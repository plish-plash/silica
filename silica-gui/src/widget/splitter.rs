use std::{cell::Cell, rc::Rc};

use crate::*;

/// Two panes side by side (or stacked), with a divider between them that the user drags to share the space.
///
/// The divider is a line, like a separator, with a handle in its middle, and it can be grabbed anywhere along it. Its
/// position is the size of the first pane in logical pixels, so the first pane keeps its size when the splitter is
/// resized, as a sidebar does, and the second pane takes the rest. Without a position, the first pane has its natural
/// size until the divider is moved. The splitter sets the first pane's minimum and maximum size along its axis, and
/// whether each pane grows.
///
/// The divider is focusable: the arrow keys along its axis move it by [`Splitter::KEY_STEP`], and Home and End to
/// either end. Assistive technology sees a splitter with its position. Create one with [`Splitter::builder`].
pub struct Splitter {
    first: NodeId,
    position: Option<i32>,
    state: Rc<SplitState>,
    on_moved: Option<EventFn<i32, Splitter>>,
}

/// The geometry a splitter shares with its divider, at the last layout.
struct SplitState {
    /// The panes are stacked, one above the other.
    vertical: bool,
    /// The splitter's content box.
    content: Cell<PhysicalRect>,
    /// The divider's content box.
    divider: Cell<PhysicalRect>,
    scale: Cell<ScaleFactor>,
}

impl SplitState {
    /// The length of `rect` along the splitter's axis.
    fn length(&self, rect: PhysicalRect) -> i32 {
        if self.vertical { rect.height() } else { rect.width() }
    }
    /// Where `point` is along the splitter's axis.
    fn along(&self, point: PhysicalPoint) -> i32 {
        if self.vertical { point.y } else { point.x }
    }
    /// The size of the first pane now, in logical pixels.
    fn first_size(&self) -> i32 {
        let pixels = self.along(self.divider.get().origin) - self.along(self.content.get().origin);
        self.to_logical(pixels)
    }
    /// The largest the first pane can be, in logical pixels: the splitter less the divider.
    fn max_size(&self) -> i32 {
        let pixels = self.length(self.content.get()) - self.length(self.divider.get());
        self.to_logical(pixels).max(0)
    }
    fn to_logical(&self, pixels: i32) -> i32 {
        (pixels as f32 / self.scale.get().get()).round() as i32
    }
}

/// A move of a splitter's divider, queued by the divider.
#[derive(Clone, Copy, Debug)]
enum Move {
    /// Dragged so that the first pane is this many physical pixels.
    Drag(i32),
    /// Moved by this many logical pixels, from the keyboard.
    By(i32),
    /// Moved to make the first pane this many logical pixels.
    To(i32),
    /// Moved as far as it goes.
    End,
    /// A drag ended.
    Done,
}

impl Splitter {
    /// How far the arrow keys move the divider, in logical pixels.
    pub const KEY_STEP: i32 = 16;

    /// A builder for a splitter named `name`, with `first` and `second` side by side. `name` is what assistive
    /// technology reads for the divider, such as what the first pane is. The panes must be detached.
    pub fn builder(name: &str, first: impl Into<NodeId>, second: impl Into<NodeId>) -> SplitterBuilder {
        SplitterBuilder {
            node: Gui::node_builder(),
            name: name.to_string(),
            first: first.into(),
            second: second.into(),
            vertical: false,
            position: None,
            on_moved: None,
        }
    }
}
impl Widget for Splitter {
    fn layout(&mut self, area: &Area) {
        self.state.content.set(area.content_rect);
        self.state.scale.set(area.scale);
    }
    fn draw(&mut self, _context: &mut DrawContext) {}
}
impl WidgetId<Splitter> {
    /// The size of the first pane in logical pixels, or `None` if the divider hasn't been moved or placed and the pane
    /// has its natural size. `None` if the splitter has been deleted.
    pub fn position(&self, gui: &Gui) -> Option<i32> {
        gui.get_widget(*self)?.position
    }
    /// Moves the divider so that the first pane is `position` logical pixels, without calling the handler. Does
    /// nothing if the splitter has been deleted.
    pub fn set_position(&self, gui: &mut Gui, position: i32) {
        let Some(splitter) = gui.get_widget_mut(*self) else {
            return;
        };
        let position = position.max(0);
        splitter.position = Some(position);
        let (first, vertical) = (splitter.first, splitter.state.vertical);
        gui.modify_style(first, |style| {
            if vertical {
                style.min_size.height = position;
                style.max_size.height = Limit::Max(position);
            } else {
                style.min_size.width = position;
                style.max_size.width = Limit::Max(position);
            }
        });
    }
    /// Applies `movement`, clamped so that both panes fit, and returns the new position and the handler to call if the
    /// move is finished.
    fn apply(&self, gui: &mut Gui, movement: Move) -> Option<(i32, Option<EventFn<i32, Splitter>>)> {
        let splitter = gui.get_widget(*self)?;
        let state = splitter.state.clone();
        let current = splitter.position.unwrap_or_else(|| state.first_size());
        let on_moved = splitter.on_moved.clone();
        let target = match movement {
            Move::Drag(pixels) => state.to_logical(pixels),
            Move::By(delta) => current + delta,
            Move::To(position) => position,
            Move::End => state.max_size(),
            Move::Done => current,
        };
        let position = target.clamp(0, state.max_size());
        self.set_position(gui, position);
        let finished = !matches!(movement, Move::Drag(_));
        Some((position, on_moved.filter(|_| finished)))
    }
}

