//! Keyboard shortcuts: a typed key plus modifiers.

/// A key that a [`Shortcut`] can use.
///
/// Keys are named, not characters, so a shortcut doesn't depend on the text a key produces: Shift or Ctrl don't change
/// it. Hosts choose how to map their keys. `silica-window` maps letters and digits by the keyboard layout where it can,
/// so Ctrl+Z is the key labeled Z, and everything else by its position.
#[allow(missing_docs)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
    I,
    J,
    K,
    L,
    M,
    N,
    O,
    P,
    Q,
    R,
    S,
    T,
    U,
    V,
    W,
    X,
    Y,
    Z,
    Digit0,
    Digit1,
    Digit2,
    Digit3,
    Digit4,
    Digit5,
    Digit6,
    Digit7,
    Digit8,
    Digit9,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    Enter,
    Escape,
    Tab,
    Space,
    Backspace,
    Delete,
    Insert,
    Home,
    End,
    PageUp,
    PageDown,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    /// `-` on a US keyboard.
    Minus,
    /// `=` on a US keyboard.
    Equal,
    /// `,` on a US keyboard.
    Comma,
    /// `.` on a US keyboard.
    Period,
    /// `/` on a US keyboard.
    Slash,
    /// `\` on a US keyboard.
    Backslash,
    /// `;` on a US keyboard.
    Semicolon,
    /// `'` on a US keyboard.
    Quote,
    /// `` ` `` on a US keyboard.
    Backquote,
    /// `[` on a US keyboard.
    BracketLeft,
    /// `]` on a US keyboard.
    BracketRight,
}

impl Key {
    /// The letter key for an ASCII letter, in either case, or the digit key for an ASCII digit. `None` for anything
    /// else.
    pub fn from_alphanumeric(c: char) -> Option<Key> {
        const LETTERS: [Key; 26] = [
            Key::A,
            Key::B,
            Key::C,
            Key::D,
            Key::E,
            Key::F,
            Key::G,
            Key::H,
            Key::I,
            Key::J,
            Key::K,
            Key::L,
            Key::M,
            Key::N,
            Key::O,
            Key::P,
            Key::Q,
            Key::R,
            Key::S,
            Key::T,
            Key::U,
            Key::V,
            Key::W,
            Key::X,
            Key::Y,
            Key::Z,
        ];
        const DIGITS: [Key; 10] = [
            Key::Digit0,
            Key::Digit1,
            Key::Digit2,
            Key::Digit3,
            Key::Digit4,
            Key::Digit5,
            Key::Digit6,
            Key::Digit7,
            Key::Digit8,
            Key::Digit9,
        ];
        match c.to_ascii_lowercase() {
            c @ 'a'..='z' => Some(LETTERS[(c as u8 - b'a') as usize]),
            c @ '0'..='9' => Some(DIGITS[(c as u8 - b'0') as usize]),
            _ => None,
        }
    }
}

/// The modifier keys held during a key press.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Modifiers {
    /// Either Shift key.
    pub shift: bool,
    /// Either Control key.
    pub ctrl: bool,
    /// Either Alt key (Option on macOS).
    pub alt: bool,
    /// Either logo key (Command on macOS, the Windows key on Windows, Super on Linux).
    pub logo: bool,
}

impl Modifiers {
    /// No modifiers.
    pub const NONE: Modifiers = Modifiers {
        shift: false,
        ctrl: false,
        alt: false,
        logo: false,
    };
    /// Shift only.
    pub const SHIFT: Modifiers = Modifiers {
        shift: true,
        ..Self::NONE
    };
    /// Control only.
    pub const CTRL: Modifiers = Modifiers {
        ctrl: true,
        ..Self::NONE
    };
    /// Alt only.
    pub const ALT: Modifiers = Modifiers {
        alt: true,
        ..Self::NONE
    };
    /// The logo key only.
    pub const LOGO: Modifiers = Modifiers {
        logo: true,
        ..Self::NONE
    };
    /// The platform's modifier for commands: Command on macOS, Control elsewhere. Use this for shortcuts such as
    /// Save or Undo, so they follow the platform's convention.
    pub const COMMAND: Modifiers = if cfg!(target_os = "macos") {
        Self::LOGO
    } else {
        Self::CTRL
    };

    /// The platform's modifier for moving and deleting by word in text: Option (Alt) on macOS, Control elsewhere.
    pub const WORD: Modifiers = if cfg!(target_os = "macos") {
        Self::ALT
    } else {
        Self::CTRL
    };

    /// The modifiers in either `self` or `other`: `Modifiers::COMMAND.with(Modifiers::SHIFT)`.
    pub const fn with(self, other: Modifiers) -> Modifiers {
        Modifiers {
            shift: self.shift || other.shift,
            ctrl: self.ctrl || other.ctrl,
            alt: self.alt || other.alt,
            logo: self.logo || other.logo,
        }
    }
}

/// A keyboard shortcut: a key pressed with exactly these modifiers.
///
/// ```
/// # use silica_gui::*;
/// let save = Shortcut::new(Modifiers::COMMAND, Key::S);
/// let save_as = Shortcut::new(Modifiers::COMMAND.with(Modifiers::SHIFT), Key::S);
/// assert_ne!(save, save_as);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Shortcut {
    /// The modifiers that must be held. Any other modifier being held means the shortcut doesn't match.
    pub modifiers: Modifiers,
    /// The key.
    pub key: Key,
}

impl Shortcut {
    /// `key` pressed with `modifiers`.
    pub const fn new(modifiers: Modifiers, key: Key) -> Self {
        Shortcut { modifiers, key }
    }
    /// `key` pressed with no modifiers.
    pub const fn key(key: Key) -> Self {
        Shortcut {
            modifiers: Modifiers::NONE,
            key,
        }
    }
    /// Whether `key` triggers the shortcut: it is the key going down, with exactly these modifiers. Repeats of a held
    /// key don't trigger it again.
    pub fn matches(&self, key: &crate::KeyInput) -> bool {
        key.pressed && !key.repeat && key.key == self.key && key.modifiers == self.modifiers
    }
}
