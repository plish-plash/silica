use crate::*;

/// Shares free space between the children that grow. Space that doesn't divide evenly goes one pixel each to the
/// first children, so none is lost.
#[derive(Default)]
struct GrowSpace {
    share: Size,
    remainder: Size,
}

impl GrowSpace {
    fn new(unused_size: Size, grow_count: i32) -> Self {
        GrowSpace {
            share: unused_size / grow_count,
            remainder: Size::new(unused_size.width % grow_count, unused_size.height % grow_count),
        }
    }
    /// The space for the next child that grows.
    fn next(&mut self) -> Size {
        let extra = Size::new(self.remainder.width.min(1), self.remainder.height.min(1));
        self.remainder -= extra;
        self.share + extra
    }
}

/// The children of `id` that take part in layout: those that aren't collapsed.
fn participating<Id: Key, Widget>(
    nodes: &SlotMap<Id, Node<Id, Widget>>,
    children: &SecondaryMap<Id, Vec<Id>>,
    id: Id,
) -> Vec<Id> {
    children.get(id).map_or_else(Vec::new, |child_ids| {
        child_ids
            .iter()
            .copied()
            .filter(|child_id| nodes[*child_id].style.visibility != Visibility::Collapsed)
            .collect()
    })
}

pub struct BoxLayout;

impl BoxLayout {
    pub fn measure<Id: Key, Widget: LayoutWidget>(
        nodes: &mut SlotMap<Id, Node<Id, Widget>>,
        children: &SecondaryMap<Id, Vec<Id>>,
        id: Id,
        mut available_space: SizeLimit,
    ) -> Size {
        let child_ids = participating(nodes, children, id);
        let style = &nodes[id].style;
        let direction = style.direction;
        let gap = style.gap;
        let mut size = Size::zero();
        for (index, child_id) in child_ids.iter().enumerate() {
            let child_size = measure(nodes, children, *child_id, available_space);
            if direction.horizontal() {
                available_space.width = available_space.width.shrink(child_size.width + gap);
                if index > 0 {
                    size.width += gap;
                }
                size.width += child_size.width;
                size.height = size.height.max(child_size.height);
            } else {
                available_space.height = available_space.height.shrink(child_size.height + gap);
                size.width = size.width.max(child_size.width);
                if index > 0 {
                    size.height += gap;
                }
                size.height += child_size.height;
            }
        }
        size
    }
    pub fn layout<Id: Key, Widget: LayoutWidget>(
        nodes: &mut SlotMap<Id, Node<Id, Widget>>,
        children: &SecondaryMap<Id, Vec<Id>>,
        id: Id,
        mut rect: Rect,
    ) {
        let child_ids = participating(nodes, children, id);
        let style = &nodes[id].style;
        let direction = style.direction;
        let main_align = style.main_align;
        let cross_align = style.cross_align;
        let gap = style.gap;
        let mut used_size = Size::zero();
        let mut grow_count = 0;
        for child_id in child_ids.iter() {
            let child = &nodes[*child_id];
            if direction.horizontal() {
                used_size.width += child.area.measured_size.width + gap;
            } else {
                used_size.height += child.area.measured_size.height + gap;
            }
            if child.style.grow {
                grow_count += 1;
            }
        }
        let unused_size = if direction.horizontal() {
            Size::new((rect.size.width - used_size.width + gap).max(0), 0)
        } else {
            Size::new(0, (rect.size.height - used_size.height + gap).max(0))
        };
        let mut grow_space = if grow_count > 0 {
            GrowSpace::new(unused_size, grow_count)
        } else {
            match main_align {
                Align::End => {
                    direction.layout_area(&mut rect, unused_size, 0);
                }
                Align::Center => {
                    direction.layout_area(&mut rect, unused_size / 2, 0);
                }
                _ => {}
            }
            GrowSpace::default()
        };
        for child_id in child_ids.iter() {
            let child = &nodes[*child_id];
            let mut child_size = child.area.measured_size;
            if child.style.grow {
                child_size += grow_space.next();
            }
            let mut child_rect = direction.layout_area(&mut rect, child_size, gap);
            child_rect = cross_align.align_area(!direction.horizontal(), child_rect, child_size);
            layout(nodes, children, *child_id, child_rect);
        }
    }
}

pub struct StackLayout;

impl StackLayout {
    pub fn measure<Id: Key, Widget: LayoutWidget>(
        nodes: &mut SlotMap<Id, Node<Id, Widget>>,
        children: &SecondaryMap<Id, Vec<Id>>,
        id: Id,
        available_space: SizeLimit,
    ) -> Size {
        let mut size = Size::zero();
        for child_id in participating(nodes, children, id) {
            let child_size = measure(nodes, children, child_id, available_space);
            size = size.max(child_size);
        }
        size
    }
    pub fn layout<Id: Key, Widget: LayoutWidget>(
        nodes: &mut SlotMap<Id, Node<Id, Widget>>,
        children: &SecondaryMap<Id, Vec<Id>>,
        id: Id,
        rect: Rect,
    ) {
        let style = &nodes[id].style;
        let direction = style.direction;
        let main_align = style.main_align;
        for child_id in participating(nodes, children, id) {
            let child = &nodes[child_id];
            let child_size = child.area.measured_size;
            let grow_align = if child.style.grow { Align::Stretch } else { main_align };
            let mut child_rect = grow_align.align_area(direction.horizontal(), rect, child_size);
            child_rect = child
                .style
                .cross_align
                .align_area(!direction.horizontal(), child_rect, child_size);
            layout(nodes, children, child_id, child_rect);
        }
    }
}

