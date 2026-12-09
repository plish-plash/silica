//! The example's app, on platforms with Wayland.

use std::{cell::Cell, collections::HashMap, rc::Rc};

use silica_app::{App, AppContext, MessageSender, WindowId, WindowOptions};
use silica_gui::*;

/// The files each window lists.
const FILES: [&str; 8] = [
    "Budget.ods",
    "Holiday.jpg",
    "Map.png",
    "Notes.txt",
    "Recipe.md",
    "Report.pdf",
    "Slides.odp",
    "Song.ogg",
];

/// A window's list of files.
type FileList = WidgetId<ListView<String, MultipleSelection>>;

/// What the windows' handlers ask the app to do.
enum Message {
    SetTitle(String),
    SetMaximized(bool),
    SetFullscreen(bool),
    NewWindow,
    /// Asks whether to delete the files selected in a window, named here.
    Confirm(WindowId, Vec<String>),
    /// Deletes the files the dialog asked about.
    DeleteFiles,
    CloseDialog,
}

#[derive(Default)]
struct Demo {
    sender: Option<MessageSender<Message>>,
    main: Option<WindowId>,
    /// Each window's list of files. Handles hold a `Gui`'s node, so they stay in the app, and messages, which must be
    /// `Send`, name windows instead.
    files: HashMap<WindowId, FileList>,
    /// The open dialog, and the window whose files it asks about.
    dialog: Option<(WindowId, WindowId)>,
    opened: u32,
}

impl Demo {
    /// Sends the app `message`, from a handler.
    fn send(&self, message: Message) {
        if let Some(sender) = &self.sender {
            let _ = sender.send(message);
        }
    }
    /// Opens a window with [`Demo::main_window`] and keeps its list of files.
    fn open_main_window(&mut self, context: &mut AppContext<Self>, title: &str) -> Option<WindowId> {
        let options = WindowOptions::new(title).app_id("org.silica.Windows");
        // The window's handlers learn its id once it is open.
        let id = Rc::new(Cell::new(None));
        let mut files = None;
        let window = context.open_window(&options, |gui| {
            let (root, list) = Demo::main_window(gui, id.clone());
            files = Some(list);
            root
        })?;
        id.set(Some(window));
        self.files.extend(files.map(|files| (window, files)));
        Some(window)
    }
    fn main_window(gui: &mut Gui, window: Rc<Cell<Option<WindowId>>>) -> (NodeId, FileList) {
        const FONTS: [&str; 24] = [
            "Andika",
            "Cantarell",
            "Carlito",
            "Comfortaa",
            "Courier Prime",
            "DejaVu Sans",
            "Fira Sans",
            "Gelasio",
            "Inter",
            "Jost",
            "Lato",
            "Liberation Sans",
            "Merriweather",
            "Noto Sans",
            "Nunito",
            "Open Sans",
            "Oxygen",
            "Poppins",
            "Raleway",
            "Roboto",
            "Source Sans",
            "Ubuntu",
            "Work Sans",
            "Zilla Slab",
        ];
        let font = DropdownButton::builder("Font", FONTS.iter().map(|font| (*font, *font))).build(gui, |_, _| {});
        let title = TextField::builder("Window title")
            .text("Windows")
            .build(gui, |mut context, title| {
                context.app::<Demo>().send(Message::SetTitle(title))
            });
        let form = Form::builder().row(font).row(title).build(gui);
        let maximized = Button::checkbox_builder("Maximized").build(gui, |mut context, on| {
            context.app::<Demo>().send(Message::SetMaximized(on));
        });
        let fullscreen = Button::checkbox_builder("Fullscreen").build(gui, |mut context, on| {
            context.app::<Demo>().send(Message::SetFullscreen(on));
        });
        // Opening a window acts on the app, so it is a command in the app action bar, which the title bar shows. It
        // has no icon, so its button shows its name.
        let new_window = Command::builder("New Window")
            .shortcut(Shortcut::new(Modifiers::COMMAND, Key::N))
            .build(gui, |mut context| context.app::<Demo>().send(Message::NewWindow));
        gui.set_app_actions([new_window]);
        let files = ListView::multiple_builder("Files", |gui, name: &String| Label::builder(name).build(gui).into())
            .items(FILES.map(String::from))
            .modify_style(|style| {
                style.min_size = Size::new(0, 50);
                style.align_self = Some(Align::Stretch);
            })
            .build(gui, |_, _| {});
        // Deleting acts on the selected files, so it is a selection action, shown above the list and enabled while
        // something is selected. The list also offers it as its context menu: right-click a file, or press the Menu key
        // or Shift+F10.
        let delete = Command::builder("Delete…")
            .icon(IconRole::EDIT_DELETE)
            .shortcut(Shortcut::new(Modifiers::NONE, Key::Delete))
            .build(gui, move |mut context| {
                let gui = context.gui();
                let names = files
                    .selected_indices(gui)
                    .into_iter()
                    .filter_map(|index| files.item(gui, index))
                    .collect();
                if let Some(window) = window.get() {
                    context.app::<Demo>().send(Message::Confirm(window, names));
                }
            });
        files.set_selection_actions(gui, [delete]);
        let root = column(gui, &[form.into(), maximized.into(), fullscreen.into(), files.into()]);
        (root, files)
    }
    fn dialog_window(gui: &mut Gui, names: &[String]) -> NodeId {
        let cancel =
            Button::builder("Cancel").build(gui, |mut context| context.app::<Demo>().send(Message::CloseDialog));
        // A destructive command, so its button is red.
        let delete = Command::builder("Delete")
            .role(CommandRole::DELETE)
            .build(gui, |mut context| context.app::<Demo>().send(Message::DeleteFiles));
        let delete = Button::command_builder(delete).build(gui);
        let buttons = row(gui, &[cancel.into(), delete.into()]);
        if let [name] = names {
            let question = Label::builder(&format!("Delete {name}? This can't be undone.")).build(gui);
            return column(gui, &[question.into(), buttons]);
        }
        let question = Label::builder(&format!("Delete {} files? This can't be undone.", names.len())).build(gui);
        // The dialog is fitted to its content, so it grows when the details are shown and shrinks when they're hidden.
        let details = Label::builder(&names.join("\n"))
            .modify_style(|style| style.visibility = Visibility::Collapsed)
            .build(gui);
        let show_details = Button::checkbox_builder("Show details").build(gui, move |mut context, on| {
            let visibility = if on { Visibility::Visible } else { Visibility::Collapsed };
            context
                .gui()
                .modify_style(details, |style| style.visibility = visibility);
        });
        column(gui, &[question.into(), show_details.into(), details.into(), buttons])
    }
}

