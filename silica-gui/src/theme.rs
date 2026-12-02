use euclid::{Box2D, SideOffsets2D};
use serde::Deserialize;
use silica_asset::{AssetError, AssetSource};
use silica_layout::Size;
use silica_wgpu::{Context, Texture, TextureConfig, TextureRect, TextureSize, Uv, UvRect, draw::*, wgpu};

use crate::{
    Color, FontSystem, Pixel, Rect, Rgba,
    render::{GuiRenderer, Quad},
    widget::{ButtonState, ButtonStyle},
};

/// Draws widgets and resolves semantic colors. A [`Gui`](crate::Gui) has one theme, shared by every widget.
///
/// Silica provides [`StandardTheme`], which is loaded from files. DESIGN.md plans to replace the widget-specific
/// methods here with typed roles, so that new widgets don't need new methods (ROADMAP Phase 5).
pub trait Theme {
    /// The fonts that labels are measured and drawn with.
    fn font_system(&self) -> &FontSystem;
    /// The texture atlas that [`GuiRenderer::draw_theme_quad`] draws from.
    fn texture(&self) -> &Texture;
    /// The color for a semantic color. [`Color::Custom`] returns its own value.
    fn color(&self, color: Color) -> Rgba;
    /// The color of a button's text and icons in `state`. Not used by the built-in widgets yet.
    fn button_foreground_color(&self, state: ButtonState) -> Rgba;
    /// Draws a recessed track, such as behind a slider. Not used by the built-in widgets yet.
    fn draw_gutter(&self, renderer: &mut GuiRenderer, rect: Rect);
    /// Draws a button-like widget filling `rect`, for its style, toggled state and interaction state.
    fn draw_button(
        &self,
        renderer: &mut GuiRenderer,
        rect: Rect,
        style: ButtonStyle,
        toggled: bool,
        state: ButtonState,
    );
}

#[derive(Deserialize)]
struct StandardPalette {
    background_color: Rgba,
    border_color: Rgba,
    gutter_color: Rgba,
    text_color: Rgba,
    accent_color: Rgba,
    accent_background_color: Rgba,
    highlight_modifier: f32,
}

#[derive(Deserialize)]
struct RectConfig {
    rect: TextureRect,
}

impl RectConfig {
    fn with_texture_size(self, size: TextureSize) -> (UvRect, Size) {
        (Uv::normalize(self.rect, size), self.rect.size().to_i32().cast_unit())
    }
}

#[derive(Deserialize)]
struct NineSliceConfig {
    rect: TextureRect,
    insets: SideOffsets2D<u32, Texture>,
}

impl NineSliceConfig {
    fn with_texture_size(self, size: TextureSize) -> NineSlice<Pixel> {
        NineSlice::new(size, self.rect, self.insets)
    }
}

#[derive(Deserialize)]
struct ButtonThemeConfig {
    normal: NineSliceConfig,
    hover: Option<NineSliceConfig>,
    press: Option<NineSliceConfig>,
    disable: Option<NineSliceConfig>,
}

impl ButtonThemeConfig {
    fn with_texture_size(self, size: TextureSize) -> ButtonTheme {
        ButtonTheme {
            normal: self.normal.with_texture_size(size),
            hover: self.hover.map(|ns| ns.with_texture_size(size)),
            press: self.press.map(|ns| ns.with_texture_size(size)),
            disable: self.disable.map(|ns| ns.with_texture_size(size)),
        }
    }
}

/// The contents of `config.yaml`. theme/README.md documents this format: keep it in sync.
#[derive(Deserialize)]
struct StandardThemeConfig {
    fonts: Vec<String>,
    texture: String,
    palette: StandardPalette,
    gutter: NineSliceConfig,
    button: ButtonThemeConfig,
    button_toggled: ButtonThemeConfig,
    button_confirm: Option<ButtonThemeConfig>,
    button_delete: Option<ButtonThemeConfig>,
    tab: ButtonThemeConfig,
    tab_active: NineSliceConfig,
    checkmark: RectConfig,
}

#[derive(Clone)]
struct ButtonTheme {
    normal: NineSlice<Pixel>,
    hover: Option<NineSlice<Pixel>>,
    press: Option<NineSlice<Pixel>>,
    disable: Option<NineSlice<Pixel>>,
}

impl ButtonTheme {
    fn draw<F>(&self, renderer: &mut GuiRenderer, rect: Box2D<i32, Pixel>, state: ButtonState, state_color: F)
    where
        F: FnOnce(Rgba, ButtonState) -> Rgba,
    {
        let draw_with_fallback = |ns: Option<&NineSlice<Pixel>>| {
            if let Some(ns) = ns {
                ns.draw(renderer, rect, Rgba::WHITE);
            } else {
                self.normal.draw(renderer, rect, state_color(Rgba::WHITE, state));
            }
        };
        match state {
            ButtonState::Normal => self.normal.draw(renderer, rect, Rgba::WHITE),
            ButtonState::Hover => draw_with_fallback(self.hover.as_ref()),
            ButtonState::Press => draw_with_fallback(self.press.as_ref()),
            ButtonState::Disable => draw_with_fallback(self.disable.as_ref()),
        }
    }
}