/// The divider between a [`Splitter`]'s panes: a line with a handle in its middle, which the user drags.
struct Divider {
    name: String,
    state: Rc<SplitState>,
    movement: EventFn<Move>,
    /// Where along the divider it was grabbed, while it is being dragged.
    grab: Option<i32>,
    hovered: bool,
}

impl Widget for Divider {
    fn layout(&mut self, area: &Area) {
        self.state.divider.set(area.content_rect);
    }
    fn input(&mut self, input: &GuiInput, context: &mut InputContext) -> InputAction {
        let rect = context.area().content_rect;
        let over = !input.blocked && input.pointer_over(rect);
        if over != self.hovered {
            self.hovered = over;
            context.request_redraw();
        }
        let state = &self.state;
        if let Some(grab) = self.grab
            && input.captured
        {
            if input.event.is_primary_up() {
                self.grab = None;
                context.queue(&self.movement, Move::Done);
                context.request_redraw();
            } else if matches!(input.event, InputKind::PointerMove) {
                let first = state.along(input.pointer) - grab - state.along(state.content.get().origin);
                context.queue(&self.movement, Move::Drag(first));
            }
            return InputAction::Block;
        }
        if input.event.is_primary_down() && over {
            self.grab = Some(state.along(input.pointer) - state.along(rect.origin));
            context.request_redraw();
            return InputAction::Block;
        }
        // Consuming the pointer over the divider makes its resize cursor show.
        if over && matches!(input.event, InputKind::PointerMove) {
            return InputAction::Block;
        }
        if input.focused
            && let Some(key) = input.event.key()
        {
            let (back, forward) = if state.vertical {
                (Key::ArrowUp, Key::ArrowDown)
            } else {
                (Key::ArrowLeft, Key::ArrowRight)
            };
            let movement = if key.is_press(back) {
                Some(Move::By(-Splitter::KEY_STEP))
            } else if key.is_press(forward) {
                Some(Move::By(Splitter::KEY_STEP))
            } else if key.is_press(Key::Home) {
                Some(Move::To(0))
            } else if key.is_press(Key::End) {
                Some(Move::End)
            } else {
                None
            };
            if let Some(movement) = movement {
                context.queue(&self.movement, movement);
                return InputAction::Block;
            }
        }
        InputAction::Pass
    }
    fn draw(&mut self, context: &mut DrawContext) {
        let rect = context.area().content_rect;
        let scale = context.scale();
        // The line, like a separator, along the middle of the divider.
        let width = context
            .theme()
            .metric(MetricRole::SEPARATOR_WIDTH)
            .unwrap_or(1.0)
            .round() as i32;
        let width = width.to_physical(scale).max(1);
        let line = if self.state.vertical {
            PhysicalRect::new(
                PhysicalPoint::new(rect.min_x(), rect.center().y - width / 2),
                PhysicalSize::new(rect.width(), width),
            )
        } else {
            PhysicalRect::new(
                PhysicalPoint::new(rect.center().x - width / 2, rect.min_y()),
                PhysicalSize::new(width, rect.height()),
            )
        };
        let color = context.color(ColorRole::SEPARATOR);
        context.renderer().draw_theme_quad(render::Quad {
            rect: line.to_box2d(),
            uv: GuiRenderer::UV_WHITE,
            color,
        });
        // The handle, at its own size in the middle.
        let interaction = match (self.grab, self.hovered) {
            (Some(_), _) => Interaction::Press,
            (None, true) => Interaction::Hover,
            _ => Interaction::Normal,
        };
        let role = if self.state.vertical {
            VisualRole::SPLITTER_HANDLE_COLUMN
        } else {
            VisualRole::SPLITTER_HANDLE
        };
        context.draw_visual(role, VisualState::new(interaction, false), rect);
    }
    fn focusable(&self) -> bool {
        true
    }
    fn focus_role(&self) -> VisualRole {
        VisualRole::FOCUS_SQUARE
    }
    fn cursor(&self, _pointer: PhysicalPoint, _area: &Area) -> CursorIcon {
        if self.state.vertical {
            CursorIcon::ResizeVertical
        } else {
            CursorIcon::ResizeHorizontal
        }
    }
    fn accessibility(
        &self,
        node: &mut accessibility::accesskit::Node,
        _context: &mut accessibility::AccessibilityContext,
    ) {
        use accessibility::accesskit::{Action, Orientation, Role};
        node.set_role(Role::Splitter);
        node.set_label(self.name.as_str());
        // A divider between stacked panes is horizontal.
        node.set_orientation(if self.state.vertical {
            Orientation::Horizontal
        } else {
            Orientation::Vertical
        });
        node.set_numeric_value(self.state.first_size() as f64);
        node.set_min_numeric_value(0.0);
        node.set_max_numeric_value(self.state.max_size() as f64);
        node.set_numeric_value_step(Splitter::KEY_STEP as f64);
        node.add_action(Action::Increment);
        node.add_action(Action::Decrement);
        node.add_action(Action::SetValue);
    }
    fn accessibility_action(
        &mut self,
        request: &accessibility::accesskit::ActionRequest,
        context: &mut InputContext,
    ) -> bool {
        use accessibility::accesskit::{Action, ActionData};
        let movement = match (request.action, &request.data) {
            (Action::Increment, _) => Move::By(Splitter::KEY_STEP),
            (Action::Decrement, _) => Move::By(-Splitter::KEY_STEP),
            (Action::SetValue, Some(ActionData::NumericValue(value))) => Move::To(value.round() as i32),
            _ => return false,
        };
        context.queue(&self.movement, movement);
        true
    }
}

