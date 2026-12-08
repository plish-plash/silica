//! What a GUI asks of the window it is in: to be moved, maximized, minimized or closed, for the title bar that a
//! backend draws when the desktop doesn't ([`TitleBar`]).

use crate::*;

/// Something a widget asks the window its GUI is in to do, which only the host can: the window belongs to the desktop.
/// Widgets ask with [`InputContext::request_window`], event handlers with [`Gui::request_window`], and the host takes
/// the requests with [`Gui::take_window_requests`] after running the events of each input.
///
/// A [`TitleBar`] asks for these. A host that doesn't decorate windows itself can ignore them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WindowRequest {
    /// Start moving the window with the pointer, as when its title bar is dragged. The compositor moves it until the
    /// button that was pressed last is released, so this is only asked while a button is held.
    Move,
    /// Maximize the window, or return it to its size before if it is maximized.
    ToggleMaximized,
    /// Minimize the window.
    Minimize,
    /// Close the window, as the desktop's close button would: the app is asked first.
    Close,
    /// Show the desktop's window menu (move, resize, always on top, ...) at a point, in the root surface's coordinates,
    /// as when the title bar is clicked with the secondary button.
    ShowMenu(PhysicalPoint),
}

impl Gui {
    /// Asks the host to do something with the window, such as to close it. Widgets ask during input with
    /// [`InputContext::request_window`]; this is for event handlers, such as a title bar's close button.
    pub fn request_window(&mut self, request: WindowRequest) {
        self.window_requests.push(request);
    }
    /// Takes what the GUI asked of its window since this was last called, in the order it was asked. Hosts call this
    /// after running the events of each input.
    pub fn take_window_requests(&mut self) -> Vec<WindowRequest> {
        std::mem::take(&mut self.window_requests)
    }
}
