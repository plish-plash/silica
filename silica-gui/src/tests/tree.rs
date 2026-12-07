//! Tree operations: attaching and re-parenting, detaching, deleting, clearing, popups, and stale handles.

use super::*;

/// The children of `node`, read from the `Gui`'s private child lists.
fn children_of(gui: &Gui, node: impl Into<NodeId>) -> Vec<NodeId> {
    gui.children.get(node.into()).cloned().unwrap_or_default()
}

fn node(gui: &mut Gui) -> NodeId {
    gui.create_node(Style::default())
}

#[test]
fn new_nodes_are_detached() {
    let mut gui = test_gui();
    let a = node(&mut gui);
    assert_eq!(gui.get_parent(a), None);
    assert_eq!(gui.get_parent(gui.root()), None);
}

#[test]
fn add_child_appends() {
    let mut gui = test_gui();
    let parent = node(&mut gui);
    let a = node(&mut gui);
    let b = node(&mut gui);
    gui.add_child(parent, a);
    gui.add_child(parent, b);
    assert_eq!(children_of(&gui, parent), [a, b]);
    assert_eq!(gui.get_parent(a), Some(parent));
    assert_eq!(gui.get_parent(b), Some(parent));
}

#[test]
fn builder_attaches_children_and_parent() {
    let mut gui = test_gui();
    let outer = node(&mut gui);
    let a = node(&mut gui);
    let b = node(&mut gui);
    let built = Gui::node_builder().child(a).child(b).parent(outer).build(&mut gui);
    assert_eq!(children_of(&gui, built), [a, b]);
    assert_eq!(gui.get_parent(a), Some(built));
    assert_eq!(gui.get_parent(built), Some(outer));
}

#[test]
fn add_child_moves_from_previous_parent() {
    let mut gui = test_gui();
    let first = node(&mut gui);
    let second = node(&mut gui);
    let child = node(&mut gui);
    gui.add_child(first, child);
    gui.add_child(second, child);
    assert_eq!(children_of(&gui, first), []);
    assert_eq!(children_of(&gui, second), [child]);
}

#[test]
fn add_child_moves_parent_link() {
    let mut gui = test_gui();
    let first = node(&mut gui);
    let second = node(&mut gui);
    let child = node(&mut gui);
    gui.add_child(first, child);
    gui.add_child(second, child);
    assert_eq!(gui.get_parent(child), Some(second));
    // So deleting the child detaches it from its new parent.
    gui.delete(child);
    assert_eq!(children_of(&gui, second), []);
}

#[test]
fn remove_child_detaches_without_deleting() {
    let mut gui = test_gui();
    let parent = node(&mut gui);
    let label = Label::builder("Keep me").build(&mut gui);
    gui.add_child(parent, label);
    gui.layout();
    gui.remove_child(parent, label);
    assert!(gui.needs_layout());
    assert_eq!(children_of(&gui, parent), []);
    assert_eq!(gui.get_parent(label), None);
    // The node still exists and can be attached again, to swap content.
    assert!(gui.get_widget(label).is_some());
    gui.add_child(parent, label);
    assert_eq!(children_of(&gui, parent), [label.into()]);
    assert_eq!(gui.get_parent(label), Some(parent));
}

#[test]
fn delete_removes_subtree() {
    let mut gui = test_gui();
    let parent = node(&mut gui);
    let child = node(&mut gui);
    let label = Label::builder("Grandchild").build(&mut gui);
    let sibling = node(&mut gui);
    gui.add_child(child, label);
    gui.add_child(parent, child);
    gui.add_child(parent, sibling);

    gui.delete(child);
    assert_eq!(children_of(&gui, parent), [sibling]);
    assert!(gui.get_widget(label).is_none());
    assert!(!gui.nodes.contains_key(child));
    assert!(!gui.nodes.contains_key(label.into()));
    assert!(gui.nodes.contains_key(sibling));
}

