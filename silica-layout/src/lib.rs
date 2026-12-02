//! The layout engine behind silica: constraint-based box, stack and grid layouts over a tree of nodes.
//!
//! This crate knows nothing about widgets, drawing or input. It lays out a tree of [`Node`]s stored in a
//! [`SlotMap`], whose child lists live in a separate [`SecondaryMap`]. Each node has a [`Style`] (the inputs) and an
//! [`Area`] (the outputs), and may hold a widget that implements [`LayoutWidget`] to report its own size.
//! `silica-gui` uses it with `Box<dyn Widget>` as the widget type and re-exports everything here.
//!
//! # How layout works
//!
//! Layout runs in two passes over integer pixels, and visits each node once in each:
//!
//! 1. [`measure`] runs bottom-up. Each node is offered some space as [`SizeLimit`], in which an axis may be unbounded.
//!    Its size is the larger of its children's combined size and its widget's intrinsic size, clamped to
//!    [`Style::min_size`] and [`Style::max_size`], plus its margin, border and padding. It is stored in
//!    [`Area::measured_size`].
//! 2. [`layout`] runs top-down. Each container gives its children rectangles according to its [`Layout`], and each node
//!    stores its final rectangles in its [`Area`].
//!
//! Both passes follow the same rules:
//!
//! - Only the children that take part in layout count: a [collapsed](Visibility::Collapsed) child takes no space and no
//!   gaps. [`Style::gap`] goes between each pair of adjacent children that do take part, whatever their size.
//! - In a [`Layout::Box`] or [`Layout::Grid`], the children that don't [grow](Style::grow) are measured first, each in
//!   the whole space less the gaps. The children that grow then share what is left equally. So the order of the
//!   children decides only where they are placed.
//! - A child is never given less than its measured size, and never more than its [`Style::max_size`]. A child that is
//!   held back by its maximum size is placed in the space it was given by its parent's alignment.
//! - Content that doesn't fit overflows its parent's content box. The parent's [`Area::overflowed`] is set, so the
//!   renderer can clip the children to the content box, and debug builds log a warning naming the parent. Axes with
//!   [`Style::overflow`] (scroll areas) are exempt.
//!
//! There is no absolute positioning: a node's position always comes from its parent's layout.
//!
//! # Box model
//!
//! From the outside in: [`Style::margin`], then [`Style::border`], then [`Style::padding`], then the content.
//! [`Area::background_rect`] is the padding box (inside the border), where the background is drawn, and
//! [`Area::content_rect`] is the content box. The border is drawn just outside `background_rect`.
//!
//! # Example
//!
//! ```
//! use silica_layout::*;
//! use slotmap::{DefaultKey, SecondaryMap, SlotMap};
//!
//! struct Fixed(Size);
//! impl LayoutWidget for Fixed {
//!     fn measure(&mut self, _available_space: SizeLimit) -> Size {
//!         self.0
//!     }
//!     fn layout(&mut self, _area: &Area) {}
//! }
//!
//! let mut nodes: SlotMap<DefaultKey, Node<DefaultKey, Fixed>> = SlotMap::new();
//! let mut children = SecondaryMap::new();
//! let root = nodes.insert(Node::new(
//!     Style {
//!         direction: Direction::Column,
//!         gap: 4,
//!         padding: SideOffsets::new_all_same(8),
//!         ..Default::default()
//!     },
//!     None,
//! ));
//! let a = nodes.insert(Node::new(Style::default(), Some(Fixed(Size::new(100, 20)))));
//! let b = nodes.insert(Node::new(Style::default(), Some(Fixed(Size::new(60, 20)))));
//! children.insert(root, vec![a, b]);
//!
//! measure_and_layout(&mut nodes, &children, root, Rect::new(Point::zero(), Size::new(400, 300)), false);
//!
//! // The children are stacked vertically inside the padding, 4 pixels apart. The default cross alignment is
//! // `Stretch`, so both are as wide as the content box.
//! assert_eq!(nodes[a].area.content_rect, Rect::new(Point::new(8, 8), Size::new(384, 20)));
//! assert_eq!(nodes[b].area.content_rect, Rect::new(Point::new(8, 32), Size::new(384, 20)));
//! assert_eq!(nodes[root].area.measured_size, Size::new(116, 60));
//! ```

