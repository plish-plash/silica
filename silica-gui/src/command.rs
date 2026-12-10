//! Commands: actions defined once, which every control that offers them shows.

use crate::*;

new_key_type! {
    /// Identifies a [`Command`] in a [`Gui`].
    pub struct CommandId;
}

/// An action defined once, with its name, an optional icon, shortcut and role, whether it is enabled, and its handler.
///
/// Controls are built from a command ([`Button::command_builder`]), and take everything from it: they show its name and
/// icon, they are enabled and disabled with it, and they report its shortcut to assistive technology. Its shortcut
/// works anywhere in its window while it is enabled, whether or not a control shows it. Create one with
/// [`Command::builder`]; its handle is a [`CommandId`].
///
/// Commands belong to a [`Gui`], so each window has its own. They aren't deleted with the controls that show them,
/// but stay until the `Gui` is dropped, unless a node owns them ([`CommandBuilder::owner`]).
pub struct Command {
    name: String,
    icon: Option<IconRole>,
    /// Whether its buttons show its icon alone.
    icon_only: bool,
    shortcut: Option<Shortcut>,
    /// Whether the window runs the command on its shortcut, rather than a widget handling the key itself
    /// ([`CommandBuilder::widget_shortcut`]).
    window_shortcut: bool,
    role: Option<CommandRole>,
    enabled: bool,
    on_run: EventFn<()>,
    /// The nodes enabled and disabled with the command. Deleted nodes stay until the next change prunes them.
    controls: Vec<NodeId>,
    /// The node the command is deleted with, if any.
    owner: Option<NodeId>,
}

impl Command {
    /// A builder for a command named `name`, which controls built from it show as their label, and assistive
    /// technology reads, such as "Save" or "Delete".
    pub fn builder(name: &str) -> CommandBuilder {
        CommandBuilder {
            name: name.to_string(),
            icon: None,
            icon_only: false,
            shortcut: None,
            window_shortcut: true,
            role: None,
            enabled: true,
            owner: None,
        }
    }
}

/// Builds a [`Command`]. Create one with [`Command::builder`].
#[must_use]
pub struct CommandBuilder {
    name: String,
    icon: Option<IconRole>,
    icon_only: bool,
    shortcut: Option<Shortcut>,
    window_shortcut: bool,
    role: Option<CommandRole>,
    enabled: bool,
    owner: Option<NodeId>,
}

