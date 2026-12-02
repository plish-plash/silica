use std::{cell::Cell, rc::Rc};

use euclid::Vector2D;

use crate::{render::GuiRenderer, *};

/// A handle that slides along a track, selecting a value from 0 to 1.
///
/// Dragging anywhere on the track moves the handle to the pointer. The handler is called with the new value on every
/// movement while dragging. Scroll areas use sliders as scrollbars.
pub struct Slider {
    vertical: bool,
    value: f32,
    scroll_size: Option<Rc<Cell<Size>>>,
    state: ButtonState,
    on_changed: EventFn,
}

impl Slider {
    const MIN_SIZE: Size = Size::new(32, 32);
    fn style() -> Style {
        Style {
            background_color: Some(Color::Gutter),
            min_size: Self::MIN_SIZE,
            ..Default::default()
        }
    }
    /// A slider widget, for use with [`NodeBuilder::build_widget`]. Prefer [`create`](Self::create).
    pub fn new<F>(vertical: bool, on_changed: F) -> Self
    where
        F: Fn(EventContext, f32) + 'static,
    {
        Slider {
            vertical,
            value: 0.0,
            scroll_size: None,
            state: ButtonState::Normal,
            on_changed: EventFn::new_param(on_changed),
        }
    }
    /// A scrollbar widget. `scroll_size` is the size of the scrolled content, shared with its [`ScrollArea`], which
    /// sets the size of the handle. Prefer [`ScrollAreaBuilder`].
    pub fn new_scrollbar<F>(vertical: bool, scroll_size: Option<Rc<Cell<Size>>>, on_changed: F) -> Self
    where
        F: Fn(EventContext, f32) + 'static,
    {
        Slider {
            vertical,
            value: 0.0,
            scroll_size,
            state: ButtonState::Normal,
            on_changed: EventFn::new_param(on_changed),
        }
    }
    /// Creates a detached slider at 0, horizontal unless `vertical` is true.
    pub fn create<F>(gui: &mut Gui, vertical: bool, on_changed: F) -> WidgetId<Self>
    where
        F: Fn(EventContext, f32) + 'static,
    {
        let slider = Self::new(vertical, on_changed);
        gui.create_widget(Self::style(), slider)
    }

    fn handle_size(&self, area: &Area) -> i32 {
        if self.vertical {
            let scroll_size = self
                .scroll_size
                .as_ref()
                .map(|size| (area.content_rect.size.height as f32) / (size.get().height as f32).max(1.0))
                .unwrap_or_default()
                .min(1.0);
            ((scroll_size * (area.content_rect.size.height as f32)) as i32).max(32)
        } else {
            let scroll_size = self
                .scroll_size
                .as_ref()
                .map(|size| (area.content_rect.size.width as f32) / (size.get().width as f32).max(1.0))
                .unwrap_or_default()
                .min(1.0);
            ((scroll_size * (area.content_rect.size.width as f32)) as i32).max(32)
        }
    }