#![warn(missing_docs)]

mod layout;
#[cfg(test)]
mod tests;

use std::marker::PhantomData;

use euclid::{BoolVector2D, point2, size2};
use silica_color::Rgba;
use slotmap::{Key, SecondaryMap, SlotMap};

use crate::layout::*;

/// The unit of layout coordinates: whole pixels, with the origin at the top left and y pointing down.
#[derive(Clone, Copy)]
pub struct Pixel;

/// A position in layout coordinates.
pub type Point = euclid::Point2D<i32, Pixel>;
/// An offset in layout coordinates.
pub type Vector = euclid::Vector2D<i32, Pixel>;
/// A size in pixels.
pub type Size = euclid::Size2D<i32, Pixel>;
/// A rectangle in layout coordinates.
pub type Rect = euclid::Rect<i32, Pixel>;
/// Per-side widths (top, right, bottom, left), used for margin, border and padding.
pub type SideOffsets = euclid::SideOffsets2D<i32, Pixel>;

/// A limit on the size along one axis: at most a number of pixels, or unbounded.
///
/// Arithmetic on a limit keeps [`Unbounded`](Self::Unbounded) unbounded, so taking margins or gaps away from
/// unbounded space can't turn it into a very large number that is then treated as a real limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    /// At most this many pixels. Layout never makes this negative.
    Max(i32),
    /// No limit.
    Unbounded,
}

impl Limit {
    /// The maximum number of pixels, or `None` if unbounded.
    pub fn bound(self) -> Option<i32> {
        match self {
            Limit::Max(max) => Some(max),
            Limit::Unbounded => None,
        }
    }
    /// The limit after `pixels` are taken away, stopping at zero. Unbounded stays unbounded.
    pub fn shrink(self, pixels: i32) -> Self {
        match self {
            Limit::Max(max) => Limit::Max((max - pixels).max(0)),
            Limit::Unbounded => Limit::Unbounded,
        }
    }
    /// The tighter of the two limits.
    pub fn min(self, other: Self) -> Self {
        match (self, other) {
            (Limit::Max(a), Limit::Max(b)) => Limit::Max(a.min(b)),
            (Limit::Max(max), Limit::Unbounded) | (Limit::Unbounded, Limit::Max(max)) => Limit::Max(max),
            (Limit::Unbounded, Limit::Unbounded) => Limit::Unbounded,
        }
    }
    /// The limit raised to at least `pixels`. Unbounded stays unbounded.
    pub fn at_least(self, pixels: i32) -> Self {
        match self {
            Limit::Max(max) => Limit::Max(max.max(pixels)),
            Limit::Unbounded => Limit::Unbounded,
        }
    }
    /// `pixels`, reduced to the limit if it is larger.
    pub fn clamp(self, pixels: i32) -> i32 {
        match self {
            Limit::Max(max) => pixels.min(max),
            Limit::Unbounded => pixels,
        }
    }
}

/// A [`Limit`] on each axis: the space offered to a node while measuring, or a maximum size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SizeLimit {
    /// The limit on the width.
    pub width: Limit,
    /// The limit on the height.
    pub height: Limit,
}

impl SizeLimit {
    /// No limit on either axis.
    pub const UNBOUNDED: SizeLimit = SizeLimit::new(Limit::Unbounded, Limit::Unbounded);

