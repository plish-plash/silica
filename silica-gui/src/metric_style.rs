//! Style lengths that come from the theme's metrics.

use crate::*;

/// Which of a node's sizes and spacing come from the theme's metrics, instead of the grid units of its [`Style`]: each
/// is a [`MetricRole`], or `None` to keep the style's own value.
///
/// Built-in widgets use this for their sizes and spacing (a button's minimum size, the padding of a text field), so the
/// theme decides them. Apps use it to space their layouts by what the space separates, with roles such as
/// [`MetricRole::SPACING_SECTION`] and [`MetricRole::WINDOW_PADDING`]:
///
/// ```no_run
/// # use silica_gui::*;
/// # fn example(gui: &mut Gui, a: NodeId, b: NodeId) -> NodeId {
/// Gui::node_builder()
///     .modify_style(|style| style.direction = Direction::Column)
///     .metric_style(
///         MetricStyle::new()
///             .gap(MetricRole::SPACING_SECTION)
///             .padding(MetricRole::WINDOW_PADDING),
///     )
///     .children([a, b])
///     .build(gui)
/// # }
/// ```
///
/// Set it with [`Builder::metric_style`] or [`Gui::set_metric_style`]. The node keeps the roles, and `Gui` resolves
/// them, in logical pixels, when they are set and before every layout, so they follow the theme. Metrics need not be
/// whole grid units (a text field's padding fits around its 1-pixel border).
///
/// The minimum width and height are a floor: the node is at least the larger of them and [`Style::min_size`], so an
/// app can make a widget larger than the theme's minimum but not smaller. The gap, margin and padding replace the
/// style's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MetricStyle {
    /// A minimum width, under [`Style::min_size`]'s.
    pub min_width: Option<MetricRole>,
    /// A minimum height, under [`Style::min_size`]'s.
    pub min_height: Option<MetricRole>,
    /// Replaces [`Style::gap`].
    pub gap: Option<MetricRole>,
    /// Replaces [`Style::margin`], from a metric's sides.
    pub margin: Option<MetricRole>,
    /// Replaces [`Style::padding`], from a metric's sides.
    pub padding: Option<MetricRole>,
}

impl MetricStyle {
    /// No lengths from metrics: the style's own are used.
    pub const fn new() -> Self {
        MetricStyle {
            min_width: None,
            min_height: None,
            gap: None,
            margin: None,
            padding: None,
        }
    }
    /// A minimum size of `width` by `height`.
    pub const fn min_size(width: MetricRole, height: MetricRole) -> Self {
        MetricStyle {
            min_width: Some(width),
            min_height: Some(height),
            ..Self::new()
        }
    }
    /// A square minimum size, `side` in each direction.
    pub const fn square(side: MetricRole) -> Self {
        Self::min_size(side, side)
    }
    /// The same, with the gap between children from `role`.
    pub const fn gap(mut self, role: MetricRole) -> Self {
        self.gap = Some(role);
        self
    }
    /// The same, with the margin from `role`.
    pub const fn margin(mut self, role: MetricRole) -> Self {
        self.margin = Some(role);
        self
    }
    /// The same, with the padding from `role`.
    pub const fn padding(mut self, role: MetricRole) -> Self {
        self.padding = Some(role);
        self
    }
    /// Whether no length comes from a metric.
    pub fn is_empty(&self) -> bool {
        *self == MetricStyle::default()
    }
    /// Writes the metrics' values from `theme` into `node`'s own lengths ([`Node::min_size`], [`Node::gap`],
    /// [`Node::margin`] and [`Node::padding`]), rounded to whole logical pixels, and clears those without a role. A
    /// metric the theme doesn't define is left out (a minimum size as zero), and logs a warning.
    pub(crate) fn apply(&self, node: &mut Node, theme: &Theme) {
        let length = |role: MetricRole| {
            let value = theme.metric(role);
            if value.is_none() {
                log::warn!("the theme has no metric for {role:?}, or it isn't one number");
            }
            value.map(|value| value.round() as i32)
        };
        let sides = |role: MetricRole| {
            let metric = theme.metric_sides(role);
            if metric.is_none() {
                log::warn!("the theme has no metric for {role:?}");
            }
            metric.map(|metric| {
                let [top, right, bottom, left] = metric.sides.map(|side| side.round() as i32);
                LogicalSideOffsets::new(top, right, bottom, left)
            })
        };
        node.min_size = LogicalSize::new(
            self.min_width.and_then(length).unwrap_or(0),
            self.min_height.and_then(length).unwrap_or(0),
        );
        node.gap = self.gap.and_then(length).map(|gap| gap.max(0) as u32);
        node.margin = self.margin.and_then(sides);
        node.padding = self.padding.and_then(sides);
    }
}

impl Gui {
    /// Which of `node`'s style lengths come from the theme's metrics. Empty if none do, or the node has been deleted.
    pub fn metric_style(&self, node: impl Into<NodeId>) -> MetricStyle {
        self.metric_styles.get(node.into()).copied().unwrap_or_default()
    }
    /// Sets which of `node`'s style lengths come from the theme's metrics, writes their values into the node, and
    /// requests layout. Does nothing if the node has been deleted.
    pub fn set_metric_style(&mut self, node: impl Into<NodeId>, metric_style: MetricStyle) {
        let node = node.into();
        let Some(entry) = self.nodes.get_mut(node) else {
            return;
        };
        metric_style.apply(entry, &self.theme);
        if metric_style.is_empty() {
            self.metric_styles.remove(node);
        } else {
            self.metric_styles.insert(node, metric_style);
        }
        self.needs_layout = true;
    }
    /// Writes every node's metrics into the node. [`layout`](Self::layout) calls this before measuring.
    pub(crate) fn apply_metric_styles(&mut self) {
        for (node, metric_style) in &self.metric_styles {
            if let Some(entry) = self.nodes.get_mut(node) {
                metric_style.apply(entry, &self.theme);
            }
        }
    }
}

impl Gui {
    /// The size `node`'s content box is given on each axis that has one, in logical pixels, whatever its minimum and
    /// maximum sizes (see [`Node::fixed_size`]). `None` on both axes if it has none, or the node has been deleted.
    pub fn fixed_size(&self, node: impl Into<NodeId>) -> FixedSize {
        self.nodes
            .get(node.into())
            .map_or(FixedSize::new(None, None), |node| node.fixed_size)
    }
    /// Gives `node`'s content box a size on each axis that has one, in logical pixels, whatever its minimum and maximum
    /// sizes, and requests layout. Does nothing if the node has been deleted.
    ///
    /// This is for sizes that come from input rather than appearance, which needn't be whole grid units, such as a
    /// splitter setting its first pane's size from where the divider was dragged. Lay out with [`Style`] and
    /// [`MetricStyle`] instead.
    pub fn set_fixed_size(&mut self, node: impl Into<NodeId>, size: FixedSize) {
        if let Some(entry) = self.nodes.get_mut(node.into()) {
            entry.fixed_size = size;
            self.needs_layout = true;
        }
    }
}
