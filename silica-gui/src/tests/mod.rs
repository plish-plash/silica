//! Tests that run without a GPU device or a window.

mod events;
mod input;
mod scroll;
mod tree;

use std::{cell::RefCell, path::Path, rc::Rc};

use silica_asset::DirectorySource;

use crate::{theme::StandardTheme, *};

/// The bundled light theme. Loading it reads the font and decodes the atlas, so it is loaded once per test thread.
fn theme() -> Rc<StandardTheme> {
    thread_local! {
        static THEME: Rc<StandardTheme> = {
            let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../theme/light_theme");
            Rc::new(StandardTheme::load(&mut DirectorySource::new(path)).unwrap_or_else(|e| panic!("{e}")))
        };
    }
    THEME.with(Rc::clone)
}

/// A GUI with the bundled light theme, laid out in an 800 × 600 area. No GPU device is needed.
pub(crate) fn test_gui() -> Gui {
    let mut gui = Gui::new(theme());
    gui.set_area(PhysicalRect::new(PhysicalPoint::origin(), PhysicalSize::new(800, 600)));
    gui
}

/// A synthetic keyboard event: a key press producing `Some(shortcut)`, or a release.
#[derive(Debug, PartialEq)]
pub(crate) struct Keyboard(Option<Shortcut>);

impl KeyboardEvent for Keyboard {
    fn shortcut(&self) -> Option<Shortcut> {
        self.0
    }
}

/// A synthetic mouse button event.
#[derive(Debug, PartialEq)]
pub(crate) struct Mouse {
    pub button: PointerButton,
    pub pressed: bool,
}

impl MouseButtonEvent for Mouse {
    fn button(&self) -> PointerButton {
        self.button
    }
    fn is_pressed(&self) -> bool {
        self.pressed
    }
}

pub(crate) type Event = InputEvent<Keyboard, Mouse>;

impl std::fmt::Debug for Event {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            InputEvent::Keyboard(key) => write!(f, "Keyboard({key:?})"),
            InputEvent::MouseMotion(point) => write!(f, "MouseMotion({point:?})"),
            InputEvent::MouseButton(mouse) => write!(f, "MouseButton({mouse:?})"),
            InputEvent::MouseOut => write!(f, "MouseOut"),
            InputEvent::MouseWheel(delta) => write!(f, "MouseWheel({delta:?})"),
        }
    }
}

impl PartialEq for Event {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (InputEvent::Keyboard(a), InputEvent::Keyboard(b)) => a == b,
            (InputEvent::MouseMotion(a), InputEvent::MouseMotion(b)) => a == b,
            (InputEvent::MouseButton(a), InputEvent::MouseButton(b)) => a == b,
            (InputEvent::MouseOut, InputEvent::MouseOut) => true,
            (InputEvent::MouseWheel(a), InputEvent::MouseWheel(b)) => a == b,
            _ => false,
        }
    }
}

pub(crate) fn motion(x: i32, y: i32) -> Event {
    InputEvent::MouseMotion(PhysicalPoint::new(x, y))
}
pub(crate) fn press() -> Event {
    InputEvent::MouseButton(Mouse {
        button: PointerButton::Primary,
        pressed: true,
    })
}
pub(crate) fn release() -> Event {
    InputEvent::MouseButton(Mouse {
        button: PointerButton::Primary,
        pressed: false,
    })
}
/// The wheel turned by `lines` toward the user, which scrolls down.
pub(crate) fn wheel_down(lines: f32) -> Event {
    InputEvent::MouseWheel(WheelDelta::Lines(euclid::Vector2D::new(0.0, -lines)))
}
/// Moves the pointer to the center of `node`, presses the primary button and releases it.
pub(crate) fn click(gui: &mut Gui, node: impl Into<NodeId>) {
    let center = gui.get_area(node.into()).unwrap().content_rect.center();
    send(gui, InputEvent::MouseMotion(center));
    send(gui, press());
    send(gui, release());
}
/// A press of `key` with `modifiers`.
pub(crate) fn key(modifiers: Modifiers, key: Key) -> Event {
    InputEvent::Keyboard(Keyboard(Some(Shortcut::new(modifiers, key))))
}
/// A key release.
pub(crate) fn key_release() -> Event {
    InputEvent::Keyboard(Keyboard(None))
}

/// Does what [`Gui::render`] does to the invalidation flags, without a GPU: lays out if needed, and clears the redraw
/// request.
pub(crate) fn draw(gui: &mut Gui) {
    gui.layout();
    gui.needs_redraw = false;
}

/// Draws a frame, as a host would before the next event, then routes `event` and runs the events it raised. Returns
/// whether a new frame is needed and the unhandled event.
pub(crate) fn send(gui: &mut Gui, event: Event) -> (bool, Option<Event>) {
    draw(gui);
    let (executor, unhandled) = gui.handle_input(event);
    executor.execute(gui, &mut ());
    (gui.needs_redraw(), unhandled)
}

/// What a [`Probe`] saw: its name and the flags of the event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Seen {
    pub name: &'static str,
    pub blocked: bool,
    pub captured: bool,
}

