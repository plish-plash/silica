//! The clipboard that text fields copy to and paste from.

/// Where text fields copy text to and paste it from. Hosts provide the system clipboard; embedded apps can keep the
/// default [`MemoryClipboard`]. See [`Gui::set_clipboard`](crate::Gui::set_clipboard).
pub trait Clipboard {
    /// The text on the clipboard, or `None` if it holds no text or can't be read.
    fn text(&mut self) -> Option<String>;
    /// Puts `text` on the clipboard. Failures are ignored.
    fn set_text(&mut self, text: &str);
}

/// A clipboard that only the GUI itself can see, for tests and for hosts without a system clipboard.
#[derive(Debug, Default)]
pub struct MemoryClipboard(Option<String>);

impl Clipboard for MemoryClipboard {
    fn text(&mut self) -> Option<String> {
        self.0.clone()
    }
    fn set_text(&mut self, text: &str) {
        self.0 = Some(text.to_string());
    }
}