    /// A size limit with the given width and height limits.
    pub const fn new(width: Limit, height: Limit) -> Self {
        SizeLimit { width, height }
    }
    /// The limits after `size` is taken away from each axis, stopping at zero.
    pub fn shrink(self, size: Size) -> Self {
        SizeLimit::new(self.width.shrink(size.width), self.height.shrink(size.height))
    }
    /// The tighter limit on each axis.
    pub fn min(self, other: Self) -> Self {
        SizeLimit::new(self.width.min(other.width), self.height.min(other.height))
    }
    /// The limits raised to at least `size` on each axis.
    pub fn at_least(self, size: Size) -> Self {
        SizeLimit::new(self.width.at_least(size.width), self.height.at_least(size.height))
    }
    /// `size`, reduced to the limits on each axis.
    pub fn clamp(self, size: Size) -> Size {
        Size::new(self.width.clamp(size.width), self.height.clamp(size.height))
    }
    /// Whether either axis is limited to zero pixels or fewer, so nothing fits.
    pub fn is_empty(self) -> bool {
        self.width.bound().is_some_and(|max| max <= 0) || self.height.bound().is_some_and(|max| max <= 0)
    }
    /// The limit on the horizontal axis if `horizontal` is true, otherwise on the vertical one.
    fn axis(self, horizontal: bool) -> Limit {
        if horizontal { self.width } else { self.height }
    }
    /// These limits with the limit on one axis replaced.
    fn with_axis(mut self, horizontal: bool, limit: Limit) -> Self {
        if horizontal {
            self.width = limit;
        } else {
            self.height = limit;
        }
        self
    }
}

impl From<Size> for SizeLimit {
    /// A limit of exactly `size` on each axis.
    fn from(size: Size) -> Self {
        SizeLimit::new(Limit::Max(size.width), Limit::Max(size.height))
    }
}

/// A semantic color, resolved to an actual color by the theme when drawing.
///
/// UI code should name what a color is for, not what it looks like, so that every theme works everywhere.
///
/// This type lives here only because [`Style`] has color fields. DESIGN.md plans to move it to `silica-gui` and
/// replace it with typed color and surface roles (ROADMAP Phase 5).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Color {
    /// The window and panel background.
    Background,
    /// Borders and separators.
    Border,
    /// The recessed track behind sliders and scrollbars.
    Gutter,
    /// The theme's highlight color.
    Accent,
    /// Text and icons.
    Foreground,
    /// A literal color. Avoid this for interface chrome. It is meant only for content, where the color is the
    /// data (DESIGN.md, principle 1), and is planned to be removed from UI-building APIs.
    Custom(Rgba),
}

/// Whether a node is shown, and whether it takes up space.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    /// The node is shown.
    #[default]
    Visible,
    /// The node and its children are not shown, but take up the same space as if they were.
    Hidden,
    /// The node and its children are not shown, and take no space and no gaps, as if they weren't in the tree.
    Collapsed,
}

/// How a node arranges its children.
///
/// In every layout, [`Style::cross_align`] places each child on the cross axis, unless the child overrides it with
/// [`Style::align_self`].
#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// Children are placed one after another along [`Style::direction`], separated by [`Style::gap`].
    ///
    /// - On the main axis, children with [`Style::grow`] share the free space equally. If no child grows,
    ///   [`Style::main_align`] positions the whole row (`End` or `Center`; `Start` and `Stretch` both pack the children
    ///   at the start).
    /// - On the cross axis, each child is placed in the whole cross size of the content box.
    #[default]
    Box,
    /// Children overlap, each placed in the whole content box.
    ///
    /// - On the axis of [`Style::direction`], each child is placed by the parent's [`Style::main_align`], or stretched
    ///   if the child has [`Style::grow`] set.
    /// - On the other axis, each child is placed by the cross alignment, as in every layout.
    Stack,
    /// Children fill a grid in order, with the given number of columns (or rows, if [`Style::direction`] is a
    /// column direction). The number must not be zero.
    ///
    /// Each column is as wide as its widest child, and every row is as tall as the tallest child. Columns are placed
    /// like the children of a [`Layout::Box`]: a column grows if its first child has [`Style::grow`] set, and
    /// [`Style::main_align`] positions the columns if none grows. Rows are packed at the start, and each child is
    /// placed within its row by the cross alignment. To position the whole grid, align the grid node in its parent.
    Grid(usize),
}

