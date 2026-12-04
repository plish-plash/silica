//! A realistic small app: a preferences window with two pages of settings.
//!
//! Run it with:
//!
//! ```sh
//! cargo run -p silica-app --example settings
//! ```
//!
//! It shows how to:
//! - lay out a form with nested boxes, using `grow` to push controls to the right and buttons to the end;
//! - keep application state outside the GUI, passed to `run`, and update it from event handlers with `context.app()`;
//! - switch tab pages by detaching one page and attaching another (detached nodes stay allocated);
//! - change a label from a handler, and request layout when its size may change;
//! - use the `Confirm` style for the main action and the `Delete` style for a destructive one;
//! - give the main action a keyboard shortcut (Ctrl+S, or Command+S on macOS);
//! - name the controls that have no text of their own, for assistive technology;
//! - edit text with a text field, which takes typing (and IME input) instead of shortcuts while it has the focus;
//! - add a role of the app's own (`status.ok`, the color of the saved message) with a theme extension, and check that
//!   the themes define every role the app uses before it starts.
//!
//! Everything works from the keyboard too: Tab moves between the controls, the arrow keys switch tabs and move the
//! slider, and Space or Enter opens the dropdown and presses buttons.

use silica_app::{Window, run};
use silica_gui::*;

/// The color of a message that something succeeded. It isn't a built-in role, so the app's theme extension defines it.
const STATUS_OK: ColorRole = ColorRole::new("status.ok");
/// The roles the app uses beyond the built-in ones. The themes are checked against them before the app starts.
const ROLES: RoleSet = RoleSet {
    colors: &[STATUS_OK],
    ..RoleSet::EMPTY
};
/// The app's theme extension, embedded in the program. A value can also name another role, or be a single literal.
const EXTENSION: &[u8] = br##"
colors:
  status.ok: { light: "#1d6b26", dark: "#7fd187" }
"##;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Language {
    English,
    German,
    French,
}

/// The application's state, passed to `run`. The GUI only displays it; handlers keep it up to date.
#[derive(Debug)]
struct Settings {
    display_name: String,
    language: Language,
    check_for_updates: bool,
    autosave_minutes: u32,
    show_toolbar: bool,
    compact_layout: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            display_name: "Ada".to_string(),
            language: Language::English,
            check_for_updates: true,
            autosave_minutes: 10,
            show_toolbar: true,
            compact_layout: false,
        }
    }
}

const MIN_AUTOSAVE_MINUTES: u32 = 1;
const MAX_AUTOSAVE_MINUTES: u32 = 60;

fn minutes_to_slider(minutes: u32) -> f32 {
    (minutes - MIN_AUTOSAVE_MINUTES) as f32 / (MAX_AUTOSAVE_MINUTES - MIN_AUTOSAVE_MINUTES) as f32
}

fn slider_to_minutes(value: f32) -> u32 {
    MIN_AUTOSAVE_MINUTES + (value * (MAX_AUTOSAVE_MINUTES - MIN_AUTOSAVE_MINUTES) as f32).round() as u32
}

fn minutes_text(minutes: u32) -> String {
    if minutes == 1 {
        "1 minute".to_string()
    } else {
        format!("{minutes} minutes")
    }
}

/// A form row: a label on the left and a control pushed to the right edge.
fn row(gui: &mut Gui, label: &str, control: impl Into<NodeId>) -> NodeId {
    let label = LabelBuilder::new(label)
        .modify_style(|style| style.grow = true)
        .build(gui);
    NodeBuilder::new()
        .modify_style(|style| {
            style.cross_align = Align::Center;
            style.gap = 16;
        })
        .child(label)
        .child(control)
        .build(gui)
}

/// A page of rows, stacked vertically.
fn page(rows: impl IntoIterator<Item = NodeId>) -> NodeBuilder {
    NodeBuilder::new()
        .modify_style(|style| {
            style.direction = Direction::Column;
            style.gap = 12;
        })
        .children(rows)
}

