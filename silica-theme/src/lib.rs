//! Theme data for silica: the palette, the images in the theme's atlas, and the fonts, loaded from any
//! [`AssetSource`].
//!
//! This crate has no GPU types, so a theme can be loaded (and a `silica_gui::Gui` built with it) without a wgpu
//! device, for example in tests. `silica-gui` uploads the atlas when it first renders and draws the widgets. It depends
//! on `silica-asset` (for loading) and `silica-color`.
//!
//! The theme format is described in the docs of [`StandardTheme`]. It will be replaced when themes move to typed roles
//! (ARCHITECTURE.md, Theming, and ROADMAP Phase 5).
//!
//! The light and dark themes are built in ([`StandardTheme::light`], [`StandardTheme::dark`]): they are embedded in the
//! program, so apps need no theme files and nothing is read from the system. Their files are in this crate's `themes`
//! directory.
//!
//! # Example
//!
//! ```no_run
//! use silica_asset::DirectorySource;
//! use silica_theme::StandardTheme;
//!
//! let built_in = StandardTheme::light();
//! println!("background: {:?}", built_in.palette().background_color);
//! // A theme of the app's own, from a directory.
//! let custom = StandardTheme::load(&mut DirectorySource::new("assets/theme".into()))?;
//! # Ok::<(), silica_asset::AssetError>(())
//! ```

#![warn(missing_docs)]

use std::{
    cell::RefCell,
    io::{Error as IoError, ErrorKind},
    rc::Rc,
};

/// The text library whose font system [`FontSystem`] wraps. It is the one `glyphon` uses.
pub use cosmic_text;
use euclid::{Box2D, SideOffsets2D};
use serde::{Deserialize, Deserializer, de::Error as _};
use silica_asset::{AssetError, AssetSource, Image, MemorySource};
use silica_color::Rgba;

/// A rectangle in a theme's atlas, in pixels: `min` is inclusive and `max` exclusive.
pub type AtlasRect = Box2D<u32, Image>;
/// The size of a nine-slice's corners on each side, in atlas pixels.
pub type AtlasInsets = SideOffsets2D<u32, Image>;

/// Deserializes side offsets (such as a nine-slice's insets) from any of:
///
/// - a number, for every side;
/// - `[vertical, horizontal]`;
/// - `[top, right, bottom, left]`;
/// - a map of `top`, `right`, `bottom` and `left`, in which a missing side is zero.
///
/// Use it on a field with `#[serde(deserialize_with = "side_offsets")]`. (`SideOffsets2D` comes from euclid, so it
/// can't implement `Deserialize` here, and euclid's own implementation needs a `_unit` key.)
fn side_offsets<'de, D, T, U>(deserializer: D) -> Result<SideOffsets2D<T, U>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Copy + Default,
{
    #[derive(Deserialize)]
    #[serde(untagged, bound(deserialize = "T: Deserialize<'de> + Default"))]
    enum Form<T> {
        All(T),
        List(Vec<T>),
        Sides(Sides<T>),
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields, bound(deserialize = "T: Deserialize<'de> + Default"))]
    struct Sides<T> {
        #[serde(default)]
        top: T,
        #[serde(default)]
        right: T,
        #[serde(default)]
        bottom: T,
        #[serde(default)]
        left: T,
    }
    const EXPECTED: &str = "expected a number, a list of 2 or 4 numbers ([vertical, horizontal] or [top, right, bottom, \
                            left]), or a map of top, right, bottom and left";
    let [top, right, bottom, left] =
        match Form::<T>::deserialize(deserializer).map_err(|_| D::Error::custom(EXPECTED))? {
            Form::All(all) => [all; 4],
            Form::List(list) => match list[..] {
                [vertical, horizontal] => [vertical, horizontal, vertical, horizontal],
                [top, right, bottom, left] => [top, right, bottom, left],
                _ => return Err(D::Error::custom(EXPECTED)),
            },
            Form::Sides(sides) => [sides.top, sides.right, sides.bottom, sides.left],
        };
    Ok(SideOffsets2D::new(top, right, bottom, left))
}

/// A shared handle to a font system: the loaded fonts and the shaping caches.
///
/// Cloning is cheap and shares the same fonts. The theme owns the font system, and every label keeps a handle.
#[derive(Clone)]
pub struct FontSystem(Rc<RefCell<cosmic_text::FontSystem>>);

