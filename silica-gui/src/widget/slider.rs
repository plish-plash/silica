use std::{cell::Cell, rc::Rc};

use euclid::Vector2D;

use crate::{render::GuiRenderer, *};

/// The scroll position of a [`ScrollArea`], shared with its scrollbars, and the sizes they need.
#[derive(Default)]
pub struct ScrollState {
    position: Cell<Vector2D<f32, Physical>>,
    view: Cell<PhysicalSize>,
    content: Cell<PhysicalSize>,
}

impl ScrollState {
    /// The scroll position on each axis, from 0 (start) to 1 (end).
    pub fn position(&self) -> Vector2D<f32, Physical> {
        self.position.get()
    }
    /// Sets the scroll position on one axis, clamped to 0 (start) to 1 (end).
    pub fn set_position(&self, position: f32, vertical: bool) {
        let mut scroll = self.position.get();
        if vertical {
            scroll.y = position.clamp(0.0, 1.0);
        } else {
            scroll.x = position.clamp(0.0, 1.0);
        }
        self.position.set(scroll);
    }
}

/// A handle that slides along a track, selecting a value from 0 to 1.
///
/// Pressing anywhere on the track moves the handle to the pointer, and the handle follows the pointer until the
/// button is released, even outside the track. When focused, the arrow keys move it by small steps, Page Up and Page
/// Down by large ones, and Home and End to either end. The handler is called with the new value whenever it changes.
/// Scroll areas use sliders as scrollbars, which aren't focusable: the scroll area handles the keys.
pub struct Slider {
    /// The accessible name. Scrollbars have none.
    name: Option<String>,
    vertical: bool,
    value: f32,
    scroll: Option<Rc<ScrollState>>,
    state: ButtonState,
    on_changed: Option<EventFn<f32, Slider>>,
}

impl Slider {
    const MIN_SIZE: Size = Size::new(32, 32);
    /// How far the arrow keys move the value.
    const KEY_STEP: f32 = 0.05;
    /// How far Page Up and Page Down move the value.
    const PAGE_STEP: f32 = 0.2;
    fn style() -> Style {
        Style {
            background_color: Some(Color::Gutter),
            min_size: Self::MIN_SIZE,
            ..Default::default()
        }
    }
    /// A slider widget named `name`, for use with [`NodeBuilder::build_widget`]. Prefer [`create`](Self::create).
    pub fn new<F>(name: &str, vertical: bool, on_changed: F) -> Self
    where
        F: Fn(EventContext<Slider>, f32) + 'static,
    {
        Slider {
            name: Some(name.to_string()),
            vertical,
            value: 0.0,
            scroll: None,
            state: ButtonState::Normal,
            on_changed: Some(EventFn::new(on_changed)),
        }
    }
    /// A scrollbar for the scroll area that shares `scroll`. Its value is the area's scroll position on its axis, and
    /// its handle shows how much of the content is visible. Prefer [`ScrollAreaBuilder`].
    pub fn new_scrollbar(vertical: bool, scroll: Rc<ScrollState>) -> Self {
        Slider {
            name: None,
            vertical,
            value: 0.0,
            scroll: Some(scroll),
            state: ButtonState::Normal,
            on_changed: None,
        }
    }
    /// Creates a detached slider at 0, horizontal unless `vertical` is true. A slider has no text of its own, so
    /// `name` is what assistive technology reads for it, usually the same as the text next to it.
    pub fn create<F>(gui: &mut Gui, name: &str, vertical: bool, on_changed: F) -> WidgetId<Self>
    where
        F: Fn(EventContext<Slider>, f32) + 'static,
    {
        let slider = Self::new(name, vertical, on_changed);
        gui.create_widget(Self::style(), slider)
    }

    fn handle_size(&self, area: &Area) -> i32 {
        let track = if self.vertical {
            area.content_rect.size.height
        } else {
            area.content_rect.size.width
        };
        // A scrollbar's handle is the visible fraction of the track; a plain slider's is square.
        let visible = self.scroll.as_ref().map_or(0.0, |scroll| {
            let (view, content) = if self.vertical {
                (scroll.view.get().height, scroll.content.get().height)
            } else {
                (scroll.view.get().width, scroll.content.get().width)
            };
            (view as f32 / content.max(1) as f32).min(1.0)
        });
        ((visible * track as f32) as i32).max(Self::MIN_SIZE.height.to_physical(area.scale))
    }

