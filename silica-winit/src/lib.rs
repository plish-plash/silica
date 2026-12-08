//! The cross-platform desktop backend of silica, on winit: [`run_app`] runs an [`App`] written
//! against `silica-app`, and [`run`] opens a window that shows a GUI, for apps without messages or windows of their
//! own.
//!
//! It owns the window, the event loop and the wgpu device, and connects the GUI to the platform: input (including input
//! methods), the cursor, the system clipboard and accessibility (through AccessKit). It has no platform-specific code,
//! so it runs wherever winit does, with one window: popups, such as menus and dropdown lists, stay inside it. Apps that
//! should feel native on Linux use `silica-wayland` instead (ROADMAP Phase 7.3).
//!
//! Hosts that own their window and render loop, such as a game engine, use `silica-gui` directly instead (see
//! ARCHITECTURE.md, Embedding). If they are built on winit, they can still use this crate's conversions from winit
//! events ([`input_events`], [`winit_cursor`]) and its [`SystemClipboard`]; the `embed` example shows one.
//!
//! # Example
//!
//! ```no_run
//! use silica_app::WindowOptions;
//! use silica_gui::*;
//!
//! fn main() {
//!     silica_winit::run(WindowOptions::new("Hello"), Themes::built_in(), (), |gui| {
//!         let label = Label::builder("Hello, world!").build(gui);
//!         Gui::node_builder()
//!             .metric_style(MetricStyle::new().padding(MetricRole::WINDOW_PADDING))
//!             .child(label)
//!             .build(gui)
//!     });
//! }
//! ```

#![warn(missing_docs)]

mod app;
mod clipboard;
mod input;
mod surface;

use std::convert::Infallible;

use silica_app::{App, AppContext, WindowOptions};
use silica_gui::{EventExecutor, Gui, NodeId, Themes};
pub use winit::keyboard;

pub use crate::{clipboard::*, input::*};

/// Runs `app` until it exits: until its last window closes, or a callback calls
/// [`AppContext::exit`](silica_app::AppContext::exit) or an event handler [`Gui::request_exit`].
///
/// Its windows are drawn with `themes`: one theme, such as [`Theme::light`](silica_gui::Theme::light), or a light and a
/// dark one, such as [`Themes::built_in`], which follow the system's preference and switch when it changes (where the
/// platform reports it; light otherwise). Frames are drawn only when something changed, not continuously.
///
/// The app can have one window at a time, and its popups stay inside it. Unless the program installed a logger, the
/// default one is installed ([`silica_app::install_logger`]).
///
/// # Panics
///
/// Panics if the event loop, a window or the GPU device can't be created.
pub fn run_app<A: App>(themes: impl Into<Themes>, app: A) {
    silica_app::install_logger();
    let event_loop = winit::event_loop::EventLoop::with_user_event().build().unwrap();
    let mut runner = app::Runner::new(themes.into(), event_loop.create_proxy(), app);
    event_loop.run_app(&mut runner).unwrap();
}

/// Opens a window with `options` that shows a GUI, and runs until the window is closed or a handler calls
/// [`Gui::request_exit`]. For apps without messages or windows of their own; others implement
/// [`App`] and use [`run_app`].
///
/// The GUI is drawn with `themes`, as in [`run_app`]. `state` is the app state, which event handlers reach with
/// [`EventContext::app`](silica_gui::EventContext::app); pass `()` if the app has none. `build` builds the tree and
/// returns the root node.
///
/// # Panics
///
/// Panics if the event loop, the window or the GPU device can't be created.
pub fn run<S, F>(options: WindowOptions, themes: impl Into<Themes>, state: S, build: F)
where
    S: 'static,
    F: FnOnce(&mut Gui) -> NodeId + 'static,
{
    let app = OneWindow {
        options,
        state,
        build: Some(Box::new(build)),
    };
    run_app(themes, app);
}

/// What builds a window's GUI and returns its root.
type Build = Box<dyn FnOnce(&mut Gui) -> NodeId>;

/// The app that [`run`] runs: one window, with state of the app's own.
struct OneWindow<S> {
    options: WindowOptions,
    state: S,
    build: Option<Build>,
}

impl<S: 'static> App for OneWindow<S> {
    type Message = Infallible;

    fn start(&mut self, context: &mut AppContext<Self>) {
        if let Some(build) = self.build.take() {
            context.open_window(&self.options, build);
        }
    }
    fn execute(&mut self, executor: EventExecutor, gui: &mut Gui) {
        executor.execute(gui, &mut self.state);
    }
}
