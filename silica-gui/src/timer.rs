//! Widget timers: what a widget does over time without input, such as a caret blinking, which the host wakes the GUI
//! for.

use web_time::Instant;

use crate::{events::CurrentWidget, *};

impl Gui {
    /// When the next widget timer is due, or `None` if no widget asked for one (see [`Widget::timer`]). A tooltip
    /// waiting to show (see [`Gui::set_tooltip`]) is a timer too. A host that
    /// supports timers asks after each [`EventExecutor::execute`], [`Gui::prepare`] and change from app code, waits
    /// until then if no input comes first, and calls [`handle_timers`](Self::handle_timers). It may be in the past.
    ///
    /// `Instant` is [`std::time::Instant`], except on the web, where it is `web_time::Instant`.
    pub fn next_timer(&self) -> Option<Instant> {
        self.tables.timers.values().copied().chain(self.tooltip_due()).min()
    }
    /// Calls the [`timer`](Widget::timer) of every widget whose timer is due at `now` (usually `Instant::now()`), and
    /// shows a tooltip that is due, and returns the events the widgets raised. Run them with
    /// [`EventExecutor::execute`], as for input.
    pub fn handle_timers(&mut self, now: Instant) -> EventExecutor {
        let due: Vec<NodeId> = (self.tables.timers.iter())
            .filter(|(_, at)| **at <= now)
            .map(|(id, _)| id)
            .collect();
        let focus_ancestors = self.focus_ancestors();
        self.show_due_tooltip(now);
        let mut executor = EventExecutor::new();
        for id in due {
            self.tables.timers.remove(id);
            if let Some(node) = self.nodes.get_mut(id)
                && let Some(widget) = node.widget.as_mut()
            {
                executor.current = Some(CurrentWidget::of(id, widget.as_ref()));
                let focus_within = focus_ancestors.contains(&id);
                widget.timer(&mut InputContext::new(
                    &node.area,
                    &mut executor,
                    &self.theme,
                    focus_within,
                ));
                executor.current = None;
            }
        }
        executor.take_events(&mut self.deferred);
        executor.apply_requests(self);
        executor
    }
    /// Sets the timers widgets asked for, each replacing the widget's last one.
    pub(crate) fn add_timers(&mut self, timers: impl IntoIterator<Item = (NodeId, Instant)>) {
        for (id, at) in timers {
            if self.nodes.contains_key(id) {
                self.tables.timers.insert(id, at);
            }
        }
    }
}