impl Layout {
    fn measure<Id: Key, Widget: LayoutWidget>(
        self,
        nodes: &mut SlotMap<Id, Node<Id, Widget>>,
        children: &SecondaryMap<Id, Vec<Id>>,
        id: Id,
        available_space: SizeLimit,
    ) -> Size {
        match self {
            Layout::Box => BoxLayout::measure(nodes, children, id, available_space),
            Layout::Stack => StackLayout::measure(nodes, children, id, available_space),
            Layout::Grid(columns) => GridLayout::measure(nodes, children, id, available_space, columns),
        }
    }
    /// Lays out the children of `id` in its content box `rect`, and returns on which axes they don't fit in it.
    fn layout<Id: Key, Widget: LayoutWidget>(
        self,
        nodes: &mut SlotMap<Id, Node<Id, Widget>>,
        children: &SecondaryMap<Id, Vec<Id>>,
        id: Id,
        rect: Rect,
    ) -> BoolVector2D {
        match self {
            Layout::Box => BoxLayout::layout(nodes, children, id, rect),
            Layout::Stack => StackLayout::layout(nodes, children, id, rect),
            Layout::Grid(columns) => GridLayout::layout(nodes, children, id, rect, columns),
        }
    }
}

/// The main axis of a [`Layout::Box`] or [`Layout::Grid`], and the order of children along it.
#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Left to right.
    #[default]
    Row,
    /// Top to bottom.
    Column,
    /// Right to left: the first child is at the right edge.
    RowReverse,
    /// Bottom to top: the first child is at the bottom edge.
    ColumnReverse,
}

impl Direction {
    fn horizontal(&self) -> bool {
        *self == Direction::Row || *self == Direction::RowReverse
    }
    fn reversed(&self) -> bool {
        *self == Direction::RowReverse || *self == Direction::ColumnReverse
    }
    /// Takes `length` pixels and a gap from the start of `rect` along the main axis, and returns the rectangle of
    /// those pixels, which has the whole cross size of `rect`.
    fn layout_area(&self, rect: &mut Rect, length: i32, gap: i32) -> Rect {
        match self {
            Direction::Row => {
                let area = Rect::new(rect.origin, size2(length, rect.height()));
                rect.origin.x += length + gap;
                rect.size.width -= length + gap;
                area
            }
            Direction::Column => {
                let area = Rect::new(rect.origin, size2(rect.width(), length));
                rect.origin.y += length + gap;
                rect.size.height -= length + gap;
                area
            }
            Direction::RowReverse => {
                rect.size.width -= length + gap;
                Rect::new(point2(rect.max_x() + gap, rect.min_y()), size2(length, rect.height()))
            }
            Direction::ColumnReverse => {
                rect.size.height -= length + gap;
                Rect::new(point2(rect.min_x(), rect.max_y() + gap), size2(rect.width(), length))
            }
        }
    }
}

/// How children are positioned on an axis when they are smaller than the space they were given.
///
/// See [`Layout`] for which axis each of [`Style::main_align`] and [`Style::cross_align`] controls. Where the start
/// and end are depends on the axis:
///
/// - On the main axis of a [`Layout::Box`] or [`Layout::Grid`], they follow [`Style::direction`], like the order of the
///   children. In [`Direction::RowReverse`] the start is the right edge, and in [`Direction::ColumnReverse`] it is the
///   bottom edge.
/// - On the cross axis, and on both axes of a [`Layout::Stack`], the start is always the left or top edge.
///
/// A child is never made smaller than its measured size or larger than its [`Style::max_size`]. When the space is
/// larger than the maximum, the child is placed in it as if it weren't stretched (`Stretch` places it like `Start`).
/// When the space is smaller than the child, the child overflows it on the side the alignment points away from: past
/// the end for `Start`, past both sides for `Center`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    /// Fill the available space. On the main axis of a box or grid, children keep their measured size unless they
    /// [grow](Style::grow), so this packs them at the start, like `Start`.
    #[default]
    Stretch,
    /// Keep the measured size, at the start.
    Start,
    /// Keep the measured size, at the end.
    End,
    /// Keep the measured size, centered. An odd leftover pixel goes after the children, towards the end.
    Center,
}

