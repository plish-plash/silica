//! Style lengths that come from the theme's metrics.

use crate::*;

/// Which of a node's sizes and spacing come from the theme's metrics, instead of numbers written in code: each is a
/// [`MetricRole`], or `None` to keep the [`Style`]'s own value.
///
/// Built-in widgets use this for their sizes and spacing (a button's minimum size, the padding of a text field), so the
/// theme decides them. Apps can use it too, for example to space a layout in [`MetricRole::GRID`]. Set it with
/// [`NodeBuilder::metric_style`] or [`Gui::set_metric_style`]. The node keeps the roles, and `Gui` resolves them when
/// they are set and before every layout.
///
/// The minimum width and height are a floor: the node is at least the larger of them and [`Style::min_size`], so an
/// app can make a widget larger than the theme's minimum but not smaller. The gap, margin and padding replace the
/// style's, so a later change to those style fields doesn't last.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MetricStyle {
    /// A minimum width, under [`Style::min_size`]'s.
    pub min_width: Option<MetricRole>,
    /// A minimum height, under [`Style::min_size`]'s.
    pub min_height: Option<MetricRole>,
    /// [`Style::gap`].
    pub gap: Option<MetricRole>,
    /// [`Style::margin`], from a metric's sides.
    pub margin: Option<MetricRole>,
    /// [`Style::padding`], from a metric's sides.
    pub padding: Option<MetricRole>,
}

impl MetricStyle {
    /// A minimum size of `width` by `height`.
    pub const fn min_size(width: MetricRole, height: MetricRole) -> Self {
        MetricStyle {
            min_width: Some(width),
            min_height: Some(height),
            gap: None,
            margin: None,
            padding: None,
        }
    }
    /// A square minimum size, `side` in each direction.
    pub const fn square(side: MetricRole) -> Self {
        Self::min_size(side, side)
    }
    /// Whether no length comes from a metric.
    pub fn is_empty(&self) -> bool {
        *self == MetricStyle::default()
    }
    /// Writes the metrics' values from `theme` into `node`, rounded to whole logical pixels: the minimum size into
    /// [`Node::min_size`], and the rest into its style. A metric the theme doesn't define leaves its field as it is
    /// (a minimum size as zero), and logs a warning.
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
                SideOffsets::new(top, right, bottom, left)
            })
        };
        node.min_size = Size::new(
            self.min_width.and_then(length).unwrap_or(0),
            self.min_height.and_then(length).unwrap_or(0),
        );
        let style = &mut node.style;
        if let Some(gap) = self.gap.and_then(length) {
            style.gap = gap.max(0) as u32;
        }
        if let Some(margin) = self.margin.and_then(sides) {
            style.margin = margin;
        }
        if let Some(padding) = self.padding.and_then(sides) {
            style.padding = padding;
        }
    }
}

impl Gui {
    /// Which of `node`'s style lengths come from the theme's metrics. Empty if none do, or the node has been deleted.
    pub fn metric_style(&self, node: impl Into<NodeId>) -> MetricStyle {
        self.metric_styles.get(node.into()).copied().unwrap_or_default()
    }
    /// Sets which of `node`'s style lengths come from the theme's metrics, writes their values into its style, and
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
    /// Writes every node's metrics into its style. [`layout`](Self::layout) calls this before measuring.
    pub(crate) fn apply_metric_styles(&mut self) {
        for (node, metric_style) in &self.metric_styles {
            if let Some(entry) = self.nodes.get_mut(node) {
                metric_style.apply(entry, &self.theme);
            }
        }
    }
}