impl FontSystem {
    /// The user's locale (for example `en-US`), used for text shaping. Falls back to `en-US`, with a warning, if it
    /// can't be found.
    pub fn get_system_locale() -> String {
        sys_locale::get_locale().unwrap_or_else(|| {
            log::warn!("failed to get system locale, falling back to en-US");
            "en-US".to_string()
        })
    }
    /// Creates a font system with the fonts in `db` and the user's locale. System fonts are not loaded.
    pub fn new(db: cosmic_text::fontdb::Database) -> Self {
        FontSystem(Rc::new(RefCell::new(cosmic_text::FontSystem::new_with_locale_and_db(
            Self::get_system_locale(),
            db,
        ))))
    }
    /// Creates a font system with the fonts loaded from `paths` in `asset_source`.
    pub fn with_font_assets<'a, S: AssetSource>(
        asset_source: &mut S,
        paths: impl IntoIterator<Item = &'a str>,
    ) -> Result<Self, AssetError> {
        let mut db = cosmic_text::fontdb::Database::new();
        for path in paths {
            db.load_font_data(silica_asset::load_bytes(asset_source, path)?);
        }
        Ok(Self::new(db))
    }
    /// Borrows the font system mutably.
    ///
    /// # Panics
    ///
    /// Panics if it is already borrowed.
    pub fn borrow_mut(&self) -> std::cell::RefMut<'_, cosmic_text::FontSystem> {
        self.0.borrow_mut()
    }
}

/// The theme's colors. See the format description on [`StandardTheme`] for what each is used for.
#[derive(Clone, Debug, Deserialize)]
#[allow(missing_docs)]
pub struct Palette {
    pub background_color: Rgba,
    pub border_color: Rgba,
    pub gutter_color: Rgba,
    pub text_color: Rgba,
    pub accent_color: Rgba,
    pub accent_background_color: Rgba,
    /// How much brighter a hovered button is when its visual has no `hover` image: red, green and blue are multiplied
    /// by this.
    pub highlight_modifier: f32,
}

fn transparent() -> Rgba {
    Rgba::NONE
}

/// The colors of the parts of a template image.
///
/// Every image in a theme's atlas is a template: each of its channels holds how much of one part covers each pixel,
/// without the part's color. Red is the fill, green the border, blue the highlight and alpha the shadow, and the parts
/// don't overlap, so together they add up to the image's coverage. The image is drawn by painting each part with its
/// color. A part without a color isn't drawn.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct PartColors {
    /// The red channel: the body of a button, or the whole of a single-color image such as an icon.
    #[serde(default = "transparent")]
    pub fill: Rgba,
    /// The green channel: the outline.
    #[serde(default = "transparent")]
    pub border: Rgba,
    /// The blue channel: the light edge.
    #[serde(default = "transparent")]
    pub highlight: Rgba,
    /// The alpha channel: the dark edge.
    #[serde(default = "transparent")]
    pub shadow: Rgba,
}

impl PartColors {
    /// Every part in `color`.
    pub const fn splat(color: Rgba) -> Self {
        PartColors {
            fill: color,
            border: color,
            highlight: color,
            shadow: color,
        }
    }
    /// The colors with `f` applied to each.
    pub fn map(self, f: impl Fn(Rgba) -> Rgba) -> Self {
        PartColors {
            fill: f(self.fill),
            border: f(self.border),
            highlight: f(self.highlight),
            shadow: f(self.shadow),
        }
    }
}

/// An image in the atlas, drawn at its own size, and the colors of its parts.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct AtlasImage {
    /// Where the image is in the atlas.
    pub rect: AtlasRect,
    /// The colors its parts are drawn in.
    pub colors: PartColors,
}

/// An image in the atlas that stretches to any size without stretching its corners, and the colors of its parts.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct NineSliceRect {
    /// The whole image.
    pub rect: AtlasRect,
    /// The size of the corners on each side.
    #[serde(deserialize_with = "side_offsets")]
    pub insets: AtlasInsets,
    /// The colors its parts are drawn in.
    pub colors: PartColors,
}

/// A nine-slice for each state of a button-like widget. A missing state is drawn by tinting `normal` (see the format
/// description on [`StandardTheme`]).
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct ButtonVisual {
    /// Enabled, with the pointer elsewhere.
    pub normal: NineSliceRect,
    /// The pointer is over the button.
    pub hover: Option<NineSliceRect>,
    /// The button is being pressed.
    pub press: Option<NineSliceRect>,
    /// The button is disabled.
    pub disable: Option<NineSliceRect>,
}

impl ButtonVisual {
    fn rects(&self) -> impl Iterator<Item = &NineSliceRect> {
        [
            Some(&self.normal),
            self.hover.as_ref(),
            self.press.as_ref(),
            self.disable.as_ref(),
        ]
        .into_iter()
        .flatten()
    }
}

