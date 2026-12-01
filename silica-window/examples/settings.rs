//! A realistic small app: a preferences window with two pages of settings.
//!
//! Run it from the workspace root, because it loads the theme by a relative path:
//!
//! ```sh
//! cargo run -p silica-window --example settings
//! ```
//!
//! It shows how to:
//! - lay out a form with nested boxes, using `grow` to push controls to the right and buttons to the end;
//! - keep application state outside the GUI and update it from event handlers;
//! - switch tab pages by detaching one page and attaching another (detached nodes stay allocated);
//! - change a label from a handler, and request layout when its size may change;
//! - use the `Confirm` style for the main action and the `Delete` style for a destructive one.

use std::{cell::RefCell, rc::Rc};

use silica_gui::*;
use silica_window::{Window, run_gui_app};

#[derive(Debug, Clone, Copy, PartialEq)]
enum Language {
    English,
    German,
    French,
}

/// The application's state. The GUI only displays it; handlers keep it up to date.
#[derive(Debug)]
struct Settings {
    language: Language,
    check_for_updates: bool,
    autosave_minutes: u32,
    show_toolbar: bool,
    compact_layout: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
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

/// Sets a label's text. Labels don't request layout themselves yet, and new text may have a different size.
fn set_label(gui: &mut Gui, label: WidgetId<Label>, text: &str) {
    label.set_text(gui, text);
    gui.request_layout();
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
    let settings = Rc::new(RefCell::new(Settings::default()));
    let initial = Settings::default();

    let status = Label::create(gui, "");

    // Every control does the same two things when it changes: update the state and say there is something to save.
    // `update` returns a handler that does both, given what to change.
    let update = {
        let settings = settings.clone();
        move |change: fn(&mut Settings, bool)| {
            let settings = settings.clone();
            move |mut context: EventContext, value: bool| {
                change(&mut settings.borrow_mut(), value);
                set_label(context.gui(), status, "You have unsaved changes.");
            }
        }
    };

    // General page.
    let language = DropdownButton::create(
        gui,
        vec![Language::English, Language::German, Language::French],
        vec!["English".to_string(), "Deutsch".to_string(), "Français".to_string()],
        0,
        {
            let settings = settings.clone();
            move |mut context, language| {
                settings.borrow_mut().language = language;
                set_label(context.gui(), status, "You have unsaved changes.");
            }
        },
    );
    let check_for_updates = Button::create_checkbox(
        gui,
        initial.check_for_updates,
        update(|settings, value| settings.check_for_updates = value),
    );
    let autosave_value = Label::create(gui, &minutes_text(initial.autosave_minutes));
    let autosave_slider = Slider::create(gui, false, {
        let settings = settings.clone();
        move |mut context, value| {
            let minutes = slider_to_minutes(value);
            settings.borrow_mut().autosave_minutes = minutes;
            let gui = context.gui();
            set_label(gui, autosave_value, &minutes_text(minutes));
            set_label(gui, status, "You have unsaved changes.");
        }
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
        .button_style(ButtonStyle::Delete)
        .label(gui, "Clear History")
        .build(gui, move |mut context| {
            set_label(context.gui(), status, "History cleared.");
        });
    let general_rows = [
        row(gui, "Language", language),
        row(gui, "Check for updates", check_for_updates),
        row(gui, "Autosave every", autosave),
        row(gui, "Recently opened files", clear_history),
    ];
    let general = page(general_rows).build(gui);

    // Appearance page.
    let show_toolbar = Button::create_checkbox(
        gui,
        initial.show_toolbar,
        update(|settings, value| settings.show_toolbar = value),
    );
    let compact_layout = Button::create_checkbox(
        gui,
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
    let tabs = TabsBuilder::new(gui, group)
        .tabs(gui, ["General", "Appearance"], 0)
        .content(content)
        .build(gui);
    gui.modify_style(tabs, |style| style.grow = true);

    // Dialog buttons, at the end of the row. The main action uses the Confirm style.
    let spacer = NodeBuilder::new().modify_style(|style| style.grow = true).build(gui);
    let close = Button::create(gui, "Close", |mut context| context.gui().request_exit());
    let save = ButtonBuilder::new()
        .button_style(ButtonStyle::Confirm)
        .label(gui, "Save")
        .build(gui, move |mut context| {
            // A real app would write the settings to disk here.
            println!("Saved {:?}", settings.borrow());
            set_label(context.gui(), status, "Settings saved.");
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

    let title = LabelBuilder::new("Preferences").font_size(24.0).build(gui);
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
    run_gui_app(window_attributes, "theme/light_theme", build_gui);
}
