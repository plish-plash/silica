//! A small retained-mode GUI that enforces good UI practice: widgets, layout, input routing, deferred events,
//! theming and rendering.
//!
//! `silica-gui` doesn't depend on a windowing library. The host converts its input events into [`InputEvent`]s,
//! runs the events that widgets queue, and calls [`Gui::render`] inside a wgpu render pass. `silica-window` is a
//! ready-made host for desktop apps, and a game engine can be a host too. This crate re-exports `silica-color` and
//! `silica-layout`, so `use silica_gui::*` is all an app usually needs. See DESIGN.md in the repository for the
//! principles behind the API.
//!
//! # Concepts
//!
//! - **The tree.** A [`Gui`] owns a tree of nodes. Each node has a layout [`Style`], a computed [`Area`] and optionally
//!   a [`Widget`]. A node without a widget is a plain container. Nodes are identified by [`NodeId`], and nodes with a
//!   widget also by a typed [`WidgetId<T>`]. Apps never hold references to widgets; they change them through methods on
//!   `WidgetId<T>` that take `&mut Gui`.
//! - **Builders.** Trees are built bottom-up with builders ([`NodeBuilder`], [`ButtonBuilder`], [`LabelBuilder`], ...).
//!   A builder's `build` creates the node and returns its id, so it can be passed to a parent's `child`.
//! - **Layout** is constraint-based, with no absolute positioning: see `silica_layout` for [`Style`] and [`Layout`].
//!   The whole tree is laid out again before rendering whenever something changed.
//! - **Input.** [`Gui::handle_input`] routes an event to the widgets, topmost first. Each returns an [`InputAction`].
//!   Events no widget consumed are given back to the host.
//! - **Deferred events.** Widgets never call app code while input is being routed. They queue [`EventFn`]s on an
//!   [`EventExecutor`], and the host runs them afterwards with [`EventExecutor::execute`]. Handlers get an
//!   [`EventContext`] with mutable access to the [`Gui`] and to app state.
//! - **Theming.** Widgets don't choose colors or images; the [`Theme`] draws them, and colors are semantic
//!   ([`Color::Foreground`], ...). [`theme::StandardTheme`] (from `silica-theme`) loads a theme from any asset source,
//!   without a GPU device.
//!
//! # Example
//!
//! A function that builds a small UI. With `silica-window`, pass it to `run_gui_app`.
//!
//! ```no_run
//! use silica_gui::*;
//!
//! fn build_gui(gui: &mut Gui) -> NodeId {
//!     let status = Label::create(gui, "Not saved yet");
//!     let save = ButtonBuilder::new()
//!         .button_style(ButtonStyle::Confirm)
//!         .label(gui, "Save")
//!         .build(gui, move |mut context| {
//!             // Runs after input dispatch, with mutable access to the whole GUI.
//!             status.set_text(context.gui(), "Saved");
//!         });
//!     NodeBuilder::new()
//!         .modify_style(|style| {
//!             style.direction = Direction::Column;
//!             style.padding = SideOffsets::new_all_same(16);
//!             style.gap = 8;
//!         })
//!         .child(status)
//!         .child(save)
//!         .build(gui)
//! }
//! ```

#![warn(missing_docs)]

/// Drawing: the renderer passed to [`Widget::draw`], and the GPU resources it uses.
pub mod render;
mod shortcut;
#[cfg(test)]
mod tests;
/// Themes, which own the appearance of every widget.
pub mod theme;
mod widget;

use std::{
    any::{Any, TypeId},
    marker::PhantomData,
    rc::Rc,
};

/// The text library used by [`Label`], re-exported for font and text attributes.
pub use glyphon;
pub use silica_color::*;
pub use silica_layout::*;
/// Theme data, re-exported for [`StandardTheme`](theme::StandardTheme) and the theme's value types.
pub use silica_theme;
pub use silica_theme::FontSystem;
use silica_wgpu::{Context, ImmediateBatcher, Texture, draw::draw_border, wgpu};
use slotmap::{SecondaryMap, SlotMap, new_key_type};

use crate::render::{GuiRenderer, ScrollRegion};
pub use crate::{shortcut::*, theme::Theme, widget::*};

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
    /// Whether this is the primary (usually left) button. Silica ignores the others.
    fn is_primary_button(&self) -> bool;
    /// Whether the button went down (`true`) or up (`false`).
    fn is_pressed(&self) -> bool;
}

/// An input event passed to [`Gui::handle_input`], generic over the host's keyboard and mouse button events.
pub enum InputEvent<Keyboard, MouseButton> {
    /// A key was pressed or released.
    Keyboard(Keyboard),
    /// The pointer moved to this position, in the same coordinates as [`Gui::set_area`].
    MouseMotion(Point),
    /// The pointer left the window. Until the next `MouseMotion`, it is over no widget.
    MouseOut,
    /// A mouse button was pressed or released.
    MouseButton(MouseButton),
    /// The wheel was scrolled. Not handled by any widget yet (ROADMAP Phase 4.2).
    MouseWheel(f32),
}

