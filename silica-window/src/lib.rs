//! A desktop host for silica, built on winit: it opens a window, runs the event loop, and drives an [`App`].
//!
//! - [`run_gui_app`] is all a GUI-only app needs: it loads a theme, builds the tree with a function you give it, and
//!   handles input, events and redraws.
//! - [`run_app`] runs any [`App`], for apps that render more than the GUI or keep their own state.
//!
//! This crate converts winit's events into `silica_gui` input events, and is the only silica crate that depends on
//! a windowing library. It owns the window and the wgpu [`Context`] for it.
//!
//! # Example
//!
//! ```no_run
//! use silica_gui::*;
//! use silica_window::{Window, run_gui_app};
//!
//! fn main() {
//!     let window_attributes = Window::default_attributes().with_title("Hello");
//!     // The theme directory is relative to the current directory.
//!     run_gui_app(window_attributes, "theme/light_theme", (), |gui| {
//!         let label = Label::create(gui, "Hello, world!");
//!         NodeBuilder::new()
//!             .modify_style(|style| style.padding = SideOffsets::new_all_same(16))
//!             .child(label)
//!             .build(gui)
//!     });
//! }
//! ```

#![warn(missing_docs)]

mod gui;

use std::sync::Arc;

use silica_gui::{
    CursorIcon, Key as ShortcutKey, Modifiers, PhysicalPoint, PointerButton, WheelDelta,
    accessibility::accesskit::{self, TreeUpdate},
};
use silica_wgpu::{Context, SurfaceSize, wgpu};
use winit::{
    application::ApplicationHandler,
    event::{ElementState, Ime, MouseScrollDelta, WindowEvent},
    event_loop::{EventLoop, EventLoopProxy},
    keyboard::{Key, KeyCode, ModifiersState, NamedKey, PhysicalKey},
    window::WindowId,
};
pub use winit::{
    event::MouseButton,
    event_loop::ActiveEventLoop,
    keyboard,
    window::{Icon, Window, WindowAttributes},
};

pub use crate::gui::*;

/// A winit key event, as passed to [`App::input`]. Synthetic events are not passed on.
pub struct KeyboardEvent {
    state: ElementState,
    repeat: bool,
    physical_key: KeyCode,
    logical_key: Key,
    modifiers: ModifiersState,
}

impl KeyboardEvent {
    /// The physical key, independent of the keyboard layout.
    pub fn physical_key(&self) -> KeyCode {
        self.physical_key
    }
    /// The key as the keyboard layout names it.
    pub fn logical_key(&self) -> &Key {
        &self.logical_key
    }
}
impl silica_gui::KeyboardEvent for KeyboardEvent {
    fn key(&self) -> Option<ShortcutKey> {
        shortcut_key(&self.logical_key, self.physical_key)
    }
    fn modifiers(&self) -> Modifiers {
        Modifiers {
            shift: self.modifiers.shift_key(),
            ctrl: self.modifiers.control_key(),
            alt: self.modifiers.alt_key(),
            logo: self.modifiers.super_key(),
        }
    }
    fn is_pressed(&self) -> bool {
        self.state == ElementState::Pressed
    }
    fn is_repeat(&self) -> bool {
        self.repeat
    }
}

/// The text a key press types, if any: not for keys pressed with Ctrl, Alt or the logo key (those are shortcuts), and
/// without control characters.
fn typed_text(text: Option<&str>, modifiers: ModifiersState) -> Option<String> {
    if modifiers.control_key() || modifiers.alt_key() || modifiers.super_key() {
        return None;
    }
    let text: String = text?.chars().filter(|c| !c.is_control()).collect();
    (!text.is_empty()).then_some(text)
}

