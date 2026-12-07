//! Desktop apps with silica: [`run`] opens a window that shows a GUI and runs it until the window is closed.
//!
//! This crate is silica's desktop app layer, built on winit. It owns the window, the event loop and the wgpu device,
//! and connects the GUI to the platform: input (including input methods), the cursor, the system clipboard and
//! accessibility (through AccessKit). It is the only silica crate that depends on a windowing library.
//!
//! Hosts that own their window and render loop, such as a game engine, use `silica-gui` directly instead (see
//! ARCHITECTURE.md, Embedding). If they are built on winit, they can still use this crate's conversions from winit
//! events ([`input_events`], [`winit_cursor`]) and its [`SystemClipboard`].
//!
//! # Example
//!
//! ```no_run
//! use silica_app::{Window, run};
//! use silica_gui::*;
//!
//! fn main() {
//!     let window_attributes = Window::default_attributes().with_title("Hello");
//!     run(window_attributes, Themes::built_in(), (), |gui| {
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

use silica_gui::{Gui, NodeId, Themes};
pub use winit::{
    keyboard,
    window::{Icon, Window, WindowAttributes},
};

pub use crate::{clipboard::*, input::*};

/// Opens a window with `window_attributes` that shows a GUI, and runs until the window is closed or a handler calls
/// [`Gui::request_exit`].
///
/// The GUI is drawn with `themes`: one theme, such as [`Theme::light`](silica_gui::Theme::light), or a light and a dark
/// one, such as [`Themes::built_in`](silica_gui::Themes::built_in), which follow the system's preference and switch
/// when it changes (where the platform reports it; light otherwise). `state` is the app state, which event handlers
/// reach with [`EventContext::app`](silica_gui::EventContext::app); pass `()` if the app has none. `build` builds the
/// tree and returns the root node.
///
/// Frames are drawn only when something changed, not continuously.
///
/// # Panics
///
/// Panics if the event loop, the window or the GPU device can't be created.
pub fn run<A, F>(window_attributes: WindowAttributes, themes: impl Into<Themes>, state: A, build: F)
where
    A: 'static,
    F: FnOnce(&mut Gui) -> NodeId + 'static,
{
    let event_loop = winit::event_loop::EventLoop::with_user_event().build().unwrap();
    let start = app::Start {
        themes: themes.into(),
        state,
        build: Box::new(build),
    };
    let mut runner = app::Runner::new(window_attributes, event_loop.create_proxy(), start);
    event_loop.run_app(&mut runner).unwrap();
}
