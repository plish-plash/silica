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
//!     run_gui_app(window_attributes, "theme/light_theme", |gui| {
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

use silica_gui::{Hotkey, Point};
use silica_wgpu::{Context, SurfaceSize, wgpu};
use winit::{
    application::ApplicationHandler,
    event::{ElementState, WindowEvent},
    event_loop::EventLoop,
    keyboard::{Key, KeyCode, ModifiersState, PhysicalKey},
    window::WindowId,
};
pub use winit::{
    event::MouseButton,
    event_loop::ActiveEventLoop,
    keyboard,
    window::{Icon, Window, WindowAttributes},
};

pub use crate::gui::*;

/// A winit key event, as passed to [`App::input`]. Key repeats and synthetic events are not passed on.
pub struct KeyboardEvent {
    state: ElementState,
    physical_key: KeyCode,
    logical_key: Key,
    modifiers: ModifiersState,
}

impl KeyboardEvent {
    /// Whether the key went down (`true`) or up (`false`).
    pub fn is_pressed(&self) -> bool {
        self.state == ElementState::Pressed
    }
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
    fn to_hotkey(&self) -> Option<Hotkey> {
        // The logical key, unlike the text the key produces, is still the character when Ctrl is held.
        match &self.logical_key {
            Key::Character(text) if self.is_pressed() => text.chars().next().map(|key| Hotkey {
                key,
                mod1: self.modifiers.control_key(),
                mod2: self.modifiers.alt_key(),
            }),
            _ => None,
        }
    }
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
    fn is_primary_button(&self) -> bool {
        self.0 == MouseButton::Left
    }
    fn is_pressed(&self) -> bool {
        self.1.is_pressed()
    }
}

/// The input events `silica-window` passes to [`App::input`].
pub type InputEvent = silica_gui::InputEvent<KeyboardEvent, MouseButtonEvent>;

/// What an [`App`] asks the host to do after handling an event.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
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
    /// Handles an input event. Pointer positions are in physical pixels from the window's top left.
    fn input(&mut self, event: InputEvent) -> AppRequest;
    /// Draws a frame into `view` by recording into `encoder`. The host submits the encoder and presents the frame.
    fn render(&mut self, context: &Context, view: &wgpu::TextureView, encoder: &mut wgpu::CommandEncoder)
    -> AppRequest;
}

// Drop order matters here, the program may crash on exit if Window is dropped before Surface.
struct AppWindow<T> {
    app: T,
    context: Context,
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
        request
    }
}

struct AppContainer<T: App> {
    param: Option<T::Param>,
    window: Option<AppWindow<T>>,
    window_attributes: WindowAttributes,
    modifiers: ModifiersState,
}

impl<T: App> AppContainer<T> {
    fn new(window_attributes: WindowAttributes, param: T::Param) -> Self {
        AppContainer {
            param: Some(param),
            window: None,
            window_attributes,
            modifiers: ModifiersState::empty(),
        }
    }
}

impl<T: App> ApplicationHandler for AppContainer<T> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let window = Arc::new(event_loop.create_window(self.window_attributes.clone()).unwrap());
        let size = window.inner_size();
        let display = Box::new(event_loop.owned_display_handle());
        let size = SurfaceSize::new(size.width, size.height);
        let context = Context::init(display, window.clone(), size);
        let mut app = T::start(window.clone(), &context, self.param.take().unwrap());
        // Some platforms never send an initial `Resized` (X11 without a window manager, for example), so report the
        // initial size here.
        app.resize_window(&context, size);
        window.request_redraw();
        self.window = Some(AppWindow { app, context, window });
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let window = self.window.as_mut().unwrap();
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
            WindowEvent::RedrawRequested => {
                request = window.render();
            }
            WindowEvent::CursorMoved { position, .. } => {
                request = window.app.input(InputEvent::MouseMotion(Point::new(
                    position.x as i32,
                    position.y as i32,
                )));
            }
            WindowEvent::CursorLeft { .. } => {
                request = window.app.input(InputEvent::MouseLeft);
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
                if let PhysicalKey::Code(key_code) = event.physical_key
                    && !event.repeat
                {
                    request = window.app.input(InputEvent::Keyboard(KeyboardEvent {
                        state: event.state,
                        physical_key: key_code,
                        logical_key: event.logical_key,
                        modifiers: self.modifiers,
                    }));
                }
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.modifiers = modifiers.state();
            }
            _ => {}
        }
        match request {
            AppRequest::None => (),
            AppRequest::Redraw => window.window.request_redraw(),
            AppRequest::Exit => event_loop.exit(),
        }
    }
}

/// Opens a window with `window_attributes`, then runs the event loop until the app exits or the window is closed.
/// `param` is passed to [`App::start`].
///
/// # Panics
///
/// Panics if the event loop, the window or the wgpu context can't be created.
pub fn run_app<T: App>(window_attributes: WindowAttributes, param: T::Param) {
    let event_loop = EventLoop::new().unwrap();
    let mut app: AppContainer<T> = AppContainer::new(window_attributes, param);
    event_loop.run_app(&mut app).unwrap();
}

#[cfg(test)]
mod tests {
    use silica_gui::KeyboardEvent as _;

    use super::*;

    fn press(key: &str, modifiers: ModifiersState) -> KeyboardEvent {
        KeyboardEvent {
            state: ElementState::Pressed,
            physical_key: KeyCode::KeyS,
            logical_key: Key::Character(key.into()),
            modifiers,
        }
    }

    #[test]
    fn ctrl_hotkey() {
        let hotkey = press("s", ModifiersState::CONTROL).to_hotkey();
        assert_eq!(
            hotkey,
            Some(Hotkey {
                key: 's',
                mod1: true,
                mod2: false
            })
        );
        assert_eq!(press("s", ModifiersState::empty()).to_hotkey(), Some(Hotkey::new('s')));
    }
}
