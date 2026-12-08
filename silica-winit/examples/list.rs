//! List views: the same items as rows and as a grid, side by side in a splitter, with buttons that add an item and
//! remove the selected ones.
//!
//! Run it with:
//!
//! ```sh
//! cargo run -p silica-winit --example list
//! ```
//!
//! It shows how to:
//! - build a list from items of the app's own type, with a function that makes each item's content;
//! - select several items with Ctrl+click (Command+click on macOS), Shift+click and the arrow keys;
//! - lay out a list as a grid, which fits as many items to a row as the width allows (resize the window);
//! - change the items through the list's handle, which keeps the selection on the same items;
//! - activate an item with a double-click or Enter;
//! - share the space between two panes with a splitter.

use silica_app::WindowOptions;
use silica_gui::*;
use silica_winit::run;

/// The names the list starts with.
const PLANETS: [&str; 8] = [
    "Mercury", "Venus", "Earth", "Mars", "Jupiter", "Saturn", "Uranus", "Neptune",
];

/// The app's state: how many items it has added, to name the next one.
#[derive(Default)]
struct App {
    added: usize,
}

fn build_gui(gui: &mut Gui) -> NodeId {
    let status = Label::builder("Select some planets. Ctrl+click and Shift+click select several.").build(gui);
    // Each item's content is built by the function given to the builder, here a label with the item's name. The list
    // puts it in a row that draws the selection.
    let rows = ListView::multiple_builder("Planets", |gui, name: &String| Label::builder(name).build(gui).into())
        .items(PLANETS.map(String::from))
        .modify_style(|style| style.grow = true)
        .on_activated(move |mut context, index| {
            let list = context.widget();
            let gui = context.gui();
            let name = list.item(gui, index).unwrap_or_default();
            status.set_text(gui, &format!("Opened {name}."));
        })
        .build(gui, move |mut context, selected| {
            let text = format!("{} selected.", selected.len());
            status.set_text(context.gui(), &text);
        });
    // The same items as a grid of equal cells, centered.
    let grid = ListView::builder("Planet grid", |gui, name: &String| {
        Label::builder(name).align(TextAlign::Center).build(gui).into()
    })
    .items(PLANETS.map(String::from))
    .layout(ListLayout::Grid)
    .modify_style(|style| style.grow = true)
    .build(gui, move |mut context, index| {
        let list = context.widget();
        let gui = context.gui();
        let name = list.item(gui, index).unwrap_or_default();
        status.set_text(gui, &format!("{name} selected in the grid."));
    });

    // Adding and removing go through the lists' handles.
    let add = Button::builder("Add")
        .icon(IconRole::LIST_ADD)
        .build(gui, move |mut context| {
            let app = context.app::<App>();
            app.added += 1;
            let name = format!("Planet {}", app.added);
            let gui = context.gui();
            let len = rows.len(gui);
            rows.insert(gui, len, name.clone());
            grid.insert(gui, len, name);
        });
    let remove = Button::builder("Remove Selected")
        .icon(IconRole::EDIT_DELETE)
        .role(ButtonRole::DELETE)
        .build(gui, move |mut context| {
            let gui = context.gui();
            // From the last, so that the indices still to remove don't move.
            for index in rows.selected_indices(gui).into_iter().rev() {
                rows.remove(gui, index);
                grid.remove(gui, index);
            }
            status.set_text(gui, "Removed.");
        });
    let buttons = Gui::node_builder()
        .metric_style(MetricStyle::new().gap(MetricRole::SPACING_RELATED))
        .child(add)
        .child(remove)
        .build(gui);
    // A splitter between the lists: drag the divider (or focus it and use the arrow keys) to share the width. The
    // rows keep their width when the window is resized, like a sidebar.
    let lists = Splitter::builder("Planet list", rows, grid)
        .position(240)
        .modify_style(|style| style.grow = true)
        .build(gui);
    Gui::node_builder()
        .modify_style(|style| style.direction = Direction::Column)
        .metric_style(
            MetricStyle::new()
                .gap(MetricRole::SPACING_UNRELATED)
                .padding(MetricRole::WINDOW_PADDING),
        )
        .child(lists)
        .child(buttons)
        .child(status)
        .build(gui)
}

fn main() {
    let options = WindowOptions::new("List Example").size(LogicalSize::new(640, 480));
    run(options, Themes::built_in(), App::default(), build_gui);
}