/// The input state that [`Widget::input`] sees: persistent pointer state plus flags describing the current event.
///
/// The flags (`blocked`, `grabbed`, `clicked`, `double_clicked`, `shortcut`) are reset after each event. DESIGN.md
/// plans a better representation that separates the two (ROADMAP Phase 4.2).
#[derive(Default)]
pub struct GuiInput {
    /// A widget earlier in the routing already consumed this event. Don't react to it, but do clear hover state.
    pub blocked: bool,
    /// This event is being delivered only to the node that grabbed input (see [`InputAction::Grab`]).
    pub grabbed: bool,
    /// The last known pointer position, in the layout coordinates of the widget receiving the event: the offsets of
    /// the scroll areas it is inside are already removed, so compare it with the widget's [`Area`] directly. If the
    /// pointer is outside those scroll areas' clip regions, the event is marked [`blocked`](Self::blocked) for the
    /// widget.
    pub pointer: Point,
    /// Whether the primary button is held down.
    pub button_pressed: bool,
    /// The primary button went down during this event.
    pub clicked: bool,
    /// Reserved for double-click detection. Never set yet (ROADMAP Phase 4.2).
    pub double_clicked: bool,
    /// The shortcut produced by this event, if it was a key press.
    pub shortcut: Option<Shortcut>,
}

impl GuiInput {
    fn process<K: KeyboardEvent, M: MouseButtonEvent>(&mut self, event: &InputEvent<K, M>) {
        match event {
            InputEvent::Keyboard(keyboard_event) => self.shortcut = keyboard_event.shortcut(),
            InputEvent::MouseMotion(point) => self.pointer = *point,
            InputEvent::MouseButton(mouse_button_event) => {
                if mouse_button_event.is_primary_button() {
                    if !self.button_pressed && mouse_button_event.is_pressed() {
                        self.clicked = true;
                    }
                    self.button_pressed = mouse_button_event.is_pressed();
                }
            }
            InputEvent::MouseOut | InputEvent::MouseWheel(_) => {}
        }
    }
    fn reset(&mut self) {
        self.blocked = false;
        self.grabbed = false;
        self.clicked = false;
        self.double_clicked = false;
        self.shortcut = None;
    }
}

/// What a widget did with an input event, returned from [`Widget::input`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum InputAction {
    /// The widget didn't consume the event. Routing continues normally.
    Pass,
    /// The widget consumed the event. Widgets later in the routing still see it, with [`GuiInput::blocked`] set, so
    /// they can clear their hover state. The event isn't returned to the host.
    Block,
    /// Like `Block`, and the **next** event is routed only to this node and its children, with [`GuiInput::grabbed`]
    /// set. A grab lasts for one event; return `Grab` again to keep it. Sliders grab while dragged, and popup menus
    /// grab until clicked.
    Grab,
}

/// What an event handler receives: access to the GUI, to the app state, to the widget that raised the event, and to
/// the queue for raising more events.
///
/// `W` is the type of the widget that raised the event, such as [`Button`] or [`Slider`], and [`widget`](Self::widget)
/// returns a handle to it. Events that no widget raised have `W = ()`, and no `widget` method.
pub struct EventContext<'a, W = ()> {
    gui: &'a mut Gui,
    app: &'a mut dyn Any,
    app_type: &'static str,
    executor: &'a mut EventExecutor,
    source: NodeId,
    widget: PhantomData<W>,
}

impl<W> EventContext<'_, W> {
    /// The GUI.
    pub fn gui(&mut self) -> &mut Gui {
        self.gui
    }
    /// The application state passed to [`EventExecutor::execute`].
    ///
    /// # Panics
    ///
    /// Panics if the host passed app state of another type, with a message naming both types.
    pub fn app<A: 'static>(&mut self) -> &mut A {
        let type_name = self.app_type;
        self.app.downcast_mut().unwrap_or_else(|| {
            panic!(
                "an event handler asked for app state of type `{}`, but the host passed `{type_name}`",
                std::any::type_name::<A>()
            )
        })
    }
    /// The event queue, for raising further events. They run before [`EventExecutor::execute`] returns.
    pub fn executor(&mut self) -> &mut EventExecutor {
        self.executor
    }
}
impl<W: Widget> EventContext<'_, W> {
    /// The widget that raised this event. It may have been deleted by an earlier handler, in which case its
    /// `WidgetId` methods do nothing.
    pub fn widget(&self) -> WidgetId<W> {
        WidgetId(self.source, PhantomData)
    }
}

/// The app state passed to [`EventExecutor::execute`], with its type's name for error messages.
struct AppState<'a> {
    value: &'a mut dyn Any,
    type_name: &'static str,
}

/// An event handler that takes a parameter of type `P`, raised by a widget of type `W`.
///
/// Widgets take handlers as closures and wrap them in an `EventFn`; apps rarely build one directly. A widget that
/// raises an event binds the handler to its parameter when it queues it with [`EventExecutor::queue`], so the handler
/// always gets a `P`. Use `P = ()` for an event without a parameter, and `W = ()` for one that no widget raises.
///
/// Cloning is cheap: the handler is shared between the widget and the queue.
///
/// When the closure doesn't say what raised it, name the types: `EventFn::<()>::new(|context, ()| ...)` for an event
/// that no widget raises.
pub struct EventFn<P, W = ()>(Rc<Handler<P, W>>);

type Handler<P, W> = dyn Fn(EventContext<W>, P);

impl<P, W> EventFn<P, W> {
    /// A handler that runs `f`.
    pub fn new<F>(f: F) -> Self
    where
        F: Fn(EventContext<W>, P) + 'static,
    {
        EventFn(Rc::new(f))
    }
}
impl<P, W> Clone for EventFn<P, W> {
    fn clone(&self) -> Self {
        EventFn(self.0.clone())
    }
}

