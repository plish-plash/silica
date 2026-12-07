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
//! - space the layout with the theme's spacing roles, named by what each space separates, rather than numbers;
//! - keep application state outside the GUI, passed to `run`, and update it from event handlers with `context.app()`;
//! - give each tab of a tab view a page, which the tab view switches between itself;
//! - offer a choice of a few options with a segmented control;
//! - group related settings under a title with group boxes;
//! - change a label from a handler, and request layout when its size may change;
//! - use the `Confirm` style for the main action and the `Delete` style for a destructive one;
//! - give the main action a keyboard shortcut (Ctrl+S, or Command+S on macOS);
//! - name the controls that have no text of their own, for assistive technology;
//! - give each check box its label, which is part of it, so clicking the label toggles it;
//! - edit text with a text field, which takes typing (and IME input) instead of shortcuts while it has the focus;
//! - add a role of the app's own (`status.ok`, the color of the saved message) with a theme extension, and check that
//!   the themes define every role the app uses before it starts.
//!
//! Everything works from the keyboard too: Tab moves between the controls, the arrow keys switch tabs, select a segment
//! and move the slider, and Space or Enter opens the dropdown and presses buttons.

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

#[derive(Debug, Clone, Copy, PartialEq)]
enum TextSize {
    Small,
    Medium,
    Large,
}

impl TextSize {
    /// Every text size, in the order of the segments that show them.
    const ALL: [TextSize; 3] = [TextSize::Small, TextSize::Medium, TextSize::Large];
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
    text_size: TextSize,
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
            text_size: TextSize::Medium,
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
    let label = Label::builder(label).modify_style(|style| style.grow = true).build(gui);
    Gui::node_builder()
        .modify_style(|style| style.cross_align = Align::Center)
        .metric_style(MetricStyle::new().gap(MetricRole::SPACING_RELATED))
        .child(label)
        .child(control)
        .build(gui)
}

/// A page of rows, stacked vertically, inset from the tab view's panel.
fn page(rows: impl IntoIterator<Item = NodeId>) -> NodeBuilder {
    Gui::node_builder()
        .modify_style(|style| style.direction = Direction::Column)
        .metric_style(
            MetricStyle::new()
                .gap(MetricRole::SPACING_UNRELATED)
                .padding(MetricRole::PANEL_PADDING),
        )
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
    // Controls without text of their own get a name for assistive technology, the same as the text of their row. A
    // check box's label is its name.
    let language = DropdownButton::builder(
        "Language",
        [
            (Language::English, "English"),
            (Language::German, "Deutsch"),
            (Language::French, "Français"),
        ],
    )
    .build(gui, move |mut context, language| {
        context.app::<Settings>().language = language;
        status.set_text_and_color(context.gui(), "You have unsaved changes.", None);
    });
    let check_for_updates = Button::checkbox_builder("Check for updates")
        .toggled(initial.check_for_updates)
        .build(gui, update(|settings, value| settings.check_for_updates = value));
    let autosave_value = Label::create(gui, &minutes_text(initial.autosave_minutes));
    let autosave_slider = Slider::builder("Autosave every")
        .value(minutes_to_slider(initial.autosave_minutes))
        // In the theme's grid units: 50 units are 200 pixels in the built-in themes.
        .modify_style(|style| style.min_size.width = 50)
        .build(gui, move |mut context, value| {
            let minutes = slider_to_minutes(value);
            context.app::<Settings>().autosave_minutes = minutes;
            let gui = context.gui();
            autosave_value.set_text(gui, &minutes_text(minutes));
            status.set_text_and_color(gui, "You have unsaved changes.", None);
        });
    let autosave = Gui::node_builder()
        .modify_style(|style| style.cross_align = Align::Center)
        .metric_style(MetricStyle::new().gap(MetricRole::SPACING_RELATED))
        .child(autosave_slider)
        .child(autosave_value)
        .build(gui);
    let clear_history =
        Button::builder("Clear History")
            .role(VisualRole::BUTTON_DELETE)
            .build(gui, move |mut context| {
                status.set_text_and_color(context.gui(), "History cleared.", None);
            });
    let display_name =
        TextField::builder("Display name")
            .text(&initial.display_name)
            .build(gui, move |mut context, name| {
                context.app::<Settings>().display_name = name;
                status.set_text_and_color(context.gui(), "You have unsaved changes.", None);
            });
    let general_rows = [
        row(gui, "Display name", display_name),
        row(gui, "Language", language),
        // A check box has its own label, after the box, which toggles it when clicked.
        check_for_updates.into(),
        row(gui, "Autosave every", autosave),
        row(gui, "Recently opened files", clear_history),
    ];
    let general = page(general_rows).build(gui);

    // Appearance page.
    let show_toolbar = Button::checkbox_builder("Show toolbar")
        .toggled(initial.show_toolbar)
        .build(gui, update(|settings, value| settings.show_toolbar = value));
    let compact_layout = Button::checkbox_builder("Compact layout")
        .toggled(initial.compact_layout)
        .build(gui, update(|settings, value| settings.compact_layout = value));
    // A choice of a few options, all visible at once. The segments are named by their labels, and the control as a
    // whole by its name.
    let initial_size = TextSize::ALL
        .iter()
        .position(|size| *size == initial.text_size)
        .unwrap();
    let text_size = SegmentedControl::builder("Text size")
        .segments(["Small", "Medium", "Large"])
        .selected(initial_size)
        .build(gui, move |mut context, index| {
            context.app::<Settings>().text_size = TextSize::ALL[index];
            status.set_text_and_color(context.gui(), "You have unsaved changes.", None);
        });
    // Related settings are grouped under a title. A group box stacks its rows, spaced by the theme.
    let window = GroupBox::builder("Window")
        .child(show_toolbar)
        .child(compact_layout)
        .build(gui);
    let text_row = row(gui, "Text size", text_size);
    let text = GroupBox::builder("Text").child(text_row).build(gui);
    let appearance = page([window.into(), text.into()]).build(gui);

    // Each tab has its own page, and the tab view shows the active tab's. Its panel is as large as the largest page,
    // so the window doesn't change size when the tab changes.
    let tabs = TabView::builder()
        .page("General", general)
        .page("Appearance", appearance)
        .modify_style(|style| style.grow = true)
        .build(gui);

    // Dialog buttons, at the end of the row. The main action uses the Confirm style, and has the platform's usual
    // shortcut.
    let spacer = Gui::node_builder().modify_style(|style| style.grow = true).build(gui);
    let close = Button::create(gui, "Close", |mut context| context.gui().request_exit());
    let save = Button::builder("Save")
        .role(VisualRole::BUTTON_CONFIRM)
        .shortcut(Shortcut::new(Modifiers::COMMAND, Key::S))
        .build(gui, move |mut context| {
            // A real app would write the settings to disk here.
            println!("Saved {:?}", context.app::<Settings>());
            status.set_text_and_color(context.gui(), "Settings saved.", Some(STATUS_OK));
        });
    let buttons = Gui::node_builder()
        .modify_style(|style| style.cross_align = Align::Center)
        .metric_style(MetricStyle::new().gap(MetricRole::SPACING_RELATED))
        .child(status)
        .child(spacer)
        .child(close)
        .child(save)
        .build(gui);

    let title = Label::builder("Preferences").font(FontRole::TITLE).build(gui);
    Gui::node_builder()
        .modify_style(|style| style.direction = Direction::Column)
        .metric_style(
            MetricStyle::new()
                .gap(MetricRole::SPACING_SECTION)
                .padding(MetricRole::WINDOW_PADDING),
        )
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