/// The contents of `config.yaml`. format.md documents this format: keep it in sync.
#[derive(Deserialize)]
struct StandardThemeConfig {
    fonts: Vec<String>,
    texture: String,
    texture_scale: f32,
    palette: Palette,
    gutter: NineSliceRect,
    button: ButtonVisual,
    button_toggled: ButtonVisual,
    button_confirm: Option<ButtonVisual>,
    button_delete: Option<ButtonVisual>,
    tab: ButtonVisual,
    tab_active: NineSliceRect,
    checkmark: AtlasImage,
    dropdown_arrow: AtlasImage,
}

/// The theme silica provides: a palette, nine-slice images from an atlas, and fonts, loaded from a theme directory
/// with [`load`](Self::load).
///
/// This is only data. `silica-gui` implements its `Theme` trait for it, which is what draws the widgets.
///
/// The format of the theme directory follows.
#[doc = include_str!("format.md")]
pub struct StandardTheme {
    font_system: FontSystem,
    atlas: Image,
    texture_scale: f32,
    palette: Palette,
    gutter: NineSliceRect,
    button: ButtonVisual,
    button_toggled: ButtonVisual,
    button_confirm: ButtonVisual,
    button_delete: ButtonVisual,
    tab: ButtonVisual,
    tab_active: NineSliceRect,
    checkmark: AtlasImage,
    dropdown_arrow: AtlasImage,
}

/// The font of the built-in themes, embedded once for both.
const BUILT_IN_FONT: &[u8] = include_bytes!("../themes/Rubik-Light.ttf");
/// The atlas of the built-in themes. It holds templates, which have no colors, so both themes share it.
const BUILT_IN_ATLAS: &[u8] = include_bytes!("../themes/atlas.png");

impl StandardTheme {
    /// The built-in light theme. It is embedded in the program, so it needs no files and reads nothing from the
    /// system.
    pub fn light() -> Self {
        Self::built_in("built-in light theme", include_bytes!("../themes/light/config.yaml"))
    }
    /// The built-in dark theme. Like [`light`](Self::light), it needs no files.
    pub fn dark() -> Self {
        Self::built_in("built-in dark theme", include_bytes!("../themes/dark/config.yaml"))
    }
    fn built_in(name: &str, config: &'static [u8]) -> Self {
        let mut source = MemorySource::new(name)
            .with("config.yaml", config)
            .with("atlas.png", BUILT_IN_ATLAS)
            .with("Rubik-Light.ttf", BUILT_IN_FONT);
        Self::load(&mut source).unwrap_or_else(|error| panic!("the {name} is invalid: {error}"))
    }
    /// Loads a theme from `asset_source`, whose root holds `config.yaml`.
    ///
    /// # Errors
    ///
    /// Returns an error if a file is missing, `config.yaml` is invalid, or one of its rectangles isn't inside the
    /// atlas. The error names the file.
    pub fn load<S: AssetSource>(asset_source: &mut S) -> Result<Self, AssetError> {
        let config: StandardThemeConfig = silica_asset::load_yaml(asset_source, "config.yaml")?;
        let font_system = FontSystem::with_font_assets(asset_source, config.fonts.iter().map(String::as_str))?;
        let atlas = silica_asset::load_image(asset_source, &config.texture)?;
        let theme = StandardTheme {
            font_system,
            atlas,
            texture_scale: config.texture_scale,
            palette: config.palette,
            gutter: config.gutter,
            button: config.button,
            button_toggled: config.button_toggled,
            button_confirm: config.button_confirm.unwrap_or(config.button),
            button_delete: config.button_delete.unwrap_or(config.button),
            tab: config.tab,
            tab_active: config.tab_active,
            checkmark: config.checkmark,
            dropdown_arrow: config.dropdown_arrow,
        };
        theme.check_rects().map_err(|message| {
            AssetError::with_path(
                &*asset_source,
                "config.yaml",
                IoError::new(ErrorKind::InvalidData, message),
            )
        })?;
        Ok(theme)
    }
    fn check_rects(&self) -> Result<(), String> {
        if !(self.texture_scale > 0.0 && self.texture_scale.is_finite()) {
            return Err(format!(
                "texture_scale: {} is not a positive number",
                self.texture_scale
            ));
        }
        let bounds = AtlasRect::from_size(self.atlas.size());
        let check = |name: &str, rect: &AtlasRect| {
            if rect.is_empty() || !bounds.contains_box(rect) {
                Err(format!(
                    "{name}: rect {rect:?} is empty or outside the {:?} atlas",
                    self.atlas.size()
                ))
            } else {
                Ok(())
            }
        };
        let check_nine_slice = |name: &str, nine_slice: &NineSliceRect| {
            check(name, &nine_slice.rect)?;
            let insets = nine_slice.insets;
            let size = nine_slice.rect.size();
            if insets.horizontal() > size.width || insets.vertical() > size.height {
                return Err(format!("{name}: insets {insets:?} are larger than the rect {size:?}"));
            }
            Ok(())
        };
        let buttons = [
            ("button", &self.button),
            ("button_toggled", &self.button_toggled),
            ("button_confirm", &self.button_confirm),
            ("button_delete", &self.button_delete),
            ("tab", &self.tab),
        ];
        for (name, visual) in buttons {
            for rect in visual.rects() {
                check_nine_slice(name, rect)?;
            }
        }
        check_nine_slice("gutter", &self.gutter)?;
        check_nine_slice("tab_active", &self.tab_active)?;
        check("checkmark", &self.checkmark.rect)?;
        check("dropdown_arrow", &self.dropdown_arrow.rect)
    }

