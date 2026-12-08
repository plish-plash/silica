//! The example's app, on platforms with Wayland.

use silica_app::{App, AppContext, MessageSender, WindowId, WindowOptions};
use silica_gui::*;

/// What the windows' handlers ask the app to do.
enum Message {
    SetTitle(String),
    SetMaximized(bool),
    SetFullscreen(bool),
    NewWindow,
    Confirm,
    CloseDialog,
}

#[derive(Default)]
struct Demo {
    sender: Option<MessageSender<Message>>,
    main: Option<WindowId>,
    dialog: Option<WindowId>,
    opened: u32,
}

impl Demo {
    /// Sends the app `message`, from a handler.
    fn send(&self, message: Message) {
        if let Some(sender) = &self.sender {
            let _ = sender.send(message);
        }
    }
    fn main_window(gui: &mut Gui) -> NodeId {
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
        let delete = Button::builder("Delete Everything…")
            .role(ButtonRole::DELETE)
            .build(gui, |mut context| context.app::<Demo>().send(Message::Confirm));
        column(gui, &[form.into(), maximized.into(), fullscreen.into(), delete.into()])
    }
    fn dialog_window(gui: &mut Gui) -> NodeId {
        let question = Label::builder("Delete everything? This can't be undone.").build(gui);
        // The dialog is fitted to its content, so it grows when the details are shown and shrinks when they're hidden.
        let details = Label::builder("Documents: 1,204 files\nPictures: 8,311 files\nMusic: 2,045 files")
            .modify_style(|style| style.visibility = Visibility::Collapsed)
            .build(gui);
        let show_details = Button::checkbox_builder("Show details").build(gui, move |mut context, on| {
            let visibility = if on { Visibility::Visible } else { Visibility::Collapsed };
            context
                .gui()
                .modify_style(details, |style| style.visibility = visibility);
        });
        let cancel =
            Button::builder("Cancel").build(gui, |mut context| context.app::<Demo>().send(Message::CloseDialog));
        let delete = Button::builder("Delete")
            .role(ButtonRole::DELETE)
            .build(gui, |mut context| context.app::<Demo>().send(Message::CloseDialog));
        let buttons = row(gui, &[cancel.into(), delete.into()]);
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
        let options = WindowOptions::new("Windows").app_id("org.silica.Windows");
        self.main = context.open_window(&options, Demo::main_window);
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
                let options = WindowOptions::new(format!("Window {}", self.opened)).app_id("org.silica.Windows");
                if context.open_window(&options, Demo::main_window).is_none() {
                    log::warn!("this backend has one window only");
                }
            }
            Message::Confirm if self.dialog.is_none() => {
                let options = WindowOptions::new("Delete Everything")
                    .app_id("org.silica.Windows")
                    .resizable(false)
                    .parent(main, true);
                self.dialog = context.open_window(&options, Demo::dialog_window);
            }
            Message::Confirm => {}
            Message::CloseDialog => {
                if let Some(dialog) = self.dialog.take() {
                    context.close_window(dialog);
                }
            }
        }
    }
    fn unhandled_key(&mut self, context: &mut AppContext<Self>, window: WindowId, key: KeyInput) {
        if !key.is_first_press(Key::Escape) {
            return;
        }
        if Some(window) == self.dialog {
            self.dialog = None;
            context.close_window(window);
        } else {
            context.exit();
        }
    }
    fn close_requested(&mut self, context: &mut AppContext<Self>, window: WindowId) {
        if Some(window) == self.dialog {
            self.dialog = None;
        }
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
