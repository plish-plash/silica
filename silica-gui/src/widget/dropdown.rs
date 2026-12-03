use std::rc::Rc;

use crate::*;

/// The arrow at the right of a dropdown button, drawn by the theme.
struct DropdownArrow;

impl Widget for DropdownArrow {
    fn draw(&mut self, context: &mut DrawContext) {
        let area = context.area();
        let renderer = context.renderer();
        renderer.theme().draw_dropdown_arrow(renderer, area.content_rect);
    }
    fn accessibility(
        &self,
        node: &mut accessibility::accesskit::Node,
        _context: &mut accessibility::AccessibilityContext,
    ) {
        // Decoration: the dropdown says that it has a popup.
        node.set_hidden();
    }
}

/// The container of a dropdown's menu, shown as a modal popup. It closes the menu on a click outside it or Escape, and
/// moves the focus between the items with the arrow keys.
struct PopupMenu {
    close: EventFn<(), PopupMenu>,
    move_focus: EventFn<bool, PopupMenu>,
}

impl Widget for PopupMenu {
    fn input(&mut self, input: &GuiInput, context: &mut InputContext) -> InputAction {
        let area = context.area();
        if input.blocked {
            return InputAction::Pass;
        }
        match &input.event {
            // A press outside the menu closes it, and is consumed: the widgets below are blocked while it is open.
            InputKind::PointerDown { .. } => {
                if !area.background_rect.contains(input.pointer) {
                    context.queue(&self.close, ());
                }
                InputAction::Block
            }
            InputKind::Key(key) if key.is_first_press(Key::Escape) => {
                context.queue(&self.close, ());
                InputAction::Block
            }
            InputKind::Key(key) if key.is_press(Key::ArrowDown) || key.is_press(Key::ArrowUp) => {
                context.queue(&self.move_focus, key.key == Key::ArrowDown);
                InputAction::Block
            }
            _ => InputAction::Pass,
        }
    }
    fn draw(&mut self, _context: &mut DrawContext) {}
    fn accessibility(
        &self,
        node: &mut accessibility::accesskit::Node,
        _context: &mut accessibility::AccessibilityContext,
    ) {
        node.set_role(accessibility::accesskit::Role::Menu);
    }
}

/// A button that shows the selected option and opens a menu of all the options when clicked.
///
/// `T` is the app's own option type. The handler receives the option the user picked.
pub struct DropdownButton<T> {
    state: ButtonState,
    /// Opens the menu below the dropdown, whose content box is the parameter.
    show: EventFn<PhysicalRect, Self>,
    value: T,
    on_selected: EventFn<T, Self>,
    options: Vec<T>,
    option_labels: Rc<Vec<String>>,
    label: WidgetId<Label>,
    menu: Option<NodeId>,
    selected_index: usize,
    name: String,
}