/// The silica key for a key event.
///
/// Letters and digits follow the keyboard layout, so Ctrl+Z is the key labeled Z on any Latin layout. The logical key
/// is used for them, since unlike the text it produces, it is still the character when Ctrl is held. Keys whose
/// logical key isn't a Latin letter or digit (on a Cyrillic layout, or a digit with Shift held, for example) use the
/// physical key instead, so shortcuts work on every layout.
fn shortcut_key(logical_key: &Key, physical_key: KeyCode) -> Option<ShortcutKey> {
    let logical = match logical_key {
        Key::Character(text) => {
            let mut chars = text.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => ShortcutKey::from_alphanumeric(c),
                _ => None,
            }
        }
        Key::Named(named) => named_key(*named),
        _ => None,
    };
    logical.or_else(|| physical_shortcut_key(physical_key))
}

fn named_key(key: NamedKey) -> Option<ShortcutKey> {
    use ShortcutKey as K;
    Some(match key {
        NamedKey::Enter => K::Enter,
        NamedKey::Escape => K::Escape,
        NamedKey::Tab => K::Tab,
        NamedKey::Space => K::Space,
        NamedKey::Backspace => K::Backspace,
        NamedKey::Delete => K::Delete,
        NamedKey::Insert => K::Insert,
        NamedKey::Home => K::Home,
        NamedKey::End => K::End,
        NamedKey::PageUp => K::PageUp,
        NamedKey::PageDown => K::PageDown,
        NamedKey::ArrowUp => K::ArrowUp,
        NamedKey::ArrowDown => K::ArrowDown,
        NamedKey::ArrowLeft => K::ArrowLeft,
        NamedKey::ArrowRight => K::ArrowRight,
        NamedKey::F1 => K::F1,
        NamedKey::F2 => K::F2,
        NamedKey::F3 => K::F3,
        NamedKey::F4 => K::F4,
        NamedKey::F5 => K::F5,
        NamedKey::F6 => K::F6,
        NamedKey::F7 => K::F7,
        NamedKey::F8 => K::F8,
        NamedKey::F9 => K::F9,
        NamedKey::F10 => K::F10,
        NamedKey::F11 => K::F11,
        NamedKey::F12 => K::F12,
        _ => return None,
    })
}

fn physical_shortcut_key(key: KeyCode) -> Option<ShortcutKey> {
    use ShortcutKey as K;
    Some(match key {
        KeyCode::KeyA => K::A,
        KeyCode::KeyB => K::B,
        KeyCode::KeyC => K::C,
        KeyCode::KeyD => K::D,
        KeyCode::KeyE => K::E,
        KeyCode::KeyF => K::F,
        KeyCode::KeyG => K::G,
        KeyCode::KeyH => K::H,
        KeyCode::KeyI => K::I,
        KeyCode::KeyJ => K::J,
        KeyCode::KeyK => K::K,
        KeyCode::KeyL => K::L,
        KeyCode::KeyM => K::M,
        KeyCode::KeyN => K::N,
        KeyCode::KeyO => K::O,
        KeyCode::KeyP => K::P,
        KeyCode::KeyQ => K::Q,
        KeyCode::KeyR => K::R,
        KeyCode::KeyS => K::S,
        KeyCode::KeyT => K::T,
        KeyCode::KeyU => K::U,
        KeyCode::KeyV => K::V,
        KeyCode::KeyW => K::W,
        KeyCode::KeyX => K::X,
        KeyCode::KeyY => K::Y,
        KeyCode::KeyZ => K::Z,
        KeyCode::Digit0 => K::Digit0,
        KeyCode::Digit1 => K::Digit1,
        KeyCode::Digit2 => K::Digit2,
        KeyCode::Digit3 => K::Digit3,
        KeyCode::Digit4 => K::Digit4,
        KeyCode::Digit5 => K::Digit5,
        KeyCode::Digit6 => K::Digit6,
        KeyCode::Digit7 => K::Digit7,
        KeyCode::Digit8 => K::Digit8,
        KeyCode::Digit9 => K::Digit9,
        KeyCode::Minus => K::Minus,
        KeyCode::Equal => K::Equal,
        KeyCode::Comma => K::Comma,
        KeyCode::Period => K::Period,
        KeyCode::Slash => K::Slash,
        KeyCode::Backslash => K::Backslash,
        KeyCode::Semicolon => K::Semicolon,
        KeyCode::Quote => K::Quote,
        KeyCode::Backquote => K::Backquote,
        KeyCode::BracketLeft => K::BracketLeft,
        KeyCode::BracketRight => K::BracketRight,
        _ => return None,
    })
}

