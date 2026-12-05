use std::{marker::PhantomData, rc::Rc};

use crate::*;

/// What kind of control a button is: what assistive technology calls it, whether it shows a check mark when it is on,
/// and the visual role it is drawn with unless it is given another. Chosen by the function that creates the builder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ButtonKind {
    /// A push button, toggle button or radio button, drawn as [`VisualRole::BUTTON`].
    Button,
    /// A check box, which draws [`VisualRole::CHECKMARK`] when it is on, drawn as [`VisualRole::BUTTON_CHECKBOX`].
    CheckBox,
    /// A tab in a [`TabsBuilder`] tab bar, drawn as [`VisualRole::BUTTON_TAB`].
    Tab,
    /// An item in a menu, drawn as [`VisualRole::BUTTON_FLAT`].
    MenuItem,
}

impl ButtonKind {
    /// The visual role a button of this kind is drawn with, unless it is given another.
    fn default_role(self) -> VisualRole {
        match self {
            ButtonKind::Button => VisualRole::BUTTON,
            ButtonKind::CheckBox => VisualRole::BUTTON_CHECKBOX,
            ButtonKind::Tab => VisualRole::BUTTON_TAB,
            ButtonKind::MenuItem => VisualRole::BUTTON_FLAT,
        }
    }
}

/// The interaction state of a button-like widget, used to choose how the theme draws it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonState {
    /// Enabled, with the pointer elsewhere.
    Normal,
    /// The pointer is over the button.
    Hover,
    /// The button is being pressed, by the pointer or by its shortcut.
    Press,
    /// The button is disabled and ignores input.
    Disable,
}

/// The result of [`ButtonState::handle_input`].
pub struct ButtonStateInput {
    /// What to return from [`Widget::input`].
    pub action: InputAction,
    /// The state changed, so the widget should request a redraw.
    pub changed: bool,
    /// The button was activated by this event.
    pub clicked: bool,
}

impl From<ButtonState> for Interaction {
    fn from(state: ButtonState) -> Self {
        match state {
            ButtonState::Normal => Interaction::Normal,
            ButtonState::Hover => Interaction::Hover,
            ButtonState::Press => Interaction::Press,
            ButtonState::Disable => Interaction::Disabled,
        }
    }
}

impl ButtonState {
    /// Updates the state for an input event, for widgets that behave like a button.
    ///
    /// The pointer is over the widget if it is inside `rect` and the event isn't blocked. Pressing the primary button
    /// over the widget presses it and captures the pointer. Releasing the button activates the widget if the pointer
    /// is still over it; dragging off first cancels the click.
    ///
    /// From the keyboard, a focused widget is pressed by Space and activated when it is released, and activated at once
    /// by Enter. Pressing `shortcut` activates it at once, focused or not. These keys are consumed.
    ///
    /// Disabled widgets still consume pointer events over them, but never change state or react to keys.
    pub fn handle_input(
        &mut self,
        input: &GuiInput,
        shortcut: Option<Shortcut>,
        rect: PhysicalRect,
    ) -> ButtonStateInput {
        let pointer_over = input.pointer_over(rect);
        let pointer_action = if input.event.is_pointer() && (pointer_over || input.captured) {
            InputAction::Block
        } else {
            InputAction::Pass
        };
        if *self == ButtonState::Disable {
            return ButtonStateInput {
                action: pointer_action,
                changed: false,
                clicked: false,
            };
        }
        if matches!(input.event, InputKind::Text(_)) {
            // Text, such as the space that Space types, doesn't change anything.
            return ButtonStateInput {
                action: InputAction::Pass,
                changed: false,
                clicked: false,
            };
        }
        let hover = if pointer_over {
            ButtonState::Hover
        } else {
            ButtonState::Normal
        };
        if let Some(key) = input.event.key() {
            let key = *key;
            let focused = input.focused;
            let (state, clicked) = if shortcut.is_some_and(|shortcut| shortcut.matches(&key))
                || (focused && key.is_first_press(Key::Enter))
            {
                (ButtonState::Press, true)
            } else if focused && key.is_press(Key::Space) {
                (ButtonState::Press, false)
            } else if focused && key.key == Key::Space && !key.pressed && *self == ButtonState::Press {
                (ButtonState::Normal, true)
            } else if *self == ButtonState::Press && !input.captured {
                // Any other key releases a press made by a key.
                (ButtonState::Normal, false)
            } else {
                // Other keys don't change hover.
                return ButtonStateInput {
                    action: InputAction::Pass,
                    changed: false,
                    clicked: false,
                };
            };
            let changed = *self != state;
            *self = state;
            let consumed = state == ButtonState::Press || clicked;
            return ButtonStateInput {
                action: if consumed {
                    InputAction::Block
                } else {
                    InputAction::Pass
                },
                changed,
                clicked,
            };
        }
        let action = pointer_action;
        let (state, clicked) = if input.captured {
            if input.event.is_primary_up() {
                (hover, pointer_over)
            } else if pointer_over {
                (ButtonState::Press, false)
            } else {
                (ButtonState::Normal, false)
            }
        } else if pointer_over && input.event.is_primary_down() {
            (ButtonState::Press, false)
        } else {
            (hover, false)
        };
        let changed = *self != state;
        *self = state;
        ButtonStateInput {
            action,
            changed,
            clicked,
        }
    }
}

