//! Group boxes: the title joining the panel, the content's spacing, and what assistive technology reads.

use super::*;
use crate::accessibility::{access_id, accesskit::Role};

/// A group box titled "Layout" with two buttons, as the root of a laid-out GUI, its panel and title, and the buttons.
fn group_gui(gui: &mut Gui) -> (WidgetId<GroupBox>, NodeId, NodeId, [WidgetId<Button>; 2]) {
    let a = Button::builder("A").build(gui, |_| {});
    let b = Button::builder("B").build(gui, |_| {});
    let group = GroupBox::builder("Layout").child(a).child(b).build(gui);
    let root = Gui::node_builder()
        .modify_style(|style| style.cross_align = Align::Start)
        .child(group)
        .build(gui);
    gui.set_root(root);
    gui.layout();
    let children = gui.children(group);
    let (panel, title) = (children[0], gui.children(children[1])[0]);
    (group, panel, title, [a, b])
}

#[test]
fn the_title_sits_on_the_panel_above_the_content() {
    let mut gui = test_gui();
    let (_, panel, title, [a, b]) = group_gui(&mut gui);
    assert_eq!(gui.get_parent(a), Some(panel));
    let panel_area = gui.get_area(panel).unwrap();
    let title_rect = gui.get_area(title).unwrap().content_rect;
    // The title is directly on the panel, at its start, and its look extends over the panel's top border.
    assert_eq!(
        title_rect.max_y(),
        panel_area.background_rect.min_y() - panel_area.border.top
    );
    assert_eq!(
        title_rect.min_x(),
        panel_area.background_rect.min_x() - panel_area.border.left
    );
    assert_eq!(title_rect.height(), metric(&gui, MetricRole::CONTROL_HEIGHT));
    // The widgets are stacked inside the panel, spaced by the theme's metrics.
    let padding = metric(&gui, MetricRole::GROUP_PADDING);
    let (a_rect, b_rect) = (
        gui.get_area(a).unwrap().content_rect,
        gui.get_area(b).unwrap().content_rect,
    );
    assert_eq!(a_rect.min_y(), panel_area.content_rect.min_y());
    assert_eq!(
        panel_area.content_rect.min_y() - panel_area.background_rect.min_y(),
        padding
    );
    assert_eq!(b_rect.min_y() - a_rect.max_y(), metric(&gui, MetricRole::GROUP_GAP));
}

#[test]
fn assistive_technology_sees_a_group_named_by_its_title() {
    let mut gui = test_gui();
    let (group, _, title, _) = group_gui(&mut gui);
    group.set_title(&mut gui, "Appearance");
    let update = gui.accessibility_tree();
    let node = |id: NodeId| {
        update
            .nodes
            .iter()
            .find(|(node, _)| *node == access_id(id))
            .map(|(_, node)| node)
    };
    let group_node = node(group.into()).unwrap();
    assert_eq!(
        (group_node.role(), group_node.label()),
        (Role::Group, Some("Appearance"))
    );
    // The title's label only repeats the name, so it is hidden.
    let label = gui.children(title)[0];
    assert!(node(label).is_none_or(|node| node.is_hidden()));
    assert_eq!(
        gui.get_widget(WidgetId::<Label>(label, std::marker::PhantomData))
            .unwrap()
            .text(),
        "Appearance"
    );
}