/// The layout inputs of a node: its size constraints, its box model and how it arranges its children.
///
/// Fields that describe the node itself ([`visibility`](Self::visibility), [`min_size`](Self::min_size),
/// [`grow`](Self::grow), [`align_self`](Self::align_self), margins, and so on) are read by the parent's layout. Fields
/// that describe the children ([`layout`](Self::layout), [`direction`](Self::direction), [`gap`](Self::gap), the
/// alignments) are read by the node's own layout.
///
/// Build one with struct update syntax: `Style { gap: 8, ..Default::default() }`.
#[derive(Clone)]
pub struct Style {
    /// Whether the node is shown, and whether it takes up space.
    pub visibility: Visibility,
    /// The color drawn behind the node, filling [`Area::background_rect`]. In `silica-gui`, a container without a
    /// widget but with a background also blocks pointer input to whatever is behind it.
    ///
    /// Planned to be replaced by surface roles (ROADMAP Phase 5).
    pub background_color: Option<Color>,
    /// The color of the border. Defaults to [`Color::Border`], but nothing is drawn unless
    /// [`border`](Self::border) is non-zero.
    ///
    /// Planned to be replaced by surface roles (ROADMAP Phase 5).
    pub border_color: Option<Color>,

    /// The minimum size of the content box (excluding padding, border and margin).
    pub min_size: Size,
    /// The maximum size of the content box (excluding padding, border and margin). It limits both the space the node
    /// is offered while measuring and the space it is given by its parent's layout.
    pub max_size: SizeLimit,
    /// Whether the node takes a share of its parent's free space along the parent's main axis (see [`Layout`]).
    pub grow: bool,
    /// How the node is placed on its parent's cross axis, instead of the parent's [`cross_align`](Self::cross_align).
    /// `None` uses the parent's.
    pub align_self: Option<Align>,
    /// For each axis, whether the children may be larger than the node. On an axis with overflow, children are
    /// measured with unbounded space, and their size doesn't count towards the node's measured size. Scroll areas
    /// use this. The children's full size is in [`Area::children_size`].
    pub overflow: BoolVector2D,

    /// How the node arranges its children.
    pub layout: Layout,
    /// The main axis for [`Layout::Box`] and [`Layout::Grid`], and the alignment axis for [`Layout::Stack`].
    pub direction: Direction,
    /// Alignment of the children along the main axis. See [`Layout`].
    pub main_align: Align,
    /// Alignment of the children across the main axis. A child can override it with
    /// [`align_self`](Self::align_self). See [`Layout`].
    pub cross_align: Align,
    /// Space between adjacent children, in pixels. A negative gap makes children overlap; this is a workaround that
    /// is planned to be removed.
    pub gap: i32,
    /// Space outside the border. Nothing is drawn here.
    pub margin: SideOffsets,
    /// The border width on each side. It is part of the node's size and is drawn in
    /// [`border_color`](Self::border_color).
    pub border: SideOffsets,
    /// Space between the border and the content.
    pub padding: SideOffsets,
}

impl Style {
    /// Same as [`Style::default`].
    pub fn new() -> Self {
        Self::default()
    }
    fn box_offsets(&self) -> SideOffsets {
        self.margin + self.border + self.padding
    }
    fn box_size(&self) -> Size {
        let offsets = self.box_offsets();
        Size::new(offsets.horizontal(), offsets.vertical())
    }
    fn apply_min_max(&self, size: Size) -> Size {
        self.max_size.clamp(size.max(self.min_size))
    }
    /// The maximum size including margin, border and padding.
    fn outer_max_size(&self) -> SizeLimit {
        let box_size = self.box_size();
        let grow = |limit: Limit, pixels: i32| match limit {
            Limit::Max(max) => Limit::Max(max + pixels),
            Limit::Unbounded => Limit::Unbounded,
        };
        SizeLimit::new(
            grow(self.max_size.width, box_size.width),
            grow(self.max_size.height, box_size.height),
        )
    }
}
impl Default for Style {
    fn default() -> Self {
        Style {
            visibility: Visibility::default(),
            background_color: None,
            border_color: Some(Color::Border),
            min_size: Size::zero(),
            max_size: SizeLimit::UNBOUNDED,
            grow: false,
            align_self: None,
            overflow: BoolVector2D { x: false, y: false },
            layout: Layout::default(),
            direction: Direction::default(),
            main_align: Align::default(),
            cross_align: Align::default(),
            gap: 0,
            margin: SideOffsets::zero(),
            border: SideOffsets::zero(),
            padding: SideOffsets::zero(),
        }
    }
}

