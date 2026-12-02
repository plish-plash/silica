//! Input routing: hover, press and click state, `Block` and `Grab`, unhandled events, and dispatch order.

use std::{cell::Cell, rc::Rc};

use super::*;

/// A GUI whose root is a column holding `children` at their measured sizes, from the top left. Laid out.
fn column_gui(gui: &mut Gui, children: &[NodeId]) {
    let root = NodeBuilder::new()
        .modify_style(|style| {
            style.direction = Direction::Column;
            style.cross_align = Align::Start;
        })
        .children(children.iter().copied())
        .build(gui);
    gui.set_root(root);
    gui.layout();
}

/// A push button that counts its clicks, alone in a laid-out GUI. Returns the button, its click count, and a point
/// inside it.
fn button_gui(gui: &mut Gui, builder: ButtonBuilder) -> (WidgetId<Button>, Rc<Cell<u32>>, (i32, i32)) {
    let clicks = Rc::new(Cell::new(0));
    let button = {
        let clicks = clicks.clone();
        builder
            .label(gui, "OK")
            .build(gui, move |_| clicks.set(clicks.get() + 1))
    };
    column_gui(gui, &[button.into()]);
    let center = gui.get_area(button).unwrap().content_rect.center();
    (button, clicks, (center.x, center.y))
}

fn state(gui: &Gui, button: WidgetId<Button>) -> ButtonState {
    gui.get_widget(button).unwrap().state()
}

// Buttons

#[test]
fn button_hover() {
    let mut gui = test_gui();
    let (button, _, (x, y)) = button_gui(&mut gui, ButtonBuilder::new());
    assert_eq!(state(&gui, button), ButtonState::Normal);

    let (redraw, unhandled) = send(&mut gui, motion(x, y));
    assert_eq!(state(&gui, button), ButtonState::Hover);
    assert!(redraw);
    assert_eq!(unhandled, None);

    // Moving within the button changes nothing.
    let (redraw, _) = send(&mut gui, motion(x + 1, y));
    assert!(!redraw);

    let (redraw, unhandled) = send(&mut gui, motion(700, 500));
    assert_eq!(state(&gui, button), ButtonState::Normal);
    assert!(redraw);
    assert!(unhandled.is_some());
}

#[test]
fn pointer_leaving_clears_hover() {
    let mut gui = test_gui();
    let (button, _, (x, y)) = button_gui(&mut gui, ButtonBuilder::new());
    send(&mut gui, motion(x, y));
    let (redraw, unhandled) = send(&mut gui, InputEvent::MouseOut);
    assert_eq!(state(&gui, button), ButtonState::Normal);
    assert!(redraw);
    assert_eq!(unhandled, Some(InputEvent::MouseOut));
    // Until the pointer moves again, it isn't over the button, even though its last position is.
    send(&mut gui, key(Modifiers::NONE, Key::X));
    assert_eq!(state(&gui, button), ButtonState::Normal);
}

#[test]
fn button_click() {
    let mut gui = test_gui();
    let (button, clicks, (x, y)) = button_gui(&mut gui, ButtonBuilder::new());
    send(&mut gui, motion(x, y));

    let (redraw, unhandled) = send(&mut gui, press());
    assert_eq!(state(&gui, button), ButtonState::Press);
    assert!(redraw);
    assert_eq!(unhandled, None);
    // Buttons currently activate on press (ROADMAP Phase 4.2 changes this to release).
    assert_eq!(clicks.get(), 1);

    send(&mut gui, release());
    assert_eq!(state(&gui, button), ButtonState::Hover);
    assert_eq!(clicks.get(), 1);
}

#[test]
fn button_press_outside() {
    let mut gui = test_gui();
    let (button, clicks, _) = button_gui(&mut gui, ButtonBuilder::new());
    send(&mut gui, motion(700, 500));
    let (_, unhandled) = send(&mut gui, press());
    assert_eq!(state(&gui, button), ButtonState::Normal);
    assert_eq!(clicks.get(), 0);
    assert!(matches!(unhandled, Some(InputEvent::MouseButton(_))));
}

