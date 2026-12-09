//! Icons and pictures: every built-in icon as an icon-only button, an icon of the app's own, a button with an icon and
//! a label, and a picture.
//!
//! Run it with:
//!
//! ```sh
//! cargo run -p silica-winit --example icons
//! ```
//!
//! It shows how to:
//! - show the theme's icons, named as in the freedesktop icon naming specification, which follow the theme and are
//!   drawn in the text color (dimmed on a disabled button);
//! - name icon-only buttons for assistive technology, which the builder requires;
//! - add a symbolic icon of the app's own with a theme extension, and check that the themes have it;
//! - show an image that is content, which keeps its own colors, with alt text for assistive technology.

use silica_app::WindowOptions;
use silica_gui::*;
use silica_winit::run;

/// The app's own icon, named after the app so that it never takes the name of an icon in an icon theme.
const STAR: IconRole = IconRole::new("icons-example-star");
/// The roles the app uses beyond the built-in ones, which its themes are checked to have.
const ROLES: RoleSet = RoleSet {
    icons: &[STAR],
    ..RoleSet::EMPTY
};
/// The star's SVG, drawn like the built-in icons: 1.5-unit strokes with round joins on a 16-unit canvas. It is drawn in
/// the text color, whatever color the SVG has. An app would usually keep it in a file of its own.
const STAR_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" xmlns="http://www.w3.org/2000/svg">
  <path d="M8,2.35 L9.62,6.38 L13.94,6.67 L10.62,9.45 L11.67,13.66 L8,11.35 L4.33,13.66 L5.38,9.45 L2.06,6.67 L6.38,6.38 Z"
    fill="none" stroke="#000" stroke-width="1.5" stroke-linejoin="round"/>
</svg>"##;

/// A colorful image made in code, standing in for a photo or an app's own artwork.
fn gradient(width: usize, height: usize) -> Image {
    let mut image = Image::new(width, height);
    for (index, pixel) in image.color_data_mut().iter_mut().enumerate() {
        let (x, y) = (index % width, index / width);
        pixel.r = (255 * x / width) as u8;
        pixel.g = (255 * y / height) as u8;
        pixel.b = 192;
        pixel.a = 255;
    }
    image
}

fn build_gui(gui: &mut Gui) -> NodeId {
    let status = Label::builder("Each icon is an icon-only button. Assistive technology reads its name.").build(gui);
    // Every icon the built-in themes have, each on an icon-only button named after what it does.
    let buttons: Vec<NodeId> = IconRole::BUILT_IN
        .iter()
        .map(|role| {
            let name = role.name();
            Button::icon_builder(name, *role)
                .build(gui, move |mut context| {
                    status.set_text(context.gui(), &format!("Pressed {name}."));
                })
                .into()
        })
        .collect();
    let icons = Gui::row().gap(MetricRole::SPACING_RELATED).children(buttons).build(gui);
    // The app's own icon is used like any other.
    let star = Button::builder("Add to favorites")
        .icon(STAR)
        .build(gui, move |mut context| {
            status.set_text(context.gui(), "Added to favorites.")
        });
    // Icons dim with the button they are on.
    let save = Button::builder("Save")
        .icon(IconRole::DOCUMENT_SAVE)
        .build(gui, move |mut context| status.set_text(context.gui(), "Saved."));
    let disabled = Button::builder("Delete")
        .icon(IconRole::EDIT_DELETE)
        .enabled(false)
        .build(gui, |_| {});
    let labeled = Gui::row()
        .gap(MetricRole::SPACING_RELATED)
        .child(save)
        .child(disabled)
        .child(star)
        .build(gui);
    // A picture keeps its own colors, and shrinks to fit if there isn't room for its natural size.
    let picture = Picture::builder(gradient(240, 120), "A gradient from blue to pink and green").build(gui);
    Gui::column()
        .cross_align(Align::Start)
        .gap(MetricRole::SPACING_SECTION)
        .padding(MetricRole::WINDOW_PADDING)
        .child(icons)
        .child(labeled)
        .child(picture)
        .child(status)
        .build(gui)
}

fn main() {
    let options = WindowOptions::new("Icons Example");
    // The built-in themes, with the app's icon added and checked: a missing icon stops the app here.
    let star = IconImage::from_svg(STAR_SVG).unwrap();
    let extension = Extension::default().with_icon(STAR.name(), star);
    let themes = Themes::built_in()
        .extend(&extension)
        .unwrap()
        .with_roles(ROLES)
        .unwrap();
    run(options, themes, (), build_gui);
}