/// The layout outputs of a node, written by [`measure`] and [`layout`].
#[derive(Default, Clone)]
pub struct Area {
    /// The combined size of the children, as measured by this node's [`Layout`]. Unlike
    /// [`measured_size`](Self::measured_size), this includes the full size on axes with [`Style::overflow`], so
    /// scroll areas use it to find how far they can scroll.
    pub children_size: Size,
    /// The size the node asked for, including margin, border and padding. Containers use it when laying out their
    /// children.
    pub measured_size: Size,
    /// Whether the node is hidden: because its [`Style::visibility`] isn't [`Visibility::Visible`], or because it was
    /// given no more space than its margin, border and padding. Hidden nodes and their children are not drawn and
    /// don't receive input.
    ///
    /// When a node is hidden for lack of space or is collapsed, its rectangles keep their values from the previous
    /// layout.
    pub hidden: bool,
    /// Whether the children don't fit in the content box, on an axis without [`Style::overflow`]. The parts of the
    /// children outside the content box should be clipped; `silica-gui` does this when drawing and for pointer input.
    pub overflowed: bool,
    /// The content box: where the widget draws and where children are placed.
    pub content_rect: Rect,
    /// The padding box (the content box plus padding), where the background is drawn. The border surrounds it.
    pub background_rect: Rect,
}

impl Area {
    /// Same as [`Area::default`].
    pub fn new() -> Self {
        Self::default()
    }
}

/// The part of a widget that takes part in layout.
pub trait LayoutWidget {
    /// Returns the size of the widget's content, given the space available for the content box.
    ///
    /// - It is called once per layout pass, and must return the same result for the same input.
    /// - An axis may be [`Limit::Unbounded`], and the widget must still return a finite size for it.
    /// - The final [`Area`] may be larger or smaller than the size returned here.
    fn measure(&mut self, available_space: SizeLimit) -> Size;
    /// Called once per layout pass with the node's final area, unless the node is hidden. Cache anything that
    /// depends on the final size here.
    fn layout(&mut self, area: &Area);
}

/// An entry in the layout tree: a style, its computed area and an optional widget.
///
/// A node without a widget is a plain container. The `Id` parameter is the slotmap key type of the tree the node
/// belongs to.
pub struct Node<Id, Widget> {
    /// The layout inputs.
    pub style: Style,
    /// The layout outputs.
    pub area: Area,
    /// The widget, if any. Its measured size is combined with the children's (see [`measure`]).
    pub widget: Option<Widget>,
    _id: PhantomData<Id>,
}

impl<Id, Widget> Node<Id, Widget> {
    /// Creates a node with an empty [`Area`].
    pub fn new(style: Style, widget: Option<Widget>) -> Self {
        Node {
            style,
            area: Area::new(),
            widget,
            _id: PhantomData,
        }
    }
}
impl<Id, Widget> Default for Node<Id, Widget> {
    fn default() -> Self {
        Self {
            style: Style::default(),
            area: Area::new(),
            widget: None,
            _id: PhantomData,
        }
    }
}