/// A queued event: a handler bound to its parameter and source.
type QueuedEvent = Box<dyn FnOnce(&mut Gui, &mut AppState, &mut EventExecutor)>;

/// The widget currently handling input or raising events, which events queued with [`EventExecutor::queue`] come
/// from.
#[derive(Clone, Copy)]
struct CurrentWidget {
    node: NodeId,
    type_id: TypeId,
    type_name: &'static str,
}

/// The queue of events raised while routing one input event.
///
/// [`Gui::handle_input`] returns one. The host runs it with [`execute`](Self::execute) once dispatch is finished, so
/// handlers never run while the tree is being traversed.
#[must_use]
#[derive(Default)]
pub struct EventExecutor {
    current: Option<CurrentWidget>,
    events: Vec<QueuedEvent>,
    redraw: bool,
    layout: bool,
}

impl EventExecutor {
    /// Creates an empty queue.
    pub fn new() -> Self {
        EventExecutor::default()
    }
    /// Queues `event` with `param`.
    ///
    /// For an event raised by a widget (`W` is a widget type), the source is the widget currently handling input, or
    /// the widget that raised the event whose handler is running.
    ///
    /// # Panics
    ///
    /// Panics if `W` is a widget type that isn't the type of the current widget, or if there is no current widget: a
    /// widget may only raise its own events. Use [`queue_from`](Self::queue_from) to raise an event for another widget.
    pub fn queue<P: 'static, W: 'static>(&mut self, event: &EventFn<P, W>, param: P) {
        let source = if TypeId::of::<W>() == TypeId::of::<()>() {
            NodeId::default()
        } else {
            match self.current {
                Some(current) if current.type_id == TypeId::of::<W>() => current.node,
                Some(current) => panic!(
                    "a `{}` queued an event raised by a `{}`; use `queue_from` to raise another widget's events",
                    current.type_name,
                    std::any::type_name::<W>()
                ),
                None => panic!(
                    "an event raised by a `{}` was queued outside its input handling; use `queue_from`",
                    std::any::type_name::<W>()
                ),
            }
        };
        self.push(source, event, param);
    }
    /// Queues `event` with `param`, raised by `widget`.
    pub fn queue_from<P: 'static, W: Widget>(&mut self, widget: WidgetId<W>, event: &EventFn<P, W>, param: P) {
        self.push(widget.into(), event, param);
    }
    fn push<P: 'static, W: 'static>(&mut self, source: NodeId, event: &EventFn<P, W>, param: P) {
        let handler = event.0.clone();
        let current = (source != NodeId::default()).then(|| CurrentWidget {
            node: source,
            type_id: TypeId::of::<W>(),
            type_name: std::any::type_name::<W>(),
        });
        self.events.push(Box::new(move |gui, app, executor| {
            executor.current = current;
            let context = EventContext {
                gui,
                app: &mut *app.value,
                app_type: app.type_name,
                executor,
                source,
                widget: PhantomData,
            };
            handler(context, param);
        }));
    }
    /// Runs every queued handler in order, passing each the `gui` and the app state `app`, which handlers reach with
    /// [`EventContext::app`]. Pass `&mut ()` if the app keeps no state there. Handlers may queue more events, which
    /// also run before this returns.
    ///
    /// Afterwards, ask [`Gui::needs_redraw`] whether a frame is needed.
    pub fn execute<A: 'static>(mut self, gui: &mut Gui, app: &mut A) {
        let mut app = AppState {
            value: app,
            type_name: std::any::type_name::<A>(),
        };
        while !self.events.is_empty() {
            for event in std::mem::take(&mut self.events) {
                event(gui, &mut app, &mut self);
                self.apply_requests(gui);
            }
        }
    }
    /// Asks for a new frame, because the current widget's appearance changed. Widgets call this from
    /// [`Widget::input`]. (Handlers can call [`Gui::request_redraw`] instead.)
    pub fn request_redraw(&mut self) {
        self.redraw = true;
    }
    /// Asks for layout, because the current widget's measured size may have changed. Widgets call this from
    /// [`Widget::input`]. Layout implies a redraw. (Handlers can call [`Gui::request_layout`] instead.)
    pub fn request_layout(&mut self) {
        self.layout = true;
    }
    /// Passes the requests made so far on to `gui`, which keeps them until it is laid out or rendered.
    fn apply_requests(&mut self, gui: &mut Gui) {
        if std::mem::take(&mut self.layout) {
            gui.needs_layout = true;
        }
        if std::mem::take(&mut self.redraw) {
            gui.needs_redraw = true;
        }
    }
}

/// Conversion to [`Any`], so that [`Gui`] can downcast widgets to their concrete type.
///
/// Implemented automatically for every [`Widget`]; you never need to implement it.
pub trait Upcast {
    /// `self` as `&dyn Any`.
    fn as_any(&self) -> &dyn Any;
    /// `self` as `&mut dyn Any`.
    fn as_any_mut(&mut self) -> &mut dyn Any;
    /// The name of the concrete type, for error messages.
    fn type_name(&self) -> &'static str;
}

