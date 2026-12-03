//! Keyboard focus, key routing and operating widgets from the keyboard.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use super::*;

/// A column of `children` at their measured sizes, as the root. Laid out.
fn column(gui: &mut Gui, children: &[NodeId]) -> NodeId {
    let root = NodeBuilder::new()
        .modify_style(|style| {
            style.direction = Direction::Column;
            style.cross_align = Align::Start;
        })
        .children(children.iter().copied())
        .build(gui);
    gui.set_root(root);
    gui.layout();
    root
}

/// A push button that counts its clicks.
fn counting_button(gui: &mut Gui, label: &str) -> (WidgetId<Button>, Rc<Cell<u32>>) {
    let clicks = Rc::new(Cell::new(0));
    let button = {
        let clicks = clicks.clone();
        Button::create(gui, label, move |_| clicks.set(clicks.get() + 1))
    };
    (button, clicks)
}

fn focused(gui: &Gui) -> Option<NodeId> {
    gui.focused()
}

#[test]
fn tab_moves_focus_in_tree_order() {
    let mut gui = test_gui();
    let (a, _) = counting_button(&mut gui, "A");
    let (b, _) = counting_button(&mut gui, "B");
    let (c, _) = counting_button(&mut gui, "C");
    let label = Label::create(&mut gui, "Not focusable");
    b.set_enabled(&mut gui, false);
    column(&mut gui, &[a.into(), b.into(), label.into(), c.into()]);
    assert_eq!(focused(&gui), None);

    // Disabled buttons and labels are skipped, and the order wraps around.
    let (_, unhandled) = send(&mut gui, tap(Key::Tab));
    assert_eq!(unhandled, None);
    assert_eq!(focused(&gui), Some(a.into()));
    assert!(gui.focus_visible());
    send(&mut gui, tap(Key::Tab));
    assert_eq!(focused(&gui), Some(c.into()));
    send(&mut gui, tap(Key::Tab));
    assert_eq!(focused(&gui), Some(a.into()));
    send(&mut gui, key(Modifiers::SHIFT, Key::Tab));
    assert_eq!(focused(&gui), Some(c.into()));
}

#[test]
fn click_focuses_without_indicator() {
    let mut gui = test_gui();
    let (a, _) = counting_button(&mut gui, "A");
    let (b, _) = counting_button(&mut gui, "B");
    column(&mut gui, &[a.into(), b.into()]);
    send(&mut gui, tap(Key::Tab));
    assert!(gui.focus_visible());
    click(&mut gui, b);
    assert_eq!(focused(&gui), Some(b.into()));
    assert!(
        !gui.focus_visible(),
        "the indicator only shows after keyboard navigation"
    );
    send(&mut gui, key(Modifiers::SHIFT, Key::Tab));
    assert_eq!(focused(&gui), Some(a.into()));
    assert!(gui.focus_visible());
}

#[test]
fn space_and_enter_activate_the_focused_button() {
    let mut gui = test_gui();
    let (a, clicks) = counting_button(&mut gui, "A");
    let (_, other_clicks) = counting_button(&mut gui, "B");
    column(&mut gui, &[a.into()]);
    gui.set_focus(a);

    // Space presses the button, and activates it when released. Repeats don't activate it again.
    let (_, unhandled) = send(&mut gui, tap(Key::Space));
    assert_eq!(unhandled, None);
    assert_eq!(gui.get_widget(a).unwrap().state(), ButtonState::Press);
    send(&mut gui, key_repeat(Key::Space));
    assert_eq!(clicks.get(), 0);
    send(&mut gui, key_up(Key::Space));
    assert_eq!(clicks.get(), 1);
    // Enter activates it at once.
    send(&mut gui, tap(Key::Enter));
    assert_eq!(clicks.get(), 2);
    assert_eq!(other_clicks.get(), 0);
}

#[test]
fn unfocused_buttons_ignore_space() {
    let mut gui = test_gui();
    let (a, clicks) = counting_button(&mut gui, "A");
    column(&mut gui, &[a.into()]);
    let (_, unhandled) = send(&mut gui, tap(Key::Space));
    send(&mut gui, key_up(Key::Space));
    assert!(unhandled.is_some());
    assert_eq!(clicks.get(), 0);
}

#[test]
fn keys_go_to_the_focused_widget_then_its_ancestors() {
    let mut gui = test_gui();
    let log = Log::default();
    let size = PhysicalSize::new(10, 10);
    let child = Probe::create(&mut gui, &log, "child", size, Probe::pass);
    gui.get_widget_mut(child).unwrap().focusable = true;
    let parent = Probe::create(&mut gui, &log, "parent", size, |input, _| {
        if input.event.key().is_some_and(|key| key.is_press(Key::Escape)) {
            InputAction::Block
        } else {
            InputAction::Pass
        }
    });
    gui.add_child(parent, child);
    let other = Probe::create(&mut gui, &log, "other", size, Probe::pass);
    column(&mut gui, &[other.into(), parent.into()]);
    gui.set_focus(child);

    let (_, unhandled) = send(&mut gui, tap(Key::Escape));
    assert_eq!(unhandled, None);
    // The parent consumed it, so the rest of the tree sees it blocked, and the focus chain doesn't see it again.
    let seen = log
        .borrow_mut()
        .drain(..)
        .map(|s| (s.name, s.focused, s.blocked))
        .collect::<Vec<_>>();
    assert_eq!(
        seen,
        [("child", true, false), ("parent", false, false), ("other", false, true)]
    );
}