#[test]
fn delete_children_keeps_parent() {
    let mut gui = test_gui();
    let parent = node(&mut gui);
    let a = node(&mut gui);
    let b = Label::builder("b").build(&mut gui);
    let grandchild = node(&mut gui);
    gui.add_child(a, grandchild);
    gui.add_child(parent, a);
    gui.add_child(parent, b);
    gui.layout();

    gui.delete_children(parent);
    assert!(gui.needs_layout());
    assert!(gui.nodes.contains_key(parent));
    assert_eq!(children_of(&gui, parent), []);
    for gone in [a, b.into(), grandchild] {
        assert!(!gui.nodes.contains_key(gone));
    }
    // The parent can take new children.
    let c = node(&mut gui);
    gui.add_child(parent, c);
    assert_eq!(children_of(&gui, parent), [c]);
}

#[test]
fn clear_makes_every_id_stale() {
    let mut gui = test_gui();
    let label = Label::builder("Old").build(&mut gui);
    let old_root = Gui::node_builder().child(label).build(&mut gui);
    gui.set_root(old_root);
    gui.layout();

    gui.clear();
    assert!(gui.needs_layout());
    assert_ne!(gui.root(), old_root);
    assert!(gui.nodes.contains_key(gui.root()));
    assert_eq!(gui.nodes.len(), 1);
    assert!(gui.get_widget(label).is_none());
    // The new tree works.
    let new_label = Label::builder("New").build(&mut gui);
    gui.add_child(gui.root(), new_label);
    gui.layout();
    assert!(!gui.get_area(new_label).unwrap().hidden);
}

#[test]
fn stale_widget_ids_do_nothing() {
    let mut gui = test_gui();
    let label = Label::builder("Label").build(&mut gui);
    let button = Button::checkbox_builder("Check")
        .toggled(true)
        .build(&mut gui, |_, _| {});
    let slider = Slider::builder("Value", 0.0..=1.0).build(&mut gui, |_, _| {});
    gui.delete(label);
    gui.delete(button);
    gui.delete(slider);

    assert!(gui.get_widget(label).is_none());
    assert!(gui.get_widget_mut(label).is_none());
    // The convenience methods do nothing, and getters return a default.
    label.set_text(&mut gui, "Ignored");
    gui.set_enabled(button, false);
    button.set_toggled(&mut gui, true);
    assert!(!gui.enabled(button), "a deleted node doesn't accept input");
    assert!(!button.toggled(&gui));
    slider.set_value(&mut gui, 0.5);
    assert_eq!(slider.value(&gui), 0.0);
}

#[test]
fn stale_node_ids_do_nothing() {
    let mut gui = test_gui();
    let parent = node(&mut gui);
    let deleted = node(&mut gui);
    let dropdown = DropdownButton::builder("Choice", [(1, "One"), (2, "Two")]).build(&mut gui, |_, _| {});
    assert_eq!(dropdown.value(&gui), Some(1));
    gui.delete(deleted);
    gui.delete(dropdown);

    assert!(gui.get_style(deleted).is_none());
    assert!(gui.get_area(deleted).is_none());
    gui.modify_style(deleted, |style| style.gap = 4);
    gui.set_style(deleted, Style::default());
    gui.add_child(parent, deleted);
    gui.add_child(deleted, parent);
    gui.add_popup(deleted, PhysicalPoint::origin(), true);
    assert_eq!(children_of(&gui, parent), []);
    assert_eq!(gui.get_parent(parent), None);
    assert!(gui.popups.is_empty());
    assert_eq!(dropdown.value(&gui), None);
}

#[test]
fn ids_are_not_reused() {
    let mut gui = test_gui();
    let old = Label::builder("Old").build(&mut gui);
    gui.delete(old);
    // The new node may take the same slot, but the old id stays stale.
    let new = Label::builder("New").build(&mut gui);
    assert_ne!(NodeId::from(old), NodeId::from(new));
    assert!(gui.get_widget(old).is_none());
    assert!(gui.get_widget(new).is_some());
}