#[test]
fn button_ignores_other_mouse_buttons() {
    let mut gui = test_gui();
    let (_, clicks, (x, y)) = button_gui(&mut gui, ButtonBuilder::new());
    send(&mut gui, motion(x, y));
    send(
        &mut gui,
        InputEvent::MouseButton(Mouse {
            primary: false,
            pressed: true,
        }),
    );
    assert_eq!(clicks.get(), 0);
}

#[test]
fn disabled_button_blocks_without_reacting() {
    let mut gui = test_gui();
    let (button, clicks, (x, y)) = button_gui(&mut gui, ButtonBuilder::new().enabled(false));
    let (redraw, unhandled) = send(&mut gui, motion(x, y));
    assert!(!redraw);
    assert_eq!(unhandled, None);
    send(&mut gui, press());
    assert_eq!(state(&gui, button), ButtonState::Disable);
    assert_eq!(clicks.get(), 0);
}

#[test]
fn toggle_button() {
    let mut gui = test_gui();
    let toggled = Rc::new(Cell::new(None));
    let button = {
        let toggled = toggled.clone();
        Button::create_toggle(&mut gui, "Bold", false, move |_, on| toggled.set(Some(on)))
    };
    column_gui(&mut gui, &[button.into()]);
    let center = gui.get_area(button).unwrap().content_rect.center();
    send(&mut gui, motion(center.x, center.y));
    send(&mut gui, press());
    assert_eq!(toggled.get(), Some(true));
    assert!(button.toggled(&gui));
    send(&mut gui, release());
    send(&mut gui, press());
    assert_eq!(toggled.get(), Some(false));
    assert!(!button.toggled(&gui));
}

#[test]
fn shortcut() {
    let mut gui = test_gui();
    let save = Shortcut::new(Modifiers::COMMAND, Key::S);
    let (button, clicks, _) = button_gui(&mut gui, ButtonBuilder::new().shortcut(save));
    send(&mut gui, motion(700, 500));
    send(&mut gui, key(Modifiers::COMMAND, Key::X));
    assert_eq!(clicks.get(), 0);
    send(&mut gui, key(Modifiers::COMMAND, Key::S));
    assert_eq!(clicks.get(), 1);
    assert_eq!(state(&gui, button), ButtonState::Press);
    // Any later event that isn't the shortcut releases it.
    send(&mut gui, key_release());
    assert_eq!(state(&gui, button), ButtonState::Normal);
}

#[test]
fn shortcut_modifiers_must_match_exactly() {
    let mut gui = test_gui();
    let save = Shortcut::new(Modifiers::COMMAND, Key::S);
    let (_, clicks, _) = button_gui(&mut gui, ButtonBuilder::new().shortcut(save));
    send(&mut gui, key(Modifiers::NONE, Key::S));
    send(&mut gui, key(Modifiers::COMMAND.with(Modifiers::SHIFT), Key::S));
    assert_eq!(clicks.get(), 0);
}

#[test]
fn shortcut_is_handled() {
    let mut gui = test_gui();
    let (_, clicks, _) = button_gui(&mut gui, ButtonBuilder::new().shortcut(Shortcut::key(Key::S)));
    send(&mut gui, motion(700, 500));
    let (_, unhandled) = send(&mut gui, key(Modifiers::NONE, Key::S));
    assert_eq!(clicks.get(), 1);
    assert_eq!(unhandled, None);
}

// Sliders, which grab the pointer while dragged

#[test]
fn slider_drag_grabs() {
    let mut gui = test_gui();
    let value = Rc::new(Cell::new(None));
    let slider = {
        let value = value.clone();
        Slider::create(&mut gui, false, move |_, v| value.set(Some(v)))
    };
    // A 132 pixel track with a 32 pixel handle leaves 100 pixels of travel.
    gui.modify_style(slider, |style| style.min_size = Size::new(132, 32));
    column_gui(&mut gui, &[slider.into()]);
    assert_eq!(
        gui.get_area(slider).unwrap().content_rect,
        Rect::new(Point::origin(), Size::new(132, 32))
    );

    send(&mut gui, motion(66, 16));
    send(&mut gui, press());
    assert_eq!(value.get(), Some(0.5));
    assert_eq!(slider.value(&gui), 0.5);

    // While dragging, the slider follows the pointer outside its track.
    let (_, unhandled) = send(&mut gui, motion(300, 300));
    assert_eq!(unhandled, None);
    assert_eq!(value.get(), Some(1.0));
    send(&mut gui, motion(-50, 300));
    assert_eq!(value.get(), Some(0.0));

    send(&mut gui, release());
    value.set(None);
    // After release, moving the pointer doesn't change the value, and events are no longer captured.
    let (_, unhandled) = send(&mut gui, motion(100, 100));
    assert_eq!(value.get(), None);
    assert!(unhandled.is_some());
}

