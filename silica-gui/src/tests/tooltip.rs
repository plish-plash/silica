//! Tooltips: shown below a widget once the pointer rests on it, hidden when it leaves or the user presses something.

use std::time::Duration;

use web_time::Instant;

use super::*;
use crate::accessibility::access_id;

/// Two buttons in a column, each with a tooltip.
fn tooltip_gui() -> (Gui, WidgetId<Button>, WidgetId<Button>) {
    let mut gui = test_gui();
    let a = Button::builder("A").tooltip("Does A").build(&mut gui, |_| {});
    let b = Button::builder("B").tooltip("Does B").build(&mut gui, |_| {});
    column_gui(&mut gui, &[a.into(), b.into()]);
    (gui, a, b)
}

fn hover(gui: &mut Gui, node: impl Into<NodeId>) {
    let center = gui.get_area(node.into()).unwrap().content_rect.center();
    send(gui, InputEvent::MouseMotion(center));
}

/// Shows a tooltip that is waiting, as the host does once it is due.
fn wait(gui: &mut Gui) {
    gui.handle_timers(Instant::now() + Duration::from_secs(1))
        .execute(gui, &mut ());
}

/// The tooltip shown: its popup and its text.
fn shown(gui: &Gui) -> Option<(NodeId, String)> {
    let popup = gui
        .popups
        .iter()
        .find(|popup| gui.tables.surfaces.get(popup.node) == Some(&SurfaceRole::POPUP_TOOLTIP))?;
    let label = WidgetId::<Label>(gui.children(popup.node)[0], std::marker::PhantomData);
    Some((popup.node, gui.get_widget(label)?.text()))
}

#[test]
fn a_tooltip_shows_below_its_widget_after_a_moment() {
    let (mut gui, a, _) = tooltip_gui();
    hover(&mut gui, a);
    assert_eq!(shown(&gui), None);
    assert!(gui.next_timer().is_some());
    wait(&mut gui);
    let (popup, text) = shown(&gui).expect("shown");
    assert_eq!(text, "Does A");
    assert!(!gui.popups[0].modal);
    gui.layout();
    let button = gui.get_area(a).unwrap().border_rect();
    let tooltip = gui.get_area(popup).unwrap().border_rect();
    assert_eq!(tooltip.min_y(), button.max_y());
    assert_eq!(tooltip.min_x(), button.center().x);

    // Leaving the button hides it, and deletes it.
    send(&mut gui, InputEvent::MouseMotion(PhysicalPoint::new(700, 500)));
    assert_eq!(shown(&gui), None);
    assert!(!gui.nodes.contains_key(popup));
    assert_eq!(gui.next_timer(), None);
}

#[test]
fn moving_to_the_next_widget_shows_its_tooltip_at_once() {
    let (mut gui, a, b) = tooltip_gui();
    hover(&mut gui, a);
    wait(&mut gui);
    hover(&mut gui, b);
    assert_eq!(shown(&gui).map(|(_, text)| text).as_deref(), Some("Does B"));
}

#[test]
fn a_press_hides_the_tooltip_until_the_pointer_leaves() {
    let (mut gui, a, b) = tooltip_gui();
    hover(&mut gui, a);
    wait(&mut gui);
    send(&mut gui, press());
    send(&mut gui, release());
    assert_eq!(shown(&gui), None);
    // Resting on it again doesn't bring it back.
    hover(&mut gui, a);
    wait(&mut gui);
    assert_eq!(shown(&gui), None);
    // Another widget's does.
    hover(&mut gui, b);
    wait(&mut gui);
    assert!(shown(&gui).is_some());
    // So does a key, and deleting the widget.
    send(&mut gui, tap(Key::A));
    assert_eq!(shown(&gui), None);
    hover(&mut gui, a);
    wait(&mut gui);
    gui.delete(a);
    assert_eq!(shown(&gui), None);
}

#[test]
fn command_buttons_with_a_shortcut_or_only_an_icon_get_one() {
    let mut gui = test_gui();
    let save = Command::builder("Save")
        .icon(IconRole::DOCUMENT_SAVE)
        .shortcut(Shortcut::new(Modifiers::CTRL, Key::S))
        .build(&mut gui, |_| {});
    let open = Command::builder("Open")
        .icon(IconRole::DOCUMENT_OPEN)
        .build(&mut gui, |_| {});
    let plain = Command::builder("Plain").build(&mut gui, |_| {});
    let save = Button::command_builder(save).build(&mut gui);
    let open = Button::command_builder(open).icon_only().build(&mut gui);
    let plain = Button::command_builder(plain).build(&mut gui);
    assert_eq!(
        gui.tooltip(save),
        Some(format!("Save ({})", Shortcut::new(Modifiers::CTRL, Key::S)).as_str())
    );
    assert_eq!(gui.tooltip(open), Some("Open"));
    assert_eq!(gui.tooltip(plain), None);

    // Assistive technology reads it as the description.
    column_gui(&mut gui, &[save.into(), open.into(), plain.into()]);
    let update = gui.accessibility_tree();
    let node = &update
        .nodes
        .iter()
        .find(|(id, _)| *id == access_id(open.into()))
        .unwrap()
        .1;
    assert_eq!(node.description(), Some("Open"));
}
