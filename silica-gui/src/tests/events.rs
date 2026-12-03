//! Deferred events: when handlers run, events raised by events, parameters, the event context, and redraw and layout
//! requests.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use super::*;

type Calls = Rc<RefCell<Vec<String>>>;

/// A handler that records `name` when it runs.
fn record(calls: &Calls, name: &str) -> EventFn<()> {
    let calls = calls.clone();
    let name = name.to_string();
    EventFn::<()>::new(move |_, ()| calls.borrow_mut().push(name.clone()))
}

#[test]
fn handlers_run_only_on_execute() {
    let mut gui = test_gui();
    let clicks = Rc::new(Cell::new(0));
    let button = {
        let clicks = clicks.clone();
        Button::create(&mut gui, "OK", move |_| clicks.set(clicks.get() + 1))
    };
    gui.set_root(button);
    gui.layout();
    let center = gui.get_area(button).unwrap().content_rect.center();
    send(&mut gui, InputEvent::MouseMotion(center));
    send(&mut gui, press());
    let (executor, _) = gui.handle_input::<Keyboard, Mouse>(release());
    // The button was activated during dispatch, but its handler hasn't run.
    assert_eq!(clicks.get(), 0);
    executor.execute(&mut gui, &mut ());
    assert_eq!(clicks.get(), 1);
}

#[test]
fn handlers_run_in_order() {
    let mut gui = test_gui();
    let calls = Calls::default();
    let mut executor = EventExecutor::new();
    executor.queue(&record(&calls, "a"), ());
    executor.queue(&record(&calls, "b"), ());
    executor.queue(&record(&calls, "c"), ());
    executor.execute(&mut gui, &mut ());
    assert_eq!(*calls.borrow(), ["a", "b", "c"]);
}

#[test]
fn events_queued_by_events_run_in_same_execute() {
    let mut gui = test_gui();
    let calls = Calls::default();
    let mut executor = EventExecutor::new();
    let chained = {
        let calls = calls.clone();
        let then = record(&calls, "a then");
        let then_again = {
            let calls = calls.clone();
            let last = record(&calls, "a then then");
            EventFn::<()>::new(move |mut context, ()| {
                calls.borrow_mut().push("a then again".to_string());
                context.executor().queue(&last, ());
            })
        };
        EventFn::<()>::new(move |mut context, ()| {
            calls.borrow_mut().push("a".to_string());
            context.executor().queue(&then, ());
            context.executor().queue(&then_again, ());
        })
    };
    executor.queue(&chained, ());
    executor.queue(&record(&calls, "b"), ());
    executor.execute(&mut gui, &mut ());
    // Events raised by a handler run after the events that were already queued, and every one runs before `execute`
    // returns.
    assert_eq!(*calls.borrow(), ["a", "b", "a then", "a then again", "a then then"]);
}

#[test]
fn parameters_are_passed_through() {
    let mut gui = test_gui();
    let received = Rc::new(RefCell::new(Vec::new()));
    let mut executor = EventExecutor::new();
    let number = {
        let received = received.clone();
        EventFn::<i32>::new(move |_, n| received.borrow_mut().push(format!("number {n}")))
    };
    let text = {
        let received = received.clone();
        EventFn::<String>::new(move |_, s| received.borrow_mut().push(format!("text {s}")))
    };
    executor.queue(&number, 7);
    executor.queue(&text, "hi".to_string());
    executor.queue(&number, -1);
    executor.execute(&mut gui, &mut ());
    assert_eq!(*received.borrow(), ["number 7", "text hi", "number -1"]);
}

#[test]
fn toggle_and_slider_parameters() {
    let mut gui = test_gui();
    let checked = Rc::new(Cell::new(None));
    let checkbox = {
        let checked = checked.clone();
        Button::create_checkbox(&mut gui, "Check", true, move |_, on| checked.set(Some(on)))
    };
    gui.set_root(checkbox);
    gui.layout();
    click(&mut gui, checkbox);
    assert_eq!(checked.get(), Some(false));
}

#[test]
fn context_names_the_raising_widget() {
    let mut gui = test_gui();
    let seen = Rc::new(Cell::new(None));
    let button = {
        let seen = seen.clone();
        Button::create_toggle(&mut gui, "Bold", false, move |mut context, _| {
            let button = context.widget();
            let toggled = button.toggled(context.gui());
            seen.set(Some((button, toggled)));
        })
    };
    gui.set_root(button);
    gui.layout();
    click(&mut gui, button);
    assert_eq!(seen.get(), Some((button, true)));
}

#[test]
fn queue_from_sets_the_raising_widget() {
    let mut gui = test_gui();
    let a = Button::create(&mut gui, "A", |_| {});
    let b = Button::create(&mut gui, "B", |_| {});
    let seen = Rc::new(RefCell::new(Vec::new()));
    let event = {
        let seen = seen.clone();
        EventFn::new(move |context: EventContext<Button>, ()| seen.borrow_mut().push(context.widget()))
    };
    let mut executor = EventExecutor::new();
    executor.queue_from(a, &event, ());
    executor.queue_from(b, &event, ());
    executor.execute(&mut gui, &mut ());
    assert_eq!(*seen.borrow(), [a, b]);
}

