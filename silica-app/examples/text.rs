//! Several long paragraphs in a scroll area with a vertical scrollbar, after a line in many scripts.
//!
//! Run it with:
//!
//! ```sh
//! cargo run -p silica-app --example text
//! ```
//!
//! The built-in fonts (Inter) cover Latin, Greek and Cyrillic. With system fonts, the characters they lack are drawn
//! in fonts from the system, loaded as they are needed:
//!
//! ```sh
//! cargo run -p silica-app --example text --features system
//! ```
//!
//! With the `complex-scripts` feature too, lines in Thai, Khmer, Lao and Myanmar text break between words.

use silica_app::{Window, run};
use silica_gui::*;

/// Text in several scripts, and symbols and emoji, most of which the built-in fonts lack.
const SCRIPTS: &str = "Καλημέρα · Здравствуйте · こんにちは · 你好 · 안녕하세요 · مرحبا · नमस्ते · สวัสดี · ✓ ★ ♫ ∑ · 🎉🙂";

fn build_gui(gui: &mut Gui) -> NodeId {
    let scripts = Label::builder(SCRIPTS).font(FontRole::HEADING).build(gui);
    // Vertically, the scroll area measures its content unbounded, so the label can be as tall as its text. The text
    // wraps to the window's width.
    let label = Label::builder(include_str!("ipsum.txt")).build(gui);
    // The builder returns a container holding the scroll area and its scrollbar. It is the root, so it fills the
    // window.
    // The scroll area's frame is a panel, so its content is spaced like a panel's.
    let content = Gui::node_builder()
        .modify_style(|style| style.direction = Direction::Column)
        .metric_style(
            MetricStyle::new()
                .gap(MetricRole::SPACING_UNRELATED)
                .padding(MetricRole::PANEL_PADDING),
        )
        .child(scripts)
        .child(label)
        .build(gui);
    ScrollArea::builder().child(content).vertical_scroll().build(gui).into()
}

fn main() {
    let window_attributes = Window::default_attributes().with_title("Text Example");
    // With the `system` feature, the app connects to the system's fonts, and the built-in themes use them for the
    // characters their own fonts lack. Without it, those characters are drawn as boxes.
    #[cfg(feature = "system")]
    let system_fonts = Some(SystemFonts::new());
    #[cfg(not(feature = "system"))]
    let system_fonts = None;
    run(
        window_attributes,
        Themes::built_in_with(system_fonts.as_ref()),
        (),
        build_gui,
    );
}
