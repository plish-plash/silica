//! Input: the events hosts pass in, what widgets see, and routing.

use std::time::Duration;

use euclid::Vector2D;
use slotmap::{SecondaryMap, SlotMap};
use web_time::Instant;

use crate::{render::ScrollRegion, *};

/// A host keyboard event, as seen by silica.
///
/// Hosts implement this for their own event type (`silica-window` implements it for winit's).
pub trait KeyboardEvent {
    /// The shortcut this event triggers, if it is a key press of a key silica knows. Key releases return `None`.
    fn shortcut(&self) -> Option<Shortcut>;
}

/// A host mouse button event, as seen by silica.
///
/// Hosts implement this for their own event type (`silica-window` implements it for winit's).
pub trait MouseButtonEvent {
    /// Which button changed.
    fn button(&self) -> PointerButton;
    /// Whether the button went down (`true`) or up (`false`).
    fn is_pressed(&self) -> bool;
}

/// A mouse button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PointerButton {
    /// The button that clicks: usually the left one, or the right one if the user swapped them.
    Primary,
    /// The button that opens context menus: usually the right one.
    Secondary,
    /// The middle button, often the wheel.
    Middle,
    /// Any other button.
    Other,
}

/// How far the mouse wheel or touchpad scrolled. Positive values move the content right and down, toward its start,
/// as turning the wheel away from you does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WheelDelta {
    /// In lines, as a mouse wheel reports it: usually 1 per notch.
    Lines(Vector2D<f32, Physical>),
    /// In pixels, as a touchpad reports it.
    Pixels(Vector2D<f32, Physical>),
}

/// An input event passed to [`Gui::handle_input`], generic over the host's keyboard and mouse button events.
pub enum InputEvent<Keyboard, MouseButton> {
    /// A key was pressed or released.
    Keyboard(Keyboard),
    /// The pointer moved to this position, in the same coordinates as [`Gui::set_area`].
    MouseMotion(PhysicalPoint),
    /// The pointer left the window. Until the next `MouseMotion`, it is over no widget.
    MouseOut,
    /// A mouse button was pressed or released.
    MouseButton(MouseButton),
    /// The wheel was scrolled.
    MouseWheel(WheelDelta),
}

/// The event a widget is seeing, as part of [`GuiInput`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum InputKind {
    /// A key event. `Some` for the press of a key that silica knows; key releases and other keys are `None` (ROADMAP
    /// Phase 4.4 separates key presses, releases and text).
    Key(Option<Shortcut>),
    /// The pointer moved.
    PointerMove,
    /// The pointer left the window. It is over no widget until it moves again.
    PointerLeave,
    /// A mouse button went down. `clicks` is 1 for a single click, 2 for the second press of a double click, and so
    /// on: presses of the same button close together in time and space count up.
    PointerDown {
        /// The button.
        button: PointerButton,
        /// How many presses in a row this is.
        clicks: u32,
    },
    /// A mouse button went up.
    PointerUp {
        /// The button.
        button: PointerButton,
    },
    /// The wheel was scrolled. Widgets that scroll handle it in [`Widget::wheel`], not in [`Widget::input`].
    Wheel(WheelDelta),
}

impl InputKind {
    /// Whether this is a pointer event (anything but a key event).
    pub fn is_pointer(&self) -> bool {
        !matches!(self, InputKind::Key(_))
    }
    /// Whether this is the primary button going down.
    pub fn is_primary_down(&self) -> bool {
        matches!(
            self,
            InputKind::PointerDown {
                button: PointerButton::Primary,
                ..
            }
        )
    }
    /// Whether this is the primary button going up.
    pub fn is_primary_up(&self) -> bool {
        matches!(
            self,
            InputKind::PointerUp {
                button: PointerButton::Primary
            }
        )
    }
}