/// A winit mouse button event, as passed to [`App::input`].
pub struct MouseButtonEvent(MouseButton, ElementState);

impl MouseButtonEvent {
    /// Which button changed.
    pub fn button(&self) -> MouseButton {
        self.0
    }
}
impl silica_gui::MouseButtonEvent for MouseButtonEvent {
    fn button(&self) -> PointerButton {
        // The platform has already swapped the buttons for left-handed users.
        match self.0 {
            MouseButton::Left => PointerButton::Primary,
            MouseButton::Right => PointerButton::Secondary,
            MouseButton::Middle => PointerButton::Middle,
            _ => PointerButton::Other,
        }
    }
    fn is_pressed(&self) -> bool {
        self.1.is_pressed()
    }
}

/// The input events `silica-window` passes to [`App::input`].
pub type InputEvent = silica_gui::InputEvent<KeyboardEvent, MouseButtonEvent>;

/// What an [`App`] asks the host to do after handling an event. Later variants take precedence when combining
/// requests.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AppRequest {
    /// Nothing.
    #[default]
    None,
    /// Draw a new frame.
    Redraw,
    /// Close the window and end the event loop.
    Exit,
}

/// An application run by [`run_app`]. The host calls it for each window event, and asks it to render when a
/// frame is needed.
///
/// Frames are only drawn on request (when the window is resized or exposed, or when the app returns
/// [`AppRequest::Redraw`]), not continuously.
pub trait App {
    /// The value passed from [`run_app`] to [`start`](Self::start).
    type Param;
    /// Creates the app once the window and its wgpu context exist. Called once, when the event loop starts.
    fn start(window: Arc<Window>, context: &Context, param: Self::Param) -> Self;
    /// The user asked to close the window. Return `false` to keep it open. The default closes it.
    fn close_window(&mut self) -> bool {
        true
    }
    /// The window was resized to `size` in physical pixels. Also called with the initial size right after
    /// [`start`](Self::start), before the first frame. A redraw follows.
    fn resize_window(&mut self, context: &Context, size: SurfaceSize);
    /// The window's scale factor changed to `scale`, for example because it moved to a monitor with a different
    /// scale. A resize and a redraw follow. The initial scale factor is `window.scale_factor()` in
    /// [`start`](Self::start). The default does nothing.
    fn scale_factor_changed(&mut self, scale: f64) {
        let _ = scale;
    }
    /// Handles an input event. Pointer positions are in physical pixels from the window's top left.
    fn input(&mut self, event: InputEvent) -> AppRequest;
    /// Draws a frame into `view` by recording into `encoder`. The host submits the encoder and presents the frame.
    fn render(&mut self, context: &Context, view: &wgpu::TextureView, encoder: &mut wgpu::CommandEncoder)
    -> AppRequest;
    /// The app's whole accessibility tree, for assistive technology such as screen readers. It is asked for when
    /// assistive technology starts reading the window, and after each frame while it is.
    ///
    /// The default is an empty window. [`GuiApp`] returns [`Gui::accessibility_tree`](silica_gui::Gui).
    fn accessibility_tree(&mut self) -> TreeUpdate {
        let window = accesskit::NodeId(0);
        TreeUpdate {
            nodes: vec![(window, accesskit::Node::new(accesskit::Role::Window))],
            tree: Some(accesskit::TreeInfo::new(window)),
            tree_id: accesskit::TreeId::ROOT,
            focus: window,
        }
    }
    /// Performs an action that assistive technology requested, such as clicking a button. The default does nothing.
    fn accessibility_action(&mut self, request: accesskit::ActionRequest) -> AppRequest {
        let _ = request;
        AppRequest::None
    }
}