/// The behavior of a node: its intrinsic size, its response to input and how it draws.
///
/// Only [`draw`](Self::draw) is required. A widget is usually created by a builder or a `create` function that returns
/// a [`WidgetId`], and changed through methods on that `WidgetId` that take `&mut Gui`. Widgets should draw through the
/// theme rather than with literal colors (see DESIGN.md, Custom widgets).
#[allow(unused)]
pub trait Widget: Upcast + 'static {
    /// Returns the size of the widget's content, given the space available for the node's content box. The node is at
    /// least this size, and at least as large as its children.
    ///
    /// - It is called once per layout pass, and must return the same result for the same input.
    /// - An axis may be [`Limit::Unbounded`], and the widget must still return a finite size for it.
    /// - The final area may be larger or smaller than the size returned here.
    ///
    /// The default returns zero, so the node's size comes from its style and children.
    fn measure(&mut self, available_space: SizeLimit) -> Size {
        Size::zero()
    }
    /// Called once per layout pass with the node's final area, unless the node is hidden. Cache anything that depends
    /// on the final size here.
    fn layout(&mut self, area: &Area) {}
    /// Handles an input event.
    ///
    /// Called for every event routed through the tree, on every visible node, including events another widget has
    /// already consumed ([`GuiInput::blocked`]), so the widget can clear its hover state. Hit-test against `area`
    /// (usually `area.content_rect`). To run app code, queue an event on `executor`. When the widget's appearance
    /// changes, call [`EventExecutor::request_redraw`], and when its measured size may change,
    /// [`EventExecutor::request_layout`].
    ///
    /// The default passes every event.
    fn input(&mut self, input: &GuiInput, executor: &mut EventExecutor, area: &Area) -> InputAction {
        InputAction::Pass
    }
    /// Draws the widget within `area`. Called every frame for visible nodes, after the node's background and border and
    /// before its children.
    fn draw(&mut self, renderer: &mut GuiRenderer, area: &Area);
    /// For a widget that scrolls its children, the offset to move them by. The children are then clipped to
    /// `area.content_rect`, both when drawing and for pointer input. Offsets and clips of nested scroll areas combine.
    ///
    /// The default returns `None`: the children are neither moved nor clipped.
    fn scroll_offset(&self, area: &Area) -> Option<Vector> {
        None
    }
}

impl<T: Widget> Upcast for T {
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
    fn type_name(&self) -> &'static str {
        std::any::type_name::<T>()
    }
}
impl LayoutWidget for Box<dyn Widget> {
    fn measure(&mut self, available_space: SizeLimit) -> Size {
        Widget::measure(self.as_mut(), available_space)
    }
    fn layout(&mut self, area: &Area) {
        Widget::layout(self.as_mut(), area)
    }
}

new_key_type! {
    /// Identifies a node in a [`Gui`]'s tree.
    ///
    /// Ids are versioned, so an id for a deleted node is never reused for a new one.
    pub struct NodeId;
}

/// Identifies a node whose widget is a `T`.
///
/// Only [`Gui`] creates these, so the type is always correct. Widgets add their own methods to their `WidgetId`, such
/// as `WidgetId<Label>::set_text`, and those methods do nothing if the node has been deleted. A `WidgetId` converts
/// into a [`NodeId`] wherever one is expected.
pub struct WidgetId<T>(NodeId, PhantomData<T>);

impl<T> Clone for WidgetId<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for WidgetId<T> {}
impl<T> PartialEq for WidgetId<T> {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}
impl<T> Eq for WidgetId<T> {}
impl<T> std::hash::Hash for WidgetId<T> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}
impl<T> std::fmt::Debug for WidgetId<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "WidgetId<{}>({:?})", std::any::type_name::<T>(), self.0)
    }
}
impl<T> From<WidgetId<T>> for NodeId {
    fn from(value: WidgetId<T>) -> Self {
        value.0
    }
}

/// A node in a [`Gui`]'s tree, holding a boxed [`Widget`].
pub type Node = silica_layout::Node<NodeId, Box<dyn Widget>>;

/// A node shown above the tree, and the point it was shown at.
struct Popup {
    node: NodeId,
    point: Point,
}

/// The widget tree, plus the state needed to lay it out, route input to it and draw it.
///
/// # Building the tree
///
/// Create nodes with builders or with [`create_node`](Self::create_node) and [`create_widget`](Self::create_widget).
/// New nodes are detached: they belong to no parent until [`add_child`](Self::add_child) (or a builder's `child` or
/// `parent`) attaches them. Make the top node the root with [`set_root`](Self::set_root).
///
/// A node removed with [`remove_child`](Self::remove_child) is detached, not destroyed, and may be attached again later
/// (to swap the content of a tab, for example). [`delete`](Self::delete) destroys a node and its whole subtree.
///
/// # Each frame
///
/// 1. Pass input to [`handle_input`](Self::handle_input), then run the returned [`EventExecutor`].
/// 2. If [`needs_redraw`](Self::needs_redraw) is true, call [`render`](Self::render) inside a render pass. It lays out
///    the tree first if anything changed.
///
/// # Invalidation
///
/// `Gui` keeps track of whether a frame is needed, so the host never has to guess. Changes made through `Gui` (and so
/// through `WidgetId` methods, which take `&mut Gui`) request a redraw or a layout themselves:
///
/// - getting a widget mutably with [`get_widget_mut`](Self::get_widget_mut) requests a redraw;
/// - changing the tree or a style, and widget methods that can change a size, such as `WidgetId<Label>::set_text`,
///   request layout, which implies a redraw.
///
/// During input, widgets request them through the [`EventExecutor`]. The host can ask
/// [`needs_redraw`](Self::needs_redraw) at any time: after input, after running events, or after app code changed the
/// GUI in response to a timer or an async result.
pub struct Gui {
    theme: Rc<dyn Theme>,
    nodes: SlotMap<NodeId, Node>,
    parents: SecondaryMap<NodeId, NodeId>,
    children: SecondaryMap<NodeId, Vec<NodeId>>,
    root: NodeId,
    popups: Vec<Popup>,
    input: GuiInput,
    grabbed_node: Option<NodeId>,
    /// Whether the pointer is in the window: it has moved, and hasn't left since.
    pointer_inside: bool,
    layout_area: Rect,
    needs_layout: bool,
    needs_redraw: bool,
    batcher: Option<ImmediateBatcher<render::Quad>>,
    theme_texture: Option<Texture>,
    exit_requested: bool,
}

