use std::{marker::PhantomData, ops::Range};

use euclid::SideOffsets2D;
use glyphon::{
    Attrs, Buffer, Metrics, Shaping, TextArea, TextBounds,
    cosmic_text::{Action, Cursor, Edit, Editor, Motion, Selection, Wrap},
};

use crate::*;

/// Builds a [`TextField`]. Create one with [`TextField::builder`].
///
/// A text field has no text of its own that could name it, so its accessible name is a parameter of
/// [`TextField::builder`], and the handler called when the text changes is a parameter of [`build`](Self::build). The
/// field's minimum width ([`MetricRole::FIELD_MIN_WIDTH`]) and padding ([`MetricRole::FIELD_PADDING`]) come from its
/// [`metric_style`](Builder::metric_style).
///
/// ```no_run
/// # use silica_gui::*;
/// # fn example(gui: &mut Gui) -> WidgetId<TextField> {
/// TextField::builder("Name")
///     .text("Untitled")
///     .build(gui, |_context, text| println!("The name is now {text}"))
/// # }
/// ```
///
/// The type parameter is what kind of field it builds: [`PlainText`] from [`TextField::builder`], or [`Password`] from
/// [`TextField::password_builder`], which can't be multi-line.
#[must_use]
pub struct TextFieldBuilder<K = PlainText> {
    node: NodeBuilder,
    name: String,
    text: String,
    rows: Option<u32>,
    on_submit: Option<EventFn<String, TextField>>,
    on_focus_lost: Option<EventFn<String, TextField>>,
    kind: PhantomData<K>,
}

/// A [`TextFieldBuilder`] for a field that shows its text, single-line or multi-line.
pub struct PlainText;
/// A [`TextFieldBuilder`] for a password field: single-line, showing a mask character for each character of its
/// text, and not letting its text be copied or cut.
pub struct Password;

impl<K> TextFieldBuilder<K> {
    fn new(name: &str) -> Self {
        TextFieldBuilder {
            node: Gui::node_builder()
                .surface(SurfaceRole::FIELD)
                .metric_style(MetricStyle {
                    min_width: Some(MetricRole::FIELD_MIN_WIDTH),
                    padding: Some(MetricRole::FIELD_PADDING),
                    ..Default::default()
                }),
            name: name.to_string(),
            text: String::new(),
            rows: None,
            on_submit: None,
            on_focus_lost: None,
            kind: PhantomData,
        }
    }
    /// Sets the text the field starts with.
    pub fn text(mut self, text: &str) -> Self {
        self.text = text.to_string();
        self
    }
    /// For a single-line field, calls `on_submit` with the text when Enter is pressed. Without it, Enter isn't used
    /// by the field.
    pub fn on_submit<F>(mut self, on_submit: F) -> Self
    where
        F: Fn(EventContext<TextField>, String) + 'static,
    {
        self.on_submit = Some(EventFn::new(on_submit));
        self
    }
    fn build_field<F>(self, gui: &mut Gui, password: bool, on_changed: F) -> WidgetId<TextField>
    where
        F: Fn(EventContext<TextField>, String) + 'static,
    {
        let mut field = TextField::new(gui.font_system(), &self.name, self.rows, on_changed);
        field.on_submit = self.on_submit;
        field.on_focus_lost = self.on_focus_lost;
        if password {
            field.secret = Some(String::new());
        }
        field.set_text(&self.text);
        self.node.build_widget(gui, field)
    }
}

impl TextFieldBuilder<PlainText> {
    /// Makes the field draw no frame, for a widget that frames it, such as a spin box: it has no surface and no
    /// minimum width, and keeps its padding.
    pub(crate) fn frameless(mut self) -> Self {
        self.node = Gui::node_builder().metric_style(MetricStyle {
            padding: Some(MetricRole::FIELD_PADDING),
            ..Default::default()
        });
        self
    }
    /// Calls `on_focus_lost` with the text when the field loses keyboard focus, so that a widget built on it can
    /// commit what was typed.
    pub(crate) fn on_focus_lost<F>(mut self, on_focus_lost: F) -> Self
    where
        F: Fn(EventContext<TextField>, String) + 'static,
    {
        self.on_focus_lost = Some(EventFn::new(on_focus_lost));
        self
    }
    /// Makes the field multi-line: Enter starts a new line, the text wraps to the field's width, and the field is at
    /// least `rows` lines tall and grows with its text. Put it in a scroll area to limit its height; the scroll area
    /// follows the caret.
    pub fn multi_line(mut self, rows: u32) -> Self {
        self.rows = Some(rows.max(1));
        self
    }
    /// Creates the text field, which calls `on_changed` with the new text whenever the user changes it.
    pub fn build<F>(self, gui: &mut Gui, on_changed: F) -> WidgetId<TextField>
    where
        F: Fn(EventContext<TextField>, String) + 'static,
    {
        self.build_field(gui, false, on_changed)
    }
}

impl TextFieldBuilder<Password> {
    /// Creates the password field, which calls `on_changed` with the new text whenever the user changes it.
    pub fn build<F>(self, gui: &mut Gui, on_changed: F) -> WidgetId<TextField>
    where
        F: Fn(EventContext<TextField>, String) + 'static,
    {
        self.build_field(gui, true, on_changed)
    }
}

impl<K> Builder for TextFieldBuilder<K> {
    fn node_builder(&mut self) -> &mut NodeBuilder {
        &mut self.node
    }
}

/// The text and selection of a field, kept for undo.
#[derive(Clone)]
struct Snapshot {
    text: String,
    cursor: Cursor,
    selection: Selection,
}

