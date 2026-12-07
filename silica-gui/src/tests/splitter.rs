//! Splitters: dragging the divider, clamping, the keyboard, vertical splitters and what assistive technology reads.

use std::{cell::RefCell, rc::Rc};

use super::*;
use crate::accessibility::{
    access_id,
    accesskit::{self, Role},
};

/// The positions a splitter's handler reported.
type Moved = Rc<RefCell<Vec<i32>>>;

/// A splitter 400 by 200 logical pixels as the root of a laid-out GUI, built from `builder` with two empty panes.
/// Returns it, its panes and divider, and the positions its handler reported.
fn splitter_gui(
    gui: &mut Gui,
    builder: impl FnOnce(NodeId, NodeId) -> SplitterBuilder,
) -> (WidgetId<Splitter>, NodeId, NodeId, NodeId, Moved) {
    let first = gui.create_node(Style {
        min_size: Size::new(40, 40),
        ..Default::default()
    });
    let second = gui.create_node(Style::default());
    let moved = Rc::new(RefCell::new(Vec::new()));
    let splitter = {
        let moved = moved.clone();
        builder(first, second)
            .modify_style(|style| {
                style.min_size = Size::new(400, 200);
                style.max_size = Size::new(400, 200).into();
            })
            .on_moved(move |_, position| moved.borrow_mut().push(position))
            .build(gui)
    };
    gui.set_root(splitter);
    gui.layout();
    let divider = gui.children(splitter)[1];
    (splitter, first, second, divider, moved)
}

#[test]
fn dragging_the_divider_resizes_the_panes() {
    let mut gui = test_gui();
    let (splitter, first, second, divider, moved) = splitter_gui(&mut gui, |first, second| {
        Splitter::builder("Sidebar", first, second).position(100)
    });
    assert_eq!(gui.get_area(first).unwrap().content_rect.width(), 100);
    let width = metric(&gui, MetricRole::SPLITTER_WIDTH);
    // The second pane takes the rest.
    assert_eq!(gui.get_area(second).unwrap().content_rect.width(), 400 - 100 - width);
    // Grabbed off its middle, the divider keeps the spot that was grabbed under the pointer.
    let rect = gui.get_area(divider).unwrap().content_rect;
    send(&mut gui, motion(rect.min_x() + 2, 100));
    send(&mut gui, press());
    send(&mut gui, motion(rect.min_x() + 52, 120));
    gui.layout();
    assert_eq!(gui.get_area(first).unwrap().content_rect.width(), 150);
    assert!(moved.borrow().is_empty(), "the handler waits for the end of the drag");
    send(&mut gui, release());
    assert_eq!(*moved.borrow(), [150]);
    assert_eq!(splitter.position(&gui), Some(150));
    // Dragged past either end, it stops where both panes still fit.
    let drag_to = |gui: &mut Gui, x: i32| {
        gui.layout();
        let center = gui.get_area(divider).unwrap().content_rect.center();
        send(gui, InputEvent::MouseMotion(center));
        send(gui, press());
        send(gui, motion(x, 100));
        send(gui, release());
    };
    drag_to(&mut gui, 1000);
    assert_eq!(splitter.position(&gui), Some(400 - width));
    drag_to(&mut gui, -100);
    assert_eq!(splitter.position(&gui), Some(0));
}

#[test]
fn without_a_position_the_first_pane_has_its_natural_size() {
    let mut gui = test_gui();
    let (splitter, first, _, divider, _) =
        splitter_gui(&mut gui, |first, second| Splitter::builder("Sidebar", first, second));
    assert_eq!(splitter.position(&gui), None);
    assert_eq!(gui.get_area(first).unwrap().content_rect.width(), 40);
    // The pointer over the divider shows that it resizes.
    let center = gui.get_area(divider).unwrap().content_rect.center();
    send(&mut gui, InputEvent::MouseMotion(center));
    assert_eq!(gui.cursor(), CursorIcon::ResizeHorizontal);
}

#[test]
fn the_keyboard_moves_the_divider() {
    let mut gui = test_gui();
    let (splitter, _, _, divider, moved) = splitter_gui(&mut gui, |first, second| {
        Splitter::builder("Sidebar", first, second).position(100)
    });
    send(&mut gui, tap(Key::Tab));
    assert_eq!(gui.focused(), Some(divider));
    send(&mut gui, tap(Key::ArrowRight));
    send(&mut gui, tap(Key::ArrowLeft));
    send(&mut gui, tap(Key::ArrowLeft));
    send(&mut gui, tap(Key::Home));
    let step = Splitter::KEY_STEP;
    assert_eq!(*moved.borrow(), [100 + step, 100, 100 - step, 0]);
    send(&mut gui, tap(Key::End));
    assert_eq!(
        splitter.position(&gui),
        Some(400 - metric(&gui, MetricRole::SPLITTER_WIDTH))
    );
}

#[test]
fn vertical_splitters_stack_the_panes() {
    let mut gui = test_gui();
    let (_, first, second, divider, _) = splitter_gui(&mut gui, |first, second| {
        Splitter::builder("Preview", first, second).vertical(true).position(60)
    });
    let (first, second) = (
        gui.get_area(first).unwrap().content_rect,
        gui.get_area(second).unwrap().content_rect,
    );
    assert_eq!((first.height(), first.width()), (60, 400));
    assert_eq!(second.min_y(), 60 + metric(&gui, MetricRole::SPLITTER_WIDTH));
    let center = gui.get_area(divider).unwrap().content_rect.center();
    send(&mut gui, InputEvent::MouseMotion(center));
    assert_eq!(gui.cursor(), CursorIcon::ResizeVertical);
}

#[test]
fn assistive_technology_sees_a_splitter() {
    let mut gui = test_gui();
    let (_, _, _, divider, moved) = splitter_gui(&mut gui, |first, second| {
        Splitter::builder("Sidebar", first, second).position(100)
    });
    let update = gui.accessibility_tree();
    let node = update
        .nodes
        .iter()
        .find(|(id, _)| *id == access_id(divider))
        .map(|(_, node)| node)
        .unwrap();
    assert_eq!(
        (node.role(), node.label(), node.numeric_value()),
        (Role::Splitter, Some("Sidebar"), Some(100.0))
    );
    let executor = gui.handle_accessibility_action(&accesskit::ActionRequest {
        action: accesskit::Action::Increment,
        target_tree: accesskit::TreeId::ROOT,
        target_node: access_id(divider),
        data: None,
    });
    executor.execute(&mut gui, &mut ());
    assert_eq!(*moved.borrow(), [100 + Splitter::KEY_STEP]);
}
