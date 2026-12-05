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
    let label = Label::builder("Hello, World!").font(FontRole::TITLE).build(gui);
    Gui::node_builder()
        .modify_style(|style| {
            style.direction = Direction::Column;
            style.padding = SideOffsets::new_all_same(16);
            style.gap = 16;
        })
        .child(label)
        // A row of buttons that share its width equally, because each one grows.
        .child(
            Gui::node_builder()
                .modify_style(|style| style.gap = 16)
                .child(
                    Button::builder("Normal Button")
                        .modify_style(|style| style.grow = true)
                        .build(gui, move |mut context| {
                            label.set_text(context.gui(), "Pressed Normal Button");
                        }),
                )
                .child(
                    Button::toggle_builder("Toggle Button")
                        .modify_style(|style| style.grow = true)
                        .build(gui, move |mut context, toggled| {
                            label.set_text(
                                context.gui(),
                                &format!("Toggle Button {}", if toggled { "On" } else { "Off" }),
                            );
                        }),
                )
                .child(
                    Button::builder("Confirm Button")
                        .modify_style(|style| style.grow = true)
                        .role(VisualRole::BUTTON_CONFIRM)
                        .build(gui, move |mut context| {
                            label.set_text(context.gui(), "Pressed Confirm Button");
                        }),
                )
                .child(
                    Button::builder("Delete Button")
                        .modify_style(|style| style.grow = true)
                        .role(VisualRole::BUTTON_DELETE)
                        .build(gui, move |mut context| {
                            label.set_text(context.gui(), "Pressed Delete Button");
                        }),
                )
                .build(gui),
        )
        // The default button (the one Enter triggers in a dialog), and a disabled button, whose label is dimmed.
        .child(
            Gui::node_builder()
                .modify_style(|style| style.gap = 16)
                .child(
                    Button::builder("Default Button")
                        .modify_style(|style| style.grow = true)
                        .role(VisualRole::BUTTON_DEFAULT)
                        .build(gui, move |mut context| {
                            label.set_text(context.gui(), "Pressed Default Button");
                        }),
                )
                .child(
                    Button::builder("Disabled Button")
                        .modify_style(|style| style.grow = true)
                        .enabled(false)
                        .build(gui, |_| {}),
                )
                .build(gui),
        )
        // A single-line and a multi-line text field. The handler gets the new text on every change.
        .child(
            Gui::node_builder()
                .modify_style(|style| {
                    style.gap = 16;
                    style.cross_align = Align::Start;
                })
                .child(
                    TextField::builder("Text field")
                        .text("Edit me")
                        .on_submit(move |mut context, text| {
                            label.set_text(context.gui(), &format!("Submitted {text:?}"));
                        })
                        .build(gui, move |mut context, text| {
                            label.set_text(context.gui(), &format!("Text field: {text}"));
                        }),
                )
                .child(
                    TextField::builder("Multi-line text field")
                        .multi_line(3)
                        .modify_style(|style| style.grow = true)
                        .text("Several lines\nof text")
                        .build(gui, |_, _| {}),
                )
                .build(gui),
        )
        // Each option comes with its label, so the app's own type doesn't need to be displayable.
        .child(
            DropdownButton::builder(
                "Number",
                [
                    (DropdownOptions::One, "One"),
                    (DropdownOptions::Two, "Two"),
                    (DropdownOptions::Three, "Three"),
                    (DropdownOptions::Four, "Four"),
                ],
            )
            .build(gui, |_, _| {}),
        )
        // Tabs are buttons in an exclusive group: selecting one deselects the others. A tab bar always comes with its
        // panel, which holds the content. It doesn't switch content yet, so all four tabs share it here. The `settings`
        // example switches pages.
        .child({
            let group = ExclusiveGroup::new(false, move |mut context, index| {
                label.set_text(
                    context.gui(),
                    &format!("Selected Tab {}", index.map(|i| i + 1).unwrap_or_default()),
                );
            });
            let content = Gui::node_builder()
                .modify_style(|style| {
                    style.padding = SideOffsets::new_all_same(8);
                    style.gap = 8;
                })
                .child(
                    Button::checkbox_builder("Checkbox").build(gui, move |mut context, toggled| {
                        label.set_text(
                            context.gui(),
                            &format!("Checkbox {}", if toggled { "On" } else { "Off" }),
                        );
                    }),
                )
                .child(Slider::builder("Slider").modify_style(|style| style.grow = true).build(
                    gui,
                    move |mut context, value| {
                        label.set_text(context.gui(), &format!("Moved Slider {}", value));
                    },
                ))
                .build(gui);
            TabsBuilder::new(gui, group, content)
                .tabs(gui, ["One", "Two", "Three", "Four"], 1)
                .build(gui)
        })
        .build(gui)
}

fn main() {
    let window_attributes = Window::default_attributes().with_title("Gallery Example");
    run(window_attributes, Themes::built_in(), (), build_gui);
}
