//! Desktop apps with silica: [`run`] opens a window that shows a GUI and runs it until the window is closed.
//!
//! This crate is silica's desktop app layer, built on winit. It owns the window, the event loop and the wgpu context,
//! and connects the GUI to the platform: input (including input methods), the cursor, the system clipboard and
//! accessibility (through AccessKit). It is the only silica crate that depends on a windowing library.
//!
//! Hosts that own their window and render loop, such as a game engine, use `silica-gui` directly instead (see
//! DESIGN.md, Embedding). If they are built on winit, they can still use this crate's conversions from winit events
//! ([`input_events`], [`winit_cursor`]) and its [`SystemClipboard`].
//!
//! # Example
//!
//! ```no_run
//! use silica_app::{Window, run};
//! use silica_gui::*;
//!
//! fn main() {
//!     let window_attributes = Window::default_attributes().with_title("Hello");
//!     // The theme directory is relative to the current directory.
//!     run(window_attributes, "theme/light_theme", (), |gui| {
//!         let label = Label::create(gui, "Hello, world!");
//!         NodeBuilder::new()
//!             .modify_style(|style| style.padding = SideOffsets::new_all_same(16))
//!             .child(label)
//!             .build(gui)
//!     });
//! }
//! ```

#![warn(missing_docs)]

mod app;
mod clipboard;
mod input;

use silica_gui::{Gui, NodeId};
pub use winit::{
    keyboard,
    window::{Icon, Window, WindowAttributes},
};

pub use crate::{clipboard::*, input::*};

/// Opens a window with `window_attributes` that shows a GUI, and runs until the window is closed or a handler calls
/// [`Gui::request_exit`].
///
/// The theme is loaded from the directory `theme`, relative to the current directory. `state` is the app state, which
/// event handlers reach with [`EventContext::app`](silica_gui::EventContext::app); pass `()` if the app has none.
/// `build` builds the tree and returns the root node.
///
/// Frames are drawn only when something changed, not continuously.
///
/// # Panics
///
/// Panics if the event loop, the window, the wgpu context or the theme can't be created.
pub fn run<A, F>(window_attributes: WindowAttributes, theme: &str, state: A, build: F)
where
    A: 'static,
    F: FnOnce(&mut Gui) -> NodeId + 'static,
{
    let event_loop = winit::event_loop::EventLoop::with_user_event().build().unwrap();
    let start = app::Start {
        theme: theme.into(),
        state,
        build: Box::new(build),
    };
    let mut runner = app::Runner::new(window_attributes, event_loop.create_proxy(), start);
    event_loop.run_app(&mut runner).unwrap();
}