impl CommandBuilder {
    /// Sets the icon that controls built from the command show, before its name. Replaces [`icon_only`]'s.
    ///
    /// [`icon_only`]: Self::icon_only
    pub fn icon(mut self, icon: IconRole) -> Self {
        self.icon = Some(icon);
        self.icon_only = false;
        self
    }
    /// Sets the icon that controls built from the command show, and makes its buttons show it alone, in a
    /// [`MetricRole::CONTROL_HEIGHT`] square, for actions whose icon says what they do as well as their name, such as
    /// Undo or Zoom In. Replaces [`icon`](Self::icon)'s.
    ///
    /// The name still names the buttons for assistive technology, and is their tooltip, with the shortcut if the
    /// command has one. It applies wherever the command is a button: in an [`ActionBar`], as the main part of a
    /// [`SplitButton`], or alone ([`Button::command_builder`]). Menu items show the icon and the name whatever this is,
    /// and the app action bar ([`Gui::set_app_actions`]) shows every command's icon alone where it has one.
    pub fn icon_only(mut self, icon: IconRole) -> Self {
        self.icon = Some(icon);
        self.icon_only = true;
        self
    }
    /// Sets the keyboard shortcut that runs the command, anywhere in its window, while it is enabled. Shortcuts
    /// without Ctrl, Alt or the logo key don't work while a text field has the focus, since they are typing.
    ///
    /// Replaces a [`widget_shortcut`](Self::widget_shortcut).
    pub fn shortcut(mut self, shortcut: Shortcut) -> Self {
        self.shortcut = Some(shortcut);
        self.window_shortcut = true;
        self
    }
    /// Sets a keyboard shortcut that a widget handles itself while it has the focus, rather than one the window runs,
    /// such as a text field's Ctrl+C for the Copy of its context menu, which belongs to the field
    /// ([`owner`](Self::owner)). Menu items and tooltips show it, and assistive technology hears it, as they would a
    /// [`shortcut`](Self::shortcut), but pressing it doesn't run the command: the focused widget uses the key as it
    /// always does. So it can be the same as another command's shortcut, and a window shortcut works wherever that
    /// widget doesn't have the focus.
    ///
    /// Replaces a [`shortcut`](Self::shortcut).
    pub fn widget_shortcut(mut self, shortcut: Shortcut) -> Self {
        self.shortcut = Some(shortcut);
        self.window_shortcut = false;
        self
    }
    /// Sets what the command does, which the buttons built from it show by color, such as [`CommandRole::DELETE`] or
    /// an app's own role. Menu items built from it look like any other. Without one, its buttons are drawn as
    /// [`VisualRole::BUTTON`]. Most commands have none: a role is for the few actions worth telling apart at a glance.
    ///
    /// The default button, which Enter triggers, isn't a role: see [`Gui::set_default_button`].
    pub fn role(mut self, role: CommandRole) -> Self {
        self.role = Some(role);
        self
    }
    /// Makes `owner` own the command, which is deleted from the `Gui` when the node is, for commands that come and go
    /// with part of the GUI, such as the actions of a notification. The default is none: the command stays until the
    /// `Gui` is dropped.
    ///
    /// Once deleted, the command is taken out of the app action bar and every context menu, and its id is stale: its
    /// getters return `None` or `false`, and its controls elsewhere do nothing (they belong inside `owner`).
    pub fn owner(mut self, owner: impl Into<NodeId>) -> Self {
        self.owner = Some(owner.into());
        self
    }
    /// Sets whether the command starts enabled. The default is `true`.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    /// Creates the command, which calls `on_run` each time it runs: when a control built from it is activated, or its
    /// shortcut is pressed. Like every event handler, it runs after input dispatch, and only if the command is still
    /// enabled then.
    ///
    /// # Panics
    ///
    /// Panics if another command in `gui` has the same [`shortcut`](Self::shortcut), which would make one of them
    /// unreachable from the keyboard. [Widget shortcuts](Self::widget_shortcut) can be the same as any other.
    pub fn build<F>(self, gui: &mut Gui, on_run: F) -> CommandId
    where
        F: Fn(EventContext) + 'static,
    {
        if let Some(shortcut) = self.shortcut.filter(|_| self.window_shortcut)
            && let Some(other) =
                (gui.commands.values()).find(|command| command.window_shortcut && command.shortcut == Some(shortcut))
        {
            panic!(
                "the commands \"{}\" and \"{}\" both have the shortcut {shortcut}",
                other.name, self.name
            );
        }
        gui.commands.insert(Command {
            name: self.name,
            icon: self.icon,
            icon_only: self.icon_only,
            shortcut: self.shortcut,
            window_shortcut: self.window_shortcut,
            role: self.role,
            enabled: self.enabled,
            on_run: EventFn::new(move |context, ()| on_run(context)),
            controls: Vec::new(),
            owner: self.owner,
        })
    }
}

