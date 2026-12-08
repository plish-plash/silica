//! The title bar a backend draws: what it asks of the window when it is dragged, double-clicked, clicked with the
//! secondary button, or its buttons are clicked.

use super::*;

/// A title bar as the root of a laid-out GUI, and its buttons: minimize, maximize and close.
fn titlebar_gui(gui: &mut Gui) -> (WidgetId<TitleBar>, [NodeId; 3]) {
    let bar = TitleBar::builder("Notes").build(gui);
    // A column, so the bar is as wide as the window, with room for the title to the left of the buttons.
    let root = Gui::node_builder()
        .modify_style(|style| style.direction = Direction::Column)
        .child(bar)
        .build(gui);
    gui.set_root(root);
    gui.layout();
    let children = gui.children(bar);
    (bar, [children[1], children[2], children[3]])
}

#[test]
fn dragging_moves_the_window_and_double_clicking_maximizes_it() {
    let mut gui = test_gui();
    let (bar, _) = titlebar_gui(&mut gui);
    let rect = gui.get_area(bar).unwrap().content_rect;
    let (x, y) = (rect.min_x() + 20, rect.center().y);
    send(&mut gui, motion(x, y));
    send(&mut gui, press());
    // A small movement is part of a click.
    send(&mut gui, motion(x + 2, y));
    assert_eq!(gui.take_window_requests(), []);
    send(&mut gui, motion(x + 10, y));
    send(&mut gui, motion(x + 20, y));
    assert_eq!(gui.take_window_requests(), [WindowRequest::Move]);
    send(&mut gui, release());

    send(&mut gui, press());
    send(&mut gui, release());
    send(&mut gui, press());
    send(&mut gui, release());
    assert_eq!(gui.take_window_requests(), [WindowRequest::ToggleMaximized]);

    let secondary = |pressed| {
        InputEvent::MouseButton(Mouse {
            button: PointerButton::Secondary,
            pressed,
        })
    };
    send(&mut gui, secondary(true));
    send(&mut gui, secondary(false));
    let point = PhysicalPoint::new(x + 20, y);
    assert_eq!(gui.take_window_requests(), [WindowRequest::ShowMenu(point)]);
}

#[test]
fn the_buttons_ask_the_window() {
    let mut gui = test_gui();
    let (bar, [minimize, maximize, close]) = titlebar_gui(&mut gui);
    click(&mut gui, minimize);
    click(&mut gui, maximize);
    click(&mut gui, close);
    assert_eq!(
        gui.take_window_requests(),
        [
            WindowRequest::Minimize,
            WindowRequest::ToggleMaximized,
            WindowRequest::Close
        ]
    );
    // A maximized window's maximize button restores it.
    bar.set_maximized(&mut gui, true);
    assert_eq!(gui.name(maximize), Some("Restore"));
    // Buttons for what the desktop can't do are hidden.
    bar.set_controls(
        &mut gui,
        WindowControls {
            minimize: false,
            ..WindowControls::ALL
        },
    );
    assert_eq!(gui.get_style(minimize).unwrap().visibility, Visibility::Collapsed);
    assert_eq!(gui.get_style(close).unwrap().visibility, Visibility::Visible);
}