    /// The value, from 0 to 1. For a scrollbar, the scroll position on its axis.
    pub fn value(&self) -> f32 {
        match &self.scroll {
            Some(scroll) if self.vertical => scroll.position().y,
            Some(scroll) => scroll.position().x,
            None => self.value,
        }
    }
    /// Moves the handle, without calling the handler. `value` is clamped to 0 to 1. For a scrollbar, this scrolls the
    /// area.
    pub fn set_value(&mut self, value: f32) {
        match &self.scroll {
            Some(scroll) => scroll.set_position(value, self.vertical),
            None => self.value = value.clamp(0.0, 1.0),
        }
    }
}
impl Widget for Slider {
    fn input(&mut self, input: &GuiInput, executor: &mut EventExecutor, area: &Area) -> InputAction {
        let state_input = self.state.handle_input(input, None, area.content_rect);
        if state_input.changed {
            executor.request_redraw();
        }
        if input.focused
            && self.scroll.is_none()
            && self.state != ButtonState::Disable
            && let Some(key) = input.event.key()
        {
            let value = self.value();
            let new_value = if key.is_press(Key::ArrowLeft) || key.is_press(Key::ArrowDown) {
                value - Self::KEY_STEP
            } else if key.is_press(Key::ArrowRight) || key.is_press(Key::ArrowUp) {
                value + Self::KEY_STEP
            } else if key.is_press(Key::PageDown) {
                value - Self::PAGE_STEP
            } else if key.is_press(Key::PageUp) {
                value + Self::PAGE_STEP
            } else if key.is_press(Key::Home) {
                0.0
            } else if key.is_press(Key::End) {
                1.0
            } else {
                return state_input.action;
            };
            self.change_value(new_value, executor);
            return InputAction::Block;
        }
        let dragging = (input.captured && !input.event.is_primary_up())
            || (state_input.action == InputAction::Block && input.event.is_primary_down());
        if dragging && self.state != ButtonState::Disable {
            let handle_size = self.handle_size(area);
            let rect = area.content_rect;
            let (position, travel) = if self.vertical {
                (input.pointer.y - rect.origin.y, rect.size.height - handle_size)
            } else {
                (input.pointer.x - rect.origin.x, rect.size.width - handle_size)
            };
            // With no room for the handle to move, the only value is 0.
            let value = if travel > 0 {
                ((position - handle_size / 2) as f32 / travel as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            self.change_value(value, executor);
        }
        state_input.action
    }
    fn draw(&mut self, renderer: &mut GuiRenderer, area: &Area) {
        let handle_size = self.handle_size(area);
        let value = self.value();
        let handle_rect = if self.vertical {
            let handle_pos =
                area.content_rect.origin.y + (value * ((area.content_rect.size.height - handle_size) as f32)) as i32;
            PhysicalRect::new(
                PhysicalPoint::new(area.content_rect.origin.x, handle_pos),
                PhysicalSize::new(area.content_rect.size.width, handle_size),
            )
        } else {
            let handle_pos =
                area.content_rect.origin.x + (value * ((area.content_rect.size.width - handle_size) as f32)) as i32;
            PhysicalRect::new(
                PhysicalPoint::new(handle_pos, area.content_rect.origin.y),
                PhysicalSize::new(handle_size, area.content_rect.size.height),
            )
        };
        renderer
            .theme()
            .draw_button(renderer, handle_rect, ButtonStyle::Normal, false, self.state);
    }
    fn focusable(&self) -> bool {
        self.scroll.is_none() && self.state != ButtonState::Disable
    }
    fn accessibility(
        &self,
        node: &mut accessibility::accesskit::Node,
        _context: &mut accessibility::AccessibilityContext,
    ) {
        use accessibility::accesskit::{Action, Orientation, Role};
        node.set_role(if self.scroll.is_some() {
            Role::ScrollBar
        } else {
            Role::Slider
        });
        if let Some(name) = &self.name {
            node.set_label(name.as_str());
        }
        node.set_orientation(if self.vertical {
            Orientation::Vertical
        } else {
            Orientation::Horizontal
        });
        node.set_numeric_value(self.value() as f64);
        node.set_min_numeric_value(0.0);
        node.set_max_numeric_value(1.0);
        node.set_numeric_value_step(Self::KEY_STEP as f64);
        if self.focusable() {
            node.add_action(Action::Increment);
            node.add_action(Action::Decrement);
            node.add_action(Action::SetValue);
        }
    }
    fn accessibility_action(
        &mut self,
        request: &accessibility::accesskit::ActionRequest,
        executor: &mut EventExecutor,
        _area: &Area,
    ) -> bool {
        use accessibility::accesskit::{Action, ActionData};
        if !self.focusable() {
            return false;
        }
        let value = self.value();
        let new_value = match (request.action, &request.data) {
            (Action::Increment, _) => value + Self::KEY_STEP,
            (Action::Decrement, _) => value - Self::KEY_STEP,
            (Action::SetValue, Some(ActionData::NumericValue(new_value))) => *new_value as f32,
            _ => return false,
        };
        self.change_value(new_value, executor);
        true
    }
}
impl Slider {
    /// Moves the handle to `value`, clamped to 0 to 1, and calls the handler if the value changed.
    fn change_value(&mut self, value: f32, executor: &mut EventExecutor) {
        let value = value.clamp(0.0, 1.0);
        if value != self.value() {
            self.set_value(value);
            if let Some(on_changed) = &self.on_changed {
                executor.queue(on_changed, value);
            }
            executor.request_redraw();
        }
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
/// The scroll position is a fraction from 0 to 1 on each axis, kept in a [`ScrollState`] shared with the scrollbars.
/// The mouse wheel scrolls it when the pointer is over it. It is focusable when its content doesn't fit, and while it
/// or a widget inside it has the focus, the arrow keys scroll it by lines, Page Up and Page Down by pages, and Home and
/// End to either end. Build one with [`ScrollAreaBuilder`], which also adds the scrollbars. The area's style must set
/// [`Style::overflow`] on the scrolled axes; the builder does this.
pub struct ScrollArea {
    scroll: Rc<ScrollState>,
}

impl ScrollArea {
    /// How far one line of a mouse wheel scrolls, in logical pixels.
    ///
    /// Phase 5 may move this into the theme's metrics.
    pub const LINE_HEIGHT: f32 = 48.0;

    /// A scroll area widget, sharing its scroll position with `scroll`.
    pub fn new(scroll: Rc<ScrollState>) -> Self {
        ScrollArea { scroll }
    }
    /// The state shared with the scrollbars.
    pub fn state(&self) -> &Rc<ScrollState> {
        &self.scroll
    }
    /// The scroll position on each axis, from 0 (start) to 1 (end).
    pub fn scroll(&self) -> Vector2D<f32, Physical> {
        self.scroll.position()
    }
    /// Sets the scroll position on one axis, from 0 (start) to 1 (end). The scrollbar follows.
    pub fn set_scroll(&mut self, scroll: f32, vertical: bool) {
        self.scroll.set_position(scroll, vertical);
    }
}
impl Widget for ScrollArea {
    fn layout(&mut self, area: &Area) {
        self.scroll.view.set(area.content_rect.size);
        self.scroll.content.set(area.children_size);
    }
    fn input(&mut self, input: &GuiInput, executor: &mut EventExecutor, area: &Area) -> InputAction {
        if input.focus_within
            && let Some(key) = input.event.key()
        {
            return if self.scroll_by_key(key, area) {
                executor.request_redraw();
                InputAction::Block
            } else {
                InputAction::Pass
            };
        }
        // The viewport is the topmost widget under the pointer where no content covers it, so the wheel reaches it.
        if input.event.is_pointer() && input.pointer_over(area.content_rect) {
            InputAction::Block
        } else {
            InputAction::Pass
        }
    }
    fn draw(&mut self, _renderer: &mut GuiRenderer, _area: &Area) {}
    fn focusable(&self) -> bool {
        let (view, content) = (self.scroll.view.get(), self.scroll.content.get());
        content.width > view.width || content.height > view.height
    }
    fn accessibility(
        &self,
        node: &mut accessibility::accesskit::Node,
        _context: &mut accessibility::AccessibilityContext,
    ) {
        use accessibility::accesskit::{Action, Role};
        node.set_role(Role::ScrollView);
        let range = (self.scroll.content.get() - self.scroll.view.get()).max(PhysicalSize::zero());
        let position = self.scroll.position();
        if range.height > 0 {
            node.set_scroll_y(position.y as f64 * range.height as f64);
            node.set_scroll_y_min(0.0);
            node.set_scroll_y_max(range.height as f64);
            node.add_action(Action::ScrollUp);
            node.add_action(Action::ScrollDown);
        }
        if range.width > 0 {
            node.set_scroll_x(position.x as f64 * range.width as f64);
            node.set_scroll_x_min(0.0);
            node.set_scroll_x_max(range.width as f64);
            node.add_action(Action::ScrollLeft);
            node.add_action(Action::ScrollRight);
        }
    }
    fn accessibility_action(
        &mut self,
        request: &accessibility::accesskit::ActionRequest,
        executor: &mut EventExecutor,
        area: &Area,
    ) -> bool {
        use accessibility::accesskit::{Action, ActionData, ScrollUnit};
        let page = matches!(request.data, Some(ActionData::ScrollUnit(ScrollUnit::Page)));
        // The same as the keys that scroll that way.
        let key = match (request.action, page) {
            (Action::ScrollUp, false) => Key::ArrowUp,
            (Action::ScrollUp, true) => Key::PageUp,
            (Action::ScrollDown, false) => Key::ArrowDown,
            (Action::ScrollDown, true) => Key::PageDown,
            (Action::ScrollLeft, _) => Key::ArrowLeft,
            (Action::ScrollRight, _) => Key::ArrowRight,
            _ => return false,
        };
        let key = KeyInput {
            key,
            modifiers: Modifiers::NONE,
            pressed: true,
            repeat: false,
        };
        let scrolled = self.scroll_by_key(&key, area);
        if scrolled {
            executor.request_redraw();
        }
        scrolled
    }
    fn scroll_offset(&self, area: &Area) -> Option<PhysicalVector> {
        // How far the content can move: zero on an axis where it fits.
        let range = (area.content_rect.size.to_vector() - area.children_size.to_vector()).min(PhysicalVector::zero());
        Some(self.scroll.position().component_mul(range.to_f32()).to_i32())
    }
    fn scroll_to_reveal(&mut self, rect: PhysicalRect, area: &Area) -> bool {
        let view = area.content_rect;
        let range = (area.children_size - view.size).max(PhysicalSize::zero());
        let offset = self.scroll_offset(area).unwrap_or_default();
        let mut scrolled = false;
        // On each axis: the new offset that shows `start..end` in `view_start..view_end`, moving as little as possible
        // and preferring the start when it doesn't fit.
        let axis = |start: i32, end: i32, view_start: i32, view_end: i32, offset: i32| {
            if start + offset < view_start || end - start > view_end - view_start {
                view_start - start
            } else if end + offset > view_end {
                view_end - end
            } else {
                offset
            }
        };
        let targets = [
            (
                axis(rect.min_x(), rect.max_x(), view.min_x(), view.max_x(), offset.x),
                offset.x,
                range.width,
                false,
            ),
            (
                axis(rect.min_y(), rect.max_y(), view.min_y(), view.max_y(), offset.y),
                offset.y,
                range.height,
                true,
            ),
        ];
        for (target, current, range, vertical) in targets {
            if target != current && range > 0 {
                self.scroll.set_position(-target as f32 / range as f32, vertical);
                scrolled = true;
            }
        }
        scrolled
    }
    fn wheel(&mut self, delta: WheelDelta, executor: &mut EventExecutor, area: &Area) -> bool {
        let pixels = match delta {
            WheelDelta::Lines(lines) => lines * Self::LINE_HEIGHT.to_physical(area.scale),
            WheelDelta::Pixels(pixels) => pixels,
        };
        let range = (area.children_size - area.content_rect.size).max(PhysicalSize::zero());
        let mut scrolled = false;
        for (delta, range, vertical) in [(pixels.x, range.width, false), (pixels.y, range.height, true)] {
            if delta != 0.0 && range > 0 {
                let position = self.scroll.position();
                let current = if vertical { position.y } else { position.x };
                // Positive deltas move the content toward its start.
                self.scroll.set_position(current - delta / range as f32, vertical);
                scrolled = true;
            }
        }
        if scrolled {
            executor.request_redraw();
        }
        scrolled
    }
}
impl ScrollArea {
    /// Scrolls for a key press, if it is one of the scrolling keys and the content can scroll that way. Returns
    /// whether it was.
    fn scroll_by_key(&mut self, key: &KeyInput, area: &Area) -> bool {
        let line = Self::LINE_HEIGHT.to_physical(area.scale);
        let page = (area.content_rect.height() as f32 - line).max(line);
        let range = (area.children_size - area.content_rect.size).max(PhysicalSize::zero());
        let position = self.scroll.position();
        // A change in pixels on one axis, or a position to jump to.
        let (vertical, change) = if key.is_press(Key::ArrowUp) {
            (true, Some(-line))
        } else if key.is_press(Key::ArrowDown) {
            (true, Some(line))
        } else if key.is_press(Key::ArrowLeft) {
            (false, Some(-line))
        } else if key.is_press(Key::ArrowRight) {
            (false, Some(line))
        } else if key.is_press(Key::PageUp) {
            (true, Some(-page))
        } else if key.is_press(Key::PageDown) {
            (true, Some(page))
        } else if key.is_press(Key::Home) {
            (true, None)
        } else if key.is_press(Key::End) {
            (true, Some(f32::INFINITY))
        } else {
            return false;
        };
        let (range, current) = if vertical {
            (range.height, position.y)
        } else {
            (range.width, position.x)
        };
        if range <= 0 {
            return false;
        }
        let target = match change {
            Some(pixels) => current + pixels / range as f32,
            None => 0.0,
        };
        self.scroll.set_position(target, vertical);
        true
    }
}
impl WidgetId<ScrollArea> {
    /// The scroll position on each axis. Zero if the area has been deleted.
    pub fn scroll(&self, gui: &Gui) -> Vector2D<f32, Physical> {
        gui.get_widget(*self).map(|area| area.scroll()).unwrap_or_default()
    }
    /// Sets the scroll position on one axis. Does nothing if the area has been deleted. The scrollbar follows.
    pub fn set_scroll(&self, gui: &mut Gui, scroll: f32, vertical: bool) {
        if let Some(area) = gui.get_widget_mut(*self) {
            area.set_scroll(scroll, vertical);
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
    scroll: Rc<ScrollState>,
    area: WidgetId<ScrollArea>,
    horizontal_scrollbar: Option<WidgetId<Slider>>,
    vertical_scrollbar: Option<WidgetId<Slider>>,
}

impl ScrollAreaBuilder {
    /// A builder for a scroll area with `style`. The overflow axes are set by the scrollbars you add.
    pub fn new(gui: &mut Gui, style: Style) -> Self {
        let scroll = Rc::new(ScrollState::default());
        let area = gui.create_widget(style, ScrollArea::new(scroll.clone()));
        ScrollAreaBuilder {
            parent: None,
            children: Vec::new(),
            scroll,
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
        let scrollbar = Slider::new_scrollbar(false, self.scroll.clone());
        self.horizontal_scrollbar = Some(gui.create_widget(Slider::style(), scrollbar));
        self
    }
    /// Scrolls vertically, with a scrollbar to the right of the content.
    pub fn vertical_scroll(mut self, gui: &mut Gui) -> Self {
        let scrollbar = Slider::new_scrollbar(true, self.scroll.clone());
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
        // The scroll area grows, so it is measured in the space the scrollbars leave (text wraps beside a vertical
        // scrollbar, for example).
        let line = |gui: &mut Gui, direction: Direction, first: NodeId, second: NodeId| {
            NodeBuilder::new()
                .modify_style(|style| style.direction = direction)
                .child(first)
                .child(second)
                .build(gui)
        };
        let container = match (self.horizontal_scrollbar, self.vertical_scrollbar) {
            (Some(horizontal), Some(vertical)) => {
                let content = line(gui, Direction::Row, self.area.into(), vertical.into());
                gui.modify_style(content, |style| style.grow = true);
                // An empty square below the vertical scrollbar, so the horizontal one ends where the content does.
                let corner = gui.create_node(Style {
                    min_size: Slider::MIN_SIZE,
                    ..Default::default()
                });
                gui.modify_style(horizontal, |style| style.grow = true);
                let bottom = line(gui, Direction::Row, horizontal.into(), corner);
                line(gui, Direction::Column, content, bottom)
            }
            (Some(horizontal), None) => line(gui, Direction::Column, self.area.into(), horizontal.into()),
            (None, Some(vertical)) => line(gui, Direction::Row, self.area.into(), vertical.into()),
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