fn build_gui(gui: &mut Gui) -> NodeId {
    let initial = Settings::default();

    let status = Label::create(gui, "");

    // Every control does the same two things when it changes: update the state and say there is something to save.
    // `update` returns a handler that does both, given what to change.
    let update = move |change: fn(&mut Settings, bool)| {
        move |mut context: EventContext<Button>, value: bool| {
            change(context.app(), value);
            status.set_text_and_color(context.gui(), "You have unsaved changes.", None);
        }
    };

    // General page.
    // Controls without text of their own get a name for assistive technology, the same as the text of their row.
    let language = DropdownButton::create(
        gui,
        "Language",
        [
            (Language::English, "English"),
            (Language::German, "Deutsch"),
            (Language::French, "Français"),
        ],
        0,
        move |mut context, language| {
            context.app::<Settings>().language = language;
            status.set_text_and_color(context.gui(), "You have unsaved changes.", None);
        },
    );
    let check_for_updates = Button::create_checkbox(
        gui,
        "Check for updates",
        initial.check_for_updates,
        update(|settings, value| settings.check_for_updates = value),
    );
    let autosave_value = Label::create(gui, &minutes_text(initial.autosave_minutes));
    let autosave_slider = Slider::create(gui, "Autosave every", false, move |mut context, value| {
        let minutes = slider_to_minutes(value);
        context.app::<Settings>().autosave_minutes = minutes;
        let gui = context.gui();
        autosave_value.set_text(gui, &minutes_text(minutes));
        status.set_text_and_color(gui, "You have unsaved changes.", None);
    });
    autosave_slider.set_value(gui, minutes_to_slider(initial.autosave_minutes));
    gui.modify_style(autosave_slider, |style| style.min_size.width = 200);
    let autosave = NodeBuilder::new()
        .modify_style(|style| {
            style.cross_align = Align::Center;
            style.gap = 8;
        })
        .child(autosave_slider)
        .child(autosave_value)
        .build(gui);
    let clear_history = ButtonBuilder::new()
        .role(VisualRole::BUTTON_DELETE)
        .label(gui, "Clear History")
        .build(gui, move |mut context| {
            status.set_text_and_color(context.gui(), "History cleared.", None);
        });
    let display_name =
        TextFieldBuilder::new("Display name")
            .text(&initial.display_name)
            .build(gui, move |mut context, name| {
                context.app::<Settings>().display_name = name;
                status.set_text_and_color(context.gui(), "You have unsaved changes.", None);
            });
    let general_rows = [
        row(gui, "Display name", display_name),
        row(gui, "Language", language),
        row(gui, "Check for updates", check_for_updates),
        row(gui, "Autosave every", autosave),
        row(gui, "Recently opened files", clear_history),
    ];
    let general = page(general_rows).build(gui);

    // Appearance page.
    let show_toolbar = Button::create_checkbox(
        gui,
        "Show toolbar",
        initial.show_toolbar,
        update(|settings, value| settings.show_toolbar = value),
    );
    let compact_layout = Button::create_checkbox(
        gui,
        "Compact layout",
        initial.compact_layout,
        update(|settings, value| settings.compact_layout = value),
    );
    let appearance_rows = [
        row(gui, "Show toolbar", show_toolbar),
        row(gui, "Compact layout", compact_layout),
    ];
    let appearance = page(appearance_rows).build(gui);

    // The tab content starts with the first page. Switching tabs detaches the current page and attaches the
    // selected one. Detached pages keep their state, so nothing is rebuilt.
    let pages = [general, appearance];
    let content = NodeBuilder::new()
        .modify_style(|style| {
            style.direction = Direction::Column;
            style.grow = true;
            style.padding = SideOffsets::new_all_same(16);
        })
        .child(general)
        .build(gui);
    let group = ExclusiveGroup::new(false, move |mut context, index| {
        let gui = context.gui();
        for page in pages {
            gui.remove_child(content, page);
        }
        if let Some(index) = index {
            gui.add_child(content, pages[index]);
        }
    });
    let tabs = TabsBuilder::new(gui, group, content)
        .tabs(gui, ["General", "Appearance"], 0)
        .build(gui);
    gui.modify_style(tabs, |style| style.grow = true);

    // Dialog buttons, at the end of the row. The main action uses the Confirm style, and has the platform's usual
    // shortcut.
    let spacer = NodeBuilder::new().modify_style(|style| style.grow = true).build(gui);
    let close = Button::create(gui, "Close", |mut context| context.gui().request_exit());
    let save = ButtonBuilder::new()
        .role(VisualRole::BUTTON_CONFIRM)
        .label(gui, "Save")
        .shortcut(Shortcut::new(Modifiers::COMMAND, Key::S))
        .build(gui, move |mut context| {
            // A real app would write the settings to disk here.
            println!("Saved {:?}", context.app::<Settings>());
            status.set_text_and_color(context.gui(), "Settings saved.", Some(STATUS_OK));
        });
    let buttons = NodeBuilder::new()
        .modify_style(|style| {
            style.cross_align = Align::Center;
            style.gap = 8;
        })
        .child(status)
        .child(spacer)
        .child(close)
        .child(save)
        .build(gui);

    let title = LabelBuilder::new("Preferences").font(FontRole::TITLE).build(gui);
    NodeBuilder::new()
        .modify_style(|style| {
            style.direction = Direction::Column;
            style.padding = SideOffsets::new_all_same(16);
            style.gap = 16;
        })
        .child(title)
        .child(tabs)
        .child(buttons)
        .build(gui)
}

fn main() {
    let window_attributes = Window::default_attributes().with_title("Preferences");
    // The built-in light and dark themes, following the system's preference, with the app's own roles added and
    // checked. A mistake in the extension or a missing role stops the app here, before any window opens.
    let extension = Extension::from_bytes("settings extension", EXTENSION).unwrap();
    let themes = Themes::built_in()
        .extend(&extension)
        .unwrap()
        .with_roles(ROLES)
        .unwrap();
    run(window_attributes, themes, Settings::default(), build_gui);
}