/// The theme silica provides: a palette, nine-slice images from a texture atlas, and fonts, loaded from a theme
/// directory with [`load`](Self::load).
///
/// The format of the theme directory is described below, and in `theme/README.md` in the repository.
#[doc = include_str!("../../theme/README.md")]
pub struct StandardTheme {
    font_system: FontSystem,
    texture: Texture,
    palette: StandardPalette,
    gutter: NineSlice<Pixel>,
    button: ButtonTheme,
    button_toggled: ButtonTheme,
    button_confirm: ButtonTheme,
    button_delete: ButtonTheme,
    tab: ButtonTheme,
    tab_active: NineSlice<Pixel>,
    checkmark: (UvRect, Size),
}

impl StandardTheme {
    /// Loads a theme from `asset_source`, whose root holds `config.yaml`.
    ///
    /// The texture is created with `texture_config`, which must be the one the [`GuiResources`](crate::render::GuiResources)
    /// were created with.
    ///
    /// # Errors
    ///
    /// Returns an error if a file is missing or `config.yaml` is invalid. The error names the file.
    pub fn load<S: AssetSource>(
        context: &Context,
        texture_config: &TextureConfig,
        asset_source: &mut S,
    ) -> Result<Self, AssetError> {
        let config: StandardThemeConfig = silica_asset::load_yaml(asset_source, "config.yaml")?;
        let font_system = FontSystem::with_font_assets(asset_source, config.fonts.iter().map(String::as_str))?;
        let image = silica_asset::load_image(asset_source, &config.texture)?;
        let texture = Texture::new_with_data(
            context,
            texture_config,
            image.size().cast_unit(),
            wgpu::TextureFormat::Rgba8UnormSrgb,
            image.data(),
        );
        let texture_size = texture.size();
        let button = config.button.with_texture_size(texture_size);
        Ok(StandardTheme {
            font_system,
            texture,
            palette: config.palette,
            gutter: config.gutter.with_texture_size(texture_size),
            button: button.clone(),
            button_toggled: config.button_toggled.with_texture_size(texture_size),
            button_confirm: config
                .button_confirm
                .map(|button| button.with_texture_size(texture_size))
                .unwrap_or(button.clone()),
            button_delete: config
                .button_delete
                .map(|button| button.with_texture_size(texture_size))
                .unwrap_or(button),
            tab: config.tab.with_texture_size(texture_size),
            tab_active: config.tab_active.with_texture_size(texture_size),
            checkmark: config.checkmark.with_texture_size(texture_size),
        })
    }
    fn state_color(&self, color: Rgba, state: ButtonState) -> Rgba {
        match state {
            ButtonState::Normal => color,
            ButtonState::Hover => color * self.palette.highlight_modifier,
            ButtonState::Press => color * 0.9,
            ButtonState::Disable => color.mul_alpha(0.5),
        }
    }
}
impl Theme for StandardTheme {
    fn font_system(&self) -> &FontSystem {
        &self.font_system
    }
    fn texture(&self) -> &Texture {
        &self.texture
    }
    fn color(&self, color: Color) -> Rgba {
        match color {
            Color::Background => self.palette.background_color,
            Color::Border => self.palette.border_color,
            Color::Gutter => self.palette.gutter_color,
            Color::Accent => self.palette.accent_color,
            Color::Foreground => self.palette.text_color,
            Color::Custom(rgba) => rgba,
        }
    }
    fn button_foreground_color(&self, state: ButtonState) -> Rgba {
        self.state_color(self.palette.text_color, state)
    }
    fn draw_gutter(&self, renderer: &mut GuiRenderer, rect: Rect) {
        self.gutter.draw(renderer, rect.to_box2d(), Rgba::WHITE);
    }
    fn draw_button(
        &self,
        renderer: &mut GuiRenderer,
        rect: Rect,
        style: ButtonStyle,
        toggled: bool,
        state: ButtonState,
    ) {
        let state_color = |color, state| self.state_color(color, state);
        let rect = rect.to_box2d();
        match style {
            ButtonStyle::Normal => {
                if toggled {
                    self.button_toggled.draw(renderer, rect, state, state_color);
                } else {
                    self.button.draw(renderer, rect, state, state_color);
                }
            }
            ButtonStyle::Confirm => self.button_confirm.draw(renderer, rect, state, state_color),
            ButtonStyle::Delete => self.button_delete.draw(renderer, rect, state, state_color),
            ButtonStyle::Flat => {
                let color = if state == ButtonState::Hover || state == ButtonState::Press {
                    self.state_color(self.palette.accent_background_color, state)
                } else {
                    self.palette.background_color
                };
                renderer.draw_theme_quad(Quad {
                    rect,
                    uv: GuiRenderer::UV_WHITE,
                    color,
                });
            }
            ButtonStyle::Tab => {
                if toggled {
                    self.tab_active.draw(renderer, rect, Rgba::WHITE);
                } else {
                    self.tab.draw(renderer, rect, state, state_color);
                }
            }
            ButtonStyle::Checkbox => {
                if toggled {
                    self.button_toggled.draw(renderer, rect, state, state_color);
                    let checkmark_rect =
                        Box2D::from_origin_and_size(rect.center() - (self.checkmark.1 / 2), self.checkmark.1);
                    renderer.draw_theme_quad(Quad {
                        rect: checkmark_rect,
                        uv: self.checkmark.0,
                        color: Rgba::WHITE,
                    });
                } else {
                    self.button.draw(renderer, rect, state, state_color);
                }
            }
        };
    }
}