pub struct GridLayout;

impl GridLayout {
    pub fn measure<Id: Key, Widget: LayoutWidget>(
        nodes: &mut SlotMap<Id, Node<Id, Widget>>,
        children: &SecondaryMap<Id, Vec<Id>>,
        id: Id,
        mut available_space: SizeLimit,
        columns: usize,
    ) -> Size {
        let child_ids = participating(nodes, children, id);
        let style = &nodes[id].style;
        let direction = style.direction;
        let gap = style.gap;
        let mut size = Size::zero();
        // Empty columns take no space and no gaps.
        for column in 0..columns.min(child_ids.len()) {
            let mut child_size = Size::zero();
            for i in (column..child_ids.len()).step_by(columns) {
                child_size = child_size.max(measure(nodes, children, child_ids[i], available_space));
            }
            if direction.horizontal() {
                available_space.width = available_space.width.shrink(child_size.width + gap);
                if column > 0 {
                    size.width += gap;
                }
                size.width += child_size.width;
                size.height = size.height.max(child_size.height);
            } else {
                available_space.height = available_space.height.shrink(child_size.height + gap);
                size.width = size.width.max(child_size.width);
                if column > 0 {
                    size.height += gap;
                }
                size.height += child_size.height;
            }
        }
        let rows = child_ids.len().div_ceil(columns) as i32;
        if rows > 0 {
            if direction.horizontal() {
                size.height = (size.height * rows) + (gap * (rows - 1));
            } else {
                size.width = (size.width * rows) + (gap * (rows - 1));
            }
        }
        size
    }
    pub fn layout<Id: Key, Widget: LayoutWidget>(
        nodes: &mut SlotMap<Id, Node<Id, Widget>>,
        children: &SecondaryMap<Id, Vec<Id>>,
        id: Id,
        mut rect: Rect,
        columns: usize,
    ) {
        let child_ids = participating(nodes, children, id);
        if child_ids.is_empty() {
            return;
        }
        let rows = child_ids.len().div_ceil(columns) as i32;
        let style = &nodes[id].style;
        let direction = style.direction;
        let main_align = style.main_align;
        let gap = style.gap;
        // The column and row sizes are found again from the measured sizes, rather than stored while measuring, so
        // that each child's measured size stays the size it asked for.
        let mut column_sizes = vec![Size::zero(); columns.min(child_ids.len())];
        for (index, child_id) in child_ids.iter().enumerate() {
            let column_size = &mut column_sizes[index % columns];
            *column_size = column_size.max(nodes[*child_id].area.measured_size);
        }
        // Every row is as tall as the tallest child, as in `measure`.
        let largest_child_size = column_sizes
            .iter()
            .fold(Size::zero(), |size, column_size| size.max(*column_size));
        let row_size = if direction.horizontal() {
            let row_size = largest_child_size.height;
            let unused_size = rect.size.height - ((row_size * rows) + (gap * (rows - 1)));
            match style.cross_align {
                Align::End => {
                    rect.origin.y += unused_size;
                    rect.size.height -= unused_size;
                }
                Align::Center => {
                    rect.origin.y += unused_size / 2;
                    rect.size.height -= unused_size / 2;
                }
                _ => {}
            }
            row_size
        } else {
            let row_size = largest_child_size.width;
            let unused_size = rect.size.width - ((row_size * rows) + (gap * (rows - 1)));
            match style.cross_align {
                Align::End => {
                    rect.origin.x += unused_size;
                    rect.size.width -= unused_size;
                }
                Align::Center => {
                    rect.origin.x += unused_size / 2;
                    rect.size.width -= unused_size / 2;
                }
                _ => {}
            }
            row_size
        };
        let row_ids = &child_ids[0..columns.min(child_ids.len())];
        let mut used_size = Size::zero();
        let mut grow_count = 0;
        for (column, child_id) in row_ids.iter().enumerate() {
            let child = &nodes[*child_id];
            if direction.horizontal() {
                used_size.width += column_sizes[column].width + gap;
            } else {
                used_size.height += column_sizes[column].height + gap;
            }
            if child.style.grow {
                grow_count += 1;
            }
        }
        let unused_size = if direction.horizontal() {
            Size::new((rect.size.width - used_size.width + gap).max(0), 0)
        } else {
            Size::new(0, (rect.size.height - used_size.height + gap).max(0))
        };
        let mut grow_space = if grow_count > 0 {
            GrowSpace::new(unused_size, grow_count)
        } else {
            match main_align {
                Align::End => {
                    direction.layout_area(&mut rect, unused_size, 0);
                }
                Align::Center => {
                    direction.layout_area(&mut rect, unused_size / 2, 0);
                }
                _ => {}
            }
            GrowSpace::default()
        };
        for (row_index, child_id) in row_ids.iter().enumerate() {
            let child = &nodes[*child_id];
            let mut child_size = column_sizes[row_index];
            if child.style.grow {
                child_size += grow_space.next();
            }
            let mut child_rect = direction.layout_area(&mut rect, child_size, gap);
            if direction.horizontal() {
                child_rect.size.height = row_size;
            } else {
                child_rect.size.width = row_size;
            }
            for i in (row_index..child_ids.len()).step_by(columns) {
                layout(nodes, children, child_ids[i], child_rect);
                if direction.horizontal() {
                    child_rect.origin.y += row_size + gap;
                } else {
                    child_rect.origin.x += row_size + gap;
                }
            }
        }
    }
}
