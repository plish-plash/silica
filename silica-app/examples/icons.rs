//! Icons and pictures: every built-in icon as an icon-only button, a button with an icon and a label, and a picture.
//!
//! Run it with:
//!
//! ```sh
//! cargo run -p silica-app --example icons
//! ```
//!
//! It shows how to:
//! - show the theme's icons, named as in the freedesktop icon naming specification, which follow the theme and are
//!   drawn in the text color (dimmed on a disabled button);
//! - name icon-only buttons for assistive technology, which the builder requires;
//! - show an image that is content, which keeps its own colors, with alt text for assistive technology.

use silica_app::{Window, run};
use silica_gui::*;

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
    let status = Label::create(
        gui,
        "Each icon is an icon-only button. Assistive technology reads its name.",
    );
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
    let icons = Gui::node_builder()
        .metric_style(MetricStyle::new().gap(MetricRole::SPACING_RELATED))
        .children(buttons)
        .build(gui);
    // Icons dim with the button they are on.
    let save = Button::builder("Save")
        .icon(IconRole::DOCUMENT_SAVE)
        .role(VisualRole::BUTTON_CONFIRM)
        .build(gui, move |mut context| status.set_text(context.gui(), "Saved."));
    let disabled = Button::builder("Delete")
        .icon(IconRole::EDIT_DELETE)
        .enabled(false)
        .build(gui, |_| {});
    let labeled = Gui::node_builder()
        .metric_style(MetricStyle::new().gap(MetricRole::SPACING_RELATED))
        .child(save)
        .child(disabled)
        .build(gui);
    // A picture keeps its own colors, and shrinks to fit if there isn't room for its natural size.
    let picture = Picture::builder(gradient(240, 120), "A gradient from blue to pink and green").build(gui);
    Gui::node_builder()
        .modify_style(|style| {
            style.direction = Direction::Column;
            style.cross_align = Align::Start;
        })
        .metric_style(
            MetricStyle::new()
                .gap(MetricRole::SPACING_SECTION)
                .padding(MetricRole::WINDOW_PADDING),
        )
        .child(icons)
        .child(labeled)
        .child(picture)
        .child(status)
        .build(gui)
}

fn main() {
    let window_attributes = Window::default_attributes().with_title("Icons Example");
    run(window_attributes, Themes::built_in(), (), build_gui);
}