/// What [`Widget::input`] sees: the event, and where the pointer is relative to the widget.
///
/// Persistent input state (the pointer capture, the previous press for counting clicks) is kept by [`Gui`]; this only
/// describes the current event as it reaches one widget.
#[derive(Debug, Clone, Copy)]
pub struct GuiInput {
    /// The event.
    pub event: InputKind,
    /// The last known pointer position, in the layout coordinates of the widget receiving the event: the offsets of
    /// the scroll areas it is inside are already removed, so compare it with the widget's [`Area`] directly.
    pub pointer: PhysicalPoint,
    /// The pointer isn't over this widget, whatever its position says: a widget above it already consumed the event,
    /// the pointer is outside a scroll area or clip region the widget is inside, the pointer is outside the window,
    /// a modal popup is open, or another widget has captured the pointer. Don't react to the event, but do clear
    /// hover state.
    pub blocked: bool,
    /// This widget has captured the pointer: it consumed a press of the primary button, and the button hasn't been
    /// released yet. It sees every pointer event first, wherever the pointer is, including the release.
    pub captured: bool,
}

impl GuiInput {
    /// Whether the pointer is over `rect` (usually the widget's `area.content_rect`) and nothing blocks it.
    pub fn pointer_over(&self, rect: PhysicalRect) -> bool {
        !self.blocked && rect.contains(self.pointer)
    }
}

/// What a widget did with an input event, returned from [`Widget::input`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputAction {
    /// The widget didn't consume the event. Routing continues normally.
    Pass,
    /// The widget consumed the event. Widgets later in the routing still see it, with [`GuiInput::blocked`] set, so
    /// they can clear their hover state. The event isn't returned to the host.
    ///
    /// Consuming a press of the primary button captures the pointer until the button is released.
    Block,
}

/// The pointer's shape, chosen by the widget under the pointer (see [`Widget::cursor`]) and applied by the host.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CursorIcon {
    /// The platform's usual arrow. Buttons use this too: on the desktop, the pointing hand is for links.
    #[default]
    Default,
    /// A pointing hand, for links.
    Pointer,
    /// A text beam, over text that can be selected or edited.
    Text,
    /// The action isn't allowed here.
    NotAllowed,
    /// Something can be moved in any direction.
    Move,
    /// Something can be resized horizontally, such as a column or a vertical splitter.
    ResizeHorizontal,
    /// Something can be resized vertically, such as a row or a horizontal splitter.
    ResizeVertical,
    /// Something can be resized diagonally, from the top left or bottom right corner.
    ResizeDiagonal,
    /// Something can be resized diagonally, from the top right or bottom left corner.
    ResizeAntiDiagonal,
}

/// A press of a mouse button, remembered to count clicks.
#[derive(Clone, Copy)]
pub(crate) struct Press {
    button: PointerButton,
    time: Instant,
    position: PhysicalPoint,
    clicks: u32,
}

impl Press {
    /// How far, in pixels on each axis, the pointer may move between the presses of a double click.
    const DISTANCE: i32 = 4;
}

/// The state of routing one event through the tree.
struct Dispatch<'a> {
    nodes: &'a mut SlotMap<NodeId, Node>,
    children: &'a SecondaryMap<NodeId, Vec<NodeId>>,
    input: GuiInput,
    executor: EventExecutor,
    /// The captured node, which has already seen the event.
    skip: Option<NodeId>,
    /// The topmost node that consumed the event: the first to return `Block` while the event wasn't blocked.
    hit: Option<NodeId>,
    /// The cursor chosen by the hit node.
    cursor: Option<CursorIcon>,
}

