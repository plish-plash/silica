use crate::*;

/// What an action bar is for, which decides how its buttons look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ActionBarKind {
    /// A toolbar, or a list view's selection action bar: each button shows its command's icon and name, or its icon
    /// alone if the command prefers it.
    Toolbar,
    /// The app action bar, in the title bar or along the top of the window: each button shows its command's icon alone
    /// where it has one, since there is little room.
    App,
}

/// A row of buttons built from [`Command`]s, offering actions where their objects are (DESIGN.md, principle 12).
///
/// It has no background or border of its own: it is a row of buttons, spaced by [`MetricRole::SPACING_RELATED`], each
/// showing its command's icon and name (or its icon alone, if the command is
/// [`icon_only`](CommandBuilder::icon_only)), enabled with it. Place one wherever its commands act, as a toolbar above the
/// content they act on. Silica makes the other two kinds itself:
///
/// - the **selection action bar** above a list view, whose commands are enabled while something is selected
///   ([`set_selection_actions`](WidgetId::set_selection_actions) on its handle);
/// - the **app action bar**, a few app-wide commands in the title bar, or along the top of the window where silica
///   draws no title bar ([`Gui::set_app_actions`]).
///
/// Assistive technology sees a toolbar. Create one with [`ActionBar::builder`].
pub struct ActionBar;

impl ActionBar {
    /// The most commands the app action bar holds ([`Gui::set_app_actions`]), so that it stays a few common actions
    /// rather than a toolbar of everything.
    pub const MAX_APP_ACTIONS: usize = 4;

    /// A builder for an action bar, with no commands until [`command`](ActionBarBuilder::command) adds them.
    pub fn builder() -> ActionBarBuilder {
        ActionBarBuilder {
            node: Self::node_builder(),
            commands: Vec::new(),
        }
    }
    /// A node builder with an action bar's style: a row, centered across, spaced by
    /// [`MetricRole::SPACING_RELATED`].
    pub(crate) fn node_builder() -> NodeBuilder {
        NodeBuilder::new()
            .modify_style(|style| style.cross_align = Align::Center)
            .metric_style(MetricStyle::new().gap(MetricRole::SPACING_RELATED))
    }
    /// Creates an action bar of `kind` from `node` (see [`node_builder`](Self::node_builder)), with a button for
    /// each of `commands`.
    pub(crate) fn build_kind(
        gui: &mut Gui,
        node: NodeBuilder,
        kind: ActionBarKind,
        commands: &[CommandId],
    ) -> WidgetId<ActionBar> {
        let bar = node.build_widget(gui, ActionBar);
        for command in commands {
            let builder = Button::command_builder(*command);
            let button = if kind == ActionBarKind::App {
                builder.icon_only().build(gui)
            } else {
                builder.build(gui)
            };
            gui.add_child(bar, button);
        }
        bar
    }
}

impl Widget for ActionBar {
    fn draw(&mut self, _context: &mut DrawContext) {}
    fn accessibility(
        &self,
        node: &mut accessibility::accesskit::Node,
        _context: &mut accessibility::AccessibilityContext,
    ) {
        node.set_role(accessibility::accesskit::Role::Toolbar);
    }
}

/// Builds an [`ActionBar`]. Create one with [`ActionBar::builder`].
#[must_use]
pub struct ActionBarBuilder {
    node: NodeBuilder,
    commands: Vec<CommandId>,
}

impl ActionBarBuilder {
    /// Adds a button for `command`, after the ones added before.
    pub fn command(mut self, command: CommandId) -> Self {
        self.commands.push(command);
        self
    }
    /// Adds a button for each of `commands`, in order.
    pub fn commands(mut self, commands: impl IntoIterator<Item = CommandId>) -> Self {
        self.commands.extend(commands);
        self
    }
    /// Creates the action bar.
    ///
    /// # Panics
    ///
    /// Panics if a command isn't in `gui`, because it was created in another one.
    pub fn build(self, gui: &mut Gui) -> WidgetId<ActionBar> {
        ActionBar::build_kind(gui, self.node, ActionBarKind::Toolbar, &self.commands)
    }
}

impl Builder for ActionBarBuilder {
    fn node_builder(&mut self) -> &mut NodeBuilder {
        &mut self.node
    }
}