#[test]
fn style_changes_request_layout() {
    let mut gui = test_gui();
    let a = node(&mut gui);
    gui.add_child(gui.root(), a);
    gui.layout();
    assert!(!gui.needs_layout());
    gui.modify_style(a, |style| style.gap = 4);
    assert!(gui.needs_layout());
    gui.layout();
    gui.set_style(a, Style::default());
    assert!(gui.needs_layout());
    gui.layout();
    gui.set_area(PhysicalRect::new(PhysicalPoint::origin(), PhysicalSize::new(800, 600)));
    assert!(!gui.needs_layout(), "the same area doesn't need layout");
    gui.set_area(PhysicalRect::new(PhysicalPoint::origin(), PhysicalSize::new(640, 480)));
    assert!(gui.needs_layout());
}

#[test]
fn popups() {
    let mut gui = test_gui();
    let log = Log::default();
    let popup = Probe::create(&mut gui, &log, "popup", PhysicalSize::new(50, 20), Probe::pass);
    gui.layout();
    gui.add_popup(popup, PhysicalPoint::new(100, 200), false);
    // A popup is laid out at its measured size, at the given point.
    assert_eq!(
        gui.get_area(popup).unwrap().content_rect,
        PhysicalRect::new(PhysicalPoint::new(100, 200), PhysicalSize::new(50, 20))
    );
    gui.remove_popup(popup);
    assert!(gui.get_widget(popup).is_some(), "removing a popup doesn't delete it");
}

#[test]
fn modal_popup_blocks_the_tree() {
    let mut gui = test_gui();
    let log = Log::default();
    let under = Probe::create(&mut gui, &log, "under", PhysicalSize::new(10, 10), Probe::block_over);
    gui.add_child(gui.root(), under);
    let popup = Probe::create(&mut gui, &log, "popup", PhysicalSize::new(10, 10), Probe::pass);
    gui.layout();
    gui.add_popup(popup, PhysicalPoint::new(100, 100), true);
    // The pointer is over `under`, but the popup is modal: it sees the event first, and everything below it sees the
    // event blocked. The event is consumed, so it isn't returned to the host.
    for _ in 0..2 {
        let (_, unhandled) = send(&mut gui, motion(1, 1));
        assert_eq!(unhandled, None);
        let seen = log
            .borrow_mut()
            .drain(..)
            .map(|s| (s.name, s.blocked))
            .collect::<Vec<_>>();
        assert_eq!(seen, [("popup", false), ("under", true)]);
    }
    gui.remove_popup(popup);
    send(&mut gui, motion(1, 1));
    let seen = log
        .borrow_mut()
        .drain(..)
        .map(|s| (s.name, s.blocked))
        .collect::<Vec<_>>();
    assert_eq!(seen, [("under", false)]);
}

#[test]
fn popups_get_input_before_the_tree() {
    let mut gui = test_gui();
    let log = Log::default();
    let under = Probe::create(&mut gui, &log, "under", PhysicalSize::new(10, 10), Probe::block_over);
    gui.add_child(gui.root(), under);
    let first = Probe::create(&mut gui, &log, "first", PhysicalSize::new(10, 10), Probe::pass);
    let second = Probe::create(&mut gui, &log, "second", PhysicalSize::new(10, 10), Probe::block_over);
    gui.layout();
    gui.add_popup(first, PhysicalPoint::new(0, 0), false);
    gui.add_popup(second, PhysicalPoint::new(0, 0), false);
    send(&mut gui, motion(5, 5));
    // The most recent popup is on top, and blocks the widgets below it.
    let seen = log.borrow().iter().map(|s| (s.name, s.blocked)).collect::<Vec<_>>();
    assert_eq!(seen, [("second", false), ("first", true), ("under", true)]);
}