#[derive(Clone)]
enum ButtonEvent {
    Normal(EventFn<(), Button>),
    Toggle(EventFn<bool, Button>),
    Exclusive(Rc<ExclusiveGroup>, usize),
}

/// Builds a [`Button`]. Create one with the function on [`Button`] for the kind of button:
///
/// | Function | Builds | Then |
/// |---|---|---|
/// | [`Button::builder`] | a push button | `build(gui, on_clicked)` |
/// | [`Button::toggle_builder`] | a toggle button | `build(gui, on_toggled)` |
/// | [`Button::checkbox_builder`] | a check box | `build(gui, on_toggled)` |
/// | [`Button::radio_builder`] | a radio button | `build(gui, group)` |
/// | [`Button::content_builder`] | a button whose content is its children | `build(gui, on_clicked)` or `build_toggle` |
///
/// The type parameter is the kind of button, so each kind has only the methods that make sense for it. Everything a
/// button needs is a parameter: its label or accessible name, which assistive technology reads, is a parameter of the
/// function that creates the builder, and its handler a parameter of `build`.
///
/// ```no_run
/// # use silica_gui::*;
/// # fn example(gui: &mut Gui) -> WidgetId<Button> {
/// Button::builder("Delete")
///     .role(VisualRole::BUTTON_DELETE)
///     .build(gui, |mut context| {
///         context.gui().request_exit();
///     })
/// # }
/// ```
///
/// Only a content button has children. A labeled button's only content is its label:
///
/// ```compile_fail,E0599
/// # use silica_gui::*;
/// # fn example(gui: &mut Gui, icon: NodeId) {
/// Button::builder("Close").child(icon).build(gui, |_| {});
/// # }
/// ```
///
/// ```no_run
/// # use silica_gui::*;
/// # fn example(gui: &mut Gui, icon: NodeId) {
/// Button::content_builder("Close")
///     .child(icon)
///     .build(gui, |_| {});
/// # }
/// ```
///
/// Buttons are at least [`MetricRole::BUTTON_MIN_WIDTH`] by [`MetricRole::CONTROL_HEIGHT`] (check boxes are
/// [`MetricRole::CONTROL_HEIGHT`] square), set by their [`metric_style`](Builder::metric_style), and their content is
/// centered vertically.
#[must_use]
pub struct ButtonBuilder<K> {
    node: NodeBuilder,
    kind: ButtonKind,
    /// The text of the label, created by `build`. A check box and a content button have none.
    label: Option<String>,
    /// The name of a button without a label.
    accessible_label: Option<String>,
    role: Option<VisualRole>,
    enabled: bool,
    toggled: bool,
    shortcut: Option<Shortcut>,
    button_kind: PhantomData<K>,
}