impl CommandId {
    /// The command's name, or `None` if it isn't in `gui`.
    pub fn name<'a>(&self, gui: &'a Gui) -> Option<&'a str> {
        gui.commands.get(*self).map(|command| command.name.as_str())
    }
    /// The command's icon, if it has one.
    pub fn icon(&self, gui: &Gui) -> Option<IconRole> {
        gui.commands.get(*self).and_then(|command| command.icon)
    }
    /// Whether the command's buttons show its icon alone ([`CommandBuilder::icon_only`]). `false` if it isn't in
    /// `gui`.
    pub fn is_icon_only(&self, gui: &Gui) -> bool {
        gui.commands.get(*self).is_some_and(|command| command.icon_only)
    }
    /// The command's shortcut, if it has one, whether the window runs it or a widget handles it
    /// ([`CommandBuilder::widget_shortcut`]).
    pub fn shortcut(&self, gui: &Gui) -> Option<Shortcut> {
        gui.commands.get(*self).and_then(|command| command.shortcut)
    }
    /// The command's role, if it has one.
    pub fn role(&self, gui: &Gui) -> Option<CommandRole> {
        gui.commands.get(*self).and_then(|command| command.role)
    }
    /// Whether the command is enabled: its controls can be used and its shortcut works. `false` if it isn't in `gui`.
    pub fn is_enabled(&self, gui: &Gui) -> bool {
        gui.commands.get(*self).is_some_and(|command| command.enabled)
    }
    /// Enables or disables the command, and with it every control built from it (see [`Gui::set_enabled`]), such as
    /// Delete while nothing is selected. A control of several commands, such as a split button's arrow, stays enabled
    /// while another of them is. Does nothing if the command isn't in `gui`.
    pub fn set_enabled(&self, gui: &mut Gui, enabled: bool) {
        let Some(command) = gui.commands.get_mut(*self) else {
            return;
        };
        command.enabled = enabled;
        let mut controls = std::mem::take(&mut command.controls);
        controls.retain(|node| gui.nodes.contains_key(*node));
        for node in &controls {
            // The command's own controls are out of its entry while this runs, so this finds only the others.
            let enabled = enabled || gui.enabled_by_command(*node);
            gui.set_enabled(*node, enabled);
        }
        if let Some(command) = gui.commands.get_mut(*self) {
            command.controls = controls;
        }
    }
    /// Makes `node` a control of the command, which is enabled and disabled with it, starting now. Controls built from
    /// a command already are; this is for custom widgets that offer one, which run it with
    /// [`InputContext::run_command`]. A node can be a control of several commands, which it offers together, such as a
    /// split button's arrow, which lists its variations: it is enabled while any of them is. Does nothing if the
    /// command isn't in `gui`.
    pub fn add_control(&self, gui: &mut Gui, node: impl Into<NodeId>) {
        let node = node.into();
        let Some(command) = gui.commands.get_mut(*self) else {
            return;
        };
        command.controls.push(node);
        let enabled = gui.enabled_by_command(node);
        gui.set_enabled(node, enabled);
    }
}

impl Gui {
    /// Deletes the commands whose owner was deleted, and takes them out of the app action bar and the context menus.
    pub(crate) fn forget_owned_commands(&mut self) {
        let before = self.commands.len();
        let nodes = &self.nodes;
        self.commands
            .retain(|_, command| command.owner.is_none_or(|owner| nodes.contains_key(owner)));
        if self.commands.len() == before {
            return;
        }
        let commands = &self.commands;
        self.app_actions.retain(|command| commands.contains_key(*command));
        for menu in self.tables.context_menus.values_mut() {
            menu.retain(|command| commands.contains_key(*command));
        }
        self.tables.context_menus.retain(|_, menu| !menu.is_empty());
    }
    /// Whether an enabled command has `node` as one of its controls.
    fn enabled_by_command(&self, node: NodeId) -> bool {
        (self.commands.values()).any(|command| command.enabled && command.controls.contains(&node))
    }
    /// The handler of `command`, if it is in the GUI and enabled.
    pub(crate) fn command_handler(&self, command: CommandId) -> Option<EventFn<()>> {
        self.commands
            .get(command)
            .filter(|command| command.enabled)
            .map(|command| command.on_run.clone())
    }
}

/// The enabled command in `commands` whose window shortcut `key` presses.
pub(crate) fn command_for_key(commands: &SlotMap<CommandId, Command>, key: &KeyInput) -> Option<CommandId> {
    commands.iter().find_map(|(id, command)| {
        let runs = command.enabled && command.window_shortcut;
        (runs && command.shortcut.is_some_and(|shortcut| shortcut.matches(key))).then_some(id)
    })
}