impl Gui {
    /// Creates a GUI with an empty root node, drawn with `theme`.
    ///
    /// This needs no GPU device: the theme's atlas is uploaded the first time the GUI [renders](Self::render). So a
    /// `Gui` can be built, laid out and sent input in tests.
    pub fn new(theme: Rc<dyn Theme>) -> Self {
        let mut nodes = SlotMap::with_key();
        let root = nodes.insert(Node::default());
        Gui {
            theme,
            nodes,
            parents: SecondaryMap::new(),
            children: SecondaryMap::new(),
            root,
            popups: Vec::new(),
            input: GuiInput::default(),
            grabbed_node: None,
            pointer_inside: false,
            layout_area: Rect::zero(),
            needs_layout: false,
            needs_redraw: true,
            batcher: None,
            theme_texture: None,
            exit_requested: false,
        }
    }

    /// The theme's font system, for creating labels.
    pub fn font_system(&self) -> &FontSystem {
        self.theme.font_system()
    }
    /// The theme's background color. Hosts clear the frame to this color before rendering.
    pub fn background_color(&self) -> Rgba {
        self.theme.color(Color::Background)
    }
    /// The root node, which is laid out to fill the area set by [`set_area`](Self::set_area).
    pub fn root(&self) -> NodeId {
        self.root
    }
    /// Makes `root` the root node. The previous root is not deleted.
    pub fn set_root(&mut self, root: impl Into<NodeId>) {
        self.root = root.into();
        self.needs_layout = true;
        self.forget_hidden_nodes();
    }
    /// Deletes every node and creates a new, empty root. Every existing id becomes stale, and every popup is removed.
    pub fn clear(&mut self) {
        self.nodes.clear();
        self.parents.clear();
        self.children.clear();
        self.popups.clear();
        self.grabbed_node = None;
        self.root = self.nodes.insert(Node::default());
        self.needs_layout = true;
    }
    /// Whether `id` is shown: it exists and is the root, a popup, or a descendant of one. (It may still be hidden by
    /// its style or for lack of space.)
    fn is_shown(&self, id: NodeId) -> bool {
        let mut node = id;
        loop {
            if !self.nodes.contains_key(node) {
                return false;
            }
            if node == self.root || self.popups.iter().any(|popup| popup.node == node) {
                return true;
            }
            match self.parents.get(node) {
                Some(parent) => node = *parent,
                None => return false,
            }
        }
    }
    /// Drops the references `Gui` keeps to nodes that were deleted or are no longer shown: popups and the input grab.
    fn forget_hidden_nodes(&mut self) {
        self.popups.retain(|popup| self.nodes.contains_key(popup.node));
        if self.grabbed_node.is_some_and(|node| !self.is_shown(node)) {
            self.grabbed_node = None;
        }
    }

    /// The widget of `id`, or `None` if the node has been deleted.
    pub fn get_widget<W: Widget>(&self, id: WidgetId<W>) -> Option<&W> {
        self.nodes
            .get(id.into())
            .and_then(|node| node.widget.as_ref())
            .map(|widget| widget.as_any().downcast_ref().expect("WidgetId has incorrect type"))
    }
    /// The widget of `id` mutably, or `None` if the node has been deleted.
    ///
    /// This requests a redraw, since the widget may be changed. If the change can affect the widget's measured size,
    /// also call [`request_layout`](Self::request_layout).
    pub fn get_widget_mut<W: Widget>(&mut self, id: WidgetId<W>) -> Option<&mut W> {
        let widget = self
            .nodes
            .get_mut(id.into())
            .and_then(|node| node.widget.as_mut())
            .map(|widget| widget.as_any_mut().downcast_mut().expect("WidgetId has incorrect type"));
        if widget.is_some() {
            self.needs_redraw = true;
        }
        widget
    }
    /// Creates a detached node holding `widget`.
    #[must_use]
    pub fn create_widget<W: Widget>(&mut self, style: Style, widget: W) -> WidgetId<W> {
        WidgetId(self.nodes.insert(Node::new(style, Some(Box::new(widget)))), PhantomData)
    }
    /// Creates a detached container node.
    #[must_use]
    pub fn create_node(&mut self, style: Style) -> NodeId {
        self.nodes.insert(Node::new(style, None))
    }
    /// Gives a new node its children. Builders use this.
    ///
    /// # Panics
    ///
    /// Panics if `node` already has children, or a child already has a parent.
    pub(crate) fn set_node_children(&mut self, node: impl Into<NodeId>, children: Vec<NodeId>) {
        if !children.is_empty() {
            let node = node.into();
            assert!(
                !self.children.contains_key(node),
                "{node:?} already has children; set_node_children is only for new nodes"
            );
            for child in children.iter() {
                if let Some(parent) = self.parents.get(*child) {
                    panic!("{child:?} already has a parent ({parent:?}); a builder's children must be detached");
                }
                self.parents.insert(*child, node);
            }
            self.children.insert(node, children);
            self.needs_layout = true;
        }
    }
    /// Destroys `node` and its whole subtree, detaching it from its parent first. A deleted popup stops being shown,
    /// and a deleted node loses its input grab.
    ///
    /// Ids for the deleted nodes become stale: accessors return `None` for them and `WidgetId` methods do nothing.
    pub fn delete(&mut self, node: impl Into<NodeId>) {
        let node = node.into();
        if let Some(parent) = self.parents.remove(node) {
            self.remove_child(parent, node);
        }
        self.delete_children(node);
        self.nodes.remove(node);
        self.forget_hidden_nodes();
    }
    /// Destroys every child of `parent`, and their subtrees.
    pub fn delete_children(&mut self, parent: impl Into<NodeId>) {
        if let Some(children) = self.children.remove(parent.into()) {
            for child in children {
                self.delete_children(child);
                self.parents.remove(child);
                self.nodes.remove(child);
            }
            self.needs_layout = true;
            self.forget_hidden_nodes();
        }
    }