    /// The value, from 0 to 1.
    pub fn value(&self) -> f32 {
        self.value
    }
    /// Moves the handle, without calling the handler. `value` should be from 0 to 1.
    pub fn set_value(&mut self, value: f32) {
        self.value = value;
    }
}
impl Widget for Slider {
    fn input(&mut self, input: &GuiInput, executor: &mut EventExecutor, area: &Area) -> InputAction {
        let state_input = self.state.handle_input(input, None, area.content_rect);
        if state_input.changed {
            executor.request_redraw();
        }
        if self.state == ButtonState::Press {
            let handle_size = self.handle_size(area);
            let rect = area.content_rect;
            let (position, travel) = if self.vertical {
                (input.pointer.y - rect.origin.y, rect.size.height - handle_size)
            } else {
                (input.pointer.x - rect.origin.x, rect.size.width - handle_size)
            };
            // With no room for the handle to move, the only value is 0.
            self.value = if travel > 0 {
                ((position - handle_size / 2) as f32 / travel as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            executor.queue(self.on_changed.clone(), Some(Box::new(self.value)));
            executor.request_redraw();
            InputAction::Grab
        } else {
            state_input.action
        }
    }
    fn draw(&mut self, renderer: &mut GuiRenderer, area: &Area) {
        let handle_size = self.handle_size(area);
        let handle_rect = if self.vertical {
            let handle_pos = area.content_rect.origin.y
                + (self.value * ((area.content_rect.size.height - handle_size) as f32)) as i32;
            Rect::new(
                Point::new(area.content_rect.origin.x, handle_pos),
                Size::new(area.content_rect.size.width, handle_size),
            )
        } else {
            let handle_pos = area.content_rect.origin.x
                + (self.value * ((area.content_rect.size.width - handle_size) as f32)) as i32;
            Rect::new(
                Point::new(handle_pos, area.content_rect.origin.y),
                Size::new(handle_size, area.content_rect.size.height),
            )
        };
        renderer
            .theme()
            .draw_button(renderer, handle_rect, ButtonStyle::Normal, false, self.state);
    }
}
impl WidgetId<Slider> {
    /// The value, from 0 to 1. `0` if the slider has been deleted.
    pub fn value(&self, gui: &Gui) -> f32 {
        gui.get_widget(*self).map(|slider| slider.value()).unwrap_or(0.0)
    }
    /// Moves the handle, without calling the handler. Does nothing if the slider has been deleted.
    pub fn set_value(&self, gui: &mut Gui, value: f32) {
        if let Some(slider) = gui.get_widget_mut(*self) {
            slider.set_value(value);
        }
    }
}

/// A viewport onto content larger than itself, which it offsets and clips.
///
/// The scroll position is a fraction from 0 to 1 on each axis. Build one with [`ScrollAreaBuilder`], which also adds
/// the scrollbars. The area's style must set [`Style::overflow`] on the scrolled axes; the builder does this.
pub struct ScrollArea {
    size: Option<Rc<Cell<Size>>>,
    scroll: Vector2D<f32, Pixel>,
}

impl ScrollArea {
    /// A scroll area widget. If `scroll_size` is given, the area writes the size of its content to it on every layout,
    /// for its scrollbars.
    pub fn new(scroll_size: Option<Rc<Cell<Size>>>) -> Self {
        ScrollArea {
            size: scroll_size,
            scroll: Vector2D::zero(),
        }
    }
    /// The scroll position on each axis, from 0 (start) to 1 (end).
    pub fn scroll(&self) -> Vector2D<f32, Pixel> {
        self.scroll
    }
    /// Sets the scroll position on one axis, from 0 (start) to 1 (end).
    pub fn set_scroll(&mut self, scroll: f32, vertical: bool) {
        if vertical {
            self.scroll.y = scroll;
        } else {
            self.scroll.x = scroll;
        }
    }
}
impl Widget for ScrollArea {
    fn layout(&mut self, area: &Area) {
        if let Some(size) = self.size.as_ref() {
            size.set(area.children_size);
        }
    }
    fn draw(&mut self, _renderer: &mut GuiRenderer, _area: &Area) {}
    fn scroll_offset(&self, area: &Area) -> Option<Vector> {
        // How far the content can move: zero on an axis where it fits.
        let range = (area.content_rect.size.to_vector() - area.children_size.to_vector()).min(Vector::zero());
        Some(self.scroll.component_mul(range.to_f32()).to_i32())
    }
}
impl WidgetId<ScrollArea> {
    /// The scroll position on each axis. Zero if the area has been deleted.
    pub fn scroll(&self, gui: &Gui) -> Vector2D<f32, Pixel> {
        gui.get_widget(*self).map(|button| button.scroll()).unwrap_or_default()
    }
    /// Sets the scroll position on one axis. Does nothing if the area has been deleted. The scrollbar isn't updated.
    pub fn set_scroll(&self, gui: &mut Gui, scroll: f32, vertical: bool) {
        if let Some(button) = gui.get_widget_mut(*self) {
            button.set_scroll(scroll, vertical);
        }
    }
}

/// Builds a [`ScrollArea`] with one or two scrollbars, inside a container with a 1-pixel border. The scroll area grows
/// to fill the container.
///
/// ```no_run
/// # use silica_gui::*;
/// # fn example(gui: &mut Gui, long_text: &str) -> NodeId {
/// let text = Label::create(gui, long_text);
/// ScrollAreaBuilder::new(gui, Style::default())
///     .child(text)
///     .vertical_scroll(gui)
///     .build(gui)
/// # }
/// ```
#[must_use]
pub struct ScrollAreaBuilder {
    parent: Option<NodeId>,
    children: Vec<NodeId>,
    size: Rc<Cell<Size>>,
    area: WidgetId<ScrollArea>,
    horizontal_scrollbar: Option<WidgetId<Slider>>,
    vertical_scrollbar: Option<WidgetId<Slider>>,
}

impl ScrollAreaBuilder {
    /// A builder for a scroll area with `style`. The overflow axes are set by the scrollbars you add.
    pub fn new(gui: &mut Gui, style: Style) -> Self {
        let size = Rc::new(Cell::new(Size::zero()));
        let area = gui.create_widget(style, ScrollArea::new(Some(size.clone())));
        ScrollAreaBuilder {
            parent: None,
            children: Vec::new(),
            size,
            area,
            horizontal_scrollbar: None,
            vertical_scrollbar: None,
        }
    }
    /// Appends the container to `parent` when it is built.
    pub fn parent(mut self, parent: impl Into<NodeId>) -> Self {
        self.parent = Some(parent.into());
        self
    }
    /// Adds a child to the scrolled content. The child must be detached.
    pub fn child(mut self, child: impl Into<NodeId>) -> Self {
        self.children.push(child.into());
        self
    }
    /// Adds several children to the scrolled content, in order.
    pub fn children(mut self, iter: impl IntoIterator<Item = NodeId>) -> Self {
        self.children.extend(iter);
        self
    }
    /// Scrolls horizontally, with a scrollbar below the content.
    pub fn horizontal_scroll(mut self, gui: &mut Gui) -> Self {
        let area = self.area;
        let scrollbar = Slider::new_scrollbar(false, Some(self.size.clone()), move |mut context, value| {
            area.set_scroll(context.gui(), value, false);
        });
        self.horizontal_scrollbar = Some(gui.create_widget(Slider::style(), scrollbar));
        self
    }
    /// Scrolls vertically, with a scrollbar to the right of the content.
    pub fn vertical_scroll(mut self, gui: &mut Gui) -> Self {
        let area = self.area;
        let scrollbar = Slider::new_scrollbar(true, Some(self.size.clone()), move |mut context, value| {
            area.set_scroll(context.gui(), value, true);
        });
        self.vertical_scrollbar = Some(gui.create_widget(Slider::style(), scrollbar));
        self
    }
    /// Creates the scroll area and its container, and returns the container.
    ///
    /// # Panics
    ///
    /// Panics if no scrollbar was added.
    pub fn build(self, gui: &mut Gui) -> NodeId {
        assert!(
            self.horizontal_scrollbar.is_some() || self.vertical_scrollbar.is_some(),
            "no scrollbars"
        );
        gui.modify_style(self.area, |style| {
            style.overflow.x = self.horizontal_scrollbar.is_some();
            style.overflow.y = self.vertical_scrollbar.is_some();
            style.grow = true;
        });
        // Each scrollbar comes before the content in a reversed direction, so it is measured first and the content is
        // measured in the space that is left (text wraps beside a vertical scrollbar, for example).
        let line = |gui: &mut Gui, direction: Direction, first: NodeId, second: NodeId| {
            NodeBuilder::new()
                .modify_style(|style| style.direction = direction)
                .child(first)
                .child(second)
                .build(gui)
        };
        let container = match (self.horizontal_scrollbar, self.vertical_scrollbar) {
            (Some(horizontal), Some(vertical)) => {
                let content = line(gui, Direction::RowReverse, vertical.into(), self.area.into());
                gui.modify_style(content, |style| style.grow = true);
                // An empty square below the vertical scrollbar, so the horizontal one ends where the content does.
                let corner = gui.create_node(Style {
                    min_size: Slider::MIN_SIZE,
                    ..Default::default()
                });
                gui.modify_style(horizontal, |style| style.grow = true);
                let bottom = line(gui, Direction::RowReverse, corner, horizontal.into());
                line(gui, Direction::ColumnReverse, bottom, content)
            }
            (Some(horizontal), None) => line(gui, Direction::ColumnReverse, horizontal.into(), self.area.into()),
            (None, Some(vertical)) => line(gui, Direction::RowReverse, vertical.into(), self.area.into()),
            (None, None) => unreachable!(),
        };
        gui.modify_style(container, |style| style.border = SideOffsets::new_all_same(1));
        gui.set_node_children(self.area, self.children);
        if let Some(parent) = self.parent {
            gui.add_child(parent, container);
        }
        container
    }
}
