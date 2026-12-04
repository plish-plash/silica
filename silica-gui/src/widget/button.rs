use std::{marker::PhantomData, rc::Rc};

use crate::*;

/// What kind of control a button is: what assistive technology calls it, and whether it shows a check mark when it is
/// on. How it looks comes from its [`VisualRole`] (see [`ButtonBuilder::role`]), which each kind has a default for.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    /// A push button, toggle button or radio button. Drawn as [`VisualRole::BUTTON`] by default.
    #[default]
    Button,
    /// A check box, which draws [`VisualRole::CHECKMARK`] when it is on. Use [`Button::create_checkbox`]. Drawn as
    /// [`VisualRole::BUTTON_CHECKBOX`] by default.
    CheckBox,
    /// A tab in a [`TabsBuilder`] tab bar. Drawn as [`VisualRole::BUTTON_TAB`] by default.
    Tab,
    /// An item in a menu. Drawn as [`VisualRole::BUTTON_FLAT`] by default.
    MenuItem,
}

impl ButtonKind {
    /// The visual role a button of this kind is drawn with, unless it is given another.
    pub fn default_role(self) -> VisualRole {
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

/// Builds a [`Button`].
///
/// The click handler is a parameter of the `build` method, so it can't be forgotten. Pick the method for the kind of
/// button: [`build`](Self::build) for a push button, [`build_toggle`](Self::build_toggle) for an on/off button, and
/// [`build_exclusive`](Self::build_exclusive) for one of a group where only one can be on.
///
/// ```no_run
/// # use silica_gui::*;
/// # fn example(gui: &mut Gui) -> WidgetId<Button> {
/// ButtonBuilder::new()
///     .role(VisualRole::BUTTON_DELETE)
///     .label(gui, "Delete")
///     .build(gui, |mut context| {
///         context.gui().request_exit();
///     })
/// # }
/// ```
///
/// A button must have an accessible name, so `build` is only available once the builder has a
/// [`label`](Self::label) (whose text names the button) or an [`accessible_label`](Self::accessible_label) (for a
/// button without text, such as an icon-only one). The type parameter tracks this: a new builder is
/// `ButtonBuilder<Unnamed>`, and either method makes it `ButtonBuilder<Named>`.
///
/// ```compile_fail
/// # use silica_gui::*;
/// # fn example(gui: &mut Gui, icon: NodeId) {
/// // An icon-only button without a name doesn't compile.
/// ButtonBuilder::new().child(icon).build(gui, |_| {});
/// # }
/// ```
///
/// ```no_run
/// # use silica_gui::*;
/// # fn example(gui: &mut Gui, icon: NodeId) {
/// ButtonBuilder::new()
///     .child(icon)
///     .accessible_label("Close")
///     .build(gui, |_| {});
/// # }
/// ```
#[must_use]
pub struct ButtonBuilder<N = Unnamed> {
    node: NodeBuilder,
    kind: ButtonKind,
    role: Option<VisualRole>,
    enabled: bool,
    toggled: bool,
    shortcut: Option<Shortcut>,
    accessible_label: Option<String>,
    name: PhantomData<N>,
}

/// A [`ButtonBuilder`] without an accessible name yet, which can't build.
pub struct Unnamed;
/// A [`ButtonBuilder`] with an accessible name, which can build.
pub struct Named;

impl ButtonBuilder<Unnamed> {
    /// A builder for an enabled button of [`ButtonKind::Button`], with the theme's minimum button size
    /// ([`MetricRole::BUTTON_MIN_WIDTH`] by [`MetricRole::CONTROL_HEIGHT`]) and its children centered vertically.
    pub fn new() -> Self {
        Self::default()
    }
}
impl<N> ButtonBuilder<N> {
    /// Replaces the whole style. Prefer [`modify_style`](Self::modify_style). The button's minimum size comes from
    /// its [`metric_style`](Self::metric_style).
    pub fn style(mut self, style: Style) -> Self {
        self.node = self.node.style(style);
        self
    }
    /// Changes the style in place.
    pub fn modify_style<F>(mut self, f: F) -> Self
    where
        F: FnOnce(&mut Style),
    {
        self.node = self.node.modify_style(f);
        self
    }
    /// Sets which style lengths come from the theme's metrics, replacing the button's minimum size. See
    /// [`MetricStyle`].
    pub fn metric_style(mut self, metric_style: MetricStyle) -> Self {
        self.node = self.node.metric_style(metric_style);
        self
    }
    /// Appends the button to `parent` when it is built.
    pub fn parent(mut self, parent: impl Into<NodeId>) -> Self {
        self.node = self.node.parent(parent);
        self
    }
    /// Adds a child to the button's content, such as an icon. The child must be detached. A label added this way
    /// names the button too, but doesn't count as a name for `build`; use [`label`](Self::label).
    pub fn child(mut self, child: impl Into<NodeId>) -> Self {
        self.node = self.node.child(child);
        self
    }
    /// Sets what kind of control the button is. The default is [`ButtonKind::Button`].
    pub fn kind(mut self, kind: ButtonKind) -> Self {
        self.kind = kind;
        self
    }
    /// Sets the visual role the button is drawn with, such as [`VisualRole::BUTTON_DELETE`] or an app's own role. The
    /// default is the kind's [`default_role`](ButtonKind::default_role).
    pub fn role(mut self, role: VisualRole) -> Self {
        self.role = Some(role);
        self
    }
    /// Sets whether the button starts enabled. The default is `true`.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    /// Sets whether a toggle or exclusive button starts on. The default is `false`.
    pub fn toggled(mut self, toggled: bool) -> Self {
        self.toggled = toggled;
        self
    }
    /// Sets a keyboard shortcut that activates the button.
    pub fn shortcut(mut self, shortcut: Shortcut) -> Self {
        self.shortcut = Some(shortcut);
        self
    }
    /// Adds a centered text label as the button's next child. Its text is the button's accessible name.
    pub fn label(mut self, gui: &mut Gui, label: &str) -> ButtonBuilder<Named> {
        let label = Button::create_label(gui, label);
        self.node = self.node.child(label);
        self.named()
    }
    /// Sets the name assistive technology reads for the button, for a button without a text label (an icon-only
    /// button or a check box, for example). It overrides the text of any label.
    pub fn accessible_label(mut self, label: impl Into<String>) -> ButtonBuilder<Named> {
        self.accessible_label = Some(label.into());
        self.named()
    }
    fn named(self) -> ButtonBuilder<Named> {
        ButtonBuilder {
            node: self.node,
            kind: self.kind,
            role: self.role,
            enabled: self.enabled,
            toggled: self.toggled,
            shortcut: self.shortcut,
            accessible_label: self.accessible_label,
            name: PhantomData,
        }
    }
    fn finish(self, gui: &mut Gui, mut button: Button) -> WidgetId<Button> {
        button.kind = self.kind;
        button.role = self.role.unwrap_or(self.kind.default_role());
        button.set_enabled(self.enabled);
        button.shortcut = self.shortcut;
        button.accessible_label = self.accessible_label;
        let has_pip = button.has_pip();
        let widget = self.node.build_widget(gui, button);
        if has_pip {
            // The space the pip is drawn in, kept when it is off so the label doesn't move.
            let slot = NodeBuilder::new()
                .metric_style(MetricStyle::square(MetricRole::CONTROL_HEIGHT))
                .build(gui);
            gui.insert_child(widget, 0, slot);
        }
        widget
    }
}
impl ButtonBuilder<Named> {
    /// Creates a push button that calls `on_clicked` each time it is activated.
    pub fn build<F>(self, gui: &mut Gui, on_clicked: F) -> WidgetId<Button>
    where
        F: Fn(EventContext<Button>) + 'static,
    {
        let button = Button::new(on_clicked);
        self.finish(gui, button)
    }
    /// Creates a button that switches between on and off each time it is activated, and calls `on_clicked` with the
    /// new state.
    pub fn build_toggle<F>(self, gui: &mut Gui, on_clicked: F) -> WidgetId<Button>
    where
        F: Fn(EventContext<Button>, bool) + 'static,
    {
        let button = Button::new_toggle(self.toggled, on_clicked);
        self.finish(gui, button)
    }
    /// Creates a button in `group`, where at most one button is on. Its index in the group is the number of buttons
    /// added to the group before it.
    pub fn build_exclusive(self, gui: &mut Gui, group: &Rc<ExclusiveGroup>) -> WidgetId<Button> {
        let button = Button::new_exclusive(self.toggled, group.clone());
        let widget = self.finish(gui, button);
        group.buttons.borrow_mut().push(widget);
        widget
    }
}
impl Default for ButtonBuilder<Unnamed> {
    fn default() -> Self {
        ButtonBuilder {
            node: NodeBuilder::new()
                .style(Button::style())
                .metric_style(Button::METRIC_STYLE),
            kind: ButtonKind::default(),
            role: None,
            enabled: true,
            toggled: false,
            shortcut: None,
            accessible_label: None,
            name: PhantomData,
        }
    }
}

/// A push button, toggle button, check box or tab.
///
/// Create one with [`ButtonBuilder`], or with [`create`](Self::create), [`create_toggle`](Self::create_toggle) or
/// [`create_checkbox`](Self::create_checkbox). Its content (usually a label) is its children. It is activated when the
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
        LabelBuilder::new(text)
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

    /// A push button widget of [`ButtonKind::Button`], for use with [`NodeBuilder::build_widget`]. Prefer
    /// [`ButtonBuilder`].
    pub fn new<F>(on_clicked: F) -> Self
    where
        F: Fn(EventContext<Button>) + 'static,
    {
        Button {
            kind: ButtonKind::Button,
            role: VisualRole::BUTTON,
            state: ButtonState::Normal,
            shortcut: None,
            toggled: false,
            on_clicked: ButtonEvent::Normal(EventFn::new(move |context, ()| on_clicked(context))),
            accessible_label: None,
        }
    }
    /// A toggle button widget of [`ButtonKind::Button`], for use with [`NodeBuilder::build_widget`]. Prefer
    /// [`ButtonBuilder`].
    pub fn new_toggle<F>(toggled: bool, on_clicked: F) -> Self
    where
        F: Fn(EventContext<Button>, bool) + 'static,
    {
        Button {
            kind: ButtonKind::Button,
            role: VisualRole::BUTTON,
            state: ButtonState::Normal,
            shortcut: None,
            toggled,
            on_clicked: ButtonEvent::Toggle(EventFn::new(on_clicked)),
            accessible_label: None,
        }
    }
    fn new_exclusive(toggled: bool, group: Rc<ExclusiveGroup>) -> Self {
        let index = group.buttons.borrow().len();
        if toggled {
            group.on_count.set(group.on_count.get() + 1);
        }
        Button {
            kind: ButtonKind::Button,
            role: VisualRole::BUTTON,
            state: ButtonState::Normal,
            shortcut: None,
            toggled,
            on_clicked: ButtonEvent::Exclusive(group, index),
            accessible_label: None,
        }
    }
    /// Creates a detached push button with a text label.
    pub fn create<F>(gui: &mut Gui, label: &str, on_clicked: F) -> WidgetId<Self>
    where
        F: Fn(EventContext<Button>) + 'static,
    {
        ButtonBuilder::new().label(gui, label).build(gui, on_clicked)
    }
    /// Creates a detached toggle button with a text label.
    pub fn create_toggle<F>(gui: &mut Gui, label: &str, toggled: bool, on_clicked: F) -> WidgetId<Self>
    where
        F: Fn(EventContext<Button>, bool) + 'static,
    {
        ButtonBuilder::new()
            .label(gui, label)
            .toggled(toggled)
            .build_toggle(gui, on_clicked)
    }
    /// Creates a detached check box: a square toggle button that shows a check mark when on. A check box has no text
    /// of its own, so `name` is what assistive technology reads for it, usually the same as the text next to it.
    pub fn create_checkbox<F>(gui: &mut Gui, name: &str, toggled: bool, on_clicked: F) -> WidgetId<Self>
    where
        F: Fn(EventContext<Button>, bool) + 'static,
    {
        ButtonBuilder::new()
            .metric_style(MetricStyle::square(MetricRole::CONTROL_HEIGHT))
            .kind(ButtonKind::CheckBox)
            .toggled(toggled)
            .accessible_label(name)
            .build_toggle(gui, on_clicked)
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
