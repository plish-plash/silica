//! Tests that run without a GPU device or a window.

use std::{path::Path, rc::Rc};

use silica_asset::DirectorySource;

use crate::{theme::StandardTheme, *};

/// The bundled light theme. Loading it reads the font and decodes the atlas, so it is loaded once per test thread.
fn theme() -> Rc<StandardTheme> {
    thread_local! {
        static THEME: Rc<StandardTheme> = {
            let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../theme/light_theme");
            Rc::new(StandardTheme::load(&mut DirectorySource::new(path)).unwrap_or_else(|e| panic!("{e}")))
        };
    }
    THEME.with(Rc::clone)
}

/// A GUI with the bundled light theme, laid out in a 800 × 600 area. No GPU device is needed.
pub(crate) fn test_gui() -> Gui {
    let mut gui = Gui::new(theme());
    gui.set_area(Rect::new(Point::origin(), Size::new(800, 600)));
    gui
}

#[test]
fn gui_without_device() {
    let mut gui = test_gui();
    let label = Label::create(&mut gui, "Hello");
    let root = NodeBuilder::new().child(label).build(&mut gui);
    gui.set_root(root);
    gui.layout();
    let area = gui.get_area(label);
    assert!(!area.hidden);
    assert!(area.content_rect.width() > 0 && area.content_rect.height() > 0);
}
