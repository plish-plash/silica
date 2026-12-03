//! The contexts that [`Widget`] methods get: what a widget can see and do while it measures, handles input or draws.
//!
//! Each context bundles the arguments a group of methods share, so that later additions reach widgets without changing
//! every widget's signature.

use std::rc::Rc;

use crate::{render::GuiRenderer, *};

/// What [`Widget::measure`] gets besides the available space: the scale factor and the theme.
pub struct MeasureContext {
    scale: ScaleFactor,
    theme: Rc<dyn Theme>,
}

impl MeasureContext {
    pub(crate) fn new(scale: ScaleFactor, theme: Rc<dyn Theme>) -> Self {
        MeasureContext { scale, theme }
    }
    /// The scale factor the tree is laid out at. Convert the widget's own logical sizes, such as a font size, with
    /// [`ToPhysical`] at this scale.
    pub fn scale(&self) -> ScaleFactor {
        self.scale
    }
    /// The theme the widget will be drawn with.
    pub fn theme(&self) -> &dyn Theme {
        &*self.theme
    }
}

/// What [`Widget::input`], [`Widget::wheel`] and [`Widget::accessibility_action`] get besides the event: the widget's
/// area and the theme, and the [`EventExecutor`] that the widget queues events and requests on.
///
/// The requests apply to the widget handling the event. Queued events run after dispatch, when the host calls
/// [`EventExecutor::execute`].
pub struct InputContext<'a> {
    area: &'a Area,
    executor: &'a mut EventExecutor,
    theme: &'a dyn Theme,
}

impl<'a> InputContext<'a> {
    pub(crate) fn new(area: &'a Area, executor: &'a mut EventExecutor, theme: &'a dyn Theme) -> Self {
        InputContext { area, executor, theme }
    }
    /// The widget's area, in the same coordinates as the pointer in [`GuiInput`].
    pub fn area(&self) -> &'a Area {
        self.area
    }
    /// The theme the widget is drawn with.
    pub fn theme(&self) -> &'a dyn Theme {
        self.theme
    }
    /// Queues `event`, raised by this widget, with `param`. See [`EventExecutor::queue`].
    ///
    /// # Panics
    ///
    /// Panics if `W` is a widget type other than this widget's: a widget may only raise its own events.
    pub fn queue<P: 'static, W: 'static>(&mut self, event: &EventFn<P, W>, param: P) {
        self.executor.queue(event, param);
    }
    /// Asks for a new frame, because the widget's appearance changed.
    pub fn request_redraw(&mut self) {
        self.executor.request_redraw();
    }
    /// Asks for layout, because the widget's measured size may have changed. Layout implies a redraw.
    pub fn request_layout(&mut self) {
        self.executor.request_layout();
    }
    /// Asks for the widget's [`reveal_rect`](Widget::reveal_rect), such as a text field's caret, to be scrolled into
    /// view in the scroll areas around it, after the next layout.
    pub fn request_reveal(&mut self) {
        self.executor.request_reveal();
    }
}

/// What [`Widget::draw`] gets: the renderer to draw with, and the widget's area.
pub struct DrawContext<'r, 'a> {
    renderer: &'r mut GuiRenderer<'a>,
    area: &'r Area,
}

impl<'r, 'a> DrawContext<'r, 'a> {
    pub(crate) fn new(renderer: &'r mut GuiRenderer<'a>, area: &'r Area) -> Self {
        DrawContext { renderer, area }
    }
    /// The widget's area. Draw within it.
    pub fn area(&self) -> &'r Area {
        self.area
    }
    /// The renderer, which draws quads and text and holds the theme.
    pub fn renderer(&mut self) -> &mut GuiRenderer<'a> {
        self.renderer
    }
    /// The theme to draw with.
    pub fn theme(&self) -> Rc<dyn Theme> {
        self.renderer.theme()
    }
    /// The scale factor the GUI is drawn at.
    pub fn scale(&self) -> ScaleFactor {
        self.renderer.scale()
    }
}