/// Builds a [`Splitter`]. Create one with [`Splitter::builder`].
///
/// The builder's style is the splitter's. The builder arranges the panes and the divider, so the style's direction is
/// replaced; the first pane doesn't grow and the second does. Give the splitter a size, or [`Style::grow`], so that
/// there is space to share.
///
/// ```no_run
/// # use silica_gui::*;
/// # fn example(gui: &mut Gui, sidebar: NodeId, content: NodeId) -> WidgetId<Splitter> {
/// Splitter::builder("Sidebar", sidebar, content)
///     .position(200)
///     .modify_style(|style| style.grow = true)
///     .build(gui)
/// # }
/// ```
#[must_use]
pub struct SplitterBuilder {
    node: NodeBuilder,
    name: String,
    first: NodeId,
    second: NodeId,
    vertical: bool,
    position: Option<i32>,
    on_moved: Option<EventFn<i32, Splitter>>,
}

impl SplitterBuilder {
    /// Stacks the panes, the first above the second, with a horizontal divider. The default is side by side, the first
    /// on the left.
    pub fn vertical(mut self, vertical: bool) -> Self {
        self.vertical = vertical;
        self
    }
    /// Places the divider so that the first pane is `position` logical pixels. The default is the first pane's natural
    /// size.
    pub fn position(mut self, position: i32) -> Self {
        self.position = Some(position);
        self
    }
    /// Calls `on_moved` with the new position, in logical pixels, each time the user finishes moving the divider: at
    /// the end of a drag, or after each key. Use it to remember the position, for example.
    pub fn on_moved<F>(mut self, on_moved: F) -> Self
    where
        F: Fn(EventContext<Splitter>, i32) + 'static,
    {
        self.on_moved = Some(EventFn::new(on_moved));
        self
    }
    /// Creates the splitter.
    ///
    /// # Panics
    ///
    /// Panics if a pane already has a parent.
    pub fn build(self, gui: &mut Gui) -> WidgetId<Splitter> {
        let vertical = self.vertical;
        let state = Rc::new(SplitState {
            vertical,
            content: Cell::new(PhysicalRect::zero()),
            divider: Cell::new(PhysicalRect::zero()),
            scale: Cell::new(ScaleFactor::identity()),
        });
        let splitter = self
            .node
            .modify_style(|style| {
                style.direction = if vertical { Direction::Column } else { Direction::Row };
            })
            .build_widget(
                gui,
                Splitter {
                    first: self.first,
                    position: None,
                    state: state.clone(),
                    on_moved: self.on_moved,
                },
            );
        let movement = EventFn::<Move>::new(move |mut context, movement| {
            if let Some((position, Some(on_moved))) = splitter.apply(context.gui(), movement) {
                context.executor().queue_from(splitter, &on_moved, position);
            }
        });
        let divider = Gui::node_builder()
            .metric_style(if vertical {
                MetricStyle {
                    min_height: Some(MetricRole::SPLITTER_WIDTH),
                    ..Default::default()
                }
            } else {
                MetricStyle {
                    min_width: Some(MetricRole::SPLITTER_WIDTH),
                    ..Default::default()
                }
            })
            .build_widget(
                gui,
                Divider {
                    name: self.name,
                    state,
                    movement,
                    grab: None,
                    hovered: false,
                },
            );
        // The splitter decides the first pane's size, and the second takes the rest.
        gui.modify_style(self.first, |style| style.grow = false);
        gui.modify_style(self.second, |style| style.grow = true);
        gui.add_child(splitter, self.first);
        gui.add_child(splitter, divider);
        gui.add_child(splitter, self.second);
        if let Some(position) = self.position {
            splitter.set_position(gui, position);
        }
        splitter
    }
}
impl Builder for SplitterBuilder {
    fn node_builder(&mut self) -> &mut NodeBuilder {
        &mut self.node
    }
}