/// A [`ButtonBuilder`] for a push button, which calls its handler each time it is activated.
pub struct PushButton;
/// A [`ButtonBuilder`] for a toggle button, which switches between on and off each time it is activated.
pub struct ToggleButton;
/// A [`ButtonBuilder`] for a check box: a square toggle button that shows a check mark when on.
pub struct CheckBox;
/// A [`ButtonBuilder`] for a radio button, one of an [`ExclusiveGroup`] where at most one is on.
pub struct RadioButton;
/// A [`ButtonBuilder`] for a button whose content is its children, such as an icon, instead of a label.
pub struct ContentButton;
/// A [`ButtonBuilder`] for a tab, which only a tab view creates.
pub(crate) struct Tab;
/// A [`ButtonBuilder`] for a menu item, which only a menu creates.
pub(crate) struct MenuItem;

impl<K> ButtonBuilder<K> {
    fn new(kind: ButtonKind, label: Option<&str>, accessible_label: Option<&str>) -> Self {
        let metric_style = if kind == ButtonKind::CheckBox {
            MetricStyle::square(MetricRole::CONTROL_HEIGHT)
        } else {
            Button::METRIC_STYLE
        };
        ButtonBuilder {
            node: Gui::node_builder().style(Button::style()).metric_style(metric_style),
            kind,
            label: label.map(str::to_string),
            accessible_label: accessible_label.map(str::to_string),
            role: None,
            enabled: true,
            toggled: false,
            shortcut: None,
            button_kind: PhantomData,
        }
    }
    /// Sets the visual role the button is drawn with, such as [`VisualRole::BUTTON_DELETE`] or an app's own role. The
    /// default depends on the kind of button: [`VisualRole::BUTTON`], or [`VisualRole::BUTTON_CHECKBOX`] for a check
    /// box.
    pub fn role(mut self, role: VisualRole) -> Self {
        self.role = Some(role);
        self
    }
    /// Sets whether the button starts enabled. The default is `true`.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    /// Sets a keyboard shortcut that activates the button.
    pub fn shortcut(mut self, shortcut: Shortcut) -> Self {
        self.shortcut = Some(shortcut);
        self
    }
    /// Sets whether the button starts on. The default is `false`.
    fn set_toggled(mut self, toggled: bool) -> Self {
        self.toggled = toggled;
        self
    }
    fn finish(self, gui: &mut Gui, mut button: Button) -> WidgetId<Button> {
        button.kind = self.kind;
        button.role = self.role.unwrap_or(self.kind.default_role());
        button.set_enabled(self.enabled);
        button.shortcut = self.shortcut;
        button.accessible_label = self.accessible_label;
        let has_pip = button.has_pip();
        let widget = self.node.build_widget(gui, button);
        if let Some(text) = self.label {
            let label = Button::create_label(gui, &text);
            gui.add_child(widget, label);
        }
        if has_pip {
            // The space the pip is drawn in, kept when it is off so the label doesn't move.
            let slot = Gui::node_builder()
                .metric_style(MetricStyle::square(MetricRole::CONTROL_HEIGHT))
                .build(gui);
            gui.insert_child(widget, 0, slot);
        }
        widget
    }
    fn build_push<F>(self, gui: &mut Gui, on_clicked: F) -> WidgetId<Button>
    where
        F: Fn(EventContext<Button>) + 'static,
    {
        let event = ButtonEvent::Normal(EventFn::new(move |context, ()| on_clicked(context)));
        self.finish(gui, Button::new(event, false))
    }
    fn build_toggled<F>(self, gui: &mut Gui, on_toggled: F) -> WidgetId<Button>
    where
        F: Fn(EventContext<Button>, bool) + 'static,
    {
        let toggled = self.toggled;
        self.finish(gui, Button::new(ButtonEvent::Toggle(EventFn::new(on_toggled)), toggled))
    }
    fn build_exclusive(self, gui: &mut Gui, group: &Rc<ExclusiveGroup>) -> WidgetId<Button> {
        let index = group.buttons.borrow().len();
        if self.toggled {
            group.on_count.set(group.on_count.get() + 1);
        }
        let toggled = self.toggled;
        let widget = self.finish(gui, Button::new(ButtonEvent::Exclusive(group.clone(), index), toggled));
        group.buttons.borrow_mut().push(widget);
        widget
    }
}
impl<K> Builder for ButtonBuilder<K> {
    fn node_builder(&mut self) -> &mut NodeBuilder {
        &mut self.node
    }
}
/// The children are the button's content, such as an icon.
impl ContainerBuilder for ButtonBuilder<ContentButton> {}

