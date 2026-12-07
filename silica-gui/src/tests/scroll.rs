//! Scroll areas: nested clips and offsets, and pointer input inside scrolled content.

use std::{marker::PhantomData, rc::Rc};

use super::*;
use crate::render::ScrollRegion;

fn rect(x: i32, y: i32, width: i32, height: i32) -> PhysicalRect {
    PhysicalRect::new(PhysicalPoint::new(x, y), PhysicalSize::new(width, height))
}

#[test]
fn nested_scroll_regions_combine() {
    let outer = ScrollRegion::default().enter(rect(10, 10, 100, 100), PhysicalVector::new(0, -50));
    assert_eq!(outer.clip, Some(rect(10, 10, 100, 100)));
    // The inner scroll area is laid out at y = 80, so it is drawn at y = 30, and clipped by the outer one.
    let inner = outer.enter(rect(20, 80, 50, 200), PhysicalVector::new(-5, -20));
    assert_eq!(inner.clip, Some(rect(20, 30, 50, 80)));
    assert_eq!(inner.offset, PhysicalVector::new(-5, -70));
    // A scroll area scrolled entirely out of its parent's clip clips everything.
    let hidden = outer.enter(rect(20, 300, 50, 50), PhysicalVector::zero());
    assert_eq!(hidden.clip.map(|clip| clip.is_empty()), Some(true));
}

#[test]
fn scroll_offset_is_zero_when_content_fits() {
    let state = Rc::<ScrollState>::default();
    let area = Viewport::new(state.clone());
    state.set_position(1.0, true);
    let mut layout_area = Area::new();
    layout_area.content_rect = rect(0, 0, 100, 100);
    layout_area.children_size = PhysicalSize::new(100, 40);
    assert_eq!(area.scroll_offset(&layout_area), Some(PhysicalVector::zero()));
    layout_area.children_size = PhysicalSize::new(100, 300);
    assert_eq!(area.scroll_offset(&layout_area), Some(PhysicalVector::new(0, -200)));
}

/// A 200 × 100 scroll area holding five buttons, at the top left of a laid-out GUI. Returns the scroll area and the
/// buttons.
fn scrolled_buttons(gui: &mut Gui) -> (WidgetId<ScrollArea>, Vec<WidgetId<Button>>) {
    let buttons: Vec<_> = (0..5)
        .map(|i| Button::builder(&i.to_string()).build(gui, |_| {}))
        .collect();
    // 32 pixels tall whatever the theme's control height, so that the scroll distances below are fixed.
    for button in &buttons {
        gui.modify_style(*button, |style| style.min_size.height = 32);
    }
    let size = Size::new(200, 100);
    let container = ScrollArea::builder()
        .modify_style(|style| {
            style.min_size = size;
            style.max_size = size.into();
        })
        .children(buttons.iter().map(|button| NodeId::from(*button)))
        .vertical_scroll()
        .build(gui);
    let root = Gui::node_builder()
        .modify_style(|style| style.cross_align = Align::Start)
        .child(container)
        .build(gui);
    gui.set_root(root);
    gui.layout();
    (container, buttons)
}

/// The viewport of the scroll area holding `content`.
fn viewport(gui: &Gui, content: impl Into<NodeId>) -> WidgetId<Viewport> {
    WidgetId(gui.get_parent(content.into()).unwrap(), PhantomData)
}

fn hovered(gui: &Gui, button: WidgetId<Button>) -> bool {
    gui.get_widget(button).unwrap().state() == ButtonState::Hover
}

#[test]
fn pointer_input_follows_scrolling() {
    let mut gui = test_gui();
    let (area, buttons) = scrolled_buttons(&mut gui);
    area.set_scroll(&mut gui, Axis::Vertical, 1.0);
    let viewport = viewport(&gui, buttons[0]);
    let offset = gui
        .get_widget(viewport)
        .unwrap()
        .scroll_offset(gui.get_area(viewport).unwrap())
        .unwrap();
    assert!(offset.y < 0);

    // The last button is drawn moved up by the offset, and that is where the pointer finds it.
    let last = gui.get_area(buttons[4]).unwrap().content_rect.center() + offset;
    send(&mut gui, InputEvent::MouseMotion(last));
    assert!(hovered(&gui, buttons[4]));
    assert!(buttons.iter().take(4).all(|button| !hovered(&gui, *button)));
}

#[test]
fn pointer_input_is_clipped() {
    let mut gui = test_gui();
    let (_, buttons) = scrolled_buttons(&mut gui);
    let clip = gui.get_area(viewport(&gui, buttons[0])).unwrap().content_rect;
    // The last button is laid out below the visible part of the scroll area.
    let last = gui.get_area(buttons[4]).unwrap().content_rect.center();
    assert!(!clip.contains(last));
    let (_, unhandled) = send(&mut gui, InputEvent::MouseMotion(last));
    assert!(!hovered(&gui, buttons[4]));
    assert!(unhandled.is_some());
}