#[test]
fn popups_stay_inside_the_area() {
    let mut gui = test_gui();
    let log = Log::default();
    let popup = Probe::create(&mut gui, &log, "popup", PhysicalSize::new(50, 20), Probe::pass);
    gui.layout();
    gui.add_popup(popup, PhysicalPoint::new(780, 590), false);
    let rect = |gui: &Gui| gui.get_area(popup).unwrap().content_rect;
    assert_eq!(
        rect(&gui),
        PhysicalRect::new(PhysicalPoint::new(750, 580), PhysicalSize::new(50, 20))
    );
    // When the area shrinks, the popup is moved back inside it.
    gui.set_area(PhysicalRect::new(PhysicalPoint::origin(), PhysicalSize::new(640, 480)));
    gui.layout();
    assert_eq!(
        rect(&gui),
        PhysicalRect::new(PhysicalPoint::new(590, 460), PhysicalSize::new(50, 20))
    );
    // When it grows again, the popup returns to the point it was shown at.
    gui.set_area(PhysicalRect::new(PhysicalPoint::origin(), PhysicalSize::new(800, 600)));
    gui.layout();
    assert_eq!(
        rect(&gui),
        PhysicalRect::new(PhysicalPoint::new(750, 580), PhysicalSize::new(50, 20))
    );
}

#[test]
fn deleting_modal_popup_is_safe() {
    let mut gui = test_gui();
    let popup = gui.create_node(Style::default());
    gui.layout();
    gui.add_popup(popup, PhysicalPoint::new(100, 100), true);
    gui.delete(popup);
    // Neither input nor layout may touch the deleted node.
    send(&mut gui, motion(1, 1));
    gui.request_layout(gui.root());
    gui.layout();
    assert!(gui.popups.is_empty());
}

#[test]
fn clear_removes_popups_and_capture() {
    let mut gui = test_gui();
    let popup = gui.create_node(Style::default());
    gui.add_popup(popup, PhysicalPoint::new(100, 100), true);
    gui.captured = Some(popup);
    gui.clear();
    assert!(gui.popups.is_empty());
    assert_eq!(gui.captured, None);
}

#[test]
fn detaching_releases_capture() {
    let mut gui = test_gui();
    let log = Log::default();
    let captor = Probe::create(&mut gui, &log, "captor", PhysicalSize::new(10, 10), Probe::block_over);
    let parent = Gui::node_builder().child(captor).build(&mut gui);
    gui.add_child(gui.root(), parent);
    gui.layout();
    send(&mut gui, motion(1, 1));
    send(&mut gui, press());
    assert_eq!(gui.captured, Some(captor.into()));
    // Detaching an ancestor takes the capturing node out of the tree.
    gui.remove_child(gui.root(), parent);
    assert_eq!(gui.captured, None);
}

#[test]
#[should_panic(expected = "it is that node or one of its ancestors")]
fn add_child_rejects_cycles() {
    let mut gui = test_gui();
    let grandparent = node(&mut gui);
    let parent = node(&mut gui);
    gui.add_child(grandparent, parent);
    gui.add_child(parent, grandparent);
}

#[test]
#[should_panic(expected = "it is that node or one of its ancestors")]
fn add_child_rejects_self() {
    let mut gui = test_gui();
    let a = node(&mut gui);
    gui.add_child(a, a);
}

#[test]
#[should_panic(expected = "a builder's children must be detached")]
fn builder_rejects_attached_child() {
    let mut gui = test_gui();
    let parent = node(&mut gui);
    let child = node(&mut gui);
    gui.add_child(parent, child);
    let _ = Gui::node_builder().child(child).build(&mut gui);
}

#[test]
fn add_child_to_same_parent_moves_to_end() {
    let mut gui = test_gui();
    let parent = node(&mut gui);
    let a = node(&mut gui);
    let b = node(&mut gui);
    gui.add_child(parent, a);
    gui.add_child(parent, b);
    gui.add_child(parent, a);
    assert_eq!(children_of(&gui, parent), [b, a]);
    assert_eq!(gui.get_parent(a), Some(parent));
}

