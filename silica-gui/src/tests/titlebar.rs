//! The title bar a backend draws: what it asks of the window when it is dragged, double-clicked, clicked with the
//! secondary button, or its buttons are clicked.

use super::*;

/// A title bar as the root of a laid-out GUI, and its buttons: minimize, maximize and close.
fn titlebar_gui(gui: &mut Gui) -> (WidgetId<TitleBar>, [NodeId; 3]) {
    let bar = TitleBar::builder("Notes").build(gui);
    // A column, so the bar is as wide as the window, with room for the title to the left of the buttons.
    let root = NodeBuilder::new()
        .modify_style(|style| style.direction = Direction::Column)
        .child(bar)
        .build(gui);
    gui.set_root(root);
    gui.layout();
    let children = gui.children(bar);
    let [.., minimize, maximize, close] = children[..] else {
        unreachable!()
    };
    (bar, [minimize, maximize, close])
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
    assert_eq!(window_requests(&mut gui), []);
    send(&mut gui, motion(x + 10, y));
    send(&mut gui, motion(x + 20, y));
    assert_eq!(window_requests(&mut gui), [WindowRequest::Move]);
    send(&mut gui, release());

    send(&mut gui, press());
    send(&mut gui, release());
    send(&mut gui, press());
    send(&mut gui, release());
    assert_eq!(window_requests(&mut gui), [WindowRequest::ToggleMaximized]);

    let secondary = |pressed| {
        InputEvent::MouseButton(Mouse {
            button: PointerButton::Secondary,
            pressed,
        })
    };
    send(&mut gui, secondary(true));
    send(&mut gui, secondary(false));
    let point = PhysicalPoint::new(x + 20, y);
    assert_eq!(window_requests(&mut gui), [WindowRequest::ShowMenu(point)]);
}

#[test]
fn the_buttons_ask_the_window() {
    let mut gui = test_gui();
    let (bar, [minimize, maximize, close]) = titlebar_gui(&mut gui);
    click(&mut gui, minimize);
    click(&mut gui, maximize);
    click(&mut gui, close);
    assert_eq!(
        window_requests(&mut gui),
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

#[test]
fn the_title_is_centered_on_the_title_bar_where_it_fits() {
    let rect = |x, width| PhysicalRect::new(PhysicalPoint::new(x, 0), PhysicalSize::new(width, 20));
    let bar = rect(0, 400);
    // Room on both sides: centered on the bar, though the title's space isn't (app actions before it).
    assert_eq!(title_x(bar, rect(100, 200), 100), 150);
    // Too close to the buttons after it: as far toward the middle as it fits.
    assert_eq!(title_x(bar, rect(200, 150), 100), 200);
    assert_eq!(title_x(bar, rect(20, 200), 100), 120);
    // Wider than its space: at its start, where the ellipsis has shortened it to fit.
    assert_eq!(title_x(bar, rect(100, 50), 100), 100);
}
