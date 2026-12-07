//! Text laid out with parley, for widgets that show text.

use std::ops::Range;

use parley::{Alignment, AlignmentOptions, FontStyle, FontWeight, Layout, LineHeight, StyleProperty};
use silica_theme::TextBrush;

use crate::{ColorRole, Font, FontSystem, PhysicalSize, ScaleFactor, ToPhysical};

/// The horizontal alignment of text within its width.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlign {
    /// At the start of the line: the left in left-to-right text.
    #[default]
    Start,
    /// Centered.
    Center,
    /// At the end of the line: the right in left-to-right text.
    End,
}

impl From<TextAlign> for Alignment {
    fn from(align: TextAlign) -> Self {
        match align {
            TextAlign::Start => Alignment::Start,
            TextAlign::Center => Alignment::Center,
            TextAlign::End => Alignment::End,
        }
    }
}

/// How a span of rich text differs from the text around it (see [`Label::set_rich_text`](crate::Label::set_rich_text)).
/// The default changes nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SpanStyle {
    /// The weight, from 100 (thin) to 900 (black), instead of the font role's. A weight the theme's fonts lack is
    /// matched to the nearest one they have, or synthesized.
    pub weight: Option<u16>,
    /// Italic. A theme without italic fonts gets slanted glyphs.
    pub italic: bool,
    /// The color role the span is drawn in, instead of the text's color.
    pub color: Option<ColorRole>,
}

impl SpanStyle {
    /// Text in `weight`.
    pub fn weight(weight: u16) -> Self {
        SpanStyle {
            weight: Some(weight),
            ..Default::default()
        }
    }
    /// Italic text.
    pub fn italic() -> Self {
        SpanStyle {
            italic: true,
            ..Default::default()
        }
    }
    /// Text in the color of `role`.
    pub fn color(role: ColorRole) -> Self {
        SpanStyle {
            color: Some(role),
            ..Default::default()
        }
    }
}

/// The settings a layout was shaped with, to know when it must be shaped again.
#[derive(Clone, Copy, PartialEq)]
struct Shaped {
    font: Font,
    scale: ScaleFactor,
}

/// Text shaped in a theme's fonts and broken into lines: what a [`Label`](crate::Label) shows, for custom widgets
/// that show text. Lay it out with [`layout`](Self::layout) when the widget is measured and laid out, and draw it
/// with [`GuiRenderer::draw_text`](crate::render::GuiRenderer::draw_text).
///
/// Sizes are physical pixels: the font's logical sizes are scaled when the text is shaped.
pub struct TextLayout {
    text: String,
    spans: Vec<(Range<usize>, SpanStyle)>,
    align: TextAlign,
    layout: Layout<TextBrush>,
    /// `None` when the text must be shaped again.
    shaped: Option<Shaped>,
    /// The width the lines were last broken at.
    width: Option<Option<i32>>,
}

impl TextLayout {
    /// Plain text, aligned to the start of the line. Lines are separated by newlines.
    pub fn new(text: &str) -> Self {
        TextLayout {
            text: text.to_string(),
            spans: Vec::new(),
            align: TextAlign::Start,
            layout: Layout::new(),
            shaped: None,
            width: None,
        }
    }
    /// The text, without its spans' styles.
    pub fn text(&self) -> &str {
        &self.text
    }
    /// Replaces the text with plain text.
    pub fn set_text(&mut self, text: &str) {
        self.text = text.to_string();
        self.spans.clear();
        self.shaped = None;
    }
    /// Replaces the text with spans that each have a style of their own.
    pub fn set_rich_text<'s>(&mut self, spans: impl IntoIterator<Item = (&'s str, SpanStyle)>) {
        self.text.clear();
        self.spans.clear();
        for (text, style) in spans {
            let start = self.text.len();
            self.text.push_str(text);
            self.spans.push((start..self.text.len(), style));
        }
        self.shaped = None;
    }
    /// Sets the alignment of the lines.
    pub fn set_align(&mut self, align: TextAlign) {
        self.align = align;
        self.width = None;
    }
    /// Shapes the text again on the next [`layout`](Self::layout), for a widget whose theme changed.
    pub fn invalidate(&mut self) {
        self.shaped = None;
    }
    /// Shapes the text in `font` at `scale` if it hasn't been, breaks it into lines no wider than `max_width` physical
    /// pixels (`None` for no limit, so that only newlines break lines), and aligns them within that width (or the
    /// widest line). Returns the size of the text, rounded up: the widest line by the height of the lines.
    pub fn layout(
        &mut self,
        font_system: &FontSystem,
        font: Font,
        scale: ScaleFactor,
        max_width: Option<i32>,
    ) -> PhysicalSize {
        let shaped = Shaped { font, scale };
        if self.shaped != Some(shaped) {
            let (mut fonts, mut layouts) = font_system.contexts();
            let mut builder = layouts.ranged_builder(&mut fonts, &self.text, scale.get(), true);
            builder.push_default(StyleProperty::FontFamily(font_system.family().clone()));
            builder.push_default(StyleProperty::FontSize(font.size));
            builder.push_default(StyleProperty::LineHeight(LineHeight::Absolute(font.line_height)));
            builder.push_default(StyleProperty::FontWeight(FontWeight::new(font.weight as f32)));
            builder.push_default(StyleProperty::Locale(font_system.locale()));
            for (range, style) in &self.spans {
                if let Some(weight) = style.weight {
                    builder.push(StyleProperty::FontWeight(FontWeight::new(weight as f32)), range.clone());
                }
                if style.italic {
                    builder.push(StyleProperty::FontStyle(FontStyle::Italic), range.clone());
                }
                if let Some(color) = style.color {
                    builder.push(StyleProperty::Brush(Some(color)), range.clone());
                }
            }
            builder.build_into(&mut self.layout, &self.text);
            self.shaped = Some(shaped);
            self.width = None;
        }
        self.break_lines(max_width)
    }
    /// Breaks the text into lines no wider than `max_width` again, in the font and scale of the last
    /// [`layout`](Self::layout), such as at a widget's final width. Does nothing before the text is laid out. Returns
    /// the size of the text.
    pub fn break_lines(&mut self, max_width: Option<i32>) -> PhysicalSize {
        if self.shaped.is_some() && self.width != Some(max_width) {
            self.layout
                .set_alignment(self.align.into(), AlignmentOptions::default());
            self.layout.break_all_lines(max_width.map(|width| width as f32));
            self.width = Some(max_width);
        }
        self.size()
    }
    /// The size of the text at the last [`layout`](Self::layout), rounded up.
    pub fn size(&self) -> PhysicalSize {
        PhysicalSize::new(self.layout.width().ceil() as i32, self.layout.height().ceil() as i32)
    }
    /// The height of a line in the font the text was last laid out in, in physical pixels.
    pub fn line_height(&self) -> i32 {
        self.shaped.map_or(0, |shaped| {
            shaped.font.line_height.to_physical(shaped.scale).ceil() as i32
        })
    }
    /// The parley layout, to draw.
    pub(crate) fn parley(&self) -> &Layout<TextBrush> {
        &self.layout
    }
}