#[test]
fn handlers_raise_events_from_their_widget() {
    let mut gui = test_gui();
    let button = Button::create(&mut gui, "A", |_| {});
    let seen = Rc::new(Cell::new(None));
    let second = {
        let seen = seen.clone();
        EventFn::new(move |context: EventContext<Button>, ()| seen.set(Some(context.widget())))
    };
    let first = EventFn::new(move |mut context: EventContext<Button>, ()| context.executor().queue(&second, ()));
    let mut executor = EventExecutor::new();
    executor.queue_from(button, &first, ());
    executor.execute(&mut gui, &mut ());
    assert_eq!(seen.get(), Some(button));
}

#[test]
#[should_panic(expected = "was queued outside its input handling")]
fn widget_events_need_a_source() {
    let mut executor = EventExecutor::new();
    executor.queue(&EventFn::new(|_: EventContext<Button>, ()| {}), ());
}

#[test]
#[should_panic(expected = "queued an event raised by a")]
fn widgets_only_raise_their_own_events() {
    let mut gui = test_gui();
    let button = Button::create(&mut gui, "A", |_| {});
    let slider_event = EventFn::new(|_: EventContext<Slider>, _: f32| {});
    let mut executor = EventExecutor::new();
    executor.queue_from(
        button,
        &EventFn::new(move |mut context: EventContext<Button>, ()| context.executor().queue(&slider_event, 0.5)),
        (),
    );
    executor.execute(&mut gui, &mut ());
}

#[test]
fn handlers_change_the_gui() {
    let mut gui = test_gui();
    let label = Label::create(&mut gui, "Before");
    let button = Button::create(&mut gui, "Go", move |mut context| {
        label.set_text(context.gui(), "After");
    });
    let root = NodeBuilder::new().child(label).child(button).build(&mut gui);
    gui.set_root(root);
    gui.layout();
    assert!(!gui.needs_layout());
    click(&mut gui, button);
    // Setting a label's text requests layout, which is still pending after `execute`, so the host knows to draw a
    // frame.
    assert!(gui.needs_layout());
}

#[test]
fn widgets_request_redraw_during_input() {
    let mut gui = test_gui();
    let button = Button::create(&mut gui, "OK", |_| {});
    gui.set_root(button);
    gui.layout();
    let center = gui.get_area(button).unwrap().content_rect.center();
    let (redraw, _) = send(&mut gui, InputEvent::MouseMotion(center));
    assert!(redraw, "hovering changes the button's appearance");
    let (redraw, _) = send(&mut gui, InputEvent::MouseMotion(center));
    assert!(!redraw, "nothing changed");
}

#[test]
fn exit_request() {
    let mut gui = test_gui();
    let mut executor = EventExecutor::new();
    executor.queue(&EventFn::<()>::new(|mut context, ()| context.gui().request_exit()), ());
    assert!(!gui.exit_requested());
    executor.execute(&mut gui, &mut ());
    assert!(gui.exit_requested());
}

#[test]
fn app_state_is_passed_to_handlers() {
    let mut gui = test_gui();
    let mut saves = 0u32;
    let mut executor = EventExecutor::new();
    let save = EventFn::<()>::new(|mut context, ()| {
        *context.app::<u32>() += 1;
        let gui = context.gui();
        gui.request_layout(gui.root());
    });
    executor.queue(&save, ());
    executor.queue(&save, ());
    gui.layout();
    executor.execute(&mut gui, &mut saves);
    assert_eq!(saves, 2);
    assert!(gui.needs_layout());
}

#[test]
#[should_panic(expected = "asked for app state of type `alloc::string::String`, but the host passed `u32`")]
fn wrong_app_state_type_panics() {
    let mut gui = test_gui();
    let mut executor = EventExecutor::new();
    executor.queue(
        &EventFn::<()>::new(|mut context, ()| {
            context.app::<String>();
        }),
        (),
    );
    executor.execute(&mut gui, &mut 0u32);
}

#[test]
fn exclusive_group_selects_one() {
    let mut gui = test_gui();
    let selected = Rc::new(Cell::new(None));
    let group = {
        let selected = selected.clone();
        ExclusiveGroup::new(false, move |_, index| selected.set(index))
    };
    let a = ButtonBuilder::new()
        .label(&mut gui, "A")
        .toggled(true)
        .build_exclusive(&mut gui, &group);
    let b = ButtonBuilder::new()
        .label(&mut gui, "B")
        .build_exclusive(&mut gui, &group);
    let root = NodeBuilder::new()
        .modify_style(|style| style.cross_align = Align::Start)
        .child(a)
        .child(b)
        .build(&mut gui);
    gui.set_root(root);
    gui.layout();

    click(&mut gui, b);
    // Turning `b` on queues an event that turns the others off, which runs in the same `execute`.
    assert_eq!(selected.get(), Some(1));
    assert!(!a.toggled(&gui));
    assert!(b.toggled(&gui));
    // Without `allow_deselect`, activating the button that is on does nothing.
    selected.set(None);
    click(&mut gui, b);
    assert_eq!(selected.get(), None);
    assert!(b.toggled(&gui));
}