/// The kind of the last edit, so that a run of edits of the same kind is undone together.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EditKind {
    Typing,
    DeleteBackward,
    DeleteForward,
    /// Anything else (paste, cut, a new line), which is always undone on its own.
    Other,
}

/// Text that an input method is composing, shown in the field at `start` but not part of its text.
struct Preedit {
    start: Cursor,
    len: usize,
}

/// The character a password field shows for each character of its text.
const MASK: char = '\u{2022}';

/// What a password field shows for `text`: a mask character for each of its characters.
fn masked(text: &str) -> String {
    std::iter::repeat_n(MASK, text.chars().count()).collect()
}

/// The byte range of a password field's text `secret` shown by the range `start..end` of its masked buffer, in which
/// each character takes [`MASK`]'s length.
fn secret_range(secret: &str, start: Cursor, end: Cursor) -> Range<usize> {
    let byte = |cursor: Cursor| {
        let index = cursor.index / MASK.len_utf8();
        secret.char_indices().nth(index).map_or(secret.len(), |(byte, _)| byte)
    };
    byte(start)..byte(end)
}

/// What a key or text event did to a field.
#[derive(Default)]
struct Outcome {
    consumed: bool,
    changed: bool,
}

/// An editable text field, single-line or multi-line.
///
/// Create one with [`TextField::builder`]. It is focusable, and while it has the focus it takes text input, including
/// from input methods (IMEs), and keys without Ctrl, Alt or the logo key don't trigger shortcuts.
///
/// - The arrow keys move the caret, by words with Ctrl (Option on macOS), and Shift selects. Home and End go to the
///   start and end of the line, and with Ctrl (Command on macOS) of the text.
/// - Backspace and Delete delete a character, or a word with Ctrl (Option on macOS), or the selection.
/// - Ctrl+A selects everything, Ctrl+C, Ctrl+X and Ctrl+V copy, cut and paste (through [`Gui::clipboard`]), and Ctrl+Z
///   undoes, Ctrl+Shift+Z or Ctrl+Y redo (with Command instead of Ctrl on macOS). Typing is undone a word at a time.
/// - Clicking places the caret, dragging selects, Shift+click extends the selection, double-clicking selects a word and
///   triple-clicking a line.
///
/// A single-line field scrolls horizontally to follow the caret. A multi-line field grows with its text, and asks the
/// scroll areas around it to follow the caret.
///
/// Screen readers see the text as one run per line, with the caret and selection, and can move them.
///
/// A password field, from [`TextField::password_builder`], shows a mask character (•) for each character, and its
/// text can't be copied or cut, only replaced. Since the mask characters make one word, Ctrl+Backspace and a
/// double-click take all of it, which doesn't give away where the words are. Screen readers see it as a password
/// input, with the mask characters as its value.
///
/// The caret doesn't blink yet: hosts have no timers (ROADMAP Phase 4.6).
pub struct TextField {
    name: String,
    /// The minimum number of lines of a multi-line field, or `None` for a single-line field.
    rows: Option<u32>,
    font_system: FontSystem,
    editor: Editor<'static>,
    /// The font ([`FontRole::BODY`]) the buffer was last shaped with, and the scale. The buffer holds its sizes in
    /// physical pixels.
    shaped: Option<Font>,
    scale: ScaleFactor,
    /// The width of the caret and of an input method's underline, in logical pixels, from the theme.
    caret_width: i32,
    /// How far a single-line field's text is scrolled to the left, in physical pixels.
    scroll_x: f32,
    /// The width of the content box at the last layout.
    view_width: f32,
    focused: bool,
    preedit: Option<Preedit>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    last_edit: Option<EditKind>,
    on_changed: EventFn<String, TextField>,
    on_submit: Option<EventFn<String, TextField>>,
    /// Called with the text when the field loses keyboard focus, for a widget built on it.
    on_focus_lost: Option<EventFn<String, TextField>>,
    /// A password field's text. The buffer then holds a mask character for each of its characters, so that editing
    /// works on the buffer as usual, and every change to the text is made to both.
    secret: Option<String>,
    copy: EventFn<String, TextField>,
    paste: EventFn<(), TextField>,
}

impl TextField {
    /// How many edits can be undone.
    const UNDO_LIMIT: usize = 100;

    /// A builder for an empty single-line text field named `name`, which is what assistive technology reads for it,
    /// usually the same as the text next to it.
    pub fn builder(name: &str) -> TextFieldBuilder {
        TextFieldBuilder::new(name)
    }
    /// A builder for an empty password field named `name`: a single-line field that shows a mask character for each
    /// character of its text.
    pub fn password_builder(name: &str) -> TextFieldBuilder<Password> {
        TextFieldBuilder::new(name)
    }
    /// A text field widget. `rows` makes it multi-line, with at least that many lines.
    fn new<F>(font_system: &FontSystem, name: &str, rows: Option<u32>, on_changed: F) -> Self
    where
        F: Fn(EventContext<TextField>, String) + 'static,
    {
        // A placeholder size, replaced by the theme's when the field is first measured.
        let mut buffer = Buffer::new(&mut font_system.borrow_mut(), Metrics::new(1.0, 1.0));
        buffer.set_wrap(if rows.is_some() { Wrap::WordOrGlyph } else { Wrap::None });
        let paste = EventFn::new(|mut context: EventContext<TextField>, ()| {
            let id = context.widget();
            let gui = context.gui();
            let Some(text) = gui.clipboard().text() else {
                return;
            };
            let Some(field) = gui.get_widget_mut(id) else {
                return;
            };
            let outcome = field.insert(&text, EditKind::Other);
            let on_changed = field.on_changed.clone();
            let new_text = field.text();
            if outcome.changed {
                gui.request_layout(id);
                gui.reveal(id);
                context.executor().queue(&on_changed, new_text);
            }
        });
        TextField {
            name: name.to_string(),
            rows,
            font_system: font_system.clone(),
            editor: Editor::new(buffer),
            shaped: None,
            scale: ScaleFactor::identity(),
            caret_width: 1,
            scroll_x: 0.0,
            view_width: 0.0,
            focused: false,
            preedit: None,
            undo: Vec::new(),
            redo: Vec::new(),
            last_edit: None,
            on_changed: EventFn::new(on_changed),
            on_submit: None,
            on_focus_lost: None,
            secret: None,
            copy: EventFn::new(|mut context, text: String| context.gui().clipboard().set_text(&text)),
            paste,
        }
    }

