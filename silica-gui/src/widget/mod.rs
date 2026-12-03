mod button;
mod label;
mod slider;
mod text;

pub use self::{button::*, label::*, slider::*, text::*};
use crate::*;

/// Builds a container node, or a node holding a custom widget.
///
/// ```no_run
/// # use silica_gui::*;
/// # fn example(gui: &mut Gui, a: NodeId, b: NodeId) -> NodeId {
/// NodeBuilder::new()
///     .modify_style(|style| {
///         style.direction = Direction::Column;
///         style.gap = 8;
///     })
///     .child(a)
///     .child(b)
///     .build(gui)
/// # }
/// ```
#[derive(Default)]
pub struct NodeBuilder {
    style: Style,
    parent: Option<NodeId>,
    children: Vec<NodeId>,
}

impl NodeBuilder {
    /// A builder with the default style and no children.
    pub fn new() -> Self {
        Self::default()
    }
    /// Replaces the whole style.
    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }
    /// Changes the style in place.
    pub fn modify_style<F>(mut self, f: F) -> Self
    where
        F: FnOnce(&mut Style),
    {
        f(&mut self.style);
        self
    }
    /// Appends the new node to `parent` when it is built.
    pub fn parent(mut self, parent: impl Into<NodeId>) -> Self {
        self.parent = Some(parent.into());
        self
    }
    /// Adds a child, after any added before. The child must be detached.
    pub fn child(mut self, child: impl Into<NodeId>) -> Self {
        self.children.push(child.into());
        self
    }
    /// Adds several children, in order. They must be detached.
    pub fn children(mut self, iter: impl IntoIterator<Item = NodeId>) -> Self {
        self.children.extend(iter);
        self
    }
    /// Creates the container node.
    ///
    /// # Panics
    ///
    /// Panics if a child already has a parent.
    pub fn build(self, gui: &mut Gui) -> NodeId {
        let node = gui.create_node(self.style);
        gui.set_node_children(node, self.children);
        if let Some(parent) = self.parent {
            gui.add_child(parent, node);
        }
        node
    }
    /// Creates a node holding `widget`. Use this when writing a builder for your own widget.
    ///
    /// # Panics
    ///
    /// Panics if a child already has a parent.
    pub fn build_widget<W: Widget>(self, gui: &mut Gui, widget: W) -> WidgetId<W> {
        let widget = gui.create_widget(self.style, widget);
        gui.set_node_children(widget, self.children);
        if let Some(parent) = self.parent {
            gui.add_child(parent, widget);
        }
        widget
    }
}

/// A thin line between groups of widgets, drawn in a solid color over its whole content area.
pub struct Separator(Color);

impl Separator {
    /// A separator in `color`.
    pub fn new(color: Color) -> Self {
        Separator(color)
    }
    /// Creates a detached separator in [`Color::Foreground`], at least 1 pixel in each direction. In a row it is
    /// stretched to the row's height by the default cross alignment.
    pub fn create(gui: &mut Gui) -> WidgetId<Self> {
        gui.create_widget(
            Style {
                min_size: Size::splat(1),
                ..Default::default()
            },
            Self::default(),
        )
    }
}
impl Default for Separator {
    fn default() -> Self {
        Separator(Color::Foreground)
    }
}
impl Widget for Separator {
    fn draw(&mut self, renderer: &mut GuiRenderer, area: &Area) {
        let color = renderer.theme().color(self.0);
        renderer.draw_theme_quad(render::Quad {
            rect: area.content_rect.to_box2d(),
            uv: GuiRenderer::UV_WHITE,
            color,
        });
    }
}