impl Dispatch<'_> {
    /// Routes the event to `id`'s subtree: children first, later children before earlier ones, then `id` itself.
    fn tree(&mut self, id: NodeId, region: ScrollRegion) {
        let Some(node) = self.nodes.get(id) else {
            return;
        };
        if node.area.hidden {
            return;
        }
        if let Some(node_children) = self.children.get(id) {
            let child_region = Gui::child_region(node, region);
            for child in node_children.iter().rev() {
                self.tree(*child, child_region);
            }
        }
        if self.skip != Some(id) {
            self.node(id, region);
        }
    }
    /// Routes the event to `id` alone.
    fn node(&mut self, id: NodeId, region: ScrollRegion) {
        let Some(node) = self.nodes.get_mut(id) else {
            return;
        };
        // The node sees the pointer in its own layout coordinates. Outside the clip, the pointer isn't over anything,
        // which widgets already handle for blocked events.
        let pointer = self.input.pointer;
        let blocked = self.input.blocked;
        self.input.pointer = pointer - region.offset;
        self.input.blocked |= !region.contains(pointer);
        let action = if let Some(widget) = node.widget.as_mut() {
            self.executor.current = Some(CurrentWidget {
                node: id,
                type_id: widget.as_any().type_id(),
                type_name: widget.type_name(),
            });
            widget.input(&self.input, &mut self.executor, &node.area)
        } else if self.input.pointer_over(node.area.background_rect)
            && node.style.background_color.is_some()
            && self.input.event.is_pointer()
        {
            InputAction::Block
        } else {
            InputAction::Pass
        };
        let hit = action == InputAction::Block && !self.input.blocked && self.hit.is_none();
        if hit || self.input.captured {
            self.hit = Some(id);
            let cursor = node
                .widget
                .as_ref()
                .map(|widget| widget.cursor(self.input.pointer, &node.area));
            self.cursor = Some(cursor.unwrap_or_default());
        }
        self.input.pointer = pointer;
        self.input.blocked = blocked || action == InputAction::Block;
    }
    /// Offers a wheel event to the hit node and then its ancestors, until one scrolls. Returns whether one did.
    fn wheel(&mut self, parents: &SecondaryMap<NodeId, NodeId>, delta: WheelDelta) -> bool {
        let mut next = self.hit;
        while let Some(id) = next {
            if let Some(node) = self.nodes.get_mut(id)
                && let Some(widget) = node.widget.as_mut()
            {
                self.executor.current = Some(CurrentWidget {
                    node: id,
                    type_id: widget.as_any().type_id(),
                    type_name: widget.type_name(),
                });
                if widget.wheel(delta, &mut self.executor, &node.area) {
                    return true;
                }
            }
            next = parents.get(id).copied();
        }
        false
    }
}

impl Gui {
    /// Turns a host event into what widgets see, and updates the persistent input state it changes.
    fn input_kind<K: KeyboardEvent, M: MouseButtonEvent>(&mut self, event: &InputEvent<K, M>) -> InputKind {
        match event {
            InputEvent::Keyboard(keyboard) => InputKind::Key(keyboard.shortcut()),
            InputEvent::MouseMotion(point) => {
                self.pointer = *point;
                self.pointer_inside = true;
                InputKind::PointerMove
            }
            InputEvent::MouseOut => {
                self.pointer_inside = false;
                InputKind::PointerLeave
            }
            InputEvent::MouseButton(mouse) if mouse.is_pressed() => {
                let button = mouse.button();
                let now = Instant::now();
                let clicks = match self.last_press {
                    Some(last)
                        if last.button == button
                            && now.duration_since(last.time) <= self.double_click_time
                            && (last.position.x - self.pointer.x).abs() <= Press::DISTANCE
                            && (last.position.y - self.pointer.y).abs() <= Press::DISTANCE =>
                    {
                        last.clicks + 1
                    }
                    _ => 1,
                };
                self.last_press = Some(Press {
                    button,
                    time: now,
                    position: self.pointer,
                    clicks,
                });
                InputKind::PointerDown { button, clicks }
            }
            InputEvent::MouseButton(mouse) => InputKind::PointerUp { button: mouse.button() },
            InputEvent::MouseWheel(delta) => InputKind::Wheel(*delta),
        }
    }

