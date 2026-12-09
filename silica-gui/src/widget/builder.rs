use crate::*;

/// What every builder shares: the style of the node it creates and the node's place in the tree.
///
/// Each builder is created by its widget's `builder` function, such as [`Button::builder`] or [`Label::builder`], and
/// a plain container's by [`Gui::node_builder`]. Builders that hold children implement [`ContainerBuilder`] too.
///
/// A builder for your own widget wraps a [`NodeBuilder`], returns it from [`node_builder`](Self::node_builder), and
/// creates its node with [`NodeBuilder::build_widget`]. The `custom_widget` example of `silica-winit` shows how.
pub trait Builder: Sized {
    /// The node builder this builder creates its node with. The other methods change it.
    fn node_builder(&mut self) -> &mut NodeBuilder;

    /// Replaces the whole style. Prefer [`modify_style`](Self::modify_style), which keeps what the builder set, such
    /// as a button's alignment.
    fn style(mut self, style: Style) -> Self {
        self.node_builder().style = style;
        self
    }
    /// Changes the style in place.
    fn modify_style<F>(mut self, f: F) -> Self
    where
        F: FnOnce(&mut Style),
    {
        f(&mut self.node_builder().style);
        self
    }
    /// Sets which style lengths come from the theme's metrics, replacing any the builder set, such as a button's
    /// minimum size. See [`MetricStyle`].
    fn metric_style(mut self, metric_style: MetricStyle) -> Self {
        self.node_builder().metric_style = metric_style;
        self
    }
    /// Sets whether the node starts enabled: a disabled control ignores input and is drawn disabled, and a disabled
    /// container disables everything inside it. The default is `true`. Change it later with [`Gui::set_enabled`].
    fn enabled(mut self, enabled: bool) -> Self {
        self.node_builder().enabled = enabled;
        self
    }
    /// Gives the node a tooltip: a short description that shows below it once the pointer has rested on it. See
    /// [`Gui::set_tooltip`].
    fn tooltip(mut self, text: &str) -> Self {
        self.node_builder().tooltip = Some(text.to_string());
        self
    }
    /// Makes the node accept drops of what `target` accepts. See [`Gui::set_drop_target`].
    fn drop_target(mut self, target: DropTarget) -> Self {
        self.node_builder().drop_target = Some(target);
        self
    }
    /// Appends the new node to `parent` when it is built.
    fn parent(mut self, parent: impl Into<NodeId>) -> Self {
        self.node_builder().parent = Some(parent.into());
        self
    }
}

/// A [`Builder`] whose node holds children: a container, or a widget with content, such as a button.
pub trait ContainerBuilder: Builder {
    /// Adds a child, after any added before. The child must be detached.
    fn child(mut self, child: impl Into<NodeId>) -> Self {
        self.node_builder().children.push(child.into());
        self
    }
    /// Adds several children, in order. They must be detached.
    fn children(mut self, iter: impl IntoIterator<Item = NodeId>) -> Self {
        self.node_builder().children.extend(iter);
        self
    }
}

/// Builds a container node, or the node of a custom widget. Create one with [`Gui::node_builder`].
///
/// ```no_run
/// # use silica_gui::*;
/// # fn example(gui: &mut Gui, a: NodeId, b: NodeId) -> NodeId {
/// Gui::node_builder()
///     .modify_style(|style| style.direction = Direction::Column)
///     .metric_style(MetricStyle::new().gap(MetricRole::SPACING_RELATED))
///     .child(a)
///     .child(b)
///     .build(gui)
/// # }
/// ```
#[must_use]
pub struct NodeBuilder {
    style: Style,
    metric_style: MetricStyle,
    surface: Option<SurfaceRole>,
    name: Option<String>,
    tooltip: Option<String>,
    drop_target: Option<DropTarget>,
    enabled: bool,
    parent: Option<NodeId>,
    children: Vec<NodeId>,
}

impl NodeBuilder {
    /// A builder with the default style and no children.
    pub(crate) fn new() -> Self {
        NodeBuilder {
            style: Style::default(),
            metric_style: MetricStyle::default(),
            surface: None,
            name: None,
            tooltip: None,
            drop_target: None,
            enabled: true,
            parent: None,
            children: Vec::new(),
        }
    }
    /// Draws the node with `surface`, such as a panel. See [`Gui::set_surface`].
    pub fn surface(mut self, surface: SurfaceRole) -> Self {
        self.surface = Some(surface);
        self
    }
    /// Gives the node a name of its own, which assistive technology reads for it. See [`Gui::set_name`].
    ///
    /// Builders of controls without text of their own take a name and set it here, so a custom widget's builder can
    /// name its node the same way.
    pub fn name(mut self, name: &str) -> Self {
        self.name = Some(name.to_string());
        self
    }
    /// Takes the parent out, for a builder that attaches another node than the one this builder creates.
    pub(crate) fn take_parent(&mut self) -> Option<NodeId> {
        self.parent.take()
    }
    /// Takes the drop target out, for a builder that gives it to another node than the one this builder creates.
    pub(crate) fn take_drop_target(&mut self) -> Option<DropTarget> {
        self.drop_target.take()
    }
    /// Takes the children out, for a builder that puts them in another node than the one this builder creates.
    pub(crate) fn take_children(&mut self) -> Vec<NodeId> {
        std::mem::take(&mut self.children)
    }
    /// Creates the container node.
    ///
    /// # Panics
    ///
    /// Panics if a child already has a parent.
    pub fn build(mut self, gui: &mut Gui) -> NodeId {
        let node = gui.create_node(std::mem::take(&mut self.style));
        self.finish(gui, node);
        node
    }
    /// Creates a node holding `widget`. Use this in the builder of your own widget.
    ///
    /// # Panics
    ///
    /// Panics if a child already has a parent.
    pub fn build_widget<W: Widget>(mut self, gui: &mut Gui, widget: W) -> WidgetId<W> {
        let widget = gui.create_widget(std::mem::take(&mut self.style), widget);
        self.finish(gui, widget.into());
        widget
    }
    /// Gives the new `node` everything but its style.
    fn finish(self, gui: &mut Gui, node: NodeId) {
        if self.surface.is_some() {
            gui.set_surface(node, self.surface);
        }
        if !self.metric_style.is_empty() {
            gui.set_metric_style(node, self.metric_style);
        }
        if let Some(name) = &self.name {
            gui.set_name(node, name);
        }
        if let Some(tooltip) = &self.tooltip {
            gui.set_tooltip(node, Some(tooltip));
        }
        if self.drop_target.is_some() {
            gui.set_drop_target(node, self.drop_target);
        }
        if !self.enabled {
            gui.set_enabled(node, false);
        }
        gui.set_node_children(node, self.children);
        if let Some(parent) = self.parent {
            gui.add_child(parent, node);
        }
    }
}

impl Builder for NodeBuilder {
    fn node_builder(&mut self) -> &mut NodeBuilder {
        self
    }
}
impl ContainerBuilder for NodeBuilder {}
