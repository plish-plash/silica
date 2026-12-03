use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use crate::{render::GuiRenderer, *};

/// A group of buttons where at most one is on at a time, like radio buttons or tabs.
///
/// Add buttons with [`ButtonBuilder::build_exclusive`] or [`TabsBuilder`]. Activating a button turns it on and the
/// others off, then calls the group's handler with the button's index. The handler's
/// [`widget`](EventContext::widget) is the button that was activated.
///
/// From the keyboard, the group is a single stop for Tab, and the arrow keys select the previous or next button, which
/// calls the handler too.
pub struct ExclusiveGroup {
    pub(super) allow_deselect: bool,
    pub(super) deselect_others: EventFn<(Rc<ExclusiveGroup>, usize), Button>,
    pub(super) select_neighbor: EventFn<(Rc<ExclusiveGroup>, usize, isize), Button>,
    pub(super) on_selected: EventFn<Option<usize>, Button>,
    pub(super) buttons: RefCell<Vec<WidgetId<Button>>>,
    /// How many buttons are on, so that buttons know whether they are focusable. A button deleted while on isn't
    /// counted off.
    pub(super) on_count: Cell<usize>,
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
                gui.set_focus_from_keyboard(buttons[target]);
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
