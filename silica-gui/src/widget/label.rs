/// Horizontal alignment of text within a label.
pub use glyphon::cosmic_text::Align as TextAlign;
use glyphon::{Attrs, Buffer, Metrics, Shaping, TextArea, TextBounds, cosmic_text::AttrsOwned};

use crate::*;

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
/// LabelBuilder::new("Settings")
///     .font(FontRole::TITLE)
///     .build(gui)
/// # }
/// ```
#[must_use]
pub struct LabelBuilder<'a> {
    node: NodeBuilder,
    text: &'a str,
    font: FontRole,
    attrs: Attrs<'static>,
    color: Option<ColorRole>,
    align: Option<TextAlign>,
}

impl<'a> LabelBuilder<'a> {
    /// A builder for a label showing `text` at the default size, left-aligned.
    pub fn new(text: &'a str) -> Self {
        LabelBuilder {
            node: NodeBuilder::new(),
            text,
            font: FontRole::BODY,
            attrs: Attrs::new(),
            color: None,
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
    /// Sets which style lengths come from the theme's metrics. See [`MetricStyle`].
    pub fn metric_style(mut self, metric_style: MetricStyle) -> Self {
        self.node = self.node.metric_style(metric_style);
        self
    }
    /// Appends the label to `parent` when it is built.
    pub fn parent(mut self, parent: impl Into<NodeId>) -> Self {
        self.node = self.node.parent(parent);
        self
    }
    /// Sets the font role of the text, such as [`FontRole::TITLE`], which gives its size, line height and weight. The
    /// default is [`FontRole::BODY`].
    pub fn font(mut self, font: FontRole) -> Self {
        self.font = font;
        self
    }
    /// Draws the text in the color the theme gives `role`, instead of the foreground color.
    pub fn color(mut self, role: ColorRole) -> Self {
        self.color = Some(role);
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
    /// Sets the horizontal alignment. Without one, text is aligned to the start of the line.
    pub fn align(mut self, align: TextAlign) -> Self {
        self.align = Some(align);
        self
    }
    /// Creates the label widget without a node, for use inside another widget.
    pub fn build_label(self, gui: &Gui) -> Label {
        let mut label = Label::new(gui.font_system(), self.font, self.attrs, self.align, self.text);
        label.color = self.color;
        label
    }
    /// Creates the label node.
    pub fn build(mut self, gui: &mut Gui) -> WidgetId<Label> {
        let node = std::mem::take(&mut self.node);
        let label = self.build_label(gui);
        node.build_widget(gui, label)
    }
}

/// Text, measured and drawn with the theme's fonts in the foreground color where it is drawn (unless it has a color
/// role): the theme's foreground, or what a widget around it set, such as a disabled button's dimmed color.
///
/// The text wraps to the width its node is given. The label's measured size is the size of its text.
pub struct Label {
    font_system: FontSystem,
    buffer: Buffer,
    /// The text, kept so that it can be set again when the font's weight changes.
    content: Content,
    /// The font role of the text.
    font: FontRole,
    /// The font the buffer was last shaped with, and the scale. The buffer holds its sizes in physical pixels.
    shaped: Option<Font>,
    scale: ScaleFactor,
    /// Hidden from assistive technology, because the widget it is in reports its text another way.
    pub(crate) accessibility_hidden: bool,
    attrs: Attrs<'static>,
    /// The color role the text is drawn in, instead of the foreground.
    color: Option<ColorRole>,
    align: Option<TextAlign>,
}

/// The text of a [`Label`]: plain, or spans with attributes of their own.
enum Content {
    Plain(String),
    Rich(Vec<(String, AttrsOwned)>),
}

impl Label {
    /// A label widget, for use with [`NodeBuilder::build_widget`]. Prefer [`LabelBuilder`]. The text is drawn in the
    /// font role `font`, which is resolved when the label is measured.
    pub fn new(
        font_system: &FontSystem,
        font: FontRole,
        attrs: Attrs<'static>,
        align: Option<TextAlign>,
        text: &str,
    ) -> Self {
        // A placeholder size, replaced by the theme's when the label is first measured.
        let mut buffer = Buffer::new(&mut font_system.borrow_mut(), Metrics::new(1.0, 1.0));
        if !text.is_empty() {
            font_system.load_fallbacks(text);
            buffer.set_text(text, &attrs, Shaping::Advanced, align);
        }
        Label {
            font_system: font_system.clone(),
            buffer,
            content: Content::Plain(text.to_string()),
            font,
            shaped: None,
            scale: ScaleFactor::identity(),
            accessibility_hidden: false,
            attrs,
            color: None,
            align,
        }
    }
    /// A label widget in [`FontRole::BODY`], with the default alignment.
    pub fn new_default(font_system: &FontSystem, text: &str) -> Self {
        Self::new(font_system, FontRole::BODY, Attrs::new(), None, text)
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
        self.content = Content::Plain(text.to_string());
        self.apply_content();
    }
    /// Replaces the text and its color. `None` uses the foreground color.
    pub fn set_text_and_color(&mut self, text: &str, color: Option<ColorRole>) {
        self.color = color;
        self.set_text(text);
    }
    /// Replaces the text with spans that each have their own attributes (font, weight, color, ...). Their weight is
    /// their own; plain text has its font role's.
    pub fn set_rich_text<'r, 's, I>(&mut self, spans: I)
    where
        I: IntoIterator<Item = (&'s str, Attrs<'r>)>,
    {
        let spans = spans
            .into_iter()
            .map(|(text, attrs)| (text.to_string(), AttrsOwned::new(&attrs)))
            .collect();
        self.content = Content::Rich(spans);
        self.apply_content();
    }
    /// Sets the buffer's text from `content`, with the label's attributes, after loading fonts for its characters.
    fn apply_content(&mut self) {
        match &self.content {
            Content::Plain(text) => {
                self.font_system.load_fallbacks(text);
                self.buffer.set_text(text, &self.attrs, Shaping::Advanced, self.align);
            }
            Content::Rich(spans) => {
                for (text, _) in spans {
                    self.font_system.load_fallbacks(text);
                }
                self.buffer.set_rich_text(
                    spans.iter().map(|(text, attrs)| (text.as_str(), attrs.as_attrs())),
                    &self.attrs,
                    Shaping::Advanced,
                    self.align,
                );
            }
        }
    }
}
impl Widget for Label {
    fn theme_changed(&mut self, theme: &Theme) {
        // Shape the text again, with the new theme's fonts and font sizes.
        self.font_system = theme.font_system().clone();
        self.shaped = None;
        self.apply_content();
    }
    fn measure(&mut self, available_space: PhysicalSizeLimit, context: &mut MeasureContext) -> PhysicalSize {
        let scale = context.scale();
        let font = crate::theme::font(context.theme(), self.font);
        if scale != self.scale || Some(font) != self.shaped {
            if self.shaped.is_none_or(|shaped| shaped.weight != font.weight) {
                self.attrs.weight = glyphon::Weight(font.weight);
                self.apply_content();
            }
            // Shape the text at its physical size.
            self.scale = scale;
            self.shaped = Some(font);
            let metrics = Metrics::new(font.size.to_physical(scale), font.line_height.to_physical(scale));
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
    fn draw(&mut self, context: &mut DrawContext) {
        let area = context.area();
        let renderer = context.renderer();
        let point = area.content_rect.origin;
        let color = self.color.map_or(renderer.foreground(), |role| renderer.color(role));
        let default_color = glyphon::Color(color.into());
        self.buffer
            .shape_until_scroll(&mut self.font_system.borrow_mut(), false);
        renderer.draw_text([TextArea {
            buffer: &self.buffer,
            left: point.x as f32,
            top: point.y as f32,
            scale: 1.0,
            bounds: TextBounds::default(),
            default_color,
            custom_glyphs: &[],
        }]);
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
    pub fn set_text_and_color(&self, gui: &mut Gui, text: &str, color: Option<ColorRole>) {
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