#[test]
fn slider_without_travel() {
    let mut gui = test_gui();
    let value = Rc::new(Cell::new(None));
    let slider = {
        let value = value.clone();
        Slider::create(&mut gui, false, move |_, v| value.set(Some(v)))
    };
    // The track is exactly as long as the handle.
    column_gui(&mut gui, &[slider.into()]);
    assert_eq!(gui.get_area(slider).unwrap().content_rect.width(), 32);
    send(&mut gui, motion(20, 16));
    send(&mut gui, press());
    assert_eq!(value.get(), Some(0.0));
}

// Routing

#[test]
fn dispatch_order() {
    let mut gui = test_gui();
    let log = Log::default();
    let size = Size::new(10, 10);
    let a1 = Probe::create(&mut gui, &log, "a1", size, Probe::pass);
    let a = Probe::create(&mut gui, &log, "a", size, Probe::pass);
    gui.add_child(a, a1);
    let b = Probe::create(&mut gui, &log, "b", size, Probe::pass);
    let root = Probe::create(&mut gui, &log, "root", size, Probe::pass);
    gui.add_child(root, a);
    gui.add_child(root, b);
    gui.set_root(root);
    gui.layout();

    send(&mut gui, motion(1, 1));
    // Depth-first, children before their parent, later children before earlier ones.
    assert_eq!(take_names(&log), ["b", "a1", "a", "root"]);
}

#[test]
fn block_marks_event_for_widgets_below() {
    let mut gui = test_gui();
    let log = Log::default();
    let size = Size::new(50, 50);
    let below = Probe::create(&mut gui, &log, "below", size, Probe::block_over);
    let above = Probe::create(&mut gui, &log, "above", size, Probe::block_over);
    let root = NodeBuilder::new()
        .modify_style(|style| style.layout = Layout::Stack)
        .child(below)
        .child(above)
        .build(&mut gui);
    gui.set_root(root);
    gui.layout();

    let (_, unhandled) = send(&mut gui, motion(10, 10));
    assert_eq!(unhandled, None);
    // The widget below still sees the event, marked as blocked.
    assert_eq!(
        *log.borrow(),
        [
            Seen {
                name: "above",
                blocked: false,
                grabbed: false
            },
            Seen {
                name: "below",
                blocked: true,
                grabbed: false
            },
        ]
    );
}

#[test]
fn overlapping_buttons_only_topmost_hovers() {
    let mut gui = test_gui();
    let below = Button::create(&mut gui, "Below", |_| {});
    let above = Button::create(&mut gui, "Above", |_| {});
    let root = NodeBuilder::new()
        .modify_style(|style| style.layout = Layout::Stack)
        .child(below)
        .child(above)
        .build(&mut gui);
    gui.set_root(root);
    gui.layout();
    // Both buttons fill the stack's width and are centered vertically by their own cross alignment.
    assert_eq!(
        gui.get_area(above).unwrap().content_rect,
        gui.get_area(below).unwrap().content_rect
    );
    let center = gui.get_area(above).unwrap().content_rect.center();
    send(&mut gui, motion(center.x, center.y));
    assert_eq!(state(&gui, above), ButtonState::Hover);
    assert_eq!(state(&gui, below), ButtonState::Normal);
}