// Drop order matters here, the program may crash on exit if Window is dropped before Surface.
struct AppWindow<T> {
    app: T,
    context: Context,
    accessibility: accesskit_winit::Adapter,
    window: Arc<Window>,
}

impl<T: App> AppWindow<T> {
    fn render(&mut self) -> AppRequest {
        let frame = if let Some(frame) = self.context.get_surface_texture(&self.window) {
            frame
        } else {
            return AppRequest::Redraw;
        };
        let view: wgpu::TextureView = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .context
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let request = self.app.render(&self.context, &view, &mut encoder);
        self.context.queue().submit([encoder.finish()]);
        self.window.pre_present_notify();
        self.context.queue().present(frame);
        // Each frame shows a change, so assistive technology gets the new tree.
        let app = &mut self.app;
        self.accessibility.update_if_active(|| app.accessibility_tree());
        request
    }
    fn apply(&self, event_loop: &ActiveEventLoop, request: AppRequest) {
        match request {
            AppRequest::None => (),
            AppRequest::Redraw => self.window.request_redraw(),
            AppRequest::Exit => event_loop.exit(),
        }
    }
}

struct AppContainer<T: App> {
    param: Option<T::Param>,
    window: Option<AppWindow<T>>,
    window_attributes: WindowAttributes,
    modifiers: ModifiersState,
    proxy: EventLoopProxy<accesskit_winit::Event>,
}

impl<T: App> AppContainer<T> {
    fn new(
        window_attributes: WindowAttributes,
        param: T::Param,
        proxy: EventLoopProxy<accesskit_winit::Event>,
    ) -> Self {
        AppContainer {
            param: Some(param),
            window: None,
            window_attributes,
            modifiers: ModifiersState::empty(),
            proxy,
        }
    }
}