#[test]
#[should_panic(expected = "dropdown selected index 2 is out of range for 2 options")]
fn dropdown_rejects_bad_index() {
    let mut gui = test_gui();
    let _ = DropdownButton::builder("Choice", [(1, "One"), (2, "Two")])
        .selected_index(2)
        .build(&mut gui, |_, _| {});
}

#[test]
fn surface_border_is_the_node_border() {
    let mut gui = test_gui();
    let panel = Gui::node_builder()
        .surface(SurfaceRole::PANEL)
        .modify_style(|style| style.min_size = Size::new(10, 10))
        .build(&mut gui);
    gui.set_root(panel);
    gui.layout();
    assert_eq!(gui.surface(panel), Some(SurfaceRole::PANEL));
    let [top, right, bottom, left] = gui.theme().surface_border(SurfaceRole::PANEL).unwrap();
    assert_eq!(
        gui.get_area(panel).unwrap().border,
        PhysicalSideOffsets::new(top, right, bottom, left)
    );
    gui.set_surface(panel, None);
    gui.layout();
    assert_eq!(gui.get_area(panel).unwrap().border, PhysicalSideOffsets::zero());
}

#[test]
fn metric_style_comes_from_the_theme() {
    let mut gui = test_gui();
    let node = Gui::node_builder()
        .metric_style(MetricStyle::square(MetricRole::CONTROL_HEIGHT).padding(MetricRole::FIELD_PADDING))
        .build(&mut gui);
    let control = metric(&gui, MetricRole::CONTROL_HEIGHT);
    let [top, right, bottom, left] = gui
        .theme()
        .metric_sides(MetricRole::FIELD_PADDING)
        .unwrap()
        .sides
        .map(|side| side as i32);
    let box_size = PhysicalSize::new(left + right, top + bottom);
    assert_ne!(box_size, PhysicalSize::zero());
    gui.set_root(node);
    gui.layout();
    let measured = gui.get_area(node).unwrap().measured_size;
    assert_eq!(measured, PhysicalSize::splat(control) + box_size);
    // The minimum size is a floor: a larger one in the style wins, a smaller one doesn't.
    gui.modify_style(node, |style| style.min_size = Size::new(control * 2, 1));
    gui.layout();
    let measured = gui.get_area(node).unwrap().measured_size;
    assert_eq!(measured, PhysicalSize::new(control * 2, control) + box_size);
    // The padding comes from the theme, which replaces the style's.
    gui.modify_style(node, |style| style.padding = SideOffsets::new_all_same(100));
    gui.layout();
    assert_eq!(gui.get_area(node).unwrap().measured_size, measured);
    // Without the metric style, the style's padding applies again.
    gui.set_metric_style(node, MetricStyle::new());
    gui.layout();
    assert_eq!(
        gui.get_area(node).unwrap().measured_size,
        PhysicalSize::new(control * 2 + 200, 201)
    );
}

#[test]
fn styles_are_in_the_themes_grid_units() {
    let mut gui = Gui::new(Rc::new(Theme::light()));
    let grid = gui.theme().grid();
    let node = Gui::node_builder()
        .modify_style(|style| {
            style.min_size = Size::new(3, 2);
            style.padding = SideOffsets::new_all_same(1);
        })
        .build(&mut gui);
    gui.set_root(node);
    gui.set_scale_factor(1.5);
    gui.layout();
    let to_physical = |units: i32| ((units * grid) as f32 * 1.5).round() as i32;
    assert_eq!(
        gui.get_area(node).unwrap().measured_size,
        PhysicalSize::new(to_physical(3) + 2 * to_physical(1), to_physical(2) + 2 * to_physical(1))
    );
}

