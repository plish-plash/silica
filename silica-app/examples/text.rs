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

use silica_app::{Window, run};
use silica_gui::*;

/// Text in several scripts, and symbols and emoji, most of which the built-in fonts lack.
const SCRIPTS: &str = "Καλημέρα · Здравствуйте · こんにちは · 你好 · 안녕하세요 · مرحبا · नमस्ते · สวัสดี · ✓ ★ ♫ ∑ · 🎉🙂";

fn build_gui(gui: &mut Gui) -> NodeId {
    let scripts = LabelBuilder::new(SCRIPTS).font(FontRole::HEADING).build(gui);
    gui.modify_style(scripts, |style| style.padding = SideOffsets::new_all_same(8));
    // Vertically, the scroll area measures its content unbounded, so the label can be as tall as its text. The text
    // wraps to the window's width.
    let label = Label::create(gui, include_str!("ipsum.txt"));
    gui.modify_style(label, |style| {
        style.padding = SideOffsets::new_all_same(8);
    });
    // The builder returns a container holding the scroll area and its scrollbar. It is the root, so it fills the
    // window.
    let content = NodeBuilder::new()
        .modify_style(|style| style.direction = Direction::Column)
        .child(scripts)
        .child(label)
        .build(gui);
    ScrollAreaBuilder::new(gui, Style::default())
        .child(content)
        .vertical_scroll(gui)
        .build(gui)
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