#[test]
fn text_goes_only_to_the_focused_widget() {
    let mut gui = test_gui();
    let log = Log::default();
    let size = PhysicalSize::new(10, 10);
    let a = Probe::create(&mut gui, &log, "a", size, Probe::pass);
    let b = Probe::create(&mut gui, &log, "b", size, Probe::pass);
    gui.get_widget_mut(b).unwrap().focusable = true;
    column(&mut gui, &[a.into(), b.into()]);
    let text = || InputEvent::Text("x".to_string());
    let (_, unhandled) = send(&mut gui, text());
    assert_eq!(unhandled, Some(text()));
    assert!(take_names(&log).is_empty());
    gui.set_focus(b);
    let (_, unhandled) = send(&mut gui, text());
    assert_eq!(take_names(&log), ["b"]);
    assert_eq!(unhandled, Some(text()), "nobody consumed it");
}

#[test]
fn shortcuts_work_with_the_pointer_outside_the_window() {
    let mut gui = test_gui();
    let clicks = Rc::new(Cell::new(0));
    let button = {
        let clicks = clicks.clone();
        ButtonBuilder::new()
            .shortcut(Shortcut::new(Modifiers::COMMAND, Key::S))
            .label(&mut gui, "Save")
            .build(&mut gui, move |_| clicks.set(clicks.get() + 1))
    };
    column(&mut gui, &[button.into()]);
    // The pointer hasn't entered the window yet, which used to block key events too.
    send(&mut gui, key(Modifiers::COMMAND, Key::S));
    assert_eq!(clicks.get(), 1);
}

#[test]
fn slider_keys() {
    let mut gui = test_gui();
    let changes = Rc::new(RefCell::new(Vec::new()));
    let slider = {
        let changes = changes.clone();
        Slider::create(&mut gui, "Value", false, move |_, value| {
            changes.borrow_mut().push(value)
        })
    };
    column(&mut gui, &[slider.into()]);
    send(&mut gui, tap(Key::Tab));
    assert_eq!(focused(&gui), Some(slider.into()));
    send(&mut gui, tap(Key::ArrowRight));
    send(&mut gui, key_repeat(Key::ArrowRight));
    assert!((slider.value(&gui) - 0.1).abs() < 1e-6);
    send(&mut gui, tap(Key::End));
    assert_eq!(slider.value(&gui), 1.0);
    // At the end, more presses change nothing and call no handler.
    let (_, unhandled) = send(&mut gui, tap(Key::ArrowUp));
    assert_eq!(unhandled, None);
    send(&mut gui, tap(Key::Home));
    assert_eq!(slider.value(&gui), 0.0);
    assert_eq!(changes.borrow().len(), 4);
}

#[test]
fn tabs_are_one_stop_and_arrow_keys_select() {
    let mut gui = test_gui();
    let selected = Rc::new(Cell::new(None));
    let group = {
        let selected = selected.clone();
        ExclusiveGroup::new(false, move |_, index| selected.set(index))
    };
    let tabs: Vec<_> = (0..3)
        .map(|index| {
            ButtonBuilder::new()
                .label(&mut gui, &index.to_string())
                .toggled(index == 0)
                .build_exclusive(&mut gui, &group)
        })
        .collect();
    let (after, _) = counting_button(&mut gui, "After");
    let mut children: Vec<NodeId> = tabs.iter().map(|tab| NodeId::from(*tab)).collect();
    children.push(after.into());
    column(&mut gui, &children);

    // Only the selected tab is a Tab stop.
    send(&mut gui, tap(Key::Tab));
    assert_eq!(focused(&gui), Some(tabs[0].into()));
    send(&mut gui, tap(Key::Tab));
    assert_eq!(focused(&gui), Some(after.into()));
    send(&mut gui, key(Modifiers::SHIFT, Key::Tab));
    // The arrow keys select the next tab and move the focus to it, wrapping around.
    send(&mut gui, tap(Key::ArrowRight));
    assert_eq!(selected.get(), Some(1));
    assert_eq!(focused(&gui), Some(tabs[1].into()));
    assert!(tabs[1].toggled(&gui) && !tabs[0].toggled(&gui));
    send(&mut gui, tap(Key::ArrowLeft));
    send(&mut gui, tap(Key::ArrowLeft));
    assert_eq!(selected.get(), Some(2));
    assert_eq!(focused(&gui), Some(tabs[2].into()));
}