    /// Appends `child` to `parent`'s children. If `child` already has a parent, it is moved.
    ///
    /// Does nothing if either node has been deleted.
    ///
    /// # Panics
    ///
    /// Panics if `child` is `parent` or one of its ancestors, since that would make a cycle.
    pub fn add_child(&mut self, parent: impl Into<NodeId>, child: impl Into<NodeId>) {
        let parent = parent.into();
        let child = child.into();
        if !self.nodes.contains_key(parent) || !self.nodes.contains_key(child) {
            return;
        }
        let mut ancestor = Some(parent);
        while let Some(node) = ancestor {
            assert!(
                node != child,
                "can't add {child:?} as a child of {parent:?}: it is that node or one of its ancestors"
            );
            ancestor = self.parents.get(node).copied();
        }
        if let Some(prev_parent) = self.parents.remove(child)
            && let Some(siblings) = self.children.get_mut(prev_parent)
        {
            siblings.retain(|c| *c != child);
        }
        self.parents.insert(child, parent);
        self.children.entry(parent).unwrap().or_default().push(child);
        self.needs_layout = true;
        self.forget_hidden_nodes();
    }
    /// Detaches `child` from `parent`. The child stays allocated and can be attached again. If the child or one of its
    /// descendants had grabbed input, the grab is released.
    pub fn remove_child(&mut self, parent: impl Into<NodeId>, child: impl Into<NodeId>) {
        if let Some(children) = self.children.get_mut(parent.into()) {
            let child = child.into();
            children.retain(|c| *c != child);
            self.parents.remove(child);
            self.needs_layout = true;
            self.forget_hidden_nodes();
        }
    }
    /// The parent of `child`, or `None` if it is detached or is the root.
    pub fn get_parent(&self, child: impl Into<NodeId>) -> Option<NodeId> {
        self.parents.get(child.into()).copied()
    }

    /// Shows `popup` above the rest of the GUI, at its measured size, with its top-left corner at `point` or as close
    /// to it as fits inside the area set by [`set_area`](Self::set_area).
    ///
    /// Popups are drawn after the root, in the order they were added, and receive input before it, the most recent
    /// first. They are laid out again whenever the tree is, so they stay inside the area when it changes. If
    /// `grab_input` is true, the next event is routed only to the popup (see [`InputAction::Grab`]); the popup keeps
    /// the grab by returning `Grab`.
    ///
    /// Does nothing if the node has been deleted.
    pub fn add_popup(&mut self, popup: impl Into<NodeId>, point: Point, grab_input: bool) {
        let node = popup.into();
        if !self.nodes.contains_key(node) {
            return;
        }
        self.popups.push(Popup { node, point });
        self.layout_popup(self.popups.len() - 1);
        if grab_input {
            self.grabbed_node = Some(node);
        }
        self.needs_redraw = true;
    }
    fn layout_popup(&mut self, index: usize) {
        let Popup { node, point } = self.popups[index];
        let bounds = self.layout_area;
        let size = measure(&mut self.nodes, &self.children, node, bounds.size.into()).min(bounds.size);
        let origin = Point::new(
            point.x.min(bounds.max_x() - size.width).max(bounds.min_x()),
            point.y.min(bounds.max_y() - size.height).max(bounds.min_y()),
        );
        silica_layout::layout(&mut self.nodes, &self.children, node, Rect::new(origin, size));
    }
    /// Stops showing `popup`, and releases its input grab. The node is not deleted.
    pub fn remove_popup(&mut self, popup: impl Into<NodeId>) {
        let popup = popup.into();
        let count = self.popups.len();
        self.popups.retain(|p| p.node != popup);
        if self.popups.len() != count {
            self.needs_redraw = true;
        }
        if self.grabbed_node == Some(popup) {
            self.grabbed_node = None;
        }
    }

