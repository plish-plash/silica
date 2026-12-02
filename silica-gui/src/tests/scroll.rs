//! Scroll areas: nested clips and offsets, and pointer input inside scrolled content.

use std::marker::PhantomData;

use super::*;
use crate::render::ScrollRegion;

fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect::new(Point::new(x, y), Size::new(width, height))
}

#[test]
fn nested_scroll_regions_combine() {
    let outer = ScrollRegion::default().enter(rect(10, 10, 100, 100), Vector::new(0, -50));
    assert_eq!(outer.clip, Some(rect(10, 10, 100, 100)));
    // The inner scroll area is laid out at y = 80, so it is drawn at y = 30, and clipped by the outer one.
    let inner = outer.enter(rect(20, 80, 50, 200), Vector::new(-5, -20));
    assert_eq!(inner.clip, Some(rect(20, 30, 50, 80)));
    assert_eq!(inner.offset, Vector::new(-5, -70));
    // A scroll area scrolled entirely out of its parent's clip clips everything.
    let hidden = outer.enter(rect(20, 300, 50, 50), Vector::zero());
    assert_eq!(hidden.clip.map(|clip| clip.is_empty()), Some(true));
}

#[test]
fn scroll_offset_is_zero_when_content_fits() {
    let mut area = ScrollArea::new(None);
    area.set_scroll(1.0, true);
    let mut layout_area = Area::new();
    layout_area.content_rect = rect(0, 0, 100, 100);
    layout_area.children_size = Size::new(100, 40);
    assert_eq!(area.scroll_offset(&layout_area), Some(Vector::zero()));
    layout_area.children_size = Size::new(100, 300);
    assert_eq!(area.scroll_offset(&layout_area), Some(Vector::new(0, -200)));
}

/// A 200 × 100 scroll area holding five buttons, at the top left of a laid-out GUI. Returns the scroll area and the
/// buttons.
fn scrolled_buttons(gui: &mut Gui) -> (WidgetId<ScrollArea>, Vec<WidgetId<Button>>) {
    let buttons: Vec<_> = (0..5).map(|i| Button::create(gui, &i.to_string(), |_| {})).collect();
    let size = Size::new(200, 100);
    let container = ScrollAreaBuilder::new(
        gui,
        Style {
            min_size: size,
            max_size: size.into(),
            direction: Direction::Column,
            ..Default::default()
        },
    )
    .children(buttons.iter().map(|button| NodeId::from(*button)))
    .vertical_scroll(gui)
    .build(gui);
    let root = NodeBuilder::new()
        .modify_style(|style| style.cross_align = Align::Start)
        .child(container)
        .build(gui);
    gui.set_root(root);
    gui.layout();
    let area = WidgetId(gui.get_parent(buttons[0]).unwrap(), PhantomData);
    (area, buttons)
}

fn hovered(gui: &Gui, button: WidgetId<Button>) -> bool {
    gui.get_widget(button).unwrap().state() == ButtonState::Hover
}

#[test]
fn pointer_input_follows_scrolling() {
    let mut gui = test_gui();
    let (area, buttons) = scrolled_buttons(&mut gui);
    area.set_scroll(&mut gui, 1.0, true);
    let offset = gui
        .get_widget(area)
        .unwrap()
        .scroll_offset(gui.get_area(area).unwrap())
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
    let (area, buttons) = scrolled_buttons(&mut gui);
    let clip = gui.get_area(area).unwrap().content_rect;
    // The last button is laid out below the visible part of the scroll area.
    let last = gui.get_area(buttons[4]).unwrap().content_rect.center();
    assert!(!clip.contains(last));
    let (_, unhandled) = send(&mut gui, InputEvent::MouseMotion(last));
    assert!(!hovered(&gui, buttons[4]));
    assert!(unhandled.is_some());
}

#[test]
fn both_scrollbars() {
    let mut gui = test_gui();
    let content = gui.create_node(Style {
        min_size: Size::new(1000, 1000),
        ..Default::default()
    });
    let container = ScrollAreaBuilder::new(&mut gui, Style::default())
        .child(content)
        .horizontal_scroll(&mut gui)
        .vertical_scroll(&mut gui)
        .build(&mut gui);
    gui.set_root(container);
    gui.layout();

    let area = gui.get_parent(content).unwrap();
    assert!(gui.get_style(area).unwrap().overflow.all());
    // The scroll area fills the window inside the 1-pixel border, apart from a 32-pixel scrollbar on the right and at
    // the bottom.
    assert_eq!(
        gui.get_area(area).unwrap().content_rect,
        Rect::new(Point::new(1, 1), Size::new(766, 566))
    );
    let sliders: Vec<Rect> = gui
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
    assert!(sliders.contains(&Rect::new(Point::new(767, 1), Size::new(32, 566))));
    assert!(sliders.contains(&Rect::new(Point::new(1, 567), Size::new(766, 32))));
}
