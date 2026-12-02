use crate::*;

/// Shares free space between the children that grow. Space that doesn't divide evenly goes one pixel each to the
/// first children, so none is lost.
struct GrowSpace {
    share: i32,
    remainder: i32,
}

impl GrowSpace {
    /// Shares `free` pixels between `count` children. `count` must not be zero.
    fn new(free: i32, count: i32) -> Self {
        GrowSpace {
            share: free / count,
            remainder: free % count,
        }
    }
    /// The space for the next child that grows.
    fn next(&mut self) -> i32 {
        let extra = self.remainder.min(1);
        self.remainder -= extra;
        self.share + extra
    }
}

/// Shares a [`Limit`] between the children that grow while measuring: each is offered an equal share of bounded
/// space, or unbounded space.
struct GrowLimit(Option<GrowSpace>);

impl GrowLimit {
    fn new(free: Limit, count: i32) -> Self {
        GrowLimit(free.bound().map(|free| GrowSpace::new(free, count.max(1))))
    }
    fn next(&mut self) -> Limit {
        match &mut self.0 {
            Some(space) => Limit::Max(space.next()),
            None => Limit::Unbounded,
        }
    }
}

/// The length of `size` along the horizontal axis if `horizontal` is true, otherwise along the vertical one.
fn length(size: Size, horizontal: bool) -> i32 {
    if horizontal { size.width } else { size.height }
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

/// The total size of `count` gaps of `gap` pixels between children, which is zero if there are no children.
fn gaps(gap: i32, count: usize) -> i32 {
    gap * (count as i32 - 1).max(0)
}

pub struct BoxLayout;

impl BoxLayout {
    pub fn measure<Id: Key, Widget: LayoutWidget>(
        nodes: &mut SlotMap<Id, Node<Id, Widget>>,
        children: &SecondaryMap<Id, Vec<Id>>,
        id: Id,
        available_space: SizeLimit,
    ) -> Size {
        let child_ids = participating(nodes, children, id);
        let style = &nodes[id].style;
        let horizontal = style.direction.horizontal();
        let gaps = gaps(style.gap, child_ids.len());
        let main_space = available_space.axis(horizontal).shrink(gaps);
        let (growing, fixed): (Vec<Id>, Vec<Id>) = child_ids
            .iter()
            .copied()
            .partition(|child_id| nodes[*child_id].style.grow);
        let mut used = 0;
        let mut cross_size = 0;
        let mut add = |child_size: Size| {
            used += length(child_size, horizontal);
            cross_size = cross_size.max(length(child_size, !horizontal));
        };
        let mut fixed_used = 0;
        for child_id in fixed {
            let child_size = measure(
                nodes,
                children,
                child_id,
                available_space.with_axis(horizontal, main_space),
            );
            fixed_used += length(child_size, horizontal);
            add(child_size);
        }
        let mut grow_limit = GrowLimit::new(main_space.shrink(fixed_used), growing.len() as i32);
        for child_id in growing {
            let limit = grow_limit.next();
            add(measure(
                nodes,
                children,
                child_id,
                available_space.with_axis(horizontal, limit),
            ));
        }
        let main_size = if child_ids.is_empty() { 0 } else { used + gaps };
        if horizontal {
            Size::new(main_size, cross_size)
        } else {
            Size::new(cross_size, main_size)
        }
    }
    pub fn layout<Id: Key, Widget: LayoutWidget>(
        nodes: &mut SlotMap<Id, Node<Id, Widget>>,
        children: &SecondaryMap<Id, Vec<Id>>,
        id: Id,
        mut rect: Rect,
    ) -> BoolVector2D {
        let child_ids = participating(nodes, children, id);
        let style = &nodes[id].style;
        let direction = style.direction;
        let horizontal = direction.horizontal();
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
        let free = length(rect.size, horizontal) - length(used_size, horizontal) + gap;
        let cross_size = length(rect.size, !horizontal);
        let unused_size = if horizontal {
            Size::new(free.max(0), 0)
        } else {
            Size::new(0, free.max(0))
        };
        let mut grow_space = if grow_count > 0 {
            GrowSpace::new(length(unused_size, direction.horizontal()), grow_count)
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
            GrowSpace::new(0, 1)
        };
        let mut cross_overflow = false;
        for child_id in child_ids.iter() {
            let child = &nodes[*child_id];
            let mut child_size = child.area.measured_size;
            cross_overflow |= length(child_size, !horizontal) > cross_size;
            if child.style.grow {
                let extra = grow_space.next();
                if direction.horizontal() {
                    child_size.width += extra;
                } else {
                    child_size.height += extra;
                }
            }
            let mut child_rect = direction.layout_area(&mut rect, child_size, gap);
            child_rect = cross_align.align_area(!direction.horizontal(), child_rect, child_size);
            layout(nodes, children, *child_id, child_rect);
        }
        let (x, y) = if horizontal {
            (free < 0, cross_overflow)
        } else {
            (cross_overflow, free < 0)
        };
        BoolVector2D { x, y }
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
    ) -> BoolVector2D {
        let style = &nodes[id].style;
        let direction = style.direction;
        let main_align = style.main_align;
        let mut overflow = BoolVector2D { x: false, y: false };
        for child_id in participating(nodes, children, id) {
            let child = &nodes[child_id];
            let child_size = child.area.measured_size;
            let grow_align = if child.style.grow { Align::Stretch } else { main_align };
            let mut child_rect = grow_align.align_area(direction.horizontal(), rect, child_size);
            child_rect = child
                .style
                .cross_align
                .align_area(!direction.horizontal(), child_rect, child_size);
            // A child is never made smaller than its measured size.
            child_rect.size = child_rect.size.max(child_size);
            overflow.x |= child_size.width > rect.width();
            overflow.y |= child_size.height > rect.height();
            layout(nodes, children, child_id, child_rect);
        }
        overflow
    }
}

pub struct GridLayout;

impl GridLayout {
    pub fn measure<Id: Key, Widget: LayoutWidget>(
        nodes: &mut SlotMap<Id, Node<Id, Widget>>,
        children: &SecondaryMap<Id, Vec<Id>>,
        id: Id,
        available_space: SizeLimit,
        columns: usize,
    ) -> Size {
        let child_ids = participating(nodes, children, id);
        if child_ids.is_empty() {
            return Size::zero();
        }
        let style = &nodes[id].style;
        let horizontal = style.direction.horizontal();
        let gap = style.gap;
        let columns = columns.min(child_ids.len());
        let rows = child_ids.len().div_ceil(columns);
        let main_gaps = gaps(gap, columns);
        let main_space = available_space.axis(horizontal).shrink(main_gaps);
        let mut used = 0;
        let mut row_size = 0;
        // Measures the children in a column with `limit` on the main axis, and returns the column's size.
        let mut measure_column = |nodes: &mut SlotMap<Id, Node<Id, Widget>>, column: usize, limit: Limit| {
            let mut column_size = 0;
            for child_id in child_ids[column..].iter().step_by(columns) {
                let child_size = measure(nodes, children, *child_id, available_space.with_axis(horizontal, limit));
                column_size = column_size.max(length(child_size, horizontal));
                row_size = row_size.max(length(child_size, !horizontal));
            }
            column_size
        };
        // A column grows if its first child does.
        let (growing, fixed): (Vec<usize>, Vec<usize>) =
            (0..columns).partition(|column| nodes[child_ids[*column]].style.grow);
        for column in fixed {
            used += measure_column(nodes, column, main_space);
        }
        let mut grow_limit = GrowLimit::new(main_space.shrink(used), growing.len() as i32);
        for column in growing {
            used += measure_column(nodes, column, grow_limit.next());
        }
        let main_size = used + main_gaps;
        let cross_size = row_size * rows as i32 + gaps(gap, rows);
        if horizontal {
            Size::new(main_size, cross_size)
        } else {
            Size::new(cross_size, main_size)
        }
    }
    pub fn layout<Id: Key, Widget: LayoutWidget>(
        nodes: &mut SlotMap<Id, Node<Id, Widget>>,
        children: &SecondaryMap<Id, Vec<Id>>,
        id: Id,
        mut rect: Rect,
        columns: usize,
    ) -> BoolVector2D {
        let child_ids = participating(nodes, children, id);
        if child_ids.is_empty() {
            return BoolVector2D { x: false, y: false };
        }
        let content_size = rect.size;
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
            GrowSpace::new(length(unused_size, direction.horizontal()), grow_count)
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
            GrowSpace::new(0, 1)
        };
        for (row_index, child_id) in row_ids.iter().enumerate() {
            let child = &nodes[*child_id];
            let mut child_size = column_sizes[row_index];
            if child.style.grow {
                let extra = grow_space.next();
                if direction.horizontal() {
                    child_size.width += extra;
                } else {
                    child_size.height += extra;
                }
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
        let horizontal = direction.horizontal();
        let main_overflow = length(used_size, horizontal) - gap > length(content_size, horizontal);
        let cross_overflow = row_size * rows + gap * (rows - 1) > length(content_size, !horizontal);
        let (x, y) = if horizontal {
            (main_overflow, cross_overflow)
        } else {
            (cross_overflow, main_overflow)
        };
        BoolVector2D { x, y }
    }
}
