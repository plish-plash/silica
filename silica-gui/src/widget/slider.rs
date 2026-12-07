use std::rc::Rc;

use crate::*;

/// A handle that slides along a track, selecting a value from 0 to 1.
///
/// Pressing anywhere on the track moves the handle to the pointer, and the handle follows the pointer until the
/// button is released, even outside the track. When focused, the arrow keys move it by small steps, Page Up and Page
/// Down by large ones, and Home and End to either end. The handler is called with the new value whenever it changes.
/// Scroll areas use sliders as scrollbars, which aren't focusable: the scroll area handles the keys. Create one with
/// [`Slider::builder`].
pub struct Slider {
    /// The accessible name. Scrollbars have none.
    name: Option<String>,
    vertical: bool,
    value: f32,
    scroll: Option<Rc<ScrollState>>,
    state: ButtonState,
    on_changed: Option<EventFn<f32, Slider>>,
    /// While the handle is dragged, how far from its start (along the track) it was grabbed, so that spot stays under
    /// the pointer.
    grab: Option<i32>,
}

impl Slider {
    /// How far the arrow keys move the value.
    const KEY_STEP: f32 = 0.05;
    /// How far Page Up and Page Down move the value.
    const PAGE_STEP: f32 = 0.2;
    /// A builder for a horizontal slider at 0, at least [`MetricRole::CONTROL_HEIGHT`] in each direction. A slider
    /// has no text of its own, so `name` is what assistive technology reads for it, usually the same as the text next
    /// to it.
    pub fn builder(name: &str) -> SliderBuilder {
        SliderBuilder {
            node: Self::node_builder(),
            name: name.to_string(),
            vertical: false,
            value: 0.0,
        }
    }
    /// A scrollbar for the scroll area that shares `scroll`. Its value is the area's scroll position on its axis, and
    /// its handle shows how much of the content is visible.
    pub(crate) fn new_scrollbar(vertical: bool, scroll: Rc<ScrollState>) -> Self {
        Slider {
            name: None,
            vertical,
            value: 0.0,
            scroll: Some(scroll),
            state: ButtonState::Normal,
            on_changed: None,
            grab: None,
        }
    }
    /// The node builder of a slider or scrollbar, at least [`MetricRole::CONTROL_HEIGHT`] in each direction.
    pub(crate) fn node_builder() -> NodeBuilder {
        Gui::node_builder().metric_style(MetricStyle::square(MetricRole::CONTROL_HEIGHT))
    }

    /// The length of the handle along the track. It is at least [`MetricRole::CONTROL_HEIGHT`] in `theme`.
    fn handle_size(&self, area: &Area, theme: &Theme) -> i32 {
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
        let min_length = theme.metric(MetricRole::CONTROL_HEIGHT).unwrap_or(0.0).round() as i32;
        ((visible * track as f32) as i32).max(min_length.to_physical(area.scale))
    }