    /// The longest time between the presses of a double click. The default is 500 milliseconds.
    pub fn set_double_click_time(&mut self, time: Duration) {
        self.double_click_time = time;
    }
    /// The cursor the host should show: chosen by the widget that captured the pointer, or else by the topmost widget
    /// under it (see [`Widget::cursor`]). Hosts check it after [`handle_input`](Self::handle_input) and apply it when
    /// it changes.
    pub fn cursor(&self) -> CursorIcon {
        self.cursor
    }

    /// Routes one input event to the widgets, and returns the events they raised and, if no widget consumed it, the
    /// input event itself.
    ///
    /// Routing is depth-first, children before their parent and later children before earlier ones, so the topmost
    /// widget sees the event first. Popups are routed to first, the most recent first, then the root. Every visible
    /// widget sees every event (see [`Widget::input`]), so widgets can clear their hover state, but only the widgets
    /// before the first one that consumes it see it unblocked:
    ///
    /// - A widget that consumes a press of the primary button **captures** the pointer until the button is released. It
    ///   sees each pointer event first, with [`GuiInput::captured`] set, and everyone else sees it blocked. Key events
    ///   are routed normally.
    /// - While a **modal** popup is open, it sees every event first, and everything below it sees the event blocked.
    /// - A **wheel** event is offered, through [`Widget::wheel`], to the topmost widget under the pointer and then to
    ///   its ancestors, until one scrolls.
    ///
    /// Scroll areas move and clip the pointer for the widgets inside them, as they do when drawing. A container
    /// without a widget but with a background consumes pointer events over it, so clicks don't fall through panels.
    ///
    /// The returned [`EventExecutor`] must be run with [`EventExecutor::execute`]. An unconsumed event can be used by
    /// the host, for example a game reacting to clicks that missed the GUI. Events are always consumed while a modal
    /// popup is open, and pointer events while the pointer is captured.
    pub fn handle_input<K: KeyboardEvent, M: MouseButtonEvent>(
        &mut self,
        event: InputEvent<K, M>,
    ) -> (EventExecutor, Option<InputEvent<K, M>>) {
        let kind = self.input_kind(&event);
        let base_region = self.base_region();
        let captured = self.captured.filter(|_| kind.is_pointer());
        let captured_region = captured.map(|id| self.region_of(id));
        let mut dispatch = Dispatch {
            nodes: &mut self.nodes,
            children: &self.children,
            input: GuiInput {
                event: kind,
                pointer: self.pointer,
                blocked: false,
                captured: false,
            },
            executor: EventExecutor::new(),
            skip: captured,
            hit: None,
            cursor: None,
        };
        if let (Some(id), Some(region)) = (captured, captured_region) {
            dispatch.input.captured = true;
            dispatch.node(id, region);
            dispatch.input.captured = false;
            dispatch.input.blocked = true;
        }
        let modal = self.popups.iter().rposition(|popup| popup.modal);
        for (index, popup) in self.popups.iter().enumerate().rev() {
            dispatch.tree(popup.node, base_region);
            if Some(index) == modal {
                dispatch.input.blocked = true;
            }
        }
        dispatch.tree(self.root, base_region);
        let mut handled = dispatch.input.blocked;
        if let InputKind::Wheel(delta) = kind
            && captured.is_none()
        {
            // The wheel scrolls something under the pointer, so it is consumed even if nothing scrolls.
            dispatch.wheel(&self.parents, delta);
        }
        let Dispatch {
            mut executor,
            hit,
            cursor,
            ..
        } = dispatch;

        if kind.is_pointer() {
            self.cursor = cursor.unwrap_or_default();
        }
        if captured.is_some() && kind.is_primary_up() {
            self.captured = None;
        } else if captured.is_none() && kind.is_primary_down() {
            // The hit node consumed the press. A container without a widget doesn't capture.
            self.captured = hit.filter(|id| self.nodes[*id].widget.is_some());
        }
        if modal.is_some() {
            handled = true;
        }
        executor.current = None;
        executor.apply_requests(self);
        let unhandled_event = if handled { None } else { Some(event) };
        (executor, unhandled_event)
    }
}