#[test]
fn builder_style_and_parent_apply_to_the_frame() {
    let mut gui = test_gui();
    let root = Gui::node_builder()
        .modify_style(|style| style.cross_align = Align::Start)
        .build(&mut gui);
    let content = gui.create_node(Style {
        min_size: Size::new(10, 1000),
        ..Default::default()
    });
    let size = Size::new(200, 100);
    let frame = ScrollArea::builder()
        .modify_style(|style| {
            style.min_size = size;
            style.max_size = size.into();
            // Replaced by the builder, which arranges the viewport and its scrollbar.
            style.direction = Direction::Column;
            style.gap = 50;
        })
        .parent(root)
        .child(content)
        .vertical_scroll()
        .build(&mut gui);
    gui.set_root(root);
    gui.layout();

    assert_eq!(gui.get_parent(frame), Some(root));
    let frame_rect = gui.get_area(frame).unwrap().content_rect;
    assert_eq!(frame_rect.size, PhysicalSize::new(200, 100));
    // The viewport and the scrollbar share the frame's content box side by side, with no gap.
    let area = viewport(&gui, content);
    let bar = metric(&gui, MetricRole::CONTROL_HEIGHT);
    assert_eq!(
        gui.get_area(area).unwrap().content_rect,
        PhysicalRect::new(frame_rect.origin, PhysicalSize::new(200 - bar, 100))
    );
}

#[test]
fn both_scrollbars() {
    let mut gui = test_gui();
    let content = gui.create_node(Style {
        min_size: Size::new(1000, 1000),
        ..Default::default()
    });
    let container = ScrollArea::builder()
        .child(content)
        .horizontal_scroll()
        .vertical_scroll()
        .build(&mut gui);
    gui.set_root(container);
    gui.layout();

    let area = viewport(&gui, content);
    assert!(gui.get_style(area).unwrap().overflow.all());
    // The viewport fills the window inside the panel's border, apart from a scrollbar as wide as the control height
    // on the right and at the bottom.
    let [top, right, bottom, left] = gui.theme().surface_border(SurfaceRole::PANEL).unwrap();
    let bar = metric(&gui, MetricRole::CONTROL_HEIGHT);
    let (width, height) = (800 - left - right - bar, 600 - top - bottom - bar);
    assert_eq!(
        gui.get_area(area).unwrap().content_rect,
        PhysicalRect::new(PhysicalPoint::new(left, top), PhysicalSize::new(width, height))
    );
    let sliders: Vec<PhysicalRect> = gui
        .nodes
        .values()
        .filter(|node| {
            node.widget
                .as_ref()
                .is_some_and(|widget| widget.as_any().is::<Slider>())
        })
        .map(|node| node.area.content_rect)
        .collect();
    assert_eq!(sliders.len(), 2);
    assert!(sliders.contains(&PhysicalRect::new(
        PhysicalPoint::new(left + width, top),
        PhysicalSize::new(bar, height)
    )));
    assert!(sliders.contains(&PhysicalRect::new(
        PhysicalPoint::new(left, top + height),
        PhysicalSize::new(width, bar)
    )));
}

#[test]
fn wheel_scrolls_area_under_pointer() {
    let mut gui = test_gui();
    let (area, buttons) = scrolled_buttons(&mut gui);
    // Five 32-pixel buttons in a 100-pixel area can scroll by 60 pixels, and a line is 48 pixels.
    let first = gui.get_area(buttons[0]).unwrap().content_rect.center();
    send(&mut gui, InputEvent::MouseMotion(first));
    let (redraw, unhandled) = send(&mut gui, wheel_down(1.0));
    assert!(redraw);
    assert_eq!(unhandled, None);
    assert_eq!(area.scroll(&gui, Axis::Vertical), 0.8);
    // The scrollbar shares the scroll position.
    let scrollbar = gui
        .nodes
        .values()
        .find_map(|node| node.widget.as_ref()?.as_any().downcast_ref::<Slider>())
        .unwrap();
    assert_eq!(scrollbar.value(), 0.8);
    // Scrolling stops at the end.
    send(&mut gui, wheel_down(1.0));
    assert_eq!(area.scroll(&gui, Axis::Vertical), 1.0);
}

#[test]
fn wheel_goes_to_outer_area_if_inner_cant_scroll() {
    let mut gui = test_gui();
    // An inner scroll area whose content fits, inside an outer one whose content doesn't.
    let inner_content = gui.create_node(Style {
        min_size: Size::new(10, 10),
        ..Default::default()
    });
    let inner = ScrollArea::builder()
        .child(inner_content)
        .vertical_scroll()
        .build(&mut gui);
    let filler = gui.create_node(Style {
        min_size: Size::new(10, 2000),
        ..Default::default()
    });
    let outer = ScrollArea::builder()
        .child(inner)
        .child(filler)
        .vertical_scroll()
        .build(&mut gui);
    gui.set_root(outer);
    gui.layout();
    let point = gui.get_area(inner_content).unwrap().content_rect.center();
    send(&mut gui, InputEvent::MouseMotion(point));
    send(&mut gui, wheel_down(1.0));
    assert_eq!(inner.scroll(&gui, Axis::Vertical), 0.0);
    assert!(outer.scroll(&gui, Axis::Vertical) > 0.0);
}

#[test]
fn wheel_lines_are_logical() {
    let mut gui = test_gui();
    gui.set_scale_factor(2.0);
    let (area, buttons) = scrolled_buttons(&mut gui);
    // At 2x, the five buttons are 320 pixels in a 200-pixel area, so the content can scroll by 120 pixels, and one
    // line is 96 pixels.
    let first = gui.get_area(buttons[0]).unwrap().content_rect.center();
    send(&mut gui, InputEvent::MouseMotion(first));
    send(&mut gui, wheel_down(1.0));
    assert_eq!(area.scroll(&gui, Axis::Vertical), 0.8);
}