#[test]
fn dropdown_from_the_keyboard() {
    let mut gui = test_gui();
    let selected = Rc::new(Cell::new(None));
    let dropdown = {
        let selected = selected.clone();
        DropdownButton::create(
            &mut gui,
            "Choice",
            [(1, "One"), (2, "Two"), (3, "Three")],
            1,
            move |_, value| selected.set(Some(value)),
        )
    };
    column(&mut gui, &[dropdown.into()]);
    send(&mut gui, tap(Key::Tab));
    assert_eq!(focused(&gui), Some(dropdown.into()));

    // Enter opens the menu, with the focus on the selected option.
    send(&mut gui, tap(Key::Enter));
    let menu = gui.popups[0].node;
    let items = gui.children[menu].clone();
    assert_eq!(focused(&gui), Some(items[1]));
    // Tab stays inside the menu.
    send(&mut gui, tap(Key::Tab));
    send(&mut gui, tap(Key::Tab));
    assert_eq!(focused(&gui), Some(items[0]));
    // Escape closes it without selecting, and gives the focus back.
    send(&mut gui, tap(Key::Escape));
    assert!(gui.popups.is_empty());
    assert_eq!(focused(&gui), Some(dropdown.into()));
    assert_eq!(selected.get(), None);

    // The arrow keys move between the options, and Enter picks one.
    send(&mut gui, tap(Key::Space));
    send(&mut gui, key_up(Key::Space));
    send(&mut gui, tap(Key::ArrowDown));
    let menu = gui.popups[0].node;
    assert_eq!(focused(&gui), Some(gui.children[menu][2]));
    send(&mut gui, tap(Key::Enter));
    assert_eq!(selected.get(), Some(3));
    assert!(gui.popups.is_empty());
    assert_eq!(focused(&gui), Some(dropdown.into()));
}

#[test]
fn focus_is_dropped_when_the_widget_goes() {
    let mut gui = test_gui();
    let (a, _) = counting_button(&mut gui, "A");
    let root = column(&mut gui, &[a.into()]);
    gui.set_focus(a);
    gui.remove_child(root, a);
    assert_eq!(focused(&gui), None);
    // Detached widgets can't be focused.
    gui.set_focus(a);
    assert_eq!(focused(&gui), None);
}

#[test]
fn arrow_keys_scroll_the_area_holding_the_focus() {
    let mut gui = test_gui();
    let buttons: Vec<_> = (0..5)
        .map(|i| Button::create(&mut gui, &i.to_string(), |_| {}))
        .collect();
    let size = Size::new(200, 100);
    let container = ScrollAreaBuilder::new(
        &mut gui,
        Style {
            min_size: size,
            max_size: size.into(),
            direction: Direction::Column,
            ..Default::default()
        },
    )
    .children(buttons.iter().map(|button| NodeId::from(*button)))
    .vertical_scroll(&mut gui)
    .build(&mut gui);
    column(&mut gui, &[container]);
    let area: WidgetId<ScrollArea> = WidgetId(gui.get_parent(buttons[0]).unwrap(), std::marker::PhantomData);

    // The first button has the focus and doesn't use the arrow keys, so the scroll area around it does.
    gui.set_focus(buttons[0]);
    let (_, unhandled) = send(&mut gui, tap(Key::ArrowDown));
    assert_eq!(unhandled, None);
    assert!(area.scroll(&gui).y > 0.0);
    send(&mut gui, tap(Key::End));
    assert_eq!(area.scroll(&gui).y, 1.0);
    send(&mut gui, tap(Key::Home));
    assert_eq!(area.scroll(&gui).y, 0.0);
    // Without the focus inside, it doesn't react.
    gui.clear_focus();
    let (_, unhandled) = send(&mut gui, tap(Key::ArrowDown));
    assert!(unhandled.is_some());
    assert_eq!(area.scroll(&gui).y, 0.0);
}

#[test]
fn space_toggles_a_check_box_despite_the_text_it_types() {
    let mut gui = test_gui();
    let checkbox = Button::create_checkbox(&mut gui, "Check", true, |_, _| {});
    column(&mut gui, &[checkbox.into()]);
    gui.set_focus(checkbox);
    // Hosts send the text a key types between its press and its release.
    send(&mut gui, tap(Key::Space));
    send(&mut gui, InputEvent::Text(" ".to_string()));
    send(&mut gui, key_up(Key::Space));
    assert!(!checkbox.toggled(&gui));
}

#[test]
fn focus_order_follows_reversed_directions() {
    // A tab view puts its tab bar after the content in a reversed column, so that the tabs are drawn over the content's
    // border. The tabs come first visually, so they come first for Tab too.
    let mut gui = test_gui();
    let (inside, _) = counting_button(&mut gui, "Inside");
    let content = NodeBuilder::new().child(inside).build(&mut gui);
    let group = ExclusiveGroup::new(false, |_, _| {});
    let tabs = TabsBuilder::new(&mut gui, group)
        .tabs(&mut gui, ["One", "Two"], 0)
        .content(content)
        .build(&mut gui);
    column(&mut gui, &[tabs]);
    send(&mut gui, tap(Key::Tab));
    let first = focused(&gui).unwrap();
    assert!(
        gui.get_widget(WidgetId::<Button>(first, std::marker::PhantomData))
            .unwrap()
            .toggled()
    );
    send(&mut gui, tap(Key::Tab));
    assert_eq!(focused(&gui), Some(inside.into()));
}
