use std::{
    cell::{Cell, RefCell},
    marker::PhantomData,
    rc::Rc,
};

use crate::{render::GuiRenderer, *};

/// What a button is for, which decides how the theme draws it.
///
/// DESIGN.md plans to replace this closed set with visual roles, so apps can add their own (ROADMAP Phase 5).
#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum ButtonStyle {
    /// An ordinary button.
    #[default]
    Normal,
    /// The affirmative or default action, such as OK or Save.
    Confirm,
    /// A destructive action, such as Delete. It must never be the default action of a dialog.
    Delete,
    /// No frame until hovered. Used for items in menus.
    Flat,
    /// A tab in a [`TabsBuilder`] tab bar.
    Tab,
    /// A check box. Use [`Button::create_checkbox`].
    Checkbox,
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

type CustomButtonEventFn = Rc<dyn Fn(&mut EventExecutor, &Area, &mut bool)>;

#[derive(Clone)]
enum ButtonEvent {
    Normal(EventFn<(), Button>),
    Toggle(EventFn<bool, Button>),
    Exclusive(Rc<ExclusiveGroup>, usize),
    Custom(CustomButtonEventFn),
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
///     .button_style(ButtonStyle::Delete)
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
    button_style: ButtonStyle,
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
    /// A builder for an enabled [`ButtonStyle::Normal`] button, with the theme's minimum button size and its
    /// children centered vertically.
    pub fn new() -> Self {
        Self::default()
    }
}
impl<N> ButtonBuilder<N> {
    /// Replaces the whole style, including the button's minimum size. Prefer
    /// [`modify_style`](Self::modify_style).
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
    /// Sets what the button is for. See [`ButtonStyle`].
    pub fn button_style(mut self, button_style: ButtonStyle) -> Self {
        self.button_style = button_style;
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
            button_style: self.button_style,
            enabled: self.enabled,
            toggled: self.toggled,
            shortcut: self.shortcut,
            accessible_label: self.accessible_label,
            name: PhantomData,
        }
    }
    fn finish(self, gui: &mut Gui, mut button: Button) -> WidgetId<Button> {
        button.set_enabled(self.enabled);
        button.shortcut = self.shortcut;
        button.accessible_label = self.accessible_label;
        self.node.build_widget(gui, button)
    }
}
impl ButtonBuilder<Named> {
    /// Creates a push button that calls `on_clicked` each time it is activated.
    pub fn build<F>(self, gui: &mut Gui, on_clicked: F) -> WidgetId<Button>
    where
        F: Fn(EventContext<Button>) + 'static,
    {
        let button = Button::new(self.button_style, on_clicked);
        self.finish(gui, button)
    }
    /// Creates a button that switches between on and off each time it is activated, and calls `on_clicked` with the
    /// new state.
    pub fn build_toggle<F>(self, gui: &mut Gui, on_clicked: F) -> WidgetId<Button>
    where
        F: Fn(EventContext<Button>, bool) + 'static,
    {
        let button = Button::new_toggle(self.button_style, self.toggled, on_clicked);
        self.finish(gui, button)
    }
    /// Creates a button in `group`, where at most one button is on. Its index in the group is the number of buttons
    /// added to the group before it.
    pub fn build_exclusive(self, gui: &mut Gui, group: &Rc<ExclusiveGroup>) -> WidgetId<Button> {
        let button = Button::new_exclusive(self.button_style, self.toggled, group.clone());
        let widget = self.finish(gui, button);
        group.buttons.borrow_mut().push(widget);
        widget
    }
}
impl Default for ButtonBuilder<Unnamed> {
    fn default() -> Self {
        ButtonBuilder {
            node: NodeBuilder::new().style(Button::style()),
            button_style: ButtonStyle::default(),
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
    button_style: ButtonStyle,
    state: ButtonState,
    shortcut: Option<Shortcut>,
    toggled: bool,
    on_clicked: ButtonEvent,
    accessible_label: Option<String>,
}

impl Button {
    const LABEL_FONT_SIZE: f32 = 20.0;
    const MIN_SIZE: Size = Size::new(128, 32);
    fn style() -> Style {
        Style {
            min_size: Self::MIN_SIZE,
            cross_align: Align::Center,
            ..Default::default()
        }
    }
    fn create_label(gui: &mut Gui, text: &str) -> WidgetId<Label> {
        LabelBuilder::new(text)
            .style(Style {
                grow: true,
                margin: SideOffsets::new(0, 6, 0, 6),
                ..Default::default()
            })
            .font_size(Self::LABEL_FONT_SIZE)
            .align(TextAlign::Center)
            .build(gui)
    }

    /// A push button widget, for use with [`NodeBuilder::build_widget`]. Prefer [`ButtonBuilder`].
    pub fn new<F>(button_style: ButtonStyle, on_clicked: F) -> Self
    where
        F: Fn(EventContext<Button>) + 'static,
    {
        Button {
            button_style,
            state: ButtonState::Normal,
            shortcut: None,
            toggled: false,
            on_clicked: ButtonEvent::Normal(EventFn::new(move |context, ()| on_clicked(context))),
            accessible_label: None,
        }
    }
    /// A toggle button widget, for use with [`NodeBuilder::build_widget`]. Prefer [`ButtonBuilder`].
    pub fn new_toggle<F>(button_style: ButtonStyle, toggled: bool, on_clicked: F) -> Self
    where
        F: Fn(EventContext<Button>, bool) + 'static,
    {
        Button {
            button_style,
            state: ButtonState::Normal,
            shortcut: None,
            toggled,
            on_clicked: ButtonEvent::Toggle(EventFn::new(on_clicked)),
            accessible_label: None,
        }
    }
    fn new_exclusive(button_style: ButtonStyle, toggled: bool, group: Rc<ExclusiveGroup>) -> Self {
        let index = group.buttons.borrow().len();
        if toggled {
            group.on_count.set(group.on_count.get() + 1);
        }
        Button {
            button_style,
            state: ButtonState::Normal,
            shortcut: None,
            toggled,
            on_clicked: ButtonEvent::Exclusive(group, index),
            accessible_label: None,
        }
    }
    /// A button widget whose activation is handled by `on_clicked`, for building other widgets out of a button.
    ///
    /// Unlike other handlers, `on_clicked` runs **during** input routing, with the event queue, the button's area and
    /// its toggled state. It must not do any work itself, only queue events.
    pub fn new_custom<F>(button_style: ButtonStyle, on_clicked: F) -> Self
    where
        F: Fn(&mut EventExecutor, &Area, &mut bool) + 'static,
    {
        Button {
            button_style,
            state: ButtonState::Normal,
            shortcut: None,
            toggled: false,
            on_clicked: ButtonEvent::Custom(Rc::new(on_clicked)),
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
            .modify_style(|style| style.min_size = Size::splat(Self::MIN_SIZE.height))
            .button_style(ButtonStyle::Checkbox)
            .toggled(toggled)
            .accessible_label(name)
            .build_toggle(gui, on_clicked)
    }

    #[cfg(test)]
    pub(crate) fn state(&self) -> ButtonState {
        self.state
    }
    /// Does what activating the button does: calls its handler, after switching a toggle button, or selects it in its
    /// group.
    fn activate(&mut self, executor: &mut EventExecutor, area: &Area) {
        match &self.on_clicked {
            ButtonEvent::Normal(event) => executor.queue(event, ()),
            ButtonEvent::Toggle(event) => {
                self.toggled = !self.toggled;
                executor.queue(event, self.toggled);
            }
            ButtonEvent::Exclusive(group, index) => {
                if !self.toggled || group.allow_deselect {
                    let group = group.clone();
                    let index = *index;
                    self.set_toggled(!self.toggled);
                    let param = if self.toggled {
                        executor.queue(&group.deselect_others, (group.clone(), index));
                        Some(index)
                    } else {
                        None
                    };
                    executor.queue(&group.on_selected, param);
                }
            }
            ButtonEvent::Custom(func) => func(executor, area, &mut self.toggled),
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
    fn input(&mut self, input: &GuiInput, executor: &mut EventExecutor, area: &Area) -> InputAction {
        let state_input = self.state.handle_input(input, self.shortcut, area.content_rect);
        if state_input.changed {
            executor.request_redraw();
        }
        if state_input.clicked {
            self.activate(executor, area);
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
                executor.queue(&group.select_neighbor, (group.clone(), *index, step));
                return InputAction::Block;
            }
        }
        state_input.action
    }
    fn draw(&mut self, renderer: &mut GuiRenderer, area: &Area) {
        renderer
            .theme()
            .draw_button(renderer, area.content_rect, self.button_style, self.toggled, self.state);
    }
    fn accessibility(
        &self,
        node: &mut accessibility::accesskit::Node,
        _context: &mut accessibility::AccessibilityContext,
    ) {
        use accessibility::accesskit::{Action, Role, Toggled};
        let role = match (&self.on_clicked, self.button_style) {
            (_, ButtonStyle::Checkbox) => Role::CheckBox,
            (_, ButtonStyle::Tab) => Role::Tab,
            (_, ButtonStyle::Flat) => Role::MenuItem,
            (ButtonEvent::Exclusive(..), _) => Role::RadioButton,
            _ => Role::Button,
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
        executor: &mut EventExecutor,
        area: &Area,
    ) -> bool {
        if request.action == accessibility::accesskit::Action::Click && self.enabled() {
            self.activate(executor, area);
            executor.request_redraw();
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

/// A group of buttons where at most one is on at a time, like radio buttons or tabs.
///
/// Add buttons with [`ButtonBuilder::build_exclusive`] or [`TabsBuilder`]. Activating a button turns it on and the
/// others off, then calls the group's handler with the button's index. The handler's
/// [`widget`](EventContext::widget) is the button that was activated.
///
/// From the keyboard, the group is a single stop for Tab, and the arrow keys select the previous or next button, which
/// calls the handler too.
pub struct ExclusiveGroup {
    allow_deselect: bool,
    deselect_others: EventFn<(Rc<ExclusiveGroup>, usize), Button>,
    select_neighbor: EventFn<(Rc<ExclusiveGroup>, usize, isize), Button>,
    on_selected: EventFn<Option<usize>, Button>,
    buttons: RefCell<Vec<WidgetId<Button>>>,
    /// How many buttons are on, so that buttons know whether they are focusable. A button deleted while on isn't
    /// counted off.
    on_count: Cell<usize>,
}

impl ExclusiveGroup {
    /// Creates an empty group.
    ///
    /// If `allow_deselect` is true, activating the button that is on turns it off, and the handler receives `None`.
    /// Otherwise activating it does nothing.
    pub fn new<F>(allow_deselect: bool, on_selected: F) -> Rc<Self>
    where
        F: Fn(EventContext<Button>, Option<usize>) + 'static,
    {
        let deselect_others = EventFn::new(|mut context: EventContext<Button>, (group, index): (Rc<Self>, usize)| {
            for (other_index, other_button) in group.buttons.borrow().iter().enumerate() {
                if other_index != index {
                    other_button.set_toggled(context.gui(), false);
                }
            }
        });
        // Selects the nearest enabled button `step` away from the one at `index`, wrapping around, and focuses it.
        let select_neighbor = EventFn::new(
            |mut context: EventContext<Button>, (group, index, step): (Rc<Self>, usize, isize)| {
                let buttons = group.buttons.borrow().clone();
                let count = buttons.len() as isize;
                let gui = context.gui();
                let target = (1..count)
                    .map(|offset| (index as isize + step * offset).rem_euclid(count) as usize)
                    .find(|other| buttons[*other].enabled(gui) && gui.get_widget(buttons[*other]).is_some());
                let Some(target) = target else {
                    return;
                };
                for (other_index, button) in buttons.iter().enumerate() {
                    button.set_toggled(gui, other_index == target);
                }
                gui.set_focus_state(Some(buttons[target].into()), true);
                context
                    .executor()
                    .queue_from(buttons[target], &group.on_selected, Some(target));
            },
        );
        Rc::new(ExclusiveGroup {
            allow_deselect,
            deselect_others,
            select_neighbor,
            on_selected: EventFn::new(on_selected),
            buttons: RefCell::new(Vec::new()),
            on_count: Cell::new(0),
        })
    }
}

/// Builds a tab bar above a content area.
///
/// The tabs are exclusive buttons in the given group. The tab bar doesn't switch content itself yet (ROADMAP Phase 6),
/// so change the content in the group's handler.
#[must_use]
pub struct TabsBuilder {
    parent: Option<NodeId>,
    group: Rc<ExclusiveGroup>,
    tabs: NodeId,
    content: Option<NodeId>,
}

impl TabsBuilder {
    /// A builder with no tabs, whose tabs will join `group`.
    pub fn new(gui: &mut Gui, group: Rc<ExclusiveGroup>) -> Self {
        let tabs = gui
            .create_widget(
                Style {
                    main_align: Align::Start,
                    gap: 4,
                    ..Default::default()
                },
                TabBar,
            )
            .into();
        TabsBuilder {
            parent: None,
            group,
            tabs,
            content: None,
        }
    }
    /// Appends the tab view to `parent` when it is built.
    pub fn parent(mut self, parent: impl Into<NodeId>) -> Self {
        self.parent = Some(parent.into());
        self
    }
    /// Adds a tab with a text label. At most one tab should be active.
    pub fn tab(self, gui: &mut Gui, label: &str, active: bool) -> Self {
        ButtonBuilder::new()
            .parent(self.tabs)
            .button_style(ButtonStyle::Tab)
            .label(gui, label)
            .toggled(active)
            .build_exclusive(gui, &self.group);
        self
    }
    /// Adds a tab for each label, with the one at `active_index` active.
    pub fn tabs<'a, I>(mut self, gui: &mut Gui, labels: I, active_index: usize) -> Self
    where
        I: IntoIterator<Item = &'a str>,
    {
        for (index, label) in labels.into_iter().enumerate() {
            self = self.tab(gui, label, index == active_index);
        }
        self
    }
    /// Sets the node shown below the tabs. It is given a 1-pixel border.
    pub fn content(mut self, content: impl Into<NodeId>) -> Self {
        self.content = Some(content.into());
        self
    }
    /// Creates the tab view: the tab bar with the content below it.
    pub fn build(self, gui: &mut Gui) -> NodeId {
        let container = gui.create_node(Style {
            direction: Direction::ColumnReverse,
            gap: -1,
            ..Default::default()
        });
        if let Some(content) = self.content {
            gui.modify_style(content, |style| {
                style.border = SideOffsets::new_all_same(1);
                style.border_color = Some(Color::Border);
            });
            gui.add_child(container, content);
        }
        gui.add_child(container, self.tabs);
        if let Some(parent) = self.parent {
            gui.add_child(parent, container);
        }
        container
    }
}

/// The arrow at the right of a dropdown button, drawn by the theme.
struct DropdownArrow;

impl Widget for DropdownArrow {
    fn draw(&mut self, renderer: &mut GuiRenderer, area: &Area) {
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

/// The row of tabs in a [`TabsBuilder`] tab view, which tells assistive technology that the buttons in it are tabs.
struct TabBar;

impl Widget for TabBar {
    fn draw(&mut self, _renderer: &mut GuiRenderer, _area: &Area) {}
    fn accessibility(
        &self,
        node: &mut accessibility::accesskit::Node,
        _context: &mut accessibility::AccessibilityContext,
    ) {
        node.set_role(accessibility::accesskit::Role::TabList);
    }
}

/// The container of a dropdown's menu, shown as a modal popup. It closes the menu on a click outside it or Escape, and
/// moves the focus between the items with the arrow keys.
struct PopupMenu {
    close: EventFn<(), PopupMenu>,
    move_focus: EventFn<bool, PopupMenu>,
}

impl Widget for PopupMenu {
    fn input(&mut self, input: &GuiInput, executor: &mut EventExecutor, area: &Area) -> InputAction {
        if input.blocked {
            return InputAction::Pass;
        }
        match &input.event {
            // A press outside the menu closes it, and is consumed: the widgets below are blocked while it is open.
            InputKind::PointerDown { .. } => {
                if !area.background_rect.contains(input.pointer) {
                    executor.queue(&self.close, ());
                }
                InputAction::Block
            }
            InputKind::Key(key) if key.is_first_press(Key::Escape) => {
                executor.queue(&self.close, ());
                InputAction::Block
            }
            InputKind::Key(key) if key.is_press(Key::ArrowDown) || key.is_press(Key::ArrowUp) => {
                executor.queue(&self.move_focus, key.key == Key::ArrowDown);
                InputAction::Block
            }
            _ => InputAction::Pass,
        }
    }
    fn draw(&mut self, _renderer: &mut GuiRenderer, _area: &Area) {}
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
    button: Button,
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
                if let Some(item) = gui
                    .children
                    .get(menu.into())
                    .and_then(|items| items.get(selected))
                    .copied()
                {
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
        let button = Button::new_custom(ButtonStyle::Normal, move |executor, area, toggled| {
            *toggled = true;
            executor.queue(&show_fn, area.content_rect);
        });
        let value = options[selected_index].clone();
        let dropdown = DropdownButton {
            button,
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
impl<T: 'static> Widget for DropdownButton<T> {
    fn input(&mut self, input: &GuiInput, executor: &mut EventExecutor, area: &Area) -> InputAction {
        self.button.input(input, executor, area)
    }
    fn draw(&mut self, renderer: &mut GuiRenderer, area: &Area) {
        self.button.draw(renderer, area);
    }
    fn focusable(&self) -> bool {
        self.button.focusable()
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
        if self.button.enabled() {
            node.add_action(Action::Click);
            node.add_action(Action::Expand);
        } else {
            node.set_disabled();
        }
    }
    fn accessibility_action(
        &mut self,
        request: &accessibility::accesskit::ActionRequest,
        executor: &mut EventExecutor,
        area: &Area,
    ) -> bool {
        use accessibility::accesskit::Action;
        let opens = matches!(request.action, Action::Click | Action::Expand);
        if opens && self.menu.is_none() && self.button.enabled() {
            self.button.activate(executor, area);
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
        dropdown.button.set_toggled(false);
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
