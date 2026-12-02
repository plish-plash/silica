//! Scroll areas: nested clips and offsets, and pointer input inside scrolled content.

use super::*;
use crate::render::View;

fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect::new(Point::new(x, y), Size::new(width, height))
}

#[test]
fn nested_views_combine() {
    let outer = View::default().enter(rect(10, 10, 100, 100), Vector::new(0, -50));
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
