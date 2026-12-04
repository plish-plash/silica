//! A showcase of every built-in widget: push, toggle, confirm and delete buttons, text fields, a dropdown, tabs, a
//! check box and a slider. Each one reports what happened in the label at the top.
//!
//! Run it with:
//!
//! ```sh
//! cargo run -p silica-app --example gallery
//! ```
//!
//! For a more realistic app, see the `settings` example.

use silica_app::{Window, run};
use silica_gui::*;

/// The dropdown's options. A dropdown can hold any `Clone` type, and its handler receives the selected value.
#[derive(Clone)]
enum DropdownOptions {
    One,
    Two,
    Three,
    Four,
}

/// Builds the tree bottom-up: each builder returns the id of its node, which is passed to its parent's `child`.
fn build_gui(gui: &mut Gui) -> NodeId {
    // Handlers capture this `WidgetId` (it is `Copy`) and change the label through the `Gui` they are given.
    let label = LabelBuilder::new("Hello, World!")
        .font(MetricRole::FONT_TITLE)
        .build(gui);
    NodeBuilder::new()
        .modify_style(|style| {
            style.direction = Direction::Column;
            style.padding = SideOffsets::new_all_same(16);
            style.gap = 16;
        })
        .child(label)
        // A row of buttons that share its width equally, because each one grows.
        .child(
            NodeBuilder::new()
                .modify_style(|style| style.gap = 16)
                .child(
                    ButtonBuilder::new()
                        .modify_style(|style| style.grow = true)
                        .label(gui, "Normal Button")
                        .build(gui, move |mut context| {
                            label.set_text(context.gui(), "Pressed Normal Button");
                        }),
                )
                .child(
                    ButtonBuilder::new()
                        .modify_style(|style| style.grow = true)
                        .label(gui, "Toggle Button")
                        .build_toggle(gui, move |mut context, toggled| {
                            label.set_text(
                                context.gui(),
                                &format!("Toggle Button {}", if toggled { "On" } else { "Off" }),
                            );
                        }),
                )
                .child(
                    ButtonBuilder::new()
                        .modify_style(|style| style.grow = true)
                        .role(VisualRole::BUTTON_CONFIRM)
                        .label(gui, "Confirm Button")
                        .build(gui, move |mut context| {
                            label.set_text(context.gui(), "Pressed Confirm Button");
                        }),
                )
                .child(
                    ButtonBuilder::new()
                        .modify_style(|style| style.grow = true)
                        .role(VisualRole::BUTTON_DELETE)
                        .label(gui, "Delete Button")
                        .build(gui, move |mut context| {
                            label.set_text(context.gui(), "Pressed Delete Button");
                        }),
                )
                .build(gui),
        )
        // The default button (the one Enter triggers in a dialog), and a disabled button, whose label is dimmed.
        .child(
            NodeBuilder::new()
                .modify_style(|style| style.gap = 16)
                .child(
                    ButtonBuilder::new()
                        .modify_style(|style| style.grow = true)
                        .role(VisualRole::BUTTON_DEFAULT)
                        .label(gui, "Default Button")
                        .build(gui, move |mut context| {
                            label.set_text(context.gui(), "Pressed Default Button");
                        }),
                )
                .child(
                    ButtonBuilder::new()
                        .modify_style(|style| style.grow = true)
                        .enabled(false)
                        .label(gui, "Disabled Button")
                        .build(gui, |_| {}),
                )
                .build(gui),
        )
        // A single-line and a multi-line text field. The handler gets the new text on every change.
        .child(
            NodeBuilder::new()
                .modify_style(|style| {
                    style.gap = 16;
                    style.cross_align = Align::Start;
                })
                .child(
                    TextFieldBuilder::new("Text field")
                        .text("Edit me")
                        .on_submit(move |mut context, text| {
                            label.set_text(context.gui(), &format!("Submitted {text:?}"));
                        })
                        .build(gui, move |mut context, text| {
                            label.set_text(context.gui(), &format!("Text field: {text}"));
                        }),
                )
                .child(
                    TextFieldBuilder::new("Multi-line text field")
                        .multi_line(3)
                        .modify_style(|style| style.grow = true)
                        .text("Several lines\nof text")
                        .build(gui, |_, _| {}),
                )
                .build(gui),
        )
        // Each option comes with its label, so the app's own type doesn't need to be displayable.
        .child(DropdownButton::create(
            gui,
            "Number",
            [
                (DropdownOptions::One, "One"),
                (DropdownOptions::Two, "Two"),
                (DropdownOptions::Three, "Three"),
                (DropdownOptions::Four, "Four"),
            ],
            0,
            |_, _| {},
        ))
        // Tabs are buttons in an exclusive group: selecting one deselects the others. The tab bar doesn't switch
        // content yet, so all four tabs share the same content here. The `settings` example switches pages.
        .child({
            let group = ExclusiveGroup::new(false, move |mut context, index| {
                label.set_text(
                    context.gui(),
                    &format!("Selected Tab {}", index.map(|i| i + 1).unwrap_or_default()),
                );
            });
            TabsBuilder::new(gui, group)
                .tabs(gui, ["One", "Two", "Three", "Four"], 1)
                .content(
                    NodeBuilder::new()
                        .modify_style(|style| {
                            style.padding = SideOffsets::new_all_same(8);
                            style.gap = 8;
                        })
                        .child(Button::create_checkbox(
                            gui,
                            "Checkbox",
                            false,
                            move |mut context, toggled| {
                                label.set_text(
                                    context.gui(),
                                    &format!("Checkbox {}", if toggled { "On" } else { "Off" }),
                                );
                            },
                        ))
                        .child({
                            let slider = Slider::create(gui, "Slider", false, move |mut context, value| {
                                label.set_text(context.gui(), &format!("Moved Slider {}", value));
                            });
                            gui.modify_style(slider, |style| style.grow = true);
                            slider
                        })
                        .build(gui),
                )
                .build(gui)
        })
        .build(gui)
}

fn main() {
    let window_attributes = Window::default_attributes().with_title("Gallery Example");
    run(window_attributes, Theme::light(), (), build_gui);
}
