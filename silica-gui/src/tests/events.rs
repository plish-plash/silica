//! Deferred events: when handlers run, events raised by events, parameters, the event context, and redraw and layout
//! requests.

use std::{
    any::{Any, TypeId},
    cell::{Cell, RefCell},
    rc::Rc,
};

use super::*;

type Calls = Rc<RefCell<Vec<String>>>;

/// A handler that records `name` when it runs.
fn record(calls: &Calls, name: &str) -> EventFn {
    let calls = calls.clone();
    let name = name.to_string();
    EventFn::new(move |_| calls.borrow_mut().push(name.clone()))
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
    let _ = gui.handle_input::<Key, Mouse>(InputEvent::MouseMotion(center));
    let (executor, _) = gui.handle_input::<Key, Mouse>(press());
    // The button was activated during dispatch, but its handler hasn't run.
    assert_eq!(clicks.get(), 0);
    executor.execute(&mut gui);
    assert_eq!(clicks.get(), 1);
}

#[test]
fn handlers_run_in_order() {
    let mut gui = test_gui();
    let calls = Calls::default();
    let mut executor = EventExecutor::new();
    executor.queue(record(&calls, "a"), None);
    executor.queue(record(&calls, "b"), None);
    executor.queue(record(&calls, "c"), None);
    executor.execute(&mut gui);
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
            EventFn::new(move |mut context| {
                calls.borrow_mut().push("a then again".to_string());
                context.executor().queue(last.clone(), None);
            })
        };
        EventFn::new(move |mut context| {
            calls.borrow_mut().push("a".to_string());
            context.executor().queue(then.clone(), None);
            context.executor().queue(then_again.clone(), None);
        })
    };
    executor.queue(chained, None);
    executor.queue(record(&calls, "b"), None);
    executor.execute(&mut gui);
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
        EventFn::new_param(move |_, n: i32| received.borrow_mut().push(format!("number {n}")))
    };
    let text = {
        let received = received.clone();
        EventFn::new_param(move |_, s: String| received.borrow_mut().push(format!("text {s}")))
    };
    executor.queue(number.clone(), Some(Box::new(7)));
    executor.queue(text, Some(Box::new("hi".to_string())));
    executor.queue(number, Some(Box::new(-1)));
    executor.execute(&mut gui);
    assert_eq!(*received.borrow(), ["number 7", "text hi", "number -1"]);
}

#[test]
#[should_panic(expected = "event parameter wrong type")]
fn wrong_parameter_type_panics() {
    // Parameters are checked at run time until handlers are typed (ROADMAP Phase 4.0).
    let mut gui = test_gui();
    let mut executor = EventExecutor::new();
    executor.queue(EventFn::new_param(|_, _: i32| {}), Some(Box::new("not a number")));
    executor.execute(&mut gui);
}

#[test]
fn toggle_and_slider_parameters() {
    let mut gui = test_gui();
    let checked = Rc::new(Cell::new(None));
    let checkbox = {
        let checked = checked.clone();
        Button::create_checkbox(&mut gui, true, move |_, on| checked.set(Some(on)))
    };
    gui.set_root(checkbox);
    gui.layout();
    let center = gui.get_area(checkbox).unwrap().content_rect.center();
    send(&mut gui, InputEvent::MouseMotion(center));
    send(&mut gui, press());
    assert_eq!(checked.get(), Some(false));
}

#[test]
fn context_names_the_raising_widget() {
    let mut gui = test_gui();
    let seen = Rc::new(Cell::new(None));
    let button = {
        let seen = seen.clone();
        Button::create_toggle(&mut gui, "Bold", false, move |mut context, _| {
            let node = context.node_id();
            let toggled = context.widget::<Button>().toggled();
            seen.set(Some((node, toggled)));
        })
    };
    gui.set_root(button);
    gui.layout();
    let center = gui.get_area(button).unwrap().content_rect.center();
    send(&mut gui, InputEvent::MouseMotion(center));
    send(&mut gui, press());
    assert_eq!(seen.get(), Some((button.into(), true)));
}

#[test]
fn queue_node_sets_the_raising_node() {
    let mut gui = test_gui();
    let a = gui.create_node(Style::default());
    let b = gui.create_node(Style::default());
    let seen = Rc::new(RefCell::new(Vec::new()));
    let event = {
        let seen = seen.clone();
        EventFn::new(move |context| seen.borrow_mut().push(context.node_id()))
    };
    let mut executor = EventExecutor::new();
    executor.queue_node(a, event.clone(), None);
    executor.queue_node(b, event, None);
    executor.execute(&mut gui);
    assert_eq!(*seen.borrow(), [a, b]);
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
    let center = gui.get_area(button).unwrap().content_rect.center();
    send(&mut gui, InputEvent::MouseMotion(center));
    send(&mut gui, press());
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
    executor.queue(EventFn::new(|mut context| context.gui().request_exit()), None);
    assert!(!gui.exit_requested());
    executor.execute(&mut gui);
    assert!(gui.exit_requested());
}

/// A host's container for app state, as described on [`EventContainer`].
struct App {
    gui: Gui,
    saves: u32,
}

impl EventContainer for App {
    fn get_by_type(&mut self, type_id: TypeId) -> Option<&mut dyn Any> {
        if type_id == TypeId::of::<Gui>() {
            Some(&mut self.gui)
        } else if type_id == TypeId::of::<u32>() {
            Some(&mut self.saves)
        } else {
            None
        }
    }
}

#[test]
fn app_state_through_container() {
    let mut app = App {
        gui: test_gui(),
        saves: 0,
    };
    let mut executor = EventExecutor::new();
    let save = EventFn::new(|mut context| {
        *context.container::<u32>() += 1;
        context.gui().request_layout();
    });
    executor.queue(save.clone(), None);
    executor.queue(save, None);
    app.gui.layout();
    executor.execute(&mut app);
    assert_eq!(app.saves, 2);
    assert!(app.gui.needs_layout());
}

#[test]
#[should_panic(expected = "doesn't provide requested type")]
fn missing_app_state_panics() {
    let mut gui = test_gui();
    let mut executor = EventExecutor::new();
    executor.queue(
        EventFn::new(|mut context| {
            context.container::<String>();
        }),
        None,
    );
    executor.execute(&mut gui);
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

    let click = |gui: &mut Gui, button: WidgetId<Button>| {
        let center = gui.get_area(button).unwrap().content_rect.center();
        send(gui, InputEvent::MouseMotion(center));
        send(gui, press());
        send(gui, release());
    };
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
    let mut executor = EventExecutor::new();
    executor.queue(EventFn::new(|mut context| context.executor().request_redraw()), None);
    assert!(executor.execute(&mut gui));

    let mut executor = EventExecutor::new();
    executor.queue(EventFn::new(|_| {}), None);
    assert!(!executor.execute(&mut gui));
}
