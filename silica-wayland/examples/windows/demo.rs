//! The example's app, on platforms with Wayland.

use std::collections::HashMap;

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
}

#[derive(Default)]
struct Demo {
    sender: Option<MessageSender<Message>>,
    main: Option<WindowId>,
    /// Each window's list of files. Handles hold a `Gui`'s node, so they stay in the app, and messages, which must be
    /// `Send`, name windows instead.
    files: HashMap<WindowId, FileList>,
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
        let mut files = None;
        let window = context.open_window(&options, |gui| {
            let (root, list) = Demo::main_window(gui);
            files = Some(list);
            root
        })?;
        self.files.extend(files.map(|files| (window, files)));
        Some(window)
    }
    fn main_window(gui: &mut Gui) -> (NodeId, FileList) {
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
        let files = ListView::multiple_builder("Files", |gui, name: &String| Label::builder(name).build(gui).into())
            .items(FILES.map(String::from))
            .modify_style(|style| {
                style.min_size = Size::new(0, 50);
                style.align_self = Some(Align::Stretch);
            })
            .build(gui, |_, _| {});
        // Deleting acts on the selected files, so it is a selection action, shown above the list and enabled while
        // something is selected. The list also offers it as its context menu: right-click a file, or press the Menu key
        // or Shift+F10. It is destructive, so its command has the delete role, and its button is red.
        let delete = Command::builder("Delete")
            .icon(IconRole::EDIT_DELETE)
            .role(CommandRole::DELETE)
            .shortcut(Shortcut::new(Modifiers::NONE, Key::Delete))
            .build(gui, move |mut context| Demo::confirm_delete(context.gui(), files));
        files.set_selection_actions(gui, [delete]);
        // Opening a window acts on the app, so it is a command in the app action bar, which the title bar shows. It
        // has no icon, so its button shows its name. Adding files asks for them in the desktop's file dialog, and adds
        // their names to the list.
        let new_window = Command::builder("New Window")
            .shortcut(Shortcut::new(Modifiers::COMMAND, Key::N))
            .build(gui, |mut context| context.app::<Demo>().send(Message::NewWindow));
        let add_files = Command::builder("Add Files")
            .icon(IconRole::LIST_ADD)
            .shortcut(Shortcut::new(Modifiers::COMMAND, Key::O))
            .build(gui, move |mut context| {
                FileDialog::open_builder("Add Files")
                    .multiple()
                    .show(context.gui(), move |mut context, paths| {
                        let gui = context.gui();
                        for path in paths {
                            let name = path
                                .file_name()
                                .unwrap_or(path.as_os_str())
                                .to_string_lossy()
                                .into_owned();
                            files.insert(gui, files.len(gui), name);
                        }
                    });
            });
        gui.set_app_actions([add_files, new_window]);
        let root = column(gui, &[form.into(), maximized.into(), fullscreen.into(), files.into()]);
        (root, files)
    }
    /// Asks whether to delete the files selected in `files`, and deletes them if the user confirms.
    fn confirm_delete(gui: &mut Gui, files: FileList) {
        let names: Vec<String> = (files.selected_indices(gui).into_iter())
            .filter_map(|index| files.item(gui, index))
            .collect();
        let builder = match &names[..] {
            [] => return,
            [name] => Dialog::confirmation_builder(&format!("Delete {name}?"), "This can't be undone.", "Delete"),
            // The dialog's window fits its content, so it grows when the details are shown and shrinks when they're
            // hidden.
            names => Dialog::confirmation_builder(
                &format!("Delete {} Files?", names.len()),
                "This can't be undone.",
                "Delete",
            )
            .details(&names.join("\n")),
        };
        // A destructive action: its button is red, and Enter doesn't press it.
        builder.destructive().show(gui, move |mut context, response| {
            // The dialog is modal, so the selection is still the one it asked about.
            if response == DialogResponse::Confirmed {
                let gui = context.gui();
                for index in files.selected_indices(gui).into_iter().rev() {
                    files.remove(gui, index);
                }
            }
        });
    }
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
        }
    }
    fn unhandled_key(&mut self, context: &mut AppContext<Self>, _: WindowId, key: KeyInput) {
        if key.is_first_press(Key::Escape) {
            context.exit();
        }
    }
    fn close_requested(&mut self, context: &mut AppContext<Self>, window: WindowId) {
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
