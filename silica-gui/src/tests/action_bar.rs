//! Action bars: toolbars, a list view's selection action bar and the app action bar in a window frame.

use super::*;
use crate::accessibility::accesskit::Role;

/// A command named `name`, with an icon, that does nothing.
fn command(gui: &mut Gui, name: &str) -> CommandId {
    Command::builder(name).icon(IconRole::EDIT_DELETE).build(gui, |_| {})
}

/// How many toolbars assistive technology sees.
fn toolbars(gui: &mut Gui) -> usize {
    let update = gui.accessibility_tree();
    update
        .nodes
        .iter()
        .filter(|(_, node)| node.role() == Role::Toolbar)
        .count()
}

#[test]
fn a_toolbar_has_a_labeled_button_for_each_command() {
    let mut gui = test_gui();
    let (cut, copy) = (command(&mut gui, "Cut"), command(&mut gui, "Copy"));
    let bar = ActionBar::builder().command(cut).command(copy).build(&mut gui);
    column_gui(&mut gui, &[bar.into()]);
    let buttons = gui.children(bar).to_vec();
    assert_eq!(buttons.len(), 2);
    // Each shows its command's icon and name.
    assert!(buttons.iter().all(|button| gui.children(*button).len() == 2));
    assert_eq!(toolbars(&mut gui), 1);
    cut.set_enabled(&mut gui, false);
    assert!(!gui.enabled(buttons[0]) && gui.enabled(buttons[1]));
}

#[test]
fn the_selection_action_bar_follows_the_selection() {
    let mut gui = test_gui();
    let remove = command(&mut gui, "Remove");
    let list = ListView::builder("Items", |gui: &mut Gui, name: &String| {
        Label::builder(name).build(gui).into()
    })
    .items(vec!["A".to_string(), "B".to_string()])
    .build(&mut gui, |_, _| {});
    list.set_selection_actions(&mut gui, [remove]);
    column_gui(&mut gui, &[list.into()]);
    let bar = gui.children(list)[0];
    assert_eq!(gui.children(bar).len(), 1);
    // Its commands are disabled while nothing is selected.
    assert!(!remove.is_enabled(&gui));
    list.set_selected_index(&mut gui, Some(1));
    assert!(remove.is_enabled(&gui));
    // Removing the selected item leaves nothing selected.
    list.remove(&mut gui, 1);
    assert!(!remove.is_enabled(&gui));
    let row = gui.get_widget(list).unwrap().row(0);
    click(&mut gui, row);
    assert!(remove.is_enabled(&gui));
    // Without selection actions, the bar is gone and the commands are the app's to enable again.
    list.set_selection_actions(&mut gui, []);
    assert_eq!(gui.children(list).len(), 1);
    list.set_selected_index(&mut gui, None);
    assert!(remove.is_enabled(&gui));
}

#[test]
fn an_undecorated_frame_shows_the_app_actions_along_the_top() {
    let mut gui = test_gui();
    let content = Gui::node_builder().build(&mut gui);
    gui.set_root(content);
    let mut frame = WindowFrame::new(&mut gui, "App");
    // Without app actions, the content is the root.
    assert_eq!((frame.node(), gui.root()), (content, content));
    let new = command(&mut gui, "New");
    gui.set_app_actions([new]);
    assert!(frame.update(&mut gui));
    assert!(!frame.update(&mut gui));
    assert_eq!(gui.root(), frame.node());
    let children = gui.children(frame.node()).to_vec();
    assert_eq!(children[1], content);
    // A button showing the command's icon alone.
    let buttons = gui.children(children[0]).to_vec();
    assert_eq!(buttons.len(), 1);
    assert_eq!(gui.children(buttons[0]).len(), 1);
    assert_eq!(gui.name(buttons[0]), Some("New"));
    // The content is the root again once there are none.
    gui.set_app_actions([]);
    frame.update(&mut gui);
    assert_eq!(gui.root(), content);
}

#[test]
fn a_decorated_frame_shows_the_app_actions_in_its_title_bar() {
    let mut gui = test_gui();
    let content = Gui::node_builder().build(&mut gui);
    gui.set_root(content);
    let new = command(&mut gui, "New");
    gui.set_app_actions([new]);
    let mut frame = WindowFrame::new(&mut gui, "App");
    assert!(frame.set_decorated(&mut gui, true));
    let titlebar = frame.titlebar().unwrap();
    assert_eq!(gui.children(frame.node()).to_vec(), vec![titlebar.into(), content]);
    gui.layout();
    assert_eq!(toolbars(&mut gui), 1);
    let open = command(&mut gui, "Open");
    gui.set_app_actions([new, open]);
    frame.update(&mut gui);
    let bar = gui.children(titlebar)[1];
    assert_eq!(gui.children(bar).len(), 2);
    // Without decorations, the bar moves out of the title bar.
    frame.set_decorated(&mut gui, false);
    assert!(frame.titlebar().is_none());
    gui.layout();
    assert_eq!(toolbars(&mut gui), 1);
}