    /// The fonts that labels are measured and drawn with.
    pub fn font_system(&self) -> &FontSystem {
        &self.font_system
    }
    /// The atlas image, which every rectangle in the theme refers to. Each image in it is a template (see
    /// [`PartColors`]).
    pub fn atlas(&self) -> &Image {
        &self.atlas
    }
    /// How many atlas pixels make one logical pixel: images are drawn at their size in the atlas divided by this. An
    /// atlas made for high-resolution screens has a scale of 2, for example.
    pub fn texture_scale(&self) -> f32 {
        self.texture_scale
    }
    /// The colors.
    pub fn palette(&self) -> &Palette {
        &self.palette
    }
    /// A recessed track, such as behind a slider. Not drawn by any built-in widget yet.
    pub fn gutter(&self) -> &NineSliceRect {
        &self.gutter
    }
    /// Normal buttons that are off, slider and scrollbar handles, and check boxes that are off.
    pub fn button(&self) -> &ButtonVisual {
        &self.button
    }
    /// Normal buttons that are on, and the box of a check box that is on.
    pub fn button_toggled(&self) -> &ButtonVisual {
        &self.button_toggled
    }
    /// Buttons that confirm an action. The same as [`button`](Self::button) if the theme doesn't define it.
    pub fn button_confirm(&self) -> &ButtonVisual {
        &self.button_confirm
    }
    /// Buttons for destructive actions. The same as [`button`](Self::button) if the theme doesn't define it.
    pub fn button_delete(&self) -> &ButtonVisual {
        &self.button_delete
    }
    /// Tabs that aren't active.
    pub fn tab(&self) -> &ButtonVisual {
        &self.tab
    }
    /// The active tab.
    pub fn tab_active(&self) -> &NineSliceRect {
        &self.tab_active
    }
    /// The check mark, drawn at its size in the atlas.
    pub fn checkmark(&self) -> &AtlasImage {
        &self.checkmark
    }
    /// The arrow on a dropdown button, drawn at its size in the atlas.
    pub fn dropdown_arrow(&self) -> &AtlasImage {
        &self.dropdown_arrow
    }
}

#[cfg(test)]
mod tests {
    use silica_asset::DirectorySource;

    use super::*;

    #[test]
    fn built_in_themes() {
        for theme in [StandardTheme::light(), StandardTheme::dark()] {
            assert!(theme.atlas().width() > 0);
            assert!(theme.font_system().borrow_mut().db().faces().count() > 0);
        }
        assert_ne!(
            StandardTheme::light().palette().background_color,
            StandardTheme::dark().palette().background_color
        );
    }

    #[test]
    fn side_offsets_forms() {
        #[derive(Deserialize)]
        struct Insets {
            #[serde(deserialize_with = "side_offsets")]
            insets: AtlasInsets,
        }
        let parse = |yaml: &'static str| {
            let mut source = MemorySource::new("test").with("a.yaml", yaml.as_bytes());
            silica_asset::load_yaml::<_, Insets>(&mut source, "a.yaml").map(|i| i.insets)
        };
        assert_eq!(parse("insets: 7").unwrap(), AtlasInsets::new_all_same(7));
        assert_eq!(parse("insets: [1, 2]").unwrap(), AtlasInsets::new(1, 2, 1, 2));
        assert_eq!(parse("insets: [1, 2, 3, 4]").unwrap(), AtlasInsets::new(1, 2, 3, 4));
        assert_eq!(
            parse("insets: { top: 5, left: 3 }").unwrap(),
            AtlasInsets::new(5, 0, 0, 3)
        );
        for bad in ["insets: [1, 2, 3]", "insets: { up: 1 }", "insets: abc"] {
            let error = parse(bad).unwrap_err().to_string();
            assert!(error.contains("a list of 2 or 4 numbers"), "{bad}: {error}");
        }
    }

    #[test]
    fn missing_theme_names_the_file() {
        let mut source = DirectorySource::new("no_such_theme".into());
        let error = StandardTheme::load(&mut source).err().unwrap();
        assert!(error.to_string().contains("config.yaml"), "{error}");
    }
}