impl ButtonBuilder<PushButton> {
    /// Creates the push button, which calls `on_clicked` each time it is activated.
    pub fn build<F>(self, gui: &mut Gui, on_clicked: F) -> WidgetId<Button>
    where
        F: Fn(EventContext<Button>) + 'static,
    {
        self.build_push(gui, on_clicked)
    }
}
impl ButtonBuilder<ToggleButton> {
    /// Sets whether the button starts on. The default is `false`.
    pub fn toggled(self, toggled: bool) -> Self {
        self.set_toggled(toggled)
    }
    /// Creates the toggle button, which calls `on_toggled` with its new state each time it is activated.
    pub fn build<F>(self, gui: &mut Gui, on_toggled: F) -> WidgetId<Button>
    where
        F: Fn(EventContext<Button>, bool) + 'static,
    {
        self.build_toggled(gui, on_toggled)
    }
}
impl ButtonBuilder<CheckBox> {
    /// Sets whether the check box starts checked. The default is `false`.
    pub fn toggled(self, toggled: bool) -> Self {
        self.set_toggled(toggled)
    }
    /// Creates the check box, which calls `on_toggled` with its new state each time it is activated.
    pub fn build<F>(self, gui: &mut Gui, on_toggled: F) -> WidgetId<Button>
    where
        F: Fn(EventContext<Button>, bool) + 'static,
    {
        self.build_toggled(gui, on_toggled)
    }
}
impl ButtonBuilder<RadioButton> {
    /// Sets whether the radio button starts on. At most one button in a group should. The default is `false`.
    pub fn toggled(self, toggled: bool) -> Self {
        self.set_toggled(toggled)
    }
    /// Creates the radio button in `group`, whose handler is called when it is selected. Its index in the group is
    /// the number of buttons added to the group before it.
    pub fn build(self, gui: &mut Gui, group: &Rc<ExclusiveGroup>) -> WidgetId<Button> {
        self.build_exclusive(gui, group)
    }
}
impl ButtonBuilder<ContentButton> {
    /// Sets whether the button starts on, if it is built with [`build_toggle`](Self::build_toggle). The default is
    /// `false`.
    pub fn toggled(self, toggled: bool) -> Self {
        self.set_toggled(toggled)
    }
    /// Creates a push button, which calls `on_clicked` each time it is activated.
    pub fn build<F>(self, gui: &mut Gui, on_clicked: F) -> WidgetId<Button>
    where
        F: Fn(EventContext<Button>) + 'static,
    {
        self.build_push(gui, on_clicked)
    }
    /// Creates a toggle button, which calls `on_toggled` with its new state each time it is activated.
    pub fn build_toggle<F>(self, gui: &mut Gui, on_toggled: F) -> WidgetId<Button>
    where
        F: Fn(EventContext<Button>, bool) + 'static,
    {
        self.build_toggled(gui, on_toggled)
    }
}
impl ButtonBuilder<Tab> {
    /// Sets whether the tab starts active. The default is `false`.
    pub(crate) fn toggled(self, toggled: bool) -> Self {
        self.set_toggled(toggled)
    }
    /// Creates the tab in `group`.
    pub(crate) fn build(self, gui: &mut Gui, group: &Rc<ExclusiveGroup>) -> WidgetId<Button> {
        self.build_exclusive(gui, group)
    }
}
impl ButtonBuilder<MenuItem> {
    /// Creates the menu item, which calls `on_clicked` when it is activated.
    pub(crate) fn build<F>(self, gui: &mut Gui, on_clicked: F) -> WidgetId<Button>
    where
        F: Fn(EventContext<Button>) + 'static,
    {
        self.build_push(gui, on_clicked)
    }
}

