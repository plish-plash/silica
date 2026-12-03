//! The system clipboard.

/// The system clipboard, for [`Gui::set_clipboard`](silica_gui::Gui::set_clipboard). [`run`](crate::run) installs it.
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
