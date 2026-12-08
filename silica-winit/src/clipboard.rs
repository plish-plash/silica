//! The system clipboard.

/// The system clipboard, for [`Gui::set_clipboard`](silica_gui::Gui::set_clipboard). [`run`](crate::run) installs it.
///
/// It holds text only. On Linux under Wayland, it needs a compositor with the data control protocol (most have it);
/// elsewhere it uses the platform's clipboard. On Linux and the BSDs it has the primary selection too, under Wayland
/// only if the compositor's data control protocol does. If the clipboard can't be opened, reading it gives nothing and
/// writing to it does nothing.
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
    #[cfg(any(
        target_os = "linux",
        target_os = "dragonfly",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd"
    ))]
    fn primary_text(&mut self) -> Option<String> {
        use arboard::{GetExtLinux, LinuxClipboardKind};
        self.0
            .as_mut()?
            .get()
            .clipboard(LinuxClipboardKind::Primary)
            .text()
            .ok()
    }
    #[cfg(any(
        target_os = "linux",
        target_os = "dragonfly",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd"
    ))]
    fn set_primary_text(&mut self, text: &str) {
        use arboard::{LinuxClipboardKind, SetExtLinux};
        if let Some(clipboard) = self.0.as_mut()
            && let Err(error) = clipboard.set().clipboard(LinuxClipboardKind::Primary).text(text)
        {
            // Every selection sets it, so a compositor without it would fill the log.
            log::debug!("can't set the primary selection: {error}");
        }
    }
}