    /// The style of `node`, or `None` if it has been deleted.
    pub fn get_style(&self, node: impl Into<NodeId>) -> Option<&Style> {
        self.nodes.get(node.into()).map(|node| &node.style)
    }
    /// Replaces the style of `node`, and requests layout. Does nothing if the node has been deleted.
    pub fn set_style(&mut self, node: impl Into<NodeId>, style: Style) {
        self.modify_style(node, |s| *s = style);
    }
    /// Changes the style of `node` in place, and requests layout. Does nothing if the node has been deleted.
    pub fn modify_style<F>(&mut self, node: impl Into<NodeId>, f: F)
    where
        F: FnOnce(&mut Style),
    {
        if let Some(node) = self.nodes.get_mut(node.into()) {
            f(&mut node.style);
            self.needs_layout = true;
        }
    }
    /// The area computed for `node` by the last layout, or `None` if it has been deleted.
    pub fn get_area(&self, node: impl Into<NodeId>) -> Option<&Area> {
        self.nodes.get(node.into()).map(|node| &node.area)
    }

    /// Whether a frame is needed: something's appearance or layout changed since the last [`render`](Self::render).
    pub fn needs_redraw(&self) -> bool {
        self.needs_redraw || self.needs_layout
    }
    /// Asks for a new frame, for a change in appearance that `Gui` can't see, such as app data that a custom widget
    /// draws.
    pub fn request_redraw(&mut self) {
        self.needs_redraw = true;
    }
    /// Whether the tree needs layout: something that can change a measured size or a position changed since the last
    /// [`layout`](Self::layout).
    pub fn needs_layout(&self) -> bool {
        self.needs_layout
    }
    /// Asks for layout because the measured size of `node` may have changed. Widget methods that can change a size
    /// call this, so apps only need it after changing a widget directly (through
    /// [`get_widget_mut`](Self::get_widget_mut)).
    ///
    /// The whole tree is laid out again for now. Naming the node lets a later version lay out only what changed
    /// (ROADMAP Phase 6).
    pub fn request_layout(&mut self, node: impl Into<NodeId>) {
        let _ = node.into();
        self.needs_layout = true;
    }
    /// Whether [`request_exit`](Self::request_exit) has been called.
    pub fn exit_requested(&self) -> bool {
        self.exit_requested
    }
    /// Asks the host to close the application.
    pub fn request_exit(&mut self) {
        self.exit_requested = true;
    }

    /// Sets the rectangle the root is laid out in, usually the whole window in physical pixels.
    pub fn set_area(&mut self, area: Rect) {
        if self.layout_area != area {
            self.layout_area = area;
            self.needs_layout = true;
        }
    }
    /// Lays out the tree if it has changed. [`render`](Self::render) calls this, so hosts rarely need to.
    pub fn layout(&mut self) {
        if self.needs_layout {
            measure_and_layout(&mut self.nodes, &self.children, self.root, self.layout_area, false);
            for index in 0..self.popups.len() {
                self.layout_popup(index);
            }
            self.needs_layout = false;
            self.needs_redraw = true;
        }
    }

    fn render_node(
        id: NodeId,
        nodes: &mut SlotMap<NodeId, Node>,
        children: &SecondaryMap<NodeId, Vec<NodeId>>,
        renderer: &mut GuiRenderer,
    ) {
        let node = nodes.get_mut(id).unwrap();
        if node.area.hidden {
            return;
        }
        if let Some(background_color) = node.style.background_color {
            let color = renderer.theme().color(background_color);
            renderer.draw_theme_quad(render::Quad {
                rect: node.area.background_rect.to_box2d(),
                uv: GuiRenderer::UV_WHITE,
                color,
            });
        }
        if let Some(border_color) = node.style.border_color {
            let color = renderer.theme().color(border_color);
            draw_border(
                renderer,
                node.area.background_rect.to_box2d(),
                node.style.border,
                GuiRenderer::UV_WHITE,
                color,
            );
        }
        let scroll_count = renderer.scroll.len();
        if let Some(widget) = node.widget.as_mut() {
            widget.draw(renderer, &node.area);
        }
        if let Some(offset) = Self::children_offset(node) {
            renderer.push_scroll_area(node.area.content_rect, offset);
        }
        if let Some(node_children) = children.get(id) {
            for child in node_children.iter() {
                Self::render_node(*child, nodes, children, renderer);
            }
        }
        while renderer.scroll.len() > scroll_count {
            renderer.pop_scroll_area();
        }
    }
    /// Lays out the tree if needed, then draws the root and the popups into `pass`.
    ///
    /// `resources` must be kept up to date with the surface size. The first call uploads the theme's atlas to a texture
    /// created with `resources`' [`TextureConfig`](silica_wgpu::TextureConfig), so always render a `Gui` with
    /// resources for the same device.
    pub fn render(&mut self, context: &Context, pass: &mut wgpu::RenderPass, resources: &mut render::GuiResources) {
        self.layout();
        let batcher = self.batcher.take().unwrap_or_else(|| ImmediateBatcher::new(context));
        let theme_texture = self
            .theme_texture
            .get_or_insert_with(|| resources.upload_image(context, self.theme.atlas()))
            .clone();
        let mut renderer = GuiRenderer {
            theme: self.theme.clone(),
            theme_texture,
            resources,
            batcher,
            context,
            pass,
            scroll: Vec::new(),
        };
        Self::render_node(self.root, &mut self.nodes, &self.children, &mut renderer);
        for popup in self.popups.iter() {
            Self::render_node(popup.node, &mut self.nodes, &self.children, &mut renderer);
        }
        renderer.finish();
        self.batcher = Some(renderer.batcher);
        self.needs_redraw = false;
    }

