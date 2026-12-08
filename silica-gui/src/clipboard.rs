//! The clipboard that text fields copy to and paste from.

/// Where text fields copy text to and paste it from. Hosts provide the system clipboard; embedded apps can keep the
/// default [`MemoryClipboard`]. See [`Gui::set_clipboard`](crate::Gui::set_clipboard).
pub trait Clipboard {
    /// The text on the clipboard, or `None` if it holds no text or can't be read.
    fn text(&mut self) -> Option<String>;
    /// Puts `text` on the clipboard. Failures are ignored.
    fn set_text(&mut self, text: &str);
    /// The text of the primary selection: on Linux, what was last selected in any app, which a middle click pastes.
    /// `None` if it holds no text, or the host has no primary selection, as the default doesn't.
    fn primary_text(&mut self) -> Option<String> {
        None
    }
    /// Makes `text` the primary selection, as selecting it does. The default does nothing, for hosts without one.
    fn set_primary_text(&mut self, text: &str) {
        let _ = text;
    }
}

/// A clipboard and primary selection that only the GUI itself can see, for tests and for hosts without a system
/// clipboard.
#[derive(Debug, Default)]
pub struct MemoryClipboard {
    text: Option<String>,
    primary: Option<String>,
}

impl Clipboard for MemoryClipboard {
    fn text(&mut self) -> Option<String> {
        self.text.clone()
    }
    fn set_text(&mut self, text: &str) {
        self.text = Some(text.to_string());
    }
    fn primary_text(&mut self) -> Option<String> {
        self.primary.clone()
    }
    fn set_primary_text(&mut self, text: &str) {
        self.primary = Some(text.to_string());
    }
}