/// A push button, toggle button, check box, radio button or tab.
///
/// Create one with one of the builders ([`builder`](Self::builder), [`toggle_builder`](Self::toggle_builder),
/// [`checkbox_builder`](Self::checkbox_builder), [`radio_builder`](Self::radio_builder),
/// [`content_builder`](Self::content_builder); see [`ButtonBuilder`]), or with [`create`](Self::create) or
/// [`create_toggle`](Self::create_toggle). Its content (usually a label) is its children. It is activated when the
/// primary button is released over it, having been pressed over it, or when its shortcut is pressed.
pub struct Button {
    kind: ButtonKind,
    role: VisualRole,
    state: ButtonState,
    shortcut: Option<Shortcut>,
    toggled: bool,
    on_clicked: ButtonEvent,
    accessible_label: Option<String>,
}

impl Button {
    pub(super) fn style() -> Style {
        Style {
            cross_align: Align::Center,
            ..Default::default()
        }
    }
    /// A button's minimum size: [`MetricRole::BUTTON_MIN_WIDTH`] by [`MetricRole::CONTROL_HEIGHT`].
    pub(super) const METRIC_STYLE: MetricStyle =
        MetricStyle::min_size(MetricRole::BUTTON_MIN_WIDTH, MetricRole::CONTROL_HEIGHT);
    /// The metrics of a label in a button: grows to fill it, with [`MetricRole::BUTTON_PADDING`] around it.
    pub(super) fn label_builder(text: &str) -> LabelBuilder<'_> {
        Label::builder(text)
            .style(Style {
                grow: true,
                ..Default::default()
            })
            .metric_style(MetricStyle {
                margin: Some(MetricRole::BUTTON_PADDING),
                ..Default::default()
            })
    }
    fn create_label(gui: &mut Gui, text: &str) -> WidgetId<Label> {
        Self::label_builder(text).align(TextAlign::Center).build(gui)
    }

    /// A builder for a push button with a centered text `label`, which is also its accessible name.
    pub fn builder(label: &str) -> ButtonBuilder<PushButton> {
        ButtonBuilder::new(ButtonKind::Button, Some(label), None)
    }
    /// A builder for a toggle button with a centered text `label`, which is also its accessible name. It is off
    /// unless `toggled`, and shows a pip at its leading edge when on.
    pub fn toggle_builder(label: &str) -> ButtonBuilder<ToggleButton> {
        ButtonBuilder::new(ButtonKind::Button, Some(label), None)
    }
    /// A builder for a check box, unchecked unless `toggled`. A check box has no
    /// text of its own, so `name` is what assistive technology reads for it, usually the same as the text next to it.
    pub fn checkbox_builder(name: &str) -> ButtonBuilder<CheckBox> {
        ButtonBuilder::new(ButtonKind::CheckBox, None, Some(name))
    }
    /// A builder for a radio button with a centered text `label`, which is also its accessible name. It joins a group
    /// when it is built, is off unless `toggled`, and shows a pip at its
    /// leading edge when on.
    pub fn radio_builder(label: &str) -> ButtonBuilder<RadioButton> {
        ButtonBuilder::new(ButtonKind::Button, Some(label), None)
    }
    /// A builder for a button whose content is its children, such as an icon, instead of a label. `name` is what
    /// assistive technology reads for it.
    pub fn content_builder(name: &str) -> ButtonBuilder<ContentButton> {
        ButtonBuilder::new(ButtonKind::Button, None, Some(name))
    }
    /// A builder for a tab with a text `label`, for a tab view.
    pub(crate) fn tab_builder(label: &str) -> ButtonBuilder<Tab> {
        ButtonBuilder::new(ButtonKind::Tab, Some(label), None)
    }
    /// A builder for a menu item with a text `label`, for a menu.
    pub(crate) fn menu_item_builder(label: &str) -> ButtonBuilder<MenuItem> {
        ButtonBuilder::new(ButtonKind::MenuItem, Some(label), None)
    }
    /// A button widget, of [`ButtonKind::Button`] until the builder sets its kind.
    fn new(on_clicked: ButtonEvent, toggled: bool) -> Self {
        Button {
            kind: ButtonKind::Button,
            role: VisualRole::BUTTON,
            state: ButtonState::Normal,
            shortcut: None,
            toggled,
            on_clicked,
            accessible_label: None,
        }
    }
    /// Creates a detached push button with a text label. A shortcut for `Button::builder(label).build(gui,
    /// on_clicked)`.
    pub fn create<F>(gui: &mut Gui, label: &str, on_clicked: F) -> WidgetId<Self>
    where
        F: Fn(EventContext<Button>) + 'static,
    {
        Button::builder(label).build(gui, on_clicked)
    }
    /// Creates a detached toggle button with a text label. A shortcut for
    /// `Button::toggle_builder(label).toggled(toggled).build(gui, on_toggled)`.
    pub fn create_toggle<F>(gui: &mut Gui, label: &str, toggled: bool, on_toggled: F) -> WidgetId<Self>
    where
        F: Fn(EventContext<Button>, bool) + 'static,
    {
        Button::toggle_builder(label).toggled(toggled).build(gui, on_toggled)
    }

    #[cfg(test)]
    pub(crate) fn state(&self) -> ButtonState {
        self.state
    }
    /// Whether the button shows a pip at its leading edge when it is on: a toggle or exclusive button that is an
    /// ordinary button (not a tab, check box or menu item).
    fn has_pip(&self) -> bool {
        self.kind == ButtonKind::Button
            && matches!(self.on_clicked, ButtonEvent::Toggle(_) | ButtonEvent::Exclusive(..))
    }
    /// Does what activating the button does: calls its handler, after switching a toggle button, or selects it in its
    /// group.
    fn activate(&mut self, context: &mut InputContext) {
        match &self.on_clicked {
            ButtonEvent::Normal(event) => context.queue(event, ()),
            ButtonEvent::Toggle(event) => {
                self.toggled = !self.toggled;
                context.queue(event, self.toggled);
            }
            ButtonEvent::Exclusive(group, index) => {
                if !self.toggled || group.allow_deselect {
                    let group = group.clone();
                    let index = *index;
                    self.set_toggled(!self.toggled);
                    let param = if self.toggled {
                        context.queue(&group.deselect_others, (group.clone(), index));
                        Some(index)
                    } else {
                        None
                    };
                    context.queue(&group.on_selected, param);
                }
            }
        }
    }
    /// Sets the name assistive technology reads for the button, instead of the text of its labels.
    pub fn set_accessible_label(&mut self, label: Option<String>) {
        self.accessible_label = label;
    }
    /// Whether the button accepts input.
    pub fn enabled(&self) -> bool {
        self.state != ButtonState::Disable
    }
    /// Enables or disables the button.
    pub fn set_enabled(&mut self, enabled: bool) {
        if enabled {
            if self.state == ButtonState::Disable {
                self.state = ButtonState::Normal;
            }
        } else {
            self.state = ButtonState::Disable;
        }
    }
    /// Whether a toggle, exclusive or check box button is on.
    pub fn toggled(&self) -> bool {
        self.toggled
    }
    /// Turns the button on or off, without calling its handler.
    pub fn set_toggled(&mut self, toggled: bool) {
        if let ButtonEvent::Exclusive(group, _) = &self.on_clicked
            && toggled != self.toggled
        {
            let count = group.on_count.get();
            group
                .on_count
                .set(if toggled { count + 1 } else { count.saturating_sub(1) });
        }
        self.toggled = toggled;
    }
}
impl Widget for Button {
    fn input(&mut self, input: &GuiInput, context: &mut InputContext) -> InputAction {
        let area = context.area();
        let state_input = self.state.handle_input(input, self.shortcut, area.content_rect);
        if state_input.changed {
            context.request_redraw();
        }
        if state_input.clicked {
            self.activate(context);
        }
        // In an exclusive group, such as tabs, the arrow keys select the previous or next button.
        if let ButtonEvent::Exclusive(group, index) = &self.on_clicked
            && input.focused
            && self.enabled()
            && let Some(key) = input.event.key()
        {
            let step = if key.is_press(Key::ArrowLeft) || key.is_press(Key::ArrowUp) {
                Some(-1)
            } else if key.is_press(Key::ArrowRight) || key.is_press(Key::ArrowDown) {
                Some(1)
            } else {
                None
            };
            if let Some(step) = step {
                context.queue(&group.select_neighbor, (group.clone(), *index, step));
                return InputAction::Block;
            }
        }
        state_input.action
    }
    fn draw(&mut self, context: &mut DrawContext) {
        let mut rect = context.area().content_rect;
        let scale = context.scale();
        // Only tabs look different when on: the active tab joins the panel below it, so its look extends over the
        // panel's top border. Other buttons show that they are on with a pip or a check mark.
        let active_tab = self.kind == ButtonKind::Tab && self.toggled;
        if active_tab {
            let border = context.theme().surface_border(SurfaceRole::PANEL).unwrap_or_default()[0];
            rect.size.height += border.to_physical(scale);
        }
        let foreground = context.draw_visual(self.role, VisualState::new(self.state.into(), active_tab), rect);
        // The label is drawn in the button's foreground, which is dimmed when it is disabled. So are the pip and the
        // check mark.
        context.set_foreground(foreground);
        let content = context.area().content_rect;
        if self.kind == ButtonKind::CheckBox && self.toggled {
            context.draw_visual(VisualRole::CHECKMARK, VisualState::default(), content);
        }
        if self.has_pip() && self.toggled {
            // In the slot at the leading edge, which is the control height wide.
            let side = context
                .theme()
                .metric(MetricRole::CONTROL_HEIGHT)
                .unwrap_or(0.0)
                .round() as i32;
            let slot = PhysicalRect::new(
                content.origin,
                PhysicalSize::new(side.to_physical(scale), content.height()),
            );
            context.draw_visual(VisualRole::PIP, VisualState::default(), slot);
        }
    }
    fn accessibility(
        &self,
        node: &mut accessibility::accesskit::Node,
        _context: &mut accessibility::AccessibilityContext,
    ) {
        use accessibility::accesskit::{Action, Role, Toggled};
        let role = match (&self.on_clicked, self.kind) {
            (_, ButtonKind::CheckBox) => Role::CheckBox,
            (_, ButtonKind::Tab) => Role::Tab,
            (_, ButtonKind::MenuItem) => Role::MenuItem,
            (ButtonEvent::Exclusive(..), ButtonKind::Button) => Role::RadioButton,
            (_, ButtonKind::Button) => Role::Button,
        };
        node.set_role(role);
        match &self.on_clicked {
            ButtonEvent::Toggle(_) | ButtonEvent::Exclusive(..) if role == Role::Tab => node.set_selected(self.toggled),
            ButtonEvent::Toggle(_) | ButtonEvent::Exclusive(..) => node.set_toggled(Toggled::from(self.toggled)),
            _ => {}
        }
        if let Some(label) = &self.accessible_label {
            node.set_label(label.as_str());
        }
        if self.enabled() {
            node.add_action(Action::Click);
        } else {
            node.set_disabled();
        }
    }
    fn accessibility_action(
        &mut self,
        request: &accessibility::accesskit::ActionRequest,
        context: &mut InputContext,
    ) -> bool {
        if request.action == accessibility::accesskit::Action::Click && self.enabled() {
            self.activate(context);
            context.request_redraw();
            true
        } else {
            false
        }
    }
    fn focusable(&self) -> bool {
        // An exclusive group is a single stop for Tab: only the button that is on is focusable, or every button if none
        // is. The arrow keys move between the buttons.
        self.enabled()
            && match &self.on_clicked {
                ButtonEvent::Exclusive(group, _) => self.toggled || group.on_count.get() == 0,
                _ => true,
            }
    }
}
impl WidgetId<Button> {
    /// Whether the button accepts input. `true` if the button has been deleted.
    pub fn enabled(&self, gui: &Gui) -> bool {
        gui.get_widget(*self).map(|button| button.enabled()).unwrap_or(true)
    }
    /// Enables or disables the button. Does nothing if the button has been deleted.
    pub fn set_enabled(&self, gui: &mut Gui, enabled: bool) {
        if let Some(button) = gui.get_widget_mut(*self) {
            button.set_enabled(enabled);
        }
    }
    /// Whether the button is on. `false` if the button has been deleted.
    pub fn toggled(&self, gui: &Gui) -> bool {
        gui.get_widget(*self).map(|button| button.toggled()).unwrap_or(false)
    }
    /// Turns the button on or off, without calling its handler. Does nothing if the button has been deleted.
    pub fn set_toggled(&self, gui: &mut Gui, toggled: bool) {
        if let Some(button) = gui.get_widget_mut(*self) {
            button.set_toggled(toggled);
        }
    }
}