impl<T: App> ApplicationHandler<accesskit_winit::Event> for AppContainer<T> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        // AccessKit must be connected to the window before it is first shown.
        let visible = self.window_attributes.visible;
        let attributes = self.window_attributes.clone().with_visible(false);
        let window = Arc::new(event_loop.create_window(attributes).unwrap());
        let accessibility = accesskit_winit::Adapter::with_event_loop_proxy(event_loop, &window, self.proxy.clone());
        window.set_visible(visible);
        let size = window.inner_size();
        let display = Box::new(event_loop.owned_display_handle());
        let size = SurfaceSize::new(size.width, size.height);
        let context = Context::init(display, window.clone(), size);
        let mut app = T::start(window.clone(), &context, self.param.take().unwrap());
        // Some platforms never send an initial `Resized` (X11 without a window manager, for example), so report the
        // initial size here.
        app.resize_window(&context, size);
        window.request_redraw();
        self.window = Some(AppWindow {
            app,
            context,
            accessibility,
            window,
        });
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: accesskit_winit::Event) {
        let Some(window) = self.window.as_mut() else {
            return;
        };
        match event.window_event {
            accesskit_winit::WindowEvent::InitialTreeRequested => {
                let app = &mut window.app;
                window.accessibility.update_if_active(|| app.accessibility_tree());
            }
            accesskit_winit::WindowEvent::ActionRequested(request) => {
                let request = window.app.accessibility_action(request);
                window.apply(event_loop, request);
            }
            accesskit_winit::WindowEvent::AccessibilityDeactivated => {}
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let window = self.window.as_mut().unwrap();
        window.accessibility.process_event(&window.window, &event);
        let mut request = AppRequest::None;
        match event {
            WindowEvent::CloseRequested => {
                if window.app.close_window() {
                    event_loop.exit();
                }
            }
            WindowEvent::Resized(size) => {
                let size = SurfaceSize::new(size.width, size.height);
                window.context.resize(size);
                window.app.resize_window(&window.context, size);
                window.window.request_redraw();
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                window.app.scale_factor_changed(scale_factor);
                window.window.request_redraw();
            }
            WindowEvent::RedrawRequested => {
                request = window.render();
            }
            WindowEvent::CursorMoved { position, .. } => {
                request = window.app.input(InputEvent::MouseMotion(PhysicalPoint::new(
                    position.x as i32,
                    position.y as i32,
                )));
            }
            WindowEvent::Ime(ime) => {
                let event = match ime {
                    Ime::Preedit(text, cursor) => Some(InputEvent::Preedit { text, cursor }),
                    Ime::Commit(text) => Some(InputEvent::Text(text)),
                    // A composition still showing when the input method goes away is dropped.
                    Ime::Disabled => Some(InputEvent::Preedit {
                        text: String::new(),
                        cursor: None,
                    }),
                    Ime::Enabled => None,
                };
                if let Some(event) = event {
                    request = window.app.input(event);
                }
            }
            WindowEvent::CursorLeft { .. } => {
                request = window.app.input(InputEvent::MouseOut);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let delta = match delta {
                    MouseScrollDelta::LineDelta(x, y) => WheelDelta::Lines(euclid::Vector2D::new(x, y)),
                    MouseScrollDelta::PixelDelta(position) => {
                        WheelDelta::Pixels(euclid::Vector2D::new(position.x as f32, position.y as f32))
                    }
                };
                request = window.app.input(InputEvent::MouseWheel(delta));
            }
            WindowEvent::MouseInput { state, button, .. } => {
                request = window
                    .app
                    .input(InputEvent::MouseButton(MouseButtonEvent(button, state)));
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } => {
                if let PhysicalKey::Code(key_code) = event.physical_key {
                    let text = event
                        .state
                        .is_pressed()
                        .then(|| typed_text(event.text.as_deref(), self.modifiers))
                        .flatten();
                    request = window.app.input(InputEvent::Keyboard(KeyboardEvent {
                        state: event.state,
                        repeat: event.repeat,
                        physical_key: key_code,
                        logical_key: event.logical_key,
                        modifiers: self.modifiers,
                    }));
                    if let Some(text) = text {
                        request = request.max(window.app.input(InputEvent::Text(text)));
                    }
                }
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.modifiers = modifiers.state();
            }
            _ => {}
        }
        window.apply(event_loop, request);
    }
}

/// The system clipboard, for [`Gui::set_clipboard`](silica_gui::Gui::set_clipboard). [`GuiApp`] installs it.
///
/// It holds text only. On Linux under Wayland, it needs a compositor with the data control protocol (most have it);
/// elsewhere it uses the platform's clipboard. If the clipboard can't be opened, reading it gives nothing and writing
/// to it does nothing.
pub struct SystemClipboard(Option<arboard::Clipboard>);

impl SystemClipboard {
    /// Opens the system clipboard.
    pub fn new() -> Self {
        SystemClipboard(
            arboard::Clipboard::new()
                .inspect_err(|error| log::warn!("can't open the system clipboard: {error}"))
                .ok(),
        )
    }
}
impl Default for SystemClipboard {
    fn default() -> Self {
        Self::new()
    }
}
impl silica_gui::Clipboard for SystemClipboard {
    fn text(&mut self) -> Option<String> {
        self.0.as_mut()?.get_text().ok()
    }
    fn set_text(&mut self, text: &str) {
        if let Some(clipboard) = self.0.as_mut()
            && let Err(error) = clipboard.set_text(text)
        {
            log::warn!("can't write to the system clipboard: {error}");
        }
    }
}

