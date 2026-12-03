/// Horizontal alignment of text within a label.
pub use glyphon::cosmic_text::Align as TextAlign;
use glyphon::{Attrs, Buffer, Metrics, Shaping, TextArea, TextBounds, TextRenderer};

use crate::{render::GuiRenderer, *};

/// Extra methods for glyphon text buffers.
pub trait BufferExt {
    /// The size of the shaped text: the widest line by the total height of the lines, rounded up.
    fn text_size(&self) -> PhysicalSize;
}

impl BufferExt for Buffer {
    fn text_size(&self) -> PhysicalSize {
        let (width, total_lines) = self.layout_runs().fold((0.0, 0usize), |(width, total_lines), run| {
            (run.line_w.max(width), total_lines + 1)
        });
        let height = (total_lines as f32) * self.metrics().line_height;
        PhysicalSize::new(width.ceil() as i32, height.ceil() as i32)
    }
}

/// Builds a [`Label`].
///
/// ```no_run
/// # use silica_gui::*;
/// # fn example(gui: &mut Gui) -> WidgetId<Label> {
/// LabelBuilder::new("Settings").font_size(24.0).build(gui)
/// # }
/// ```
#[must_use]
pub struct LabelBuilder<'a> {
    node: NodeBuilder,
    text: &'a str,
    font_size: f32,
    line_height: f32,
    attrs: Attrs<'static>,
    align: Option<TextAlign>,
}

impl<'a> LabelBuilder<'a> {
    /// A builder for a label showing `text` at the default size, left-aligned.
    pub fn new(text: &'a str) -> Self {
        LabelBuilder {
            node: NodeBuilder::new(),
            text,
            font_size: Label::DEFAULT_FONT_SIZE,
            line_height: 1.0,
            attrs: Attrs::new(),
            align: None,
        }
    }
    /// Replaces the whole style.
    pub fn style(mut self, style: Style) -> Self {
        self.node = self.node.style(style);
        self
    }
    /// Changes the style in place.
    pub fn modify_style<F>(mut self, f: F) -> Self
    where
        F: FnOnce(&mut Style),
    {
        self.node = self.node.modify_style(f);
        self
    }
    /// Appends the label to `parent` when it is built.
    pub fn parent(mut self, parent: impl Into<NodeId>) -> Self {
        self.node = self.node.parent(parent);
        self
    }
    /// Sets the font size in logical pixels. The default is 18.
    pub fn font_size(mut self, font_size: f32) -> Self {
        self.font_size = font_size;
        self
    }
    /// Sets the line height as a multiple of the font size. The default is 1.
    pub fn line_height(mut self, line_height: f32) -> Self {
        self.line_height = line_height;
        self
    }
    /// Sets a literal text color instead of the theme's foreground color.
    ///
    /// Avoid this for interface text: it bypasses the theme, and is planned to be removed (ROADMAP Phase 5).
    pub fn color(mut self, color: Rgba) -> Self {
        self.attrs.color_opt = Some(glyphon::Color(color.into()));
        self
    }
    /// Sets the font family.
    pub fn font_family(mut self, family: glyphon::Family<'static>) -> Self {
        self.attrs.family = family;
        self
    }
    /// Sets the font stretch (width).
    pub fn font_stretch(mut self, stretch: glyphon::Stretch) -> Self {
        self.attrs.stretch = stretch;
        self
    }
    /// Sets the font style (normal, italic or oblique).
    pub fn font_style(mut self, style: glyphon::Style) -> Self {
        self.attrs.style = style;
        self
    }
    /// Sets the font weight.
    pub fn font_weight(mut self, weight: glyphon::Weight) -> Self {
        self.attrs.weight = weight;
        self
    }
    /// Sets the horizontal alignment. Without one, text is aligned to the start of the line.
    pub fn align(mut self, align: TextAlign) -> Self {
        self.align = Some(align);
        self
    }
    /// Creates the label widget without a node, for use inside another widget.
    pub fn build_label(self, gui: &Gui) -> Label {
        Label::new(
            gui.font_system(),
            Metrics::relative(self.font_size, self.line_height),
            self.attrs,
            self.align,
            self.text,
        )
    }
    /// Creates the label node.
    pub fn build(mut self, gui: &mut Gui) -> WidgetId<Label> {
        let node = std::mem::take(&mut self.node);
        let label = self.build_label(gui);
        node.build_widget(gui, label)
    }
}

/// Text, measured and drawn with the theme's fonts in the theme's foreground color (unless a color is given).
///
/// The text wraps to the width its node is given. The label's measured size is the size of its text.
pub struct Label {
    font_system: FontSystem,
    text_renderer: Option<TextRenderer>,
    buffer: Buffer,
    /// The font size and line height in logical pixels. The buffer holds them in physical pixels, at `scale`.
    metrics: Metrics,
    scale: ScaleFactor,
    /// Hidden from assistive technology, because the widget it is in reports its text another way.
    pub(crate) accessibility_hidden: bool,
    attrs: Attrs<'static>,
    align: Option<TextAlign>,
}

impl Label {
    const DEFAULT_FONT_SIZE: f32 = 18.0;
    /// A label widget, for use with [`NodeBuilder::build_widget`]. Prefer [`LabelBuilder`]. The font size and line
    /// height in `metrics` are in logical pixels.
    pub fn new(
        font_system: &FontSystem,
        metrics: Metrics,
        attrs: Attrs<'static>,
        align: Option<TextAlign>,
        text: &str,
    ) -> Self {
        let mut buffer = Buffer::new(&mut font_system.borrow_mut(), metrics);
        if !text.is_empty() {
            buffer.set_text(text, &attrs, Shaping::Advanced, align);
        }
        Label {
            font_system: font_system.clone(),
            text_renderer: None,
            buffer,
            metrics,
            scale: ScaleFactor::identity(),
            accessibility_hidden: false,
            attrs,
            align,
        }
    }
    /// A label widget at the default size and alignment.
    pub fn new_default(font_system: &FontSystem, text: &str) -> Self {
        Self::new(
            font_system,
            Metrics::relative(Self::DEFAULT_FONT_SIZE, 1.0),
            Attrs::new(),
            None,
            text,
        )
    }
    /// Creates a detached label at the default size.
    pub fn create(gui: &mut Gui, text: &str) -> WidgetId<Self> {
        let label = Self::new_default(gui.font_system(), text);
        gui.create_widget(Style::default(), label)
    }