impl<T: Clone + 'static> DropdownButton<T> {
    fn create_label(gui: &mut Gui, text: &str) -> WidgetId<Label> {
        let label = LabelBuilder::new(text)
            .style(Style {
                grow: true,
                margin: SideOffsets::new(0, 6, 0, 6),
                ..Default::default()
            })
            .font_size(Button::LABEL_FONT_SIZE)
            .build(gui);
        // The dropdown reports the selected option as its value, so the label would only repeat it.
        if let Some(label) = gui.get_widget_mut(label) {
            label.accessibility_hidden = true;
        }
        label
    }
    fn create_menu(gui: &mut Gui, dropdown: WidgetId<Self>) -> Option<WidgetId<PopupMenu>> {
        let mut builder = NodeBuilder::new().modify_style(|style| {
            style.direction = Direction::Column;
            style.border = SideOffsets::new_all_same(1);
        });
        let labels = gui.get_widget(dropdown)?.option_labels.clone();
        for (index, label) in labels.iter().enumerate() {
            builder = builder.child(
                ButtonBuilder::new()
                    .button_style(ButtonStyle::Flat)
                    .label(gui, label)
                    .build(gui, move |mut context| {
                        let gui = context.gui();
                        dropdown.hide_menu(gui);
                        if let Some((event, param)) = dropdown.set_value_event(gui, index) {
                            context.executor().queue_from(dropdown, &event, param);
                        }
                    }),
            );
        }
        Some(builder.build_widget(
            gui,
            PopupMenu {
                close: EventFn::new(move |mut context, ()| dropdown.hide_menu(context.gui())),
                move_focus: EventFn::new(|mut context, forward| context.gui().move_focus(forward)),
            },
        ))
    }

    /// Creates a detached dropdown named `name` with `options`, each an option and the label it is shown with, and the
    /// option at `selected_index` selected.
    ///
    /// The name is what assistive technology reads for the dropdown, usually the same as the text next to it; the
    /// selected option's label is its value.
    ///
    /// Options and their labels are given together, so each option always has a label, and the app's own option type
    /// doesn't need to be displayable.
    ///
    /// # Panics
    ///
    /// Panics if `selected_index` is out of range, which includes `options` being empty.
    pub fn create<F, S>(
        gui: &mut Gui,
        name: &str,
        options: impl IntoIterator<Item = (T, S)>,
        selected_index: usize,
        on_selected: F,
    ) -> WidgetId<Self>
    where
        F: Fn(EventContext<Self>, T) + 'static,
        S: Into<String>,
    {
        let (options, labels): (Vec<T>, Vec<String>) = options
            .into_iter()
            .map(|(option, label)| (option, label.into()))
            .unzip();
        assert!(
            selected_index < options.len(),
            "dropdown selected index {selected_index} is out of range for {} options",
            options.len()
        );
        let show_fn = EventFn::new(move |mut context: EventContext<Self>, rect: PhysicalRect| {
            let dropdown = context.widget();
            let gui = context.gui();
            // An earlier handler may have deleted the dropdown.
            let Some(menu) = Self::create_menu(gui, dropdown) else {
                return;
            };
            gui.add_popup(menu, PhysicalPoint::new(rect.min_x(), rect.max_y()), true);
            if let Some(dropdown) = gui.get_widget_mut(dropdown) {
                dropdown.menu = Some(menu.into());
                // The menu has the focus; start at the selected option.
                let selected = dropdown.selected_index;
                if let Some(item) = gui.children(menu).get(selected).copied() {
                    gui.set_focus(item);
                }
            }
        });

        let label = Self::create_label(gui, &labels[selected_index]);
        let arrow = gui.create_widget(
            Style {
                min_size: Size::splat(32),
                ..Default::default()
            },
            DropdownArrow,
        );
        let value = options[selected_index].clone();
        let dropdown = DropdownButton {
            state: ButtonState::Normal,
            show: show_fn,
            value,
            on_selected: EventFn::new(on_selected),
            options,
            option_labels: Rc::new(labels),
            label,
            menu: None,
            selected_index,
            name: name.to_string(),
        };
        NodeBuilder::new()
            .style(Button::style())
            .child(label)
            .child(arrow)
            .build_widget(gui, dropdown)
    }
}
impl<T> DropdownButton<T> {
    fn enabled(&self) -> bool {
        self.state != ButtonState::Disable
    }
}
impl<T: 'static> Widget for DropdownButton<T> {
    fn input(&mut self, input: &GuiInput, context: &mut InputContext) -> InputAction {
        let area = context.area();
        // It behaves like a button, and opens the menu when activated.
        let state_input = self.state.handle_input(input, None, area.content_rect);
        if state_input.changed {
            context.request_redraw();
        }
        if state_input.clicked {
            context.queue(&self.show, area.content_rect);
        }
        state_input.action
    }
    fn draw(&mut self, context: &mut DrawContext) {
        let area = context.area();
        let renderer = context.renderer();
        // Drawn as a button, pressed in while the menu is open.
        renderer.theme().draw_button(
            renderer,
            area.content_rect,
            ButtonStyle::Normal,
            self.menu.is_some(),
            self.state,
        );
    }
    fn focusable(&self) -> bool {
        self.enabled()
    }
    fn accessibility(
        &self,
        node: &mut accessibility::accesskit::Node,
        _context: &mut accessibility::AccessibilityContext,
    ) {
        use accessibility::accesskit::{Action, HasPopup, Role};
        node.set_role(Role::ComboBox);
        node.set_label(self.name.as_str());
        node.set_value(self.option_labels[self.selected_index].as_str());
        node.set_has_popup(HasPopup::Menu);
        node.set_expanded(self.menu.is_some());
        if self.enabled() {
            node.add_action(Action::Click);
            node.add_action(Action::Expand);
        } else {
            node.set_disabled();
        }
    }
    fn accessibility_action(
        &mut self,
        request: &accessibility::accesskit::ActionRequest,
        context: &mut InputContext,
    ) -> bool {
        use accessibility::accesskit::Action;
        let area = context.area();
        let opens = matches!(request.action, Action::Click | Action::Expand);
        if opens && self.menu.is_none() && self.enabled() {
            context.queue(&self.show, area.content_rect);
            true
        } else {
            false
        }
    }
}
impl<T: Clone + 'static> WidgetId<DropdownButton<T>> {
    fn hide_menu(&self, gui: &mut Gui) {
        let Some(dropdown) = gui.get_widget_mut(*self) else {
            return;
        };
        if let Some(menu) = dropdown.menu.take() {
            gui.remove_popup(menu);
            gui.delete(menu);
        }
    }
    fn set_value_event(&self, gui: &mut Gui, index: usize) -> Option<(EventFn<T, DropdownButton<T>>, T)> {
        let dropdown = gui.get_widget_mut(*self)?;
        let value = dropdown.options[index].clone();
        dropdown.value = value.clone();
        dropdown.selected_index = index;
        let label = dropdown.label;
        let option_labels = dropdown.option_labels.clone();
        let event = dropdown.on_selected.clone();
        label.set_text(gui, &option_labels[index]);
        Some((event, value))
    }
    /// The selected option, or `None` if the dropdown has been deleted.
    pub fn value(&self, gui: &Gui) -> Option<T> {
        gui.get_widget(*self).map(|dropdown| dropdown.value.clone())
    }
}