/// The winit cursor for a silica [`CursorIcon`], for apps that apply [`Gui::cursor`](silica_gui::Gui::cursor)
/// themselves. [`GuiApp`] does this for you.
pub fn winit_cursor(cursor: CursorIcon) -> winit::window::CursorIcon {
    use winit::window::CursorIcon as W;
    match cursor {
        CursorIcon::Default => W::Default,
        CursorIcon::Pointer => W::Pointer,
        CursorIcon::Text => W::Text,
        CursorIcon::NotAllowed => W::NotAllowed,
        CursorIcon::Move => W::Move,
        CursorIcon::ResizeHorizontal => W::EwResize,
        CursorIcon::ResizeVertical => W::NsResize,
        CursorIcon::ResizeDiagonal => W::NwseResize,
        CursorIcon::ResizeAntiDiagonal => W::NeswResize,
    }
}

/// Opens a window with `window_attributes`, then runs the event loop until the app exits or the window is closed.
/// `param` is passed to [`App::start`].
///
/// # Panics
///
/// Panics if the event loop, the window or the wgpu context can't be created.
pub fn run_app<T: App>(window_attributes: WindowAttributes, param: T::Param) {
    let event_loop = EventLoop::with_user_event().build().unwrap();
    let mut app: AppContainer<T> = AppContainer::new(window_attributes, param, event_loop.create_proxy());
    event_loop.run_app(&mut app).unwrap();
}

#[cfg(test)]
mod tests {
    use silica_gui::{KeyboardEvent as _, Shortcut};

    use super::*;

    fn press(logical_key: Key, physical_key: KeyCode, modifiers: ModifiersState) -> KeyboardEvent {
        KeyboardEvent {
            state: ElementState::Pressed,
            repeat: false,
            physical_key,
            logical_key,
            modifiers,
        }
    }
    /// The shortcut an event would trigger.
    fn shortcut(event: &KeyboardEvent) -> Option<Shortcut> {
        Some(Shortcut::new(event.modifiers(), event.key()?))
    }

    #[test]
    fn ctrl_shortcut() {
        let event = press(Key::Character("s".into()), KeyCode::KeyS, ModifiersState::CONTROL);
        assert_eq!(shortcut(&event), Some(Shortcut::new(Modifiers::CTRL, ShortcutKey::S)));
        let event = press(Key::Character("S".into()), KeyCode::KeyS, ModifiersState::SHIFT);
        assert_eq!(shortcut(&event), Some(Shortcut::new(Modifiers::SHIFT, ShortcutKey::S)));
    }

    #[test]
    fn letters_follow_the_layout() {
        // Z is where Y is on a German keyboard.
        let event = press(Key::Character("z".into()), KeyCode::KeyY, ModifiersState::CONTROL);
        assert_eq!(shortcut(&event), Some(Shortcut::new(Modifiers::CTRL, ShortcutKey::Z)));
    }

    #[test]
    fn non_latin_keys_use_the_physical_key() {
        let event = press(Key::Character("я".into()), KeyCode::KeyZ, ModifiersState::CONTROL);
        assert_eq!(shortcut(&event), Some(Shortcut::new(Modifiers::CTRL, ShortcutKey::Z)));
        let event = press(Key::Character("!".into()), KeyCode::Digit1, ModifiersState::SHIFT);
        assert_eq!(
            shortcut(&event),
            Some(Shortcut::new(Modifiers::SHIFT, ShortcutKey::Digit1))
        );
    }

    #[test]
    fn named_keys() {
        let event = press(Key::Named(NamedKey::Escape), KeyCode::Escape, ModifiersState::empty());
        assert_eq!(shortcut(&event), Some(Shortcut::key(ShortcutKey::Escape)));
    }

    #[test]
    fn typed_text_skips_shortcuts_and_control_characters() {
        assert_eq!(typed_text(Some("a"), ModifiersState::empty()), Some("a".to_string()));
        assert_eq!(typed_text(Some("A"), ModifiersState::SHIFT), Some("A".to_string()));
        assert_eq!(typed_text(Some("s"), ModifiersState::CONTROL), None);
        assert_eq!(typed_text(Some("\r"), ModifiersState::empty()), None);
        assert_eq!(typed_text(Some("\u{1b}"), ModifiersState::empty()), None);
        assert_eq!(typed_text(None, ModifiersState::empty()), None);
    }
}
