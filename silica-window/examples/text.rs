//! Several long paragraphs in a scroll area with a vertical scrollbar.
//!
//! Run it from the workspace root, because it loads the theme by a relative path:
//!
//! ```sh
//! cargo run -p silica-window --example text
//! ```

use silica_gui::*;
use silica_window::{Window, run_gui_app};

fn build_gui(gui: &mut Gui) -> NodeId {
    // Vertically, the scroll area measures its content unbounded, so the label can be as tall as its text. The label
    // is measured wrapped to the window's width, but without an alignment it is drawn unwrapped for now (ROADMAP
    // Phase 3, label wrapping).
    let label = Label::create(gui, include_str!("ipsum.txt"));
    gui.modify_style(label, |style| {
        style.padding = SideOffsets::new_all_same(8);
    });
    // The builder returns a container holding the scroll area and its scrollbar. It is the root, so it fills the
    // window.
    ScrollAreaBuilder::new(gui, Style::default())
        .child(label)
        .vertical_scroll(gui)
        .build(gui)
}

fn main() {
    let window_attributes = Window::default_attributes().with_title("Text Example");
    run_gui_app(window_attributes, "theme/light_theme", build_gui);
}