pub(crate) type Log = Rc<RefCell<Vec<Seen>>>;

/// A widget that records every event it sees, and responds with `respond`.
pub(crate) struct Probe {
    name: &'static str,
    size: PhysicalSize,
    log: Log,
    respond: fn(&GuiInput, &Area) -> InputAction,
}

impl Probe {
    /// Passes every event.
    pub fn pass(_: &GuiInput, _: &Area) -> InputAction {
        InputAction::Pass
    }
    /// Blocks events when the pointer is over it, like a button.
    pub fn block_over(input: &GuiInput, area: &Area) -> InputAction {
        if input.pointer_over(area.content_rect) {
            InputAction::Block
        } else {
            InputAction::Pass
        }
    }

    pub fn create(
        gui: &mut Gui,
        log: &Log,
        name: &'static str,
        size: PhysicalSize,
        respond: fn(&GuiInput, &Area) -> InputAction,
    ) -> WidgetId<Probe> {
        gui.create_widget(
            Style::default(),
            Probe {
                name,
                size,
                log: log.clone(),
                respond,
            },
        )
    }
}
impl Widget for Probe {
    fn measure(&mut self, _available_space: PhysicalSizeLimit, _scale: ScaleFactor) -> PhysicalSize {
        self.size
    }
    fn input(&mut self, input: &GuiInput, _executor: &mut EventExecutor, area: &Area) -> InputAction {
        self.log.borrow_mut().push(Seen {
            name: self.name,
            blocked: input.blocked,
            captured: input.captured,
        });
        (self.respond)(input, area)
    }
    fn draw(&mut self, _renderer: &mut render::GuiRenderer, _area: &Area) {}
}

/// The names of the probes that saw events, in order, and clears the log.
pub(crate) fn take_names(log: &Log) -> Vec<&'static str> {
    log.borrow_mut().drain(..).map(|seen| seen.name).collect()
}

#[test]
fn gui_without_device() {
    let mut gui = test_gui();
    let label = Label::create(&mut gui, "Hello");
    let root = NodeBuilder::new().child(label).build(&mut gui);
    gui.set_root(root);
    gui.layout();
    let area = gui.get_area(label).unwrap();
    assert!(!area.hidden);
    assert!(area.content_rect.width() > 0 && area.content_rect.height() > 0);
}

#[test]
fn label_draws_text_wrapped_as_measured() {
    let mut gui = test_gui();
    let label = Label::create(
        &mut gui,
        "Several words that wrap onto more than one line at this width",
    );
    let root = NodeBuilder::new()
        .modify_style(|style| {
            style.cross_align = Align::Start;
            style.max_size = SizeLimit::new(Limit::Max(150), Limit::Unbounded);
        })
        .child(label)
        .build(&mut gui);
    gui.set_root(root);
    gui.layout();
    let area = gui.get_area(label).unwrap().clone();
    assert!(area.content_rect.width() <= 150);
    let drawn = gui.get_widget_mut(label).unwrap().drawn_size();
    assert_eq!(drawn, area.content_rect.size);
}

// Scaling

#[test]
fn scale_factor_change_requests_layout() {
    let mut gui = test_gui();
    draw(&mut gui);
    gui.set_scale_factor(1.0);
    assert!(!gui.needs_layout(), "the scale didn't change");
    gui.set_scale_factor(1.5);
    assert!(gui.needs_layout());
}

#[test]
fn widgets_scale_with_the_gui() {
    let mut gui = test_gui();
    let label = Label::create(&mut gui, "Hello");
    let button = Button::create(&mut gui, "OK", |_| {});
    let root = NodeBuilder::new()
        .modify_style(|style| {
            style.direction = Direction::Column;
            style.cross_align = Align::Start;
        })
        .child(label)
        .child(button)
        .build(&mut gui);
    gui.set_root(root);
    gui.layout();
    let size = |gui: &Gui, node: NodeId| gui.get_area(node).unwrap().content_rect.size;
    let label_1x = size(&gui, label.into());
    assert_eq!(size(&gui, button.into()), PhysicalSize::new(128, 32));

    gui.set_scale_factor(2.0);
    gui.layout();
    // The button's minimum size is in logical pixels.
    assert_eq!(size(&gui, button.into()), PhysicalSize::new(256, 64));
    // Text is shaped at twice the size, so it is about twice as large, give or take a pixel of rounding.
    let label_2x = size(&gui, label.into());
    assert!(
        (label_2x.width - 2 * label_1x.width).abs() <= 2,
        "{label_1x:?} at 2x is {label_2x:?}"
    );
    assert!(
        (label_2x.height - 2 * label_1x.height).abs() <= 2,
        "{label_1x:?} at 2x is {label_2x:?}"
    );
    // The label draws the text it measured.
    let drawn = gui.get_widget_mut(label).unwrap().drawn_size();
    assert_eq!(drawn, label_2x);
}

#[test]
#[should_panic(expected = "scale factor must be positive")]
fn zero_scale_factor_panics() {
    test_gui().set_scale_factor(0.0);
}