#[test]
fn handlers_request_redraw() {
    let mut gui = test_gui();
    draw(&mut gui);
    let mut executor = EventExecutor::new();
    executor.queue(&EventFn::<()>::new(|_, ()| {}), ());
    executor.execute(&mut gui, &mut ());
    assert!(!gui.needs_redraw());

    let mut executor = EventExecutor::new();
    executor.queue(
        &EventFn::<()>::new(|mut context, ()| context.gui().request_redraw()),
        (),
    );
    executor.execute(&mut gui, &mut ());
    assert!(gui.needs_redraw());

    // Requests through the executor reach the `Gui` too.
    draw(&mut gui);
    let mut executor = EventExecutor::new();
    executor.queue(
        &EventFn::<()>::new(|mut context, ()| context.executor().request_redraw()),
        (),
    );
    executor.execute(&mut gui, &mut ());
    assert!(gui.needs_redraw());
}

#[test]
fn widget_setters_request_redraw() {
    // Changing a widget outside input, from app code or a handler, needs no explicit request.
    let mut gui = test_gui();
    let button = Button::create(&mut gui, "OK", |_| {});
    gui.set_root(button);
    draw(&mut gui);
    button.set_enabled(&mut gui, false);
    assert!(gui.needs_redraw());
    assert!(!gui.needs_layout(), "the button's size can't change");
}

#[test]
fn label_setters_request_layout() {
    let mut gui = test_gui();
    let label = Label::create(&mut gui, "Short");
    gui.set_root(label);
    draw(&mut gui);
    label.set_text(&mut gui, "Much longer text");
    assert!(gui.needs_layout());
    assert!(gui.needs_redraw(), "layout implies a redraw");
    gui.layout();
    assert!(gui.needs_redraw(), "laying out doesn't draw the new layout");
}

#[test]
fn widgets_request_layout_during_input() {
    struct Grows;
    impl Widget for Grows {
        fn input(&mut self, input: &GuiInput, executor: &mut EventExecutor, _area: &Area) -> InputAction {
            if input.event.is_primary_down() {
                executor.request_layout();
            }
            InputAction::Pass
        }
        fn draw(&mut self, _renderer: &mut render::GuiRenderer, _area: &Area) {}
    }
    let mut gui = test_gui();
    let widget = gui.create_widget(Style::default(), Grows);
    gui.set_root(widget);
    send(&mut gui, press());
    assert!(gui.needs_layout());
}

#[test]
fn popups_request_redraw() {
    let mut gui = test_gui();
    let popup = Label::create(&mut gui, "Popup");
    draw(&mut gui);
    gui.add_popup(popup, PhysicalPoint::origin(), false);
    assert!(gui.needs_redraw());
    draw(&mut gui);
    gui.remove_popup(popup);
    assert!(gui.needs_redraw());
    draw(&mut gui);
    gui.remove_popup(popup);
    assert!(!gui.needs_redraw(), "it wasn't shown");
}

#[test]
fn dropdown_selects_an_option() {
    // The dropdown raises its own event from a handler of a menu button, a different widget.
    let mut gui = test_gui();
    let selected = Rc::new(Cell::new(None));
    let dropdown = {
        let selected = selected.clone();
        DropdownButton::create(
            &mut gui,
            "Choice",
            [(1, "One"), (2, "Two")],
            0,
            move |context, value| {
                selected.set(Some((context.widget(), value)));
            },
        )
    };
    let root = NodeBuilder::new()
        .modify_style(|style| style.cross_align = Align::Start)
        .child(dropdown)
        .build(&mut gui);
    gui.set_root(root);
    gui.layout();
    click(&mut gui, dropdown);
    let menu = gui.popups[0].node;
    let second = gui.children[menu][1];
    click(&mut gui, second);
    assert_eq!(selected.get(), Some((dropdown, 2)));
    assert_eq!(dropdown.value(&gui), Some(2));
    assert!(gui.popups.is_empty());
}

#[test]
fn click_outside_dropdown_menu_closes_it() {
    let mut gui = test_gui();
    let dropdown = DropdownButton::create(&mut gui, "Choice", [(1, "One"), (2, "Two")], 0, |_, _| {});
    let clicks = Rc::new(Cell::new(0));
    let button = {
        let clicks = clicks.clone();
        Button::create(&mut gui, "Other", move |_| clicks.set(clicks.get() + 1))
    };
    let root = NodeBuilder::new()
        .modify_style(|style| {
            style.cross_align = Align::Start;
            style.gap = 200;
        })
        .child(dropdown)
        .child(button)
        .build(&mut gui);
    gui.set_root(root);
    gui.layout();
    click(&mut gui, dropdown);
    assert_eq!(gui.popups.len(), 1);
    // The menu is modal: the click closes it, and doesn't reach the button below.
    click(&mut gui, button);
    assert!(gui.popups.is_empty());
    assert_eq!(clicks.get(), 0);
    assert_eq!(dropdown.value(&gui), Some(1));
}