#[test]
fn grab_routes_next_event_only_to_grabber() {
    let mut gui = test_gui();
    let log = Log::default();
    let size = Size::new(10, 10);
    let child = Probe::create(&mut gui, &log, "child", size, Probe::pass);
    let grabber = Probe::create(&mut gui, &log, "grabber", size, Probe::grab);
    gui.add_child(grabber, child);
    let other = Probe::create(&mut gui, &log, "other", size, Probe::pass);
    column_gui(&mut gui, &[grabber.into(), other.into()]);

    let (_, unhandled) = send(&mut gui, motion(500, 500));
    assert_eq!(unhandled, None);
    assert_eq!(take_names(&log), ["other", "child", "grabber"]);

    // The grab lasts one event at a time: the grabber keeps it by returning `Grab` again.
    for _ in 0..2 {
        send(&mut gui, motion(500, 500));
        let seen = log.borrow_mut().drain(..).collect::<Vec<_>>();
        assert_eq!(seen.iter().map(|s| s.name).collect::<Vec<_>>(), ["child", "grabber"]);
        assert!(seen.iter().all(|s| s.grabbed));
    }
}

#[test]
fn grab_released_when_not_renewed() {
    let mut gui = test_gui();
    let log = Log::default();
    let grabber = Probe::create(&mut gui, &log, "grabber", Size::new(10, 10), Probe::grab);
    let other = Probe::create(&mut gui, &log, "other", Size::new(10, 10), Probe::pass);
    column_gui(&mut gui, &[grabber.into(), other.into()]);
    send(&mut gui, motion(1, 1));
    take_names(&log);
    // From now on the grabber passes, so it sees the next event alone but doesn't renew the grab.
    if let Some(probe) = gui.get_widget_mut(grabber) {
        probe.respond = Probe::pass;
    }
    send(&mut gui, motion(1, 1));
    assert_eq!(take_names(&log), ["grabber"]);
    send(&mut gui, motion(1, 1));
    assert_eq!(take_names(&log), ["other", "grabber"]);
}

#[test]
fn hidden_nodes_get_no_input() {
    let mut gui = test_gui();
    let log = Log::default();
    let visible = Probe::create(&mut gui, &log, "visible", Size::new(10, 10), Probe::pass);
    let hidden = Probe::create(&mut gui, &log, "hidden", Size::new(10, 10), Probe::pass);
    gui.modify_style(hidden, |style| style.visibility = Visibility::Hidden);
    column_gui(&mut gui, &[visible.into(), hidden.into()]);
    send(&mut gui, motion(1, 1));
    assert_eq!(take_names(&log), ["visible"]);
}

#[test]
fn overflowing_children_are_clipped() {
    let mut gui = test_gui();
    let log = Log::default();
    let probe = Probe::create(&mut gui, &log, "probe", Size::new(20, 20), Probe::block_over);
    let parent = NodeBuilder::new()
        .modify_style(|style| style.max_size = Size::new(10, 10).into())
        .child(probe)
        .build(&mut gui);
    column_gui(&mut gui, &[parent]);
    assert!(gui.get_area(parent).unwrap().overflowed);
    // Inside the probe, but outside its parent's content box.
    let (_, unhandled) = send(&mut gui, motion(15, 15));
    assert!(log.borrow().last().unwrap().blocked);
    assert!(unhandled.is_some());
    let (_, unhandled) = send(&mut gui, motion(5, 5));
    assert!(!log.borrow().last().unwrap().blocked);
    assert!(unhandled.is_none());
}

#[test]
fn unhandled_events_are_returned() {
    let mut gui = test_gui();
    let log = Log::default();
    let probe = Probe::create(&mut gui, &log, "probe", Size::new(10, 10), Probe::pass);
    column_gui(&mut gui, &[probe.into()]);
    let (_, unhandled) = send(&mut gui, key(Modifiers::NONE, Key::Q));
    assert_eq!(unhandled, Some(key(Modifiers::NONE, Key::Q)));
    let (_, unhandled) = send(&mut gui, InputEvent::MouseWheel(1.5));
    assert!(matches!(unhandled, Some(InputEvent::MouseWheel(delta)) if delta == 1.5));
}

#[test]
fn container_with_background_blocks_pointer() {
    let mut gui = test_gui();
    let panel = NodeBuilder::new()
        .modify_style(|style| {
            style.background_color = Some(Color::Background);
            style.min_size = Size::new(100, 100);
        })
        .build(&mut gui);
    column_gui(&mut gui, &[panel]);
    let (_, unhandled) = send(&mut gui, motion(50, 50));
    assert_eq!(unhandled, None);
    let (_, unhandled) = send(&mut gui, motion(150, 50));
    assert!(unhandled.is_some());
}