#[test]
fn fixed_size_comes_from_input_not_the_grid() {
    let mut gui = Gui::new(Rc::new(Theme::light()));
    let node = Gui::node_builder()
        .modify_style(|style| style.min_size = Size::new(10, 10))
        .build(&mut gui);
    gui.set_root(node);
    gui.set_fixed_size(node, FixedSize::new(Some(13), None));
    assert_eq!(gui.fixed_size(node), FixedSize::new(Some(13), None));
    gui.layout();
    let grid = gui.theme().grid();
    assert_eq!(
        gui.get_area(node).unwrap().measured_size,
        PhysicalSize::new(13, 10 * grid)
    );
}

#[test]
fn insert_child_at_index() {
    let mut gui = test_gui();
    let parent = node(&mut gui);
    let [a, b, c] = [node(&mut gui), node(&mut gui), node(&mut gui)];
    gui.add_child(parent, a);
    gui.insert_child(parent, 0, b);
    gui.insert_child(parent, 2, c);
    assert_eq!(children_of(&gui, parent), [b, a, c]);
    // Moving a child counts the index without it.
    gui.insert_child(parent, 1, b);
    assert_eq!(children_of(&gui, parent), [a, b, c]);
    gui.insert_child(parent, 2, a);
    assert_eq!(children_of(&gui, parent), [b, c, a]);
}

#[test]
#[should_panic(expected = "child index 3 is out of range")]
fn insert_child_past_the_end_panics() {
    let mut gui = test_gui();
    let parent = node(&mut gui);
    let [a, b] = [node(&mut gui), node(&mut gui)];
    gui.add_child(parent, a);
    gui.insert_child(parent, 3, b);
}

#[test]
fn segments_are_joined_to_their_neighbors() {
    let mut gui = test_gui();
    let joined = |gui: &mut Gui, labels: &[&str], vertical: bool| {
        // The segments touch, even if the style asks for a gap.
        let control = SegmentedControl::builder(
            "Choice",
            labels.iter().enumerate().map(|(index, label)| (index, *label)),
        )
        .vertical(vertical)
        .modify_style(|style| style.gap = 10)
        .build(gui, |_, _| {});
        let segments = gui.children(control).to_vec();
        let joined: Vec<Sides> = segments
            .iter()
            .map(|segment| {
                gui.get_widget(WidgetId::<Button<Segment>>(*segment, PhantomData))
                    .unwrap()
                    .joined()
            })
            .collect();
        (control, segments, joined)
    };
    let sides = |top, right, bottom, left| Sides {
        top,
        right,
        bottom,
        left,
    };
    let (row, segments, row_joined) = joined(&mut gui, &["A", "B", "C"], false);
    assert_eq!(
        row_joined,
        [
            sides(false, true, false, false),
            sides(false, true, false, true),
            sides(false, false, false, true)
        ]
    );
    let (_, _, column_joined) = joined(&mut gui, &["A", "B"], true);
    assert_eq!(
        column_joined,
        [sides(false, false, true, false), sides(true, false, false, false)]
    );
    let (_, _, single_joined) = joined(&mut gui, &["A"], false);
    assert_eq!(single_joined, [Sides::NONE]);
    gui.set_root(row);
    gui.layout();
    let first = gui.get_area(segments[0]).unwrap().content_rect;
    let second = gui.get_area(segments[1]).unwrap().content_rect;
    assert_eq!(first.max_x(), second.min_x());
    // The focus indicator follows what a segment draws, which extends over the edge it shares with the one before.
    let overlap = gui.theme().metric_sides(MetricRole::SEGMENT_OVERLAP).unwrap().sides[1] as i32;
    let focus_rect = |gui: &Gui, segment: NodeId| {
        let button = gui
            .get_widget(WidgetId::<Button<Segment>>(segment, PhantomData))
            .unwrap();
        button.focus_rect(gui.get_area(segment).unwrap(), gui.theme())
    };
    assert_eq!(focus_rect(&gui, segments[0]), first);
    assert_eq!(focus_rect(&gui, segments[1]).min_x(), second.min_x() - overlap);
    assert_eq!(focus_rect(&gui, segments[1]).max_x(), second.max_x());
}