    /// If the children of `node` are clipped to its content box, the offset they are moved by: the scroll offset of a
    /// widget that scrolls them, or zero for children that [overflowed](Area::overflowed).
    fn children_offset(node: &Node) -> Option<Vector> {
        let scroll_offset = node.widget.as_ref().and_then(|widget| widget.scroll_offset(&node.area));
        scroll_offset.or(node.area.overflowed.then(Vector::zero))
    }
    /// The region the children of `node` are seen through.
    fn child_region(node: &Node, region: ScrollRegion) -> ScrollRegion {
        match Self::children_offset(node) {
            Some(offset) => region.enter(node.area.content_rect, offset),
            None => region,
        }
    }
    /// The region the root and popups are seen through. When the pointer is outside the window, it clips everything, so
    /// the pointer is over no widget.
    fn base_region(&self) -> ScrollRegion {
        ScrollRegion {
            clip: (!self.pointer_inside).then(Rect::zero),
            offset: Vector::zero(),
        }
    }
    /// The region `id` is seen through: the combination of the scroll areas among its ancestors.
    fn region_of(&self, id: NodeId) -> ScrollRegion {
        let mut ancestors = Vec::new();
        let mut node = id;
        while let Some(parent) = self.parents.get(node) {
            ancestors.push(*parent);
            node = *parent;
        }
        ancestors.iter().rev().fold(self.base_region(), |region, ancestor| {
            Self::child_region(&self.nodes[*ancestor], region)
        })
    }
    #[allow(clippy::too_many_arguments)]
    fn dispatch_input_event(
        id: NodeId,
        region: ScrollRegion,
        nodes: &mut SlotMap<NodeId, Node>,
        children: &SecondaryMap<NodeId, Vec<NodeId>>,
        input: &mut GuiInput,
        grabbed_node: &mut Option<NodeId>,
        executor: &mut EventExecutor,
    ) {
        let node = nodes.get(id).unwrap();
        if node.area.hidden {
            return;
        }
        if let Some(node_children) = children.get(id) {
            let child_region = Self::child_region(node, region);
            for child in node_children.iter().rev() {
                Self::dispatch_input_event(*child, child_region, nodes, children, input, grabbed_node, executor);
            }
        }
        // The node sees the pointer in its own layout coordinates. Outside the clip, the pointer isn't over anything,
        // which widgets already handle for blocked events.
        let pointer = input.pointer;
        let blocked = input.blocked;
        input.pointer = pointer - region.offset;
        input.blocked |= !region.contains(pointer);
        let node = nodes.get_mut(id).unwrap();
        let action = if let Some(widget) = node.widget.as_mut() {
            executor.current = Some(CurrentWidget {
                node: id,
                type_id: widget.as_any().type_id(),
                type_name: widget.type_name(),
            });
            widget.input(input, executor, &node.area)
        } else if !input.blocked
            && node.style.background_color.is_some()
            && node.area.background_rect.contains(input.pointer)
        {
            InputAction::Block
        } else {
            InputAction::Pass
        };
        input.pointer = pointer;
        input.blocked = blocked;
        match action {
            InputAction::Pass => {}
            InputAction::Block => {
                input.blocked = true;
            }
            InputAction::Grab => {
                input.blocked = true;
                *grabbed_node = Some(id);
            }
        }
    }
    /// Routes one input event to the widgets, and returns the events they raised and, if no widget consumed it, the
    /// input event itself.
    ///
    /// Popups are routed to first, the most recent first, then the root. Routing is depth-first, children before their
    /// parent and later children before earlier ones, so the topmost widget sees the event first. Every visible widget
    /// sees every event (see [`Widget::input`]). Scroll areas move and clip the pointer for the widgets inside them, as
    /// they do when drawing. If a node grabbed input, only that node and its children see the event. A container
    /// without a widget but with a background consumes the event when the pointer is over it, so clicks don't fall
    /// through panels.
    ///
    /// The returned [`EventExecutor`] must be run with [`EventExecutor::execute`]. An unconsumed event can be used by
    /// the host, for example a game reacting to clicks that missed the GUI.
    pub fn handle_input<K: KeyboardEvent, M: MouseButtonEvent>(
        &mut self,
        event: InputEvent<K, M>,
    ) -> (EventExecutor, Option<InputEvent<K, M>>) {
        self.input.process(&event);
        match event {
            InputEvent::MouseMotion(_) => self.pointer_inside = true,
            InputEvent::MouseOut => self.pointer_inside = false,
            _ => {}
        }
        let base_region = self.base_region();
        let mut executor = EventExecutor::new();
        if let Some(id) = self.grabbed_node.take() {
            self.input.grabbed = true;
            let region = self.region_of(id);
            Self::dispatch_input_event(
                id,
                region,
                &mut self.nodes,
                &self.children,
                &mut self.input,
                &mut self.grabbed_node,
                &mut executor,
            );
        } else {
            for popup in self.popups.iter().rev() {
                Self::dispatch_input_event(
                    popup.node,
                    base_region,
                    &mut self.nodes,
                    &self.children,
                    &mut self.input,
                    &mut self.grabbed_node,
                    &mut executor,
                );
            }
            Self::dispatch_input_event(
                self.root,
                base_region,
                &mut self.nodes,
                &self.children,
                &mut self.input,
                &mut self.grabbed_node,
                &mut executor,
            );
        }
        executor.current = None;
        executor.apply_requests(self);
        let unhandled_event = if self.input.blocked { None } else { Some(event) };
        self.input.reset();
        (executor, unhandled_event)
    }
}