    /// Whether the value runs against the track's direction: a vertical slider has 0 at the bottom. A scrollbar's value
    /// is the scroll position, so it has 0 at the top.
    fn inverted(&self) -> bool {
        self.vertical && self.scroll.is_none()
    }
    /// Where the handle is drawn in `area`, at the current value.
    fn handle_rect(&self, area: &Area, theme: &Theme) -> PhysicalRect {
        let handle_size = self.handle_size(area, theme);
        let rect = area.content_rect;
        let travel = if self.vertical { rect.height() } else { rect.width() } - handle_size;
        let fraction = if self.inverted() {
            1.0 - self.value()
        } else {
            self.value()
        };
        let offset = (fraction * travel.max(0) as f32) as i32;
        if self.vertical {
            PhysicalRect::new(
                PhysicalPoint::new(rect.min_x(), rect.min_y() + offset),
                PhysicalSize::new(rect.width(), handle_size),
            )
        } else {
            PhysicalRect::new(
                PhysicalPoint::new(rect.min_x() + offset, rect.min_y()),
                PhysicalSize::new(handle_size, rect.height()),
            )
        }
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
/// Builds a [`Slider`]. Create one with [`Slider::builder`].
///
/// ```no_run
/// # use silica_gui::*;
/// # fn example(gui: &mut Gui) -> WidgetId<Slider> {
/// Slider::builder("Volume")
///     .value(0.5)
///     .build(gui, |_context, value| println!("The volume is now {value}"))
/// # }
/// ```
#[must_use]
pub struct SliderBuilder {
    node: NodeBuilder,
    name: String,
    vertical: bool,
    value: f32,
}

impl SliderBuilder {
    /// Makes the slider vertical, with 0 at the bottom, so that Up raises the value. The default is horizontal, with 0
    /// at the left.
    pub fn vertical(mut self, vertical: bool) -> Self {
        self.vertical = vertical;
        self
    }
    /// Sets the value the slider starts at, clamped to 0 to 1. The default is 0.
    pub fn value(mut self, value: f32) -> Self {
        self.value = value.clamp(0.0, 1.0);
        self
    }
    /// Creates the slider, which calls `on_changed` with the new value whenever the user moves it.
    pub fn build<F>(self, gui: &mut Gui, on_changed: F) -> WidgetId<Slider>
    where
        F: Fn(EventContext<Slider>, f32) + 'static,
    {
        let slider = Slider {
            name: Some(self.name),
            vertical: self.vertical,
            value: self.value,
            scroll: None,
            state: ButtonState::Normal,
            on_changed: Some(EventFn::new(on_changed)),
            grab: None,
        };
        self.node.build_widget(gui, slider)
    }
}
impl Builder for SliderBuilder {
    fn node_builder(&mut self) -> &mut NodeBuilder {
        &mut self.node
    }
}

impl Widget for Slider {
    fn input(&mut self, input: &GuiInput, context: &mut InputContext) -> InputAction {
        let area = context.area();
        let state_input = self.state.handle_input(input, None, area.content_rect);
        if state_input.changed {
            context.request_redraw();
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
            self.change_value(new_value, context);
            return InputAction::Block;
        }
        if self.state == ButtonState::Disable {
            self.grab = None;
            return state_input.action;
        }
        let rect = area.content_rect;
        let along = |point: PhysicalPoint| if self.vertical { point.y } else { point.x };
        if state_input.action == InputAction::Block && input.event.is_primary_down() {
            // Grabbing the handle keeps the spot grabbed under the pointer; a press on the track away from it brings
            // the handle's middle to the pointer.
            let handle = self.handle_rect(area, context.theme());
            let handle_size = self.handle_size(area, context.theme());
            let grabbed = along(input.pointer) - along(handle.origin);
            self.grab = Some(if (0..handle_size).contains(&grabbed) {
                grabbed
            } else {
                handle_size / 2
            });
        } else if input.event.is_primary_up() {
            self.grab = None;
        }
        let dragging = input.captured || input.event.is_primary_down();
        if let Some(grab) = self.grab
            && dragging
        {
            let handle_size = self.handle_size(area, context.theme());
            let (position, travel) = if self.vertical {
                (input.pointer.y - rect.origin.y, rect.size.height - handle_size)
            } else {
                (input.pointer.x - rect.origin.x, rect.size.width - handle_size)
            };
            // With no room for the handle to move, the only value is 0.
            let fraction = if travel > 0 {
                ((position - grab) as f32 / travel as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let value = if self.inverted() && travel > 0 {
                1.0 - fraction
            } else {
                fraction
            };
            self.change_value(value, context);
        }
        state_input.action
    }
    fn draw(&mut self, context: &mut DrawContext) {
        let area = context.area();
        let handle_rect = self.handle_rect(area, context.theme());
        // The track is disabled with the slider, and otherwise in its normal look.
        let track_state = if self.state == ButtonState::Disable {
            Interaction::Disabled
        } else {
            Interaction::Normal
        };
        context.draw_visual(
            VisualRole::TRACK,
            VisualState::new(track_state, false),
            area.content_rect,
        );
        let handle_state = VisualState::new(self.state.into(), false);
        context.draw_visual(VisualRole::BUTTON_HANDLE, handle_state, handle_rect);
        // A slider's handle has grip lines across the way it moves, in the handle's state so that they dim with it, and
        // it reads as something to drag. A scrollbar's handle shows how much is visible, and stays plain.
        if self.scroll.is_none() {
            let grip = if self.vertical {
                VisualRole::GRIP_COLUMN
            } else {
                VisualRole::GRIP
            };
            context.draw_visual(grip, handle_state, handle_rect);
        }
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
        context: &mut InputContext,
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
        self.change_value(new_value, context);
        true
    }
}
impl Slider {
    /// Moves the handle to `value`, clamped to 0 to 1, and calls the handler if the value changed.
    fn change_value(&mut self, value: f32, context: &mut InputContext) {
        let value = value.clamp(0.0, 1.0);
        if value != self.value() {
            self.set_value(value);
            if let Some(on_changed) = &self.on_changed {
                context.queue(on_changed, value);
            }
            context.request_redraw();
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