    fn multi_line(&self) -> bool {
        self.rows.is_some()
    }
    /// The text, without the text an input method is composing. Lines are separated by newlines.
    pub fn text(&self) -> String {
        if let Some(secret) = &self.secret {
            return secret.clone();
        }
        self.editor.with_buffer(|buffer| {
            let lines: Vec<String> = buffer
                .lines
                .iter()
                .enumerate()
                .map(|(index, line)| {
                    let mut text = line.text().to_string();
                    if let Some(preedit) = self.preedit.as_ref().filter(|p| p.start.line == index) {
                        text.replace_range(preedit.start.index..preedit.start.index + preedit.len, "");
                    }
                    text
                })
                .collect();
            lines.join("\n")
        })
    }
    /// Replaces the text, puts the caret at its end, and forgets the undo history. The handler isn't called. A
    /// single-line field turns line breaks into spaces.
    pub fn set_text(&mut self, text: &str) {
        self.preedit = None;
        self.set_buffer_text(&self.clean(text));
        self.editor.set_selection(Selection::None);
        self.editor
            .action(&mut self.font_system.borrow_mut(), Action::Motion(Motion::BufferEnd));
        self.undo.clear();
        self.redo.clear();
        self.last_edit = None;
        self.scroll_x = 0.0;
    }
    /// The text a single-line field can hold: line breaks become spaces.
    fn clean(&self, text: &str) -> String {
        if self.multi_line() {
            text.replace("\r\n", "\n")
        } else {
            text.replace("\r\n", " ").replace(['\n', '\r'], " ")
        }
    }
    fn set_buffer_text(&mut self, text: &str) {
        let weight = self.shaped.map_or(400, |font| font.weight);
        let attrs = Attrs::new().weight(glyphon::Weight(weight));
        let shown = match &mut self.secret {
            Some(secret) => {
                *secret = text.to_string();
                masked(text)
            }
            None => text.to_string(),
        };
        self.font_system.load_fallbacks(&shown);
        self.editor.with_buffer_mut(|buffer| {
            buffer.set_text(&shown, &attrs, Shaping::Advanced, None);
        });
    }
    /// What the buffer shows for `text`: the text itself, or for a password field, its mask.
    fn shown(&self, text: &str) -> String {
        if self.secret.is_some() {
            masked(text)
        } else {
            text.to_string()
        }
    }
    /// Deletes the selection, if any, and in a password field puts `text` in its place in the field's text, which
    /// the caller then inserts into the buffer.
    fn replace_selection(&mut self, text: &str) {
        if let Some(secret) = &mut self.secret {
            let cursor = self.editor.cursor();
            let (start, end) = self.editor.selection_bounds().unwrap_or((cursor, cursor));
            secret.replace_range(secret_range(secret, start, end), text);
        }
        self.editor.delete_selection();
    }
    fn snapshot(&self) -> Snapshot {
        Snapshot {
            text: self.text(),
            cursor: self.editor.cursor(),
            selection: self.editor.selection(),
        }
    }
    fn restore(&mut self, snapshot: Snapshot) {
        self.set_buffer_text(&snapshot.text);
        self.editor.set_cursor(snapshot.cursor);
        self.editor.set_selection(snapshot.selection);
    }
    /// Records the state before an edit of `kind`, unless it continues a run of edits of the same kind.
    fn begin_edit(&mut self, kind: EditKind) {
        if kind == EditKind::Other || self.last_edit != Some(kind) {
            self.undo.push(self.snapshot());
            if self.undo.len() > Self::UNDO_LIMIT {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
        self.last_edit = Some(kind);
    }
    fn undo(&mut self) -> bool {
        let Some(snapshot) = self.undo.pop() else {
            return false;
        };
        self.redo.push(self.snapshot());
        self.restore(snapshot);
        self.last_edit = None;
        true
    }
    fn redo(&mut self) -> bool {
        let Some(snapshot) = self.redo.pop() else {
            return false;
        };
        self.undo.push(self.snapshot());
        self.restore(snapshot);
        self.last_edit = None;
        true
    }

    /// Replaces the selection with `text`, as an edit of `kind`.
    fn insert(&mut self, text: &str, kind: EditKind) -> Outcome {
        let text = self.clean(text);
        if text.is_empty() && self.editor.selection_bounds().is_none() {
            return Outcome::default();
        }
        // A word boundary ends a run of typing, so typing is undone a word at a time.
        let kind = if kind == EditKind::Typing && text.chars().any(char::is_whitespace) {
            self.last_edit = None;
            EditKind::Typing
        } else {
            kind
        };
        self.begin_edit(kind);
        self.replace_selection(&text);
        let shown = self.shown(&text);
        self.font_system.load_fallbacks(&shown);
        self.editor.insert_string(&shown, None);
        Outcome {
            consumed: true,
            changed: true,
        }
    }
    /// Deletes the selection, or what `motion` moves over, as an edit of `kind`.
    fn delete(&mut self, motion: Motion, kind: EditKind) -> Outcome {
        let before = self.text();
        self.begin_edit(kind);
        if self.editor.selection_bounds().is_none() {
            self.editor.set_selection(Selection::Normal(self.editor.cursor()));
            self.editor
                .action(&mut self.font_system.borrow_mut(), Action::Motion(motion));
        }
        self.replace_selection("");
        self.editor.set_selection(Selection::None);
        Outcome {
            consumed: true,
            changed: self.text() != before,
        }
    }
    /// Moves the caret by `motion`, extending the selection if `select` is true. Without `select`, Left and Right
    /// collapse a selection to its start or end.
    fn motion(&mut self, motion: Motion, select: bool) {
        self.last_edit = None;
        if select {
            if self.editor.selection() == Selection::None {
                self.editor.set_selection(Selection::Normal(self.editor.cursor()));
            }
        } else if let Some((start, end)) = self.editor.selection_bounds() {
            self.editor.set_selection(Selection::None);
            match motion {
                Motion::Left | Motion::Previous => return self.editor.set_cursor(start),
                Motion::Right | Motion::Next => return self.editor.set_cursor(end),
                _ => {}
            }
        }
        self.editor
            .action(&mut self.font_system.borrow_mut(), Action::Motion(motion));
    }
    fn select_all(&mut self) {
        self.last_edit = None;
        let mut font_system = self.font_system.borrow_mut();
        self.editor
            .action(&mut font_system, Action::Motion(Motion::BufferStart));
        self.editor.set_selection(Selection::Normal(self.editor.cursor()));
        self.editor.action(&mut font_system, Action::Motion(Motion::BufferEnd));
    }

    /// Shows `text` from an input method at the caret, replacing the previous preedit, with the caret at `cursor`.
    fn set_preedit(&mut self, text: &str, cursor: Option<(usize, usize)>) {
        self.remove_preedit();
        let text = text.replace(['\n', '\r'], " ");
        if text.is_empty() {
            return;
        }
        if self.editor.selection_bounds().is_some() {
            // Composing replaces the selection.
            self.begin_edit(EditKind::Other);
            self.replace_selection("");
        }
        let caret = cursor.map_or(text.len(), |(start, _)| start.min(text.len()));
        // A password field masks what is being composed too, with the caret after the same characters.
        let caret = self.shown(text.get(..caret).unwrap_or(&text)).len();
        let text = self.shown(&text);
        self.font_system.load_fallbacks(&text);
        let start = self.editor.cursor();
        self.editor.insert_at(start, &text, None);
        self.editor.set_cursor(Cursor::new(start.line, start.index + caret));
        self.preedit = Some(Preedit { start, len: text.len() });
    }
    fn remove_preedit(&mut self) {
        if let Some(preedit) = self.preedit.take() {
            let end = Cursor::new(preedit.start.line, preedit.start.index + preedit.len);
            self.editor.delete_range(preedit.start, end);
            self.editor.set_cursor(preedit.start);
        }
    }

    /// Handles a key event while focused.
    fn key(&mut self, key: &KeyInput, context: &mut InputContext) -> Outcome {
        let consumed = Outcome {
            consumed: true,
            changed: false,
        };
        if !key.pressed || self.preedit.is_some() {
            // While composing, the input method handles keys.
            return Outcome {
                consumed: self.preedit.is_some(),
                changed: false,
            };
        }
        let mods = key.modifiers;
        let shift = mods.shift;
        let base = Modifiers { shift: false, ..mods };
        let command = base == Modifiers::COMMAND;
        let word = base == Modifiers::WORD;
        let plain = base == Modifiers::NONE;
        let multi_line = self.multi_line();
        match key.key {
            Key::ArrowLeft | Key::ArrowRight if plain || word => {
                let left = key.key == Key::ArrowLeft;
                let motion = match (left, word) {
                    (true, false) => Motion::Left,
                    (false, false) => Motion::Right,
                    (true, true) => Motion::LeftWord,
                    (false, true) => Motion::RightWord,
                };
                self.motion(motion, shift);
                consumed
            }
            Key::ArrowUp | Key::ArrowDown if plain && multi_line => {
                let motion = if key.key == Key::ArrowUp {
                    Motion::Up
                } else {
                    Motion::Down
                };
                self.motion(motion, shift);
                consumed
            }
            Key::Home | Key::End if plain || command => {
                let motion = match (key.key == Key::Home, command) {
                    (true, false) => Motion::Home,
                    (false, false) => Motion::End,
                    (true, true) => Motion::BufferStart,
                    (false, true) => Motion::BufferEnd,
                };
                self.motion(motion, shift);
                consumed
            }
            Key::Backspace if plain || word => {
                let motion = if word { Motion::PreviousWord } else { Motion::Previous };
                self.delete(motion, EditKind::DeleteBackward)
            }
            Key::Delete if plain || word => {
                let motion = if word { Motion::NextWord } else { Motion::Next };
                self.delete(motion, EditKind::DeleteForward)
            }
            Key::Enter if plain && !shift && multi_line => self.insert("\n", EditKind::Other),
            Key::Enter if plain && !shift => match &self.on_submit {
                Some(on_submit) => {
                    context.queue(on_submit, self.text());
                    consumed
                }
                None => Outcome::default(),
            },
            Key::A if command && !shift => {
                self.select_all();
                consumed
            }
            // A password can't be copied or cut, so that it doesn't end up on the clipboard.
            Key::C | Key::X if command && !shift && self.secret.is_some() => consumed,
            Key::C | Key::X if command && !shift => {
                let Some(selected) = self.editor.copy_selection() else {
                    return consumed;
                };
                context.queue(&self.copy, selected);
                if key.key == Key::X {
                    self.delete(Motion::Next, EditKind::Other)
                } else {
                    consumed
                }
            }
            Key::V if command && !shift => {
                context.queue(&self.paste, ());
                consumed
            }
            Key::Z if command => Outcome {
                consumed: true,
                changed: if shift { self.redo() } else { self.undo() },
            },
            Key::Y if command && !shift => Outcome {
                consumed: true,
                changed: self.redo(),
            },
            // Keys that type text: the text comes in its own event, and the key itself does nothing else.
            _ if plain && typing_key(key.key) => consumed,
            _ => Outcome::default(),
        }
    }

    /// The position of the text's top left corner, in layout coordinates, for a field whose content box is `content`.
    fn text_origin(&self, content: PhysicalRect) -> (f32, f32) {
        let top = if self.multi_line() {
            content.min_y() as f32
        } else {
            // A single line is centered vertically.
            content.min_y() as f32 + ((content.height() as f32 - self.line_height()) / 2.0).max(0.0)
        };
        (content.min_x() as f32 - self.scroll_x, top)
    }
    pub(crate) fn line_height(&self) -> f32 {
        self.editor.with_buffer(|buffer| buffer.metrics().line_height)
    }
    /// The caret, relative to the text's top left corner.
    fn caret(&mut self) -> Option<(f32, f32)> {
        self.editor.shape_as_needed(&mut self.font_system.borrow_mut(), false);
        self.editor.cursor_position().map(|(x, y)| (x as f32, y as f32))
    }
    fn caret_rect(&self, area: &Area) -> PhysicalRect {
        let (left, top) = self.text_origin(area.content_rect);
        let (x, y) = self.editor.cursor_position().unwrap_or((0, 0));
        PhysicalRect::new(
            PhysicalPoint::new((left + x as f32).round() as i32, (top + y as f32).round() as i32),
            PhysicalSize::new(
                self.caret_width.to_physical(self.scale),
                self.line_height().ceil() as i32,
            ),
        )
    }
    /// Scrolls a single-line field's text so that the caret is visible.
    fn follow_caret(&mut self) {
        if self.multi_line() {
            return;
        }
        let Some((x, _)) = self.caret() else {
            return;
        };
        let caret_width = self.caret_width.to_physical(self.scale) as f32;
        let text_width = self.editor.with_buffer(|buffer| buffer.text_size().width) as f32;
        let max_scroll = (text_width + caret_width - self.view_width).max(0.0);
        if x < self.scroll_x {
            self.scroll_x = x;
        } else if x + caret_width > self.scroll_x + self.view_width {
            self.scroll_x = x + caret_width - self.view_width;
        }
        self.scroll_x = self.scroll_x.clamp(0.0, max_scroll);
    }
    /// The rectangles to draw for the selection (`false`) and the underline of an input method's preedit (`true`), in
    /// layout coordinates, for a field whose content box is `content`. The selection is only drawn while focused.
    pub(crate) fn highlights(&self, content: PhysicalRect) -> Vec<(PhysicalRect, bool)> {
        let (left, top) = self.text_origin(content);
        let rect = |x: f32, y: f32, width: f32, height: f32| {
            PhysicalRect::new(
                PhysicalPoint::new((left + x).floor() as i32, (top + y).floor() as i32),
                PhysicalSize::new(width.ceil() as i32, height.ceil() as i32),
            )
        };
        let selection = self.editor.selection_bounds().filter(|_| self.focused);
        let preedit = self
            .preedit
            .as_ref()
            .map(|p| (p.start, Cursor::new(p.start.line, p.start.index + p.len)));
        let underline = self.caret_width.to_physical(self.scale) as f32;
        let mut highlights = Vec::new();
        self.editor.with_buffer(|buffer| {
            for run in buffer.layout_runs() {
                // A bug in cosmic-text 0.19: `LayoutRun::highlight` treats every line outside the range as selected
                // (it only compares positions on the start and end lines), although its docs say it returns nothing
                // for them. So lines outside the range are left out here. When upgrading cosmic-text, check whether
                // it is fixed; this filter is harmless either way. `selection_highlights_only_selected_lines` tests it.
                let on_lines = |start: Cursor, end: Cursor| (start.line..=end.line).contains(&run.line_i);
                if let Some((start, end)) = selection.filter(|(start, end)| on_lines(*start, *end)) {
                    for (x, width) in run.highlight(start, end) {
                        highlights.push((rect(x, run.line_top, width, run.line_height), false));
                    }
                }
                if let Some((start, end)) = preedit.filter(|(start, end)| on_lines(*start, *end)) {
                    for (x, width) in run.highlight(start, end) {
                        let y = run.line_top + run.line_height - underline;
                        highlights.push((rect(x, y, width, underline), true));
                    }
                }
            }
        });
        highlights
    }
    /// The point in the text, relative to its top left corner, under the pointer.
    fn hit_point(&self, input: &GuiInput, area: &Area) -> (i32, i32) {
        let (left, top) = self.text_origin(area.content_rect);
        (
            (input.pointer.x as f32 - left).round() as i32,
            (input.pointer.y as f32 - top).round() as i32,
        )
    }
}

/// One line of a field's text as it is shown, for screen readers (AccessKit's text runs).
struct TextRun {
    /// The line of the buffer, which can be shown as several runs when it wraps.
    line: usize,
    /// The bytes of the line in the run.
    start: usize,
    end: usize,
    /// The text, with a newline at the end if the line ends here and isn't the last one.
    value: String,
    /// The length in bytes of each character (grapheme), including the newline.
    lengths: Vec<u8>,
    /// Where each character starts and how wide it is, relative to the start of the run.
    positions: Vec<f32>,
    widths: Vec<f32>,
    /// The characters that start words.
    word_starts: Vec<u8>,
    top: f32,
    height: f32,
    width: f32,
}

impl TextField {
    /// The text as runs, one for each line as shown, covering all of the text in order.
    fn text_runs(&self) -> Vec<TextRun> {
        use unicode_segmentation::UnicodeSegmentation;
        self.editor.with_buffer(|buffer| {
            let line_count = buffer.lines.len();
            let layout_runs: Vec<_> = buffer.layout_runs().collect();
            let mut runs = Vec::new();
            for (index, run) in layout_runs.iter().enumerate() {
                let line_text = buffer.lines[run.line_i].text();
                let first = index == 0 || layout_runs[index - 1].line_i != run.line_i;
                let last_in_line = layout_runs.get(index + 1).is_none_or(|next| next.line_i != run.line_i);
                let start_of = |run: &glyphon::LayoutRun| run.glyphs.iter().map(|g| g.start).min();
                let start = if first { 0 } else { start_of(run).unwrap_or(0) };
                let end = if last_in_line {
                    line_text.len()
                } else {
                    start_of(&layout_runs[index + 1]).unwrap_or(line_text.len())
                };
                let newline = last_in_line && run.line_i + 1 < line_count;
                let mut value = line_text[start..end].to_string();
                if newline {
                    value.push('\n');
                }
                let mut lengths = Vec::new();
                let mut positions = Vec::new();
                let mut word_starts = Vec::new();
                let mut offset = 0;
                let mut previous_space = true;
                for (character, grapheme) in value.graphemes(true).enumerate() {
                    let is_space = grapheme.chars().all(char::is_whitespace);
                    if !is_space && previous_space && character > 0 {
                        word_starts.push(character.min(u8::MAX as usize) as u8);
                    }
                    previous_space = is_space;
                    lengths.push(grapheme.len().min(u8::MAX as usize) as u8);
                    let x = run
                        .cursor_position(&Cursor::new(run.line_i, start + offset))
                        .unwrap_or(run.line_w);
                    positions.push(x);
                    offset += grapheme.len();
                }
                let widths = (0..positions.len())
                    .map(|i| {
                        let next = positions.get(i + 1).copied().unwrap_or(run.line_w);
                        (next - positions[i]).max(0.0)
                    })
                    .collect();
                runs.push(TextRun {
                    line: run.line_i,
                    start,
                    end,
                    value,
                    lengths,
                    positions,
                    widths,
                    word_starts,
                    top: run.line_top,
                    height: run.line_height,
                    width: run.line_w,
                });
            }
            runs
        })
    }
}

/// The run and the character in it where `cursor` is. At the end of a line that ends with a newline, that is the
/// newline; where a wrapped line continues, it is the start of the next run.
fn position_in_runs(runs: &[TextRun], cursor: Cursor) -> Option<(usize, usize)> {
    let index = runs.iter().position(|run| {
        run.line == cursor.line
            && cursor.index >= run.start
            && (cursor.index < run.end || (cursor.index == run.end && !runs_continue(runs, run)))
    })?;
    let run = &runs[index];
    let mut bytes = run.start;
    let mut character = 0;
    for length in &run.lengths {
        if bytes >= cursor.index {
            break;
        }
        bytes += *length as usize;
        character += 1;
    }
    Some((index, character))
}

/// Whether the line of `run` continues in a later run.
fn runs_continue(runs: &[TextRun], run: &TextRun) -> bool {
    runs.iter()
        .any(|other| other.line == run.line && other.start > run.start)
}

/// Whether a key without modifiers types text, rather than doing something else.
fn typing_key(key: Key) -> bool {
    !matches!(
        key,
        Key::Enter
            | Key::Escape
            | Key::Tab
            | Key::Insert
            | Key::PageUp
            | Key::PageDown
            | Key::ArrowUp
            | Key::ArrowDown
            | Key::F1
            | Key::F2
            | Key::F3
            | Key::F4
            | Key::F5
            | Key::F6
            | Key::F7
            | Key::F8
            | Key::F9
            | Key::F10
            | Key::F11
            | Key::F12
    )
}

impl Widget for TextField {
    fn theme_changed(&mut self, theme: &Theme) {
        // Shape the text again, with the new theme's fonts and font sizes, keeping the caret and selection.
        self.font_system = theme.font_system().clone();
        self.shaped = None;
        let (cursor, selection) = (self.editor.cursor(), self.editor.selection());
        self.set_buffer_text(&self.text());
        self.editor.set_cursor(cursor);
        self.editor.set_selection(selection);
    }
    fn measure(&mut self, available_space: PhysicalSizeLimit, context: &mut MeasureContext) -> PhysicalSize {
        let scale = context.scale();
        let theme = context.theme();
        let font = crate::theme::font(theme, FontRole::BODY);
        self.caret_width = theme.metric(MetricRole::CARET_WIDTH).unwrap_or(1.0).round() as i32;
        if scale != self.scale || Some(font) != self.shaped {
            let weight_changed = self.shaped.map_or(400, |shaped| shaped.weight) != font.weight;
            self.scale = scale;
            self.shaped = Some(font);
            if weight_changed {
                // Set the text again in the new weight, keeping the caret and selection.
                let (cursor, selection) = (self.editor.cursor(), self.editor.selection());
                self.set_buffer_text(&self.text());
                self.editor.set_cursor(cursor);
                self.editor.set_selection(selection);
            }
            let metrics = Metrics::new(font.size.to_physical(scale), font.line_height.to_physical(scale));
            self.editor.with_buffer_mut(|buffer| buffer.set_metrics(metrics));
        }
        let line_height = self.line_height();
        match self.rows {
            None => PhysicalSize::new(0, line_height.ceil() as i32),
            Some(rows) => {
                let width = available_space.width.bound();
                self.editor
                    .with_buffer_mut(|buffer| buffer.set_size(width.map(|w| w as f32), None));
                self.editor.shape_as_needed(&mut self.font_system.borrow_mut(), false);
                let text_height = self.editor.with_buffer(|buffer| buffer.text_size().height);
                let height = (rows as f32 * line_height).ceil() as i32;
                PhysicalSize::new(width.unwrap_or(0), height.max(text_height))
            }
        }
    }
    fn layout(&mut self, area: &Area) {
        self.view_width = area.content_rect.width() as f32;
        if self.multi_line() {
            self.editor
                .with_buffer_mut(|buffer| buffer.set_size(Some(self.view_width), None));
        }
        self.follow_caret();
    }
    fn input(&mut self, input: &GuiInput, context: &mut InputContext) -> InputAction {
        let area = context.area();
        let before_cursor = (self.editor.cursor(), self.editor.selection());
        let outcome = match &input.event {
            InputKind::Key(key) if input.focused => self.key(key, context),
            InputKind::Text(text) if input.focused => {
                self.remove_preedit();
                self.insert(text, EditKind::Typing)
            }
            InputKind::Preedit { text, cursor } if input.focused => {
                self.set_preedit(text, *cursor);
                context.request_layout();
                Outcome {
                    consumed: true,
                    changed: false,
                }
            }
            InputKind::PointerDown {
                button: PointerButton::Primary,
                clicks,
            } if input.pointer_over(area.content_rect) || input.pointer_over(area.background_rect) => {
                self.remove_preedit();
                self.last_edit = None;
                let (x, y) = self.hit_point(input, area);
                let action = match clicks {
                    1 if input.modifiers.shift => {
                        if self.editor.selection() == Selection::None {
                            self.editor.set_selection(Selection::Normal(self.editor.cursor()));
                        }
                        Action::Drag { x, y }
                    }
                    1 => Action::Click { x, y },
                    2 => Action::DoubleClick { x, y },
                    _ => Action::TripleClick { x, y },
                };
                self.editor.action(&mut self.font_system.borrow_mut(), action);
                Outcome {
                    consumed: true,
                    changed: false,
                }
            }
            InputKind::PointerMove if input.captured => {
                let (x, y) = self.hit_point(input, area);
                self.editor
                    .action(&mut self.font_system.borrow_mut(), Action::Drag { x, y });
                Outcome {
                    consumed: true,
                    changed: false,
                }
            }
            event if event.is_pointer() && (input.pointer_over(area.background_rect) || input.captured) => Outcome {
                consumed: true,
                changed: false,
            },
            _ => Outcome::default(),
        };
        let moved = (self.editor.cursor(), self.editor.selection()) != before_cursor;
        if outcome.changed {
            context.queue(&self.on_changed, self.text());
            context.request_layout();
        }
        if outcome.changed || moved {
            self.follow_caret();
            context.request_redraw();
            context.request_reveal();
        }
        if outcome.consumed {
            InputAction::Block
        } else {
            InputAction::Pass
        }
    }
    fn draw(&mut self, context: &mut DrawContext) {
        let area = context.area();
        let renderer = context.renderer();
        let foreground = renderer.foreground();
        let selection = renderer.color(ColorRole::SELECTION);
        let content = area.content_rect;
        let caret = self.caret();
        let (left, top) = self.text_origin(content);
        renderer.push_scroll_area(content, PhysicalVector::zero());
        let highlights = self.highlights(content);
        let rect = |x: f32, y: f32, width: f32, height: f32| {
            PhysicalRect::new(
                PhysicalPoint::new((left + x).floor() as i32, (top + y).floor() as i32),
                PhysicalSize::new(width.ceil() as i32, height.ceil() as i32),
            )
        };
        let fill = |renderer: &mut GuiRenderer, rect: PhysicalRect, color: Rgba| {
            renderer.draw_theme_quad(render::Quad {
                rect: rect.to_box2d(),
                uv: GuiRenderer::UV_WHITE,
                color,
            })
        };
        for (rect, _) in highlights.iter().filter(|(_, underline)| !underline) {
            fill(renderer, *rect, selection);
        }
        let default_color = glyphon::Color(foreground.into());
        self.editor.with_buffer(|buffer| {
            renderer.draw_text([TextArea {
                buffer,
                left,
                top,
                scale: 1.0,
                bounds: TextBounds {
                    left: content.min_x(),
                    top: content.min_y(),
                    right: content.max_x(),
                    bottom: content.max_y(),
                },
                default_color,
                custom_glyphs: &[],
            }]);
        });
        for (rect, _) in highlights.iter().filter(|(_, underline)| *underline) {
            fill(renderer, *rect, foreground);
        }
        if self.focused
            && let Some((x, y)) = caret
        {
            let width = self.caret_width.to_physical(self.scale) as f32;
            fill(renderer, rect(x, y, width, self.line_height()), foreground);
        }
        renderer.pop_scroll_area();
    }
    fn focus_role(&self) -> VisualRole {
        VisualRole::FOCUS_SQUARE_FIELD
    }
    fn focusable(&self) -> bool {
        true
    }
    fn focus_changed(&mut self, focused: bool, context: &mut FocusContext) {
        self.focused = focused;
        if !focused && let Some(on_focus_lost) = &self.on_focus_lost {
            context.queue(on_focus_lost, self.text());
        }
        if !focused {
            self.remove_preedit();
            self.last_edit = None;
        }
    }
    fn text_input_area(&self, area: &Area) -> Option<PhysicalRect> {
        Some(self.caret_rect(area))
    }
    fn reveal_rect(&self, area: &Area) -> PhysicalRect {
        if self.multi_line() {
            // The caret's line, with as much of the field's padding and border as there is around it, so that the
            // first and last lines are shown with the field's edge.
            let caret = self.caret_rect(area);
            let frame = area.border_rect();
            let edges = SideOffsets2D::new(
                area.content_rect.min_y() - frame.min_y(),
                0,
                frame.max_y() - area.content_rect.max_y(),
                0,
            );
            caret.outer_rect(edges).intersection(&frame).unwrap_or(caret)
        } else {
            area.border_rect()
        }
    }
    fn cursor(&self, _pointer: PhysicalPoint, _area: &Area) -> CursorIcon {
        CursorIcon::Text
    }
    fn accessibility(
        &self,
        node: &mut accessibility::accesskit::Node,
        context: &mut accessibility::AccessibilityContext,
    ) {
        use accessibility::accesskit::{Action as AccessAction, Node as AccessNode, Role, TextPosition, TextSelection};
        node.set_role(if self.secret.is_some() {
            Role::PasswordInput
        } else if self.multi_line() {
            Role::MultilineTextInput
        } else {
            Role::TextInput
        });
        node.set_label(self.name.as_str());
        // A password field's value is its mask, as is the text in its runs.
        node.set_value(self.shown(&self.text()));
        node.add_action(AccessAction::SetValue);
        node.add_action(AccessAction::SetTextSelection);
        // One text run per line as shown, so that screen readers can read by character, word and line, and follow the
        // caret.
        let (left, top) = self.text_origin(context.area().content_rect);
        let runs = self.text_runs();
        for run in &runs {
            let mut access = AccessNode::new(Role::TextRun);
            let bounds = PhysicalRect::new(
                PhysicalPoint::new(left.floor() as i32, (top + run.top).floor() as i32),
                PhysicalSize::new(run.width.ceil() as i32, run.height.ceil() as i32),
            );
            access.set_bounds(context.bounds(bounds));
            access.set_value(run.value.as_str());
            access.set_character_lengths(run.lengths.clone());
            access.set_character_positions(run.positions.clone());
            access.set_character_widths(run.widths.clone());
            access.set_word_starts(run.word_starts.clone());
            context.add_child(access);
        }
        let position = |cursor: Cursor| {
            let (run, character_index) = position_in_runs(&runs, cursor)?;
            Some(TextPosition {
                node: context.child_id(run),
                character_index,
            })
        };
        let focus = self.editor.cursor();
        let anchor = match self.editor.selection_bounds() {
            Some((start, end)) if start == focus => end,
            Some((start, _)) => start,
            None => focus,
        };
        if let (Some(anchor), Some(focus)) = (position(anchor), position(focus)) {
            node.set_text_selection(TextSelection { anchor, focus });
        }
    }
    fn accessibility_action(
        &mut self,
        request: &accessibility::accesskit::ActionRequest,
        context: &mut InputContext,
    ) -> bool {
        use accessibility::accesskit::{Action as AccessAction, ActionData};
        match (request.action, &request.data) {
            (AccessAction::SetValue, Some(ActionData::Value(value))) => {
                self.remove_preedit();
                self.select_all();
                if self.insert(value, EditKind::Other).changed {
                    context.queue(&self.on_changed, self.text());
                    context.request_layout();
                }
                true
            }
            (AccessAction::SetTextSelection, Some(ActionData::SetTextSelection(selection))) => {
                let runs = self.text_runs();
                let cursor = |position: &accessibility::accesskit::TextPosition| {
                    let run = runs.get(accessibility::AccessibilityContext::child_index(position.node)?)?;
                    let bytes: usize = run
                        .lengths
                        .iter()
                        .take(position.character_index)
                        .map(|l| *l as usize)
                        .sum();
                    Some(Cursor::new(run.line, (run.start + bytes).min(run.end)))
                };
                let (Some(anchor), Some(focus)) = (cursor(&selection.anchor), cursor(&selection.focus)) else {
                    return false;
                };
                self.remove_preedit();
                self.last_edit = None;
                self.editor.set_selection(if anchor == focus {
                    Selection::None
                } else {
                    Selection::Normal(anchor)
                });
                self.editor.set_cursor(focus);
                self.follow_caret();
                context.request_redraw();
                context.request_reveal();
                true
            }
            _ => false,
        }
    }
}
impl WidgetId<TextField> {
    /// The text. Empty if the field has been deleted.
    pub fn text(&self, gui: &Gui) -> String {
        gui.get_widget(*self).map(|field| field.text()).unwrap_or_default()
    }
    /// Replaces the text, puts the caret at its end, and forgets the undo history, without calling the handler. Does
    /// nothing if the field has been deleted.
    pub fn set_text(&self, gui: &mut Gui, text: &str) {
        if let Some(field) = gui.get_widget_mut(*self) {
            field.set_text(text);
            gui.request_layout(*self);
        }
    }
}