fn row(gui: &mut Gui, children: &[NodeId]) -> NodeId {
    Gui::node_builder()
        .metric_style(MetricStyle::new().gap(MetricRole::SPACING_RELATED))
        .children(children.iter().copied())
        .build(gui)
}
fn column(gui: &mut Gui, children: &[NodeId]) -> NodeId {
    Gui::node_builder()
        .modify_style(|style| {
            style.direction = Direction::Column;
            style.cross_align = Align::Start;
        })
        .metric_style(
            MetricStyle::new()
                .gap(MetricRole::SPACING_UNRELATED)
                .padding(MetricRole::WINDOW_PADDING),
        )
        .children(children.iter().copied())
        .build(gui)
}

impl App for Demo {
    type Message = Message;

    fn start(&mut self, context: &mut AppContext<Self>) {
        self.sender = Some(context.sender());
        self.main = self.open_main_window(context, "Windows");
    }
    fn message(&mut self, context: &mut AppContext<Self>, message: Message) {
        let Some(main) = self.main else {
            return;
        };
        match message {
            Message::SetTitle(title) => context.set_title(main, &title),
            Message::SetMaximized(on) => context.set_maximized(main, on),
            Message::SetFullscreen(on) => context.set_fullscreen(main, on),
            Message::NewWindow => {
                self.opened += 1;
                if self
                    .open_main_window(context, &format!("Window {}", self.opened))
                    .is_none()
                {
                    log::warn!("this backend has one window only");
                }
            }
            Message::Confirm(window, names) if self.dialog.is_none() && !names.is_empty() => {
                let options = WindowOptions::new("Delete Files")
                    .app_id("org.silica.Windows")
                    .resizable(false)
                    .parent(window, true);
                let dialog = context.open_window(&options, |gui| Demo::dialog_window(gui, &names));
                self.dialog = dialog.map(|dialog| (dialog, window));
            }
            Message::Confirm(..) => {}
            Message::DeleteFiles => {
                // The dialog is modal, so the selection is still the one it asked about.
                if let Some((dialog, window)) = self.dialog.take() {
                    if let (Some(files), Some(gui)) = (self.files.get(&window), context.gui(window)) {
                        for index in files.selected_indices(gui).into_iter().rev() {
                            files.remove(gui, index);
                        }
                    }
                    context.close_window(dialog);
                }
            }
            Message::CloseDialog => {
                if let Some((dialog, _)) = self.dialog.take() {
                    context.close_window(dialog);
                }
            }
        }
    }
    fn unhandled_key(&mut self, context: &mut AppContext<Self>, window: WindowId, key: KeyInput) {
        if !key.is_first_press(Key::Escape) {
            return;
        }
        if self.dialog.is_some_and(|(dialog, _)| dialog == window) {
            self.dialog = None;
            context.close_window(window);
        } else {
            context.exit();
        }
    }
    fn close_requested(&mut self, context: &mut AppContext<Self>, window: WindowId) {
        if self.dialog.is_some_and(|(dialog, _)| dialog == window) {
            self.dialog = None;
        }
        self.files.remove(&window);
        // Closing the main window closes the app, with the windows it opened.
        if Some(window) == self.main {
            context.exit();
        }
        context.close_window(window);
    }
}

pub fn main() {
    silica_wayland::run_app(Themes::built_in(), Demo::default());
}
