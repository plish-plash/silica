use std::{marker::PhantomData, rc::Rc};

use crate::*;

/// What kind of control a button is: what assistive technology calls it, whether it shows a check mark when it is on,
/// and the visual role it is drawn with unless it is given another. Chosen by the function that creates the builder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ButtonKind {
    /// A push button, drawn as [`VisualRole::BUTTON`].
    Button,
    /// A check box, which draws [`VisualRole::CHECKMARK`] when it is on, drawn as [`VisualRole::BUTTON_CHECKBOX`].
    CheckBox,
    /// A tab in a [`TabView`], drawn as [`VisualRole::BUTTON_TAB`]. Toggled on, it is the active tab.
    Tab,
    /// A segment of a [`SegmentedControl`], drawn as [`VisualRole::BUTTON_SEGMENT`], joined to its neighbors.
    /// Toggled on, it is selected.
    Segment,
    /// An item in a menu, drawn as [`VisualRole::BUTTON_FLAT`].
    MenuItem,
    /// One of a spin box's up and down buttons, drawn as [`VisualRole::BUTTON_FLAT`]. It isn't focusable, and it is
    /// hidden from assistive technology: the spin box handles the keys and actions that step its value.
    Stepper,
}

impl ButtonKind {
    /// The visual role a button of this kind is drawn with, unless it is given another.
    fn default_role(self) -> VisualRole {
        match self {
            ButtonKind::Button => VisualRole::BUTTON,
            ButtonKind::CheckBox => VisualRole::BUTTON_CHECKBOX,
            ButtonKind::Tab => VisualRole::BUTTON_TAB,
            ButtonKind::MenuItem | ButtonKind::Stepper => VisualRole::BUTTON_FLAT,
            ButtonKind::Segment => VisualRole::BUTTON_SEGMENT,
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
/// | [`Button::checkbox_builder`] | a check box | `build(gui, on_toggled)` |
/// | [`Button::content_builder`] | a push button whose content is its children | `build(gui, on_clicked)` |
/// | [`Button::icon_builder`] | an icon-only push button | `build(gui, on_clicked)` |
///
/// Something that is on or off is a check box. For one of several choices, or for several related on/off settings
/// shown together, use a [`SegmentedControl`]; for a choice from a long list, a [`DropdownButton`].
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
/// Buttons are at least [`MetricRole::BUTTON_MIN_WIDTH`] by [`MetricRole::CONTROL_HEIGHT`] (a check box's box is
/// [`MetricRole::CONTROL_HEIGHT`] square, with its label [`MetricRole::SPACING_RELATED`] after it), set by their
/// [`metric_style`](Builder::metric_style), and their content is centered vertically.
#[must_use]
pub struct ButtonBuilder<K> {
    node: NodeBuilder,
    kind: ButtonKind,
    /// The text of the label, created by `build`. A content button has none.
    label: Option<String>,
    /// The name of a button without a label.
    accessible_label: Option<String>,
    /// The sides where a segment is joined to its neighbors.
    joined: Sides,
    role: Option<VisualRole>,
    enabled: bool,
    toggled: bool,
    shortcut: Option<Shortcut>,
    /// An icon before the label, or the whole content of an icon-only button. Created by `build`.
    icon: Option<IconRole>,
    button_kind: PhantomData<K>,
}

/// A [`ButtonBuilder`] for a push button, which calls its handler each time it is activated.
pub struct PushButton;
/// A [`ButtonBuilder`] for a check box: a square box that shows a check mark when on, with its label after it.
pub struct CheckBox;
/// A [`ButtonBuilder`] for a button whose content is its children, such as an icon, instead of a label.
pub struct ContentButton;
/// A [`ButtonBuilder`] for a tab, which only a tab view creates.
pub(crate) struct Tab;
/// A [`ButtonBuilder`] for a menu item, which only a menu creates.
pub(crate) struct MenuItem;
/// A [`ButtonBuilder`] for a segment, which only a segmented control creates.
pub(crate) struct Segment;
/// A [`ButtonBuilder`] for a spin box's up or down button, which only a spin box creates.
pub(crate) struct Stepper;

impl<K> ButtonBuilder<K> {
    fn new(kind: ButtonKind, label: Option<&str>, accessible_label: Option<&str>) -> Self {
        let metric_style = match kind {
            // The box and its label belong together.
            ButtonKind::CheckBox => MetricStyle {
                min_height: Some(MetricRole::CONTROL_HEIGHT),
                ..MetricStyle::new().gap(MetricRole::SPACING_RELATED)
            },
            ButtonKind::Stepper => MetricStyle {
                min_width: Some(MetricRole::SPIN_BUTTON_WIDTH),
                ..Default::default()
            },
            _ => Button::METRIC_STYLE,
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
            joined: Sides::NONE,
            icon: None,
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
        button.joined = self.joined;
        let widget = self.node.build_widget(gui, button);
        if let Some(role) = self.icon {
            let icon = Icon::builder(role).build(gui);
            gui.add_child(widget, icon);
            // The icon, and the label after it, are centered together.
            gui.modify_style(widget, |style| style.main_align = Align::Center);
        }
        if self.kind == ButtonKind::CheckBox
            && let Some(text) = self.label
        {
            // The box is drawn over a square before the label, which isn't centered and doesn't grow.
            let square = Gui::node_builder()
                .metric_style(MetricStyle::square(MetricRole::CONTROL_HEIGHT))
                .build(gui);
            let label = Label::builder(&text).build(gui);
            gui.add_child(widget, square);
            gui.add_child(widget, label);
        } else if let Some(text) = self.label {
            let label = Button::create_label(gui, &text);
            if self.icon.is_some() {
                gui.modify_style(label, |style| style.grow = false);
            }
            gui.add_child(widget, label);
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
    /// Shows `role` before the label, centered with it. The label still names the button.
    pub fn icon(mut self, role: IconRole) -> Self {
        self.icon = Some(role);
        self
    }
    /// Creates the push button, which calls `on_clicked` each time it is activated.
    pub fn build<F>(self, gui: &mut Gui, on_clicked: F) -> WidgetId<Button>
    where
        F: Fn(EventContext<Button>) + 'static,
    {
        self.build_push(gui, on_clicked)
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
impl ButtonBuilder<ContentButton> {
    /// Creates the push button, which calls `on_clicked` each time it is activated.
    pub fn build<F>(self, gui: &mut Gui, on_clicked: F) -> WidgetId<Button>
    where
        F: Fn(EventContext<Button>) + 'static,
    {
        self.build_push(gui, on_clicked)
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
impl ButtonBuilder<Segment> {
    /// Sets whether the segment starts selected. The default is `false`.
    pub(crate) fn toggled(self, toggled: bool) -> Self {
        self.set_toggled(toggled)
    }
    /// Creates the segment in `group`, for a segmented control where one segment is selected.
    pub(crate) fn build_in_group(self, gui: &mut Gui, group: &Rc<ExclusiveGroup>) -> WidgetId<Button> {
        self.build_exclusive(gui, group)
    }
    /// Creates the segment on its own, for a segmented control where each segment is selected or not.
    pub(crate) fn build_toggle<F>(self, gui: &mut Gui, on_toggled: F) -> WidgetId<Button>
    where
        F: Fn(EventContext<Button>, bool) + 'static,
    {
        self.build_toggled(gui, on_toggled)
    }
}
impl ButtonBuilder<Stepper> {
    /// Creates the button, which calls `on_clicked` each time it is activated.
    pub(crate) fn build<F>(self, gui: &mut Gui, on_clicked: F) -> WidgetId<Button>
    where
        F: Fn(EventContext<Button>) + 'static,
    {
        self.build_push(gui, on_clicked)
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

/// A push button or check box, or a tab, segment or menu item inside another widget.
///
/// Create one with one of the builders ([`builder`](Self::builder), [`checkbox_builder`](Self::checkbox_builder),
/// [`content_builder`](Self::content_builder); see [`ButtonBuilder`]), or with [`create`](Self::create). Its content (usually a label) is its children. It is activated when the
/// primary button is released over it, having been pressed over it, or when its shortcut is pressed.
pub struct Button {
    kind: ButtonKind,
    role: VisualRole,
    state: ButtonState,
    shortcut: Option<Shortcut>,
    toggled: bool,
    on_clicked: ButtonEvent,
    accessible_label: Option<String>,
    /// The sides where a segment is joined to its neighbors.
    joined: Sides,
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
    /// A builder for a check box, unchecked unless [`toggled`](ButtonBuilder::toggled), with a text `label` after the
    /// box, which is also its accessible name. The label is part of the check box: clicking it toggles the box.
    pub fn checkbox_builder(label: &str) -> ButtonBuilder<CheckBox> {
        ButtonBuilder::new(ButtonKind::CheckBox, Some(label), None)
    }
    /// A builder for a button whose content is its children, such as an icon, instead of a label. `name` is what
    /// assistive technology reads for it.
    pub fn content_builder(name: &str) -> ButtonBuilder<ContentButton> {
        ButtonBuilder::new(ButtonKind::Button, None, Some(name))
    }
    /// A builder for an icon-only push button showing `icon`: a square, [`MetricRole::CONTROL_HEIGHT`] on each side,
    /// with the icon in the middle. It has no text, so `name` is what assistive technology reads for it, such as what
    /// the button does ("Delete").
    pub fn icon_builder(name: &str, icon: IconRole) -> ButtonBuilder<ContentButton> {
        let mut builder = ButtonBuilder::new(ButtonKind::Button, None, Some(name))
            .metric_style(MetricStyle::square(MetricRole::CONTROL_HEIGHT));
        builder.icon = Some(icon);
        builder
    }
    /// A builder for a tab with a text `label`, for a tab view.
    pub(crate) fn tab_builder(label: &str) -> ButtonBuilder<Tab> {
        ButtonBuilder::new(ButtonKind::Tab, Some(label), None)
    }
    /// A builder for a segment with a text `label`, joined to its neighbors on the `joined` sides, for a segmented
    /// control.
    pub(crate) fn segment_builder(label: &str, joined: Sides) -> ButtonBuilder<Segment> {
        let mut builder = ButtonBuilder::new(ButtonKind::Segment, Some(label), None);
        builder.joined = joined;
        builder
    }
    /// A builder for a spin box's up button (`up`) or down button, with a small arrow, growing to share the height of
    /// the spin box.
    pub(crate) fn stepper_builder(gui: &mut Gui, up: bool) -> ButtonBuilder<Stepper> {
        let role = if up {
            VisualRole::ARROW_UP_SMALL
        } else {
            VisualRole::ARROW_DOWN_SMALL
        };
        // The arrow fills the button, and is drawn in its middle.
        let arrow = Gui::node_builder()
            .modify_style(|style| {
                style.grow = true;
                style.align_self = Some(Align::Stretch);
            })
            .build_widget(gui, ThemeIcon(role));
        let mut builder = ButtonBuilder::new(ButtonKind::Stepper, None, None).modify_style(|style| style.grow = true);
        builder.node = builder.node.child(arrow);
        builder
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
            joined: Sides::NONE,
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
    #[cfg(test)]
    pub(crate) fn state(&self) -> ButtonState {
        self.state
    }
    #[cfg(test)]
    pub(crate) fn joined(&self) -> Sides {
        self.joined
    }
    /// Does what activating the button does: calls its handler, after switching a check box or segment, or selects it
    /// in its group.
    fn activate(&mut self, context: &mut InputContext) {
        match &self.on_clicked {
            ButtonEvent::Normal(event) => context.queue(event, ()),
            ButtonEvent::Toggle(event) => {
                self.toggled = !self.toggled;
                context.queue(event, self.toggled);
            }
            ButtonEvent::Exclusive(group, index) => {
                if !self.toggled {
                    let (group, index) = (group.clone(), *index);
                    self.set_toggled(true);
                    context.queue(&group.deselect_others, (group.clone(), index));
                    context.queue(&group.on_selected, index);
                }
            }
        }
    }
    /// The rectangle a segment over `rect` is drawn in. Each segment after the first is drawn over the edge it shares
    /// with the one before it: the previous segment's right edge in a row, or its bottom edge in a column
    /// ([`MetricRole::SEGMENT_OVERLAP`]).
    fn segment_rect(&self, mut rect: PhysicalRect, theme: &Theme, scale: ScaleFactor) -> PhysicalRect {
        let [_, right, bottom, _] = theme
            .metric_sides(MetricRole::SEGMENT_OVERLAP)
            .map(|metric| metric.sides.map(|side| (side.round() as i32).to_physical(scale)))
            .unwrap_or_default();
        if self.joined.left {
            rect.origin.x -= right;
            rect.size.width += right;
        }
        if self.joined.top {
            rect.origin.y -= bottom;
            rect.size.height += bottom;
        }
        rect
    }
    /// Where a check box draws its box in `area`: a [`MetricRole::CONTROL_HEIGHT`] square at the start of the content
    /// box, centered vertically, before the label.
    fn box_rect(area: &Area, theme: &Theme) -> PhysicalRect {
        let content = area.content_rect;
        let side = (theme.metric(MetricRole::CONTROL_HEIGHT).unwrap_or_default().round() as i32)
            .to_physical(area.scale)
            .min(content.height());
        let y = content.origin.y + (content.height() - side) / 2;
        PhysicalRect::new(PhysicalPoint::new(content.origin.x, y), PhysicalSize::splat(side))
    }
    /// Where the pointer is over the button: its content box, or for a check box, the box and its label, but not the
    /// space after the label when the check box is stretched.
    fn hit_rect(&self, area: &Area) -> PhysicalRect {
        let mut rect = area.content_rect;
        if self.kind == ButtonKind::CheckBox {
            rect.size.width = rect.size.width.min(area.children_size.width);
        }
        rect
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
    /// Whether a check box is checked, a segment selected or a tab active.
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
        let state_input = self.state.handle_input(input, self.shortcut, self.hit_rect(area));
        if state_input.changed {
            context.request_redraw();
        }
        if state_input.clicked {
            self.activate(context);
        }
        // In an exclusive group, such as tabs or the segments of a segmented control, the arrow keys select the
        // previous or next button.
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
        // Tabs and segments look different when on: a selected segment has the selection color, and the active tab
        // joins the panel below it, so its look extends over the panel's top border. A check box shows a check mark.
        let active_tab = self.kind == ButtonKind::Tab && self.toggled;
        if active_tab {
            let border = context.theme().surface_border(SurfaceRole::PANEL).unwrap_or_default()[0];
            rect.size.height += border.to_physical(scale);
        }
        if self.kind == ButtonKind::Segment {
            rect = self.segment_rect(rect, context.theme(), scale);
        }
        if self.kind == ButtonKind::CheckBox {
            rect = Self::box_rect(context.area(), context.theme());
        }
        let toggled_look = active_tab || (self.kind == ButtonKind::Segment && self.toggled);
        let state = VisualState::new(self.state.into(), toggled_look);
        let foreground = context.draw_visual_joined(self.role, state, rect, self.joined);
        // The label is drawn in the button's foreground, which is dimmed when it is disabled. So is the check mark.
        context.set_foreground(foreground);
        if self.kind == ButtonKind::CheckBox && self.toggled {
            context.draw_visual(VisualRole::CHECKMARK, VisualState::default(), rect);
        }
    }
    fn accessibility(
        &self,
        node: &mut accessibility::accesskit::Node,
        _context: &mut accessibility::AccessibilityContext,
    ) {
        use accessibility::accesskit::{Action, Role, Toggled};
        if self.kind == ButtonKind::Stepper {
            // The spin box around it reports its value and handles the actions that step it.
            node.set_hidden();
            return;
        }
        let role = match (&self.on_clicked, self.kind) {
            (_, ButtonKind::CheckBox) => Role::CheckBox,
            (_, ButtonKind::Tab) => Role::Tab,
            (_, ButtonKind::MenuItem) => Role::MenuItem,
            (ButtonEvent::Exclusive(..), ButtonKind::Segment) => Role::RadioButton,
            (_, ButtonKind::Button | ButtonKind::Segment | ButtonKind::Stepper) => Role::Button,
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
    fn focus_rect(&self, area: &Area, theme: &Theme) -> PhysicalRect {
        // Around what a segment draws, which extends over its neighbor, and around a check box's box.
        match self.kind {
            ButtonKind::Segment => self.segment_rect(area.border_rect(), theme, area.scale),
            ButtonKind::CheckBox => Self::box_rect(area, theme),
            _ => area.border_rect(),
        }
    }
    fn focusable(&self) -> bool {
        // An exclusive group is a single stop for Tab: only the button that is on is focusable, or every button if none
        // is. The arrow keys move between the buttons.
        // A spin box's buttons aren't Tab stops: its text field takes the keys that step the value.
        self.enabled()
            && self.kind != ButtonKind::Stepper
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
    /// Whether the check box is checked (or the segment selected, or the tab active). `false` if the button has been
    /// deleted.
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