/// Measures `id` and its subtree bottom-up, storing each node's [`Area::measured_size`] and
/// [`Area::children_size`], and returns `id`'s measured size.
///
/// `available_space` is the space the parent offers, including margin, border and padding. A
/// [collapsed](Visibility::Collapsed) node measures as zero, and its subtree isn't measured.
pub fn measure<Id: Key, Widget: LayoutWidget>(
    nodes: &mut SlotMap<Id, Node<Id, Widget>>,
    children: &SecondaryMap<Id, Vec<Id>>,
    id: Id,
    available_space: SizeLimit,
) -> Size {
    let node = &mut nodes[id];
    if node.style.visibility == Visibility::Collapsed {
        node.area.measured_size = Size::zero();
        node.area.children_size = Size::zero();
        return Size::zero();
    }
    let style = &node.style;
    let box_size = style.box_size();
    let available_space = available_space
        .shrink(box_size)
        .at_least(style.min_size)
        .min(style.max_size);
    let children_space = SizeLimit::new(
        if style.overflow.x {
            Limit::Unbounded
        } else {
            available_space.width
        },
        if style.overflow.y {
            Limit::Unbounded
        } else {
            available_space.height
        },
    );
    let mut size = style.layout.measure(nodes, children, id, children_space);
    let node = &mut nodes[id];
    node.area.children_size = size;
    size = node.style.overflow.select_size(Size::zero(), size);
    if let Some(widget) = node.widget.as_mut() {
        size = size.max(widget.measure(available_space));
    }
    size = node.style.apply_min_max(size) + box_size;
    node.area.measured_size = size;
    size
}
/// Lays out `id` and its subtree top-down in `rect`, which includes the node's margin.
///
/// The subtree must have been measured first with [`measure`]. Each node's [`Area`] is updated, and each visible
/// widget's [`LayoutWidget::layout`] is called. If the children don't fit, [`Area::overflowed`] is set, and debug
/// builds log a warning.
pub fn layout<Id: Key, Widget: LayoutWidget>(
    nodes: &mut SlotMap<Id, Node<Id, Widget>>,
    children: &SecondaryMap<Id, Vec<Id>>,
    id: Id,
    mut rect: Rect,
) {
    let node = &mut nodes[id];
    let box_offsets = node.style.box_offsets();
    if node.style.visibility == Visibility::Collapsed
        || rect.width() <= box_offsets.horizontal()
        || rect.height() <= box_offsets.vertical()
    {
        node.area.hidden = true;
        return;
    }
    rect = rect.inner_rect(box_offsets);
    node.area.hidden = node.style.visibility == Visibility::Hidden;
    node.area.content_rect = rect;
    node.area.background_rect = rect.outer_rect(node.style.padding);
    if node.area.hidden {
        return;
    }
    if let Some(widget) = node.widget.as_mut() {
        widget.layout(&node.area);
    }
    let overflow = node.style.layout.layout(nodes, children, id, rect);
    // Collapsed children aren't laid out, so they are marked hidden here.
    for child_id in children.get(id).into_iter().flatten() {
        let child = &mut nodes[*child_id];
        if child.style.visibility == Visibility::Collapsed {
            child.area.hidden = true;
        }
    }
    let node = &mut nodes[id];
    node.area.overflowed = overflow.and(node.style.overflow.not()).any();
    #[cfg(debug_assertions)]
    if node.area.overflowed {
        log::warn!("the children of node {id:?} don't fit in its content box {rect:?}, and are clipped");
    }
}
/// Measures and lays out `id` in `rect`, which includes the node's margin.
///
/// The node fills `rect`, up to its [`Style::max_size`]. If `shrink` is true, it gets its measured size at
/// `rect.origin` instead, which is for sizing a window to its content: pass the largest size the window may have, and
/// use the node's [`Area::measured_size`] as the window's size.
pub fn measure_and_layout<Id: Key, Widget: LayoutWidget>(
    nodes: &mut SlotMap<Id, Node<Id, Widget>>,
    children: &SecondaryMap<Id, Vec<Id>>,
    id: Id,
    mut rect: Rect,
    shrink: bool,
) {
    let size = measure(nodes, children, id, rect.size.into());
    rect.size = if shrink {
        size
    } else {
        nodes[id].style.outer_max_size().clamp(rect.size)
    };
    layout(nodes, children, id, rect);
}