    /// The size of the text as it will be drawn, after the last layout.
    #[cfg(test)]
    pub(crate) fn drawn_size(&mut self) -> PhysicalSize {
        self.buffer
            .shape_until_scroll(&mut self.font_system.borrow_mut(), false);
        self.buffer.text_size()
    }

    /// The text, without its attributes. Lines are separated by newlines.
    pub fn text(&self) -> String {
        self.buffer
            .lines
            .iter()
            .map(|line| line.text())
            .collect::<Vec<_>>()
            .join("\n")
    }
    /// Replaces the text, keeping the attributes.
    ///
    /// This doesn't request layout, because the label can't reach its [`Gui`]. Prefer [`WidgetId<Label>::set_text`],
    /// which does.
    pub fn set_text(&mut self, text: &str) {
        self.buffer.set_text(text, &self.attrs, Shaping::Advanced, self.align);
    }
    /// Replaces the text and its color. `None` uses the theme's foreground color.
    pub fn set_text_and_color(&mut self, text: &str, color: Option<Rgba>) {
        self.attrs.color_opt = color.map(|color| glyphon::Color(color.into()));
        self.buffer.set_text(text, &self.attrs, Shaping::Advanced, self.align);
    }
    /// Replaces the text with spans that each have their own attributes (font, weight, color, ...). Attributes a
    /// span doesn't set come from the label's own.
    pub fn set_rich_text<'r, 's, I>(&mut self, spans: I)
    where
        I: IntoIterator<Item = (&'s str, Attrs<'r>)>,
    {
        self.buffer
            .set_rich_text(spans, &self.attrs, Shaping::Advanced, self.align);
    }
}
impl Widget for Label {
    fn measure(&mut self, available_space: PhysicalSizeLimit, scale: ScaleFactor) -> PhysicalSize {
        if scale != self.scale {
            // Shape the text at its physical size.
            self.scale = scale;
            let metrics = Metrics::new(
                self.metrics.font_size.to_physical(scale),
                self.metrics.line_height.to_physical(scale),
            );
            self.buffer.set_metrics(metrics);
        }
        if available_space.is_empty() {
            return PhysicalSize::zero();
        }
        let width_constraint = available_space.width.bound().map(|width| width as f32);
        let height_constraint = available_space.height.bound().map(|height| height as f32);
        self.buffer.set_size(width_constraint, height_constraint);
        self.buffer
            .shape_until_scroll(&mut self.font_system.borrow_mut(), false);
        self.buffer.text_size()
    }
    fn accessibility(
        &self,
        node: &mut accessibility::accesskit::Node,
        _context: &mut accessibility::AccessibilityContext,
    ) {
        node.set_role(accessibility::accesskit::Role::Label);
        node.set_value(self.text());
        if self.accessibility_hidden {
            node.set_hidden();
        }
    }
    fn layout(&mut self, area: &Area) {
        // Wrap to the final width, as `measure` did. The measured width is rounded up, so text laid out at its
        // measured size wraps the same way it was measured.
        let size = area.content_rect.size.to_f32();
        self.buffer.set_size(Some(size.width), Some(size.height));
    }
    fn draw(&mut self, renderer: &mut GuiRenderer, area: &Area) {
        let point = area.content_rect.origin;
        let default_color = glyphon::Color(renderer.theme().color(Color::Foreground).into());
        let text_renderer = self
            .text_renderer
            .get_or_insert_with(|| renderer.create_text_renderer());
        self.buffer
            .shape_until_scroll(&mut self.font_system.borrow_mut(), false);
        renderer.prepare_text(
            text_renderer,
            [TextArea {
                buffer: &self.buffer,
                left: point.x as f32,
                top: point.y as f32,
                scale: 1.0,
                bounds: TextBounds::default(),
                default_color,
                custom_glyphs: &[],
            }],
        );
        renderer.draw_text(text_renderer);
    }
}
impl WidgetId<Label> {
    /// Replaces the text, and requests layout, since the text's size may change. Does nothing if the label has been
    /// deleted.
    pub fn set_text(&self, gui: &mut Gui, text: &str) {
        if let Some(label) = gui.get_widget_mut(*self) {
            label.set_text(text);
            gui.request_layout(*self);
        }
    }
    /// Replaces the text and its color. Does nothing if the label has been deleted. See [`set_text`](Self::set_text).
    pub fn set_text_and_color(&self, gui: &mut Gui, text: &str, color: Option<Rgba>) {
        if let Some(label) = gui.get_widget_mut(*self) {
            label.set_text_and_color(text, color);
            gui.request_layout(*self);
        }
    }
    /// Replaces the text with attributed spans. Does nothing if the label has been deleted. See
    /// [`set_text`](Self::set_text).
    pub fn set_rich_text<'r, 's, I>(&self, gui: &mut Gui, spans: I)
    where
        I: IntoIterator<Item = (&'s str, Attrs<'r>)>,
    {
        if let Some(label) = gui.get_widget_mut(*self) {
            label.set_rich_text(spans);
            gui.request_layout(*self);
        }
    }
}
