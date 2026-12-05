use std::marker::PhantomData;

use crate::*;

/// A row or column of joined buttons, its segments, each with a text label. A selected segment has the selection color.
///
/// - **Single selection** ([`SegmentedControl::builder`]) is a choice of one option from a few, like radio buttons: one
///   segment is always selected, and selecting another calls the handler with its index. From the keyboard, the control
///   is a single stop for Tab, and the arrow keys select the previous or next segment.
/// - **Multiple selection** ([`SegmentedControl::multiple_builder`]) is a few related on/off settings shown together,
///   such as bold, italic and underline: each segment is selected or not on its own, and activating one calls the
///   handler with its index and new state. Each segment is a stop for Tab.
///
/// For a single on/off setting, use a check box ([`Button::checkbox_builder`]), and for a choice from many options, a
/// [`DropdownButton`].
///
/// The type parameter is the kind of selection, [`SingleSelection`] or [`MultipleSelection`], so each kind has the
/// right methods on its [`WidgetId`].
pub struct SegmentedControl<M = SingleSelection> {
    /// What assistive technology reads for the control.
    name: String,
    multiple: bool,
    segments: Vec<WidgetId<Button>>,
    mode: PhantomData<M>,
}

/// A [`SegmentedControl`] where one segment is selected at a time.
pub struct SingleSelection;
/// A [`SegmentedControl`] where each segment is selected or not on its own.
pub struct MultipleSelection;

impl SegmentedControl<SingleSelection> {
    /// A builder for a segmented control with no segments yet, where one segment is selected at a time, the first
    /// unless [`selected`](SegmentedControlBuilder::<SingleSelection>::selected) says otherwise. `name` is what
    /// assistive technology reads for the control as a whole, usually the same as the text next to it; each segment is
    /// named by its label.
    pub fn builder(name: &str) -> SegmentedControlBuilder<SingleSelection> {
        SegmentedControlBuilder::new(name, vec![0])
    }
}
impl SegmentedControl<MultipleSelection> {
    /// A builder for a segmented control with no segments yet, where each segment is selected or not on its own, none
    /// unless [`selected`](SegmentedControlBuilder::<MultipleSelection>::selected) says otherwise. `name` is what
    /// assistive technology reads for the control as a whole; each segment is named by its label.
    pub fn multiple_builder(name: &str) -> SegmentedControlBuilder<MultipleSelection> {
        SegmentedControlBuilder::new(name, Vec::new())
    }
}
impl<M: 'static> Widget for SegmentedControl<M> {
    fn draw(&mut self, _context: &mut DrawContext) {}
    fn accessibility(
        &self,
        node: &mut accessibility::accesskit::Node,
        _context: &mut accessibility::AccessibilityContext,
    ) {
        use accessibility::accesskit::Role;
        node.set_role(if self.multiple { Role::Group } else { Role::RadioGroup });
        node.set_label(self.name.as_str());
    }
}
impl<M: 'static> WidgetId<SegmentedControl<M>> {
    /// The segments, in order. Empty if the control has been deleted.
    fn segments(&self, gui: &Gui) -> Vec<WidgetId<Button>> {
        gui.get_widget(*self)
            .map(|control| control.segments.clone())
            .unwrap_or_default()
    }
    /// The segment at `index`, or `None` if the control has been deleted.
    ///
    /// # Panics
    ///
    /// Panics if `index` is out of range.
    fn segment(&self, gui: &Gui, index: usize) -> Option<WidgetId<Button>> {
        let segments = &gui.get_widget(*self)?.segments;
        assert!(
            index < segments.len(),
            "segment index {index} is out of range for {} segments",
            segments.len()
        );
        Some(segments[index])
    }
    /// Enables or disables every segment. Does nothing if the control has been deleted.
    pub fn set_enabled(&self, gui: &mut Gui, enabled: bool) {
        for segment in self.segments(gui) {
            segment.set_enabled(gui, enabled);
        }
    }
}
impl WidgetId<SegmentedControl<SingleSelection>> {
    /// The index of the selected segment. `None` if the control has been deleted.
    pub fn selected(&self, gui: &Gui) -> Option<usize> {
        self.segments(gui).iter().position(|segment| segment.toggled(gui))
    }
    /// Selects the segment at `index`, without calling the handler. Does nothing if the control has been deleted.
    ///
    /// # Panics
    ///
    /// Panics if `index` is out of range.
    pub fn set_selected(&self, gui: &mut Gui, index: usize) {
        if self.segment(gui, index).is_some() {
            for (segment_index, segment) in self.segments(gui).into_iter().enumerate() {
                segment.set_toggled(gui, segment_index == index);
            }
        }
    }
}
impl WidgetId<SegmentedControl<MultipleSelection>> {
    /// Whether the segment at `index` is selected. `false` if the control has been deleted.
    ///
    /// # Panics
    ///
    /// Panics if `index` is out of range.
    pub fn is_selected(&self, gui: &Gui, index: usize) -> bool {
        self.segment(gui, index).is_some_and(|segment| segment.toggled(gui))
    }
    /// Selects the segment at `index`, or not, without calling the handler. Does nothing if the control has been
    /// deleted.
    ///
    /// # Panics
    ///
    /// Panics if `index` is out of range.
    pub fn set_selected(&self, gui: &mut Gui, index: usize, selected: bool) {
        if let Some(segment) = self.segment(gui, index) {
            segment.set_toggled(gui, selected);
        }
    }
}

/// Builds a [`SegmentedControl`]. Create one with [`SegmentedControl::builder`] or
/// [`SegmentedControl::multiple_builder`].
///
/// The builder's style is the control's. The builder arranges the segments, which are joined, so the style's direction,
/// cross alignment and gap are replaced. In a row, the segments are as wide as their labels (at least
/// [`MetricRole::BUTTON_MIN_WIDTH`]); in a column, they are all as wide as the widest.
///
/// ```no_run
/// # use silica_gui::*;
/// # fn example(gui: &mut Gui) {
/// SegmentedControl::builder("Alignment")
///     .segments(["Left", "Center", "Right"])
///     .build(gui, |_context, index| println!("Alignment {index}"));
/// SegmentedControl::multiple_builder("Style")
///     .segments(["Bold", "Italic", "Underline"])
///     .selected([0])
///     .build(gui, |_context, index, selected| {
///         println!("Style {index}: {selected}")
///     });
/// # }
/// ```
#[must_use]
pub struct SegmentedControlBuilder<M> {
    node: NodeBuilder,
    name: String,
    labels: Vec<String>,
    selected: Vec<usize>,
    vertical: bool,
    mode: PhantomData<M>,
}

impl<M: 'static> SegmentedControlBuilder<M> {
    fn new(name: &str, selected: Vec<usize>) -> Self {
        SegmentedControlBuilder {
            node: Gui::node_builder(),
            name: name.to_string(),
            labels: Vec::new(),
            selected,
            vertical: false,
            mode: PhantomData,
        }
    }
    /// Adds a segment with a text label, after any added before.
    pub fn segment(mut self, label: &str) -> Self {
        self.labels.push(label.to_string());
        self
    }
    /// Adds a segment for each label, in order.
    pub fn segments<'a>(mut self, labels: impl IntoIterator<Item = &'a str>) -> Self {
        self.labels.extend(labels.into_iter().map(str::to_string));
        self
    }
    /// Arranges the segments in a column, from top to bottom. The default is a row, from left to right.
    pub fn vertical(mut self, vertical: bool) -> Self {
        self.vertical = vertical;
        self
    }
    /// Creates the control and its segments, building each with `build_segment` from its index, a builder with its
    /// label, visual role and whether it starts selected, and the control.
    fn finish(
        self,
        gui: &mut Gui,
        multiple: bool,
        mut build_segment: impl FnMut(
            &mut Gui,
            usize,
            ButtonBuilder<Segment>,
            WidgetId<SegmentedControl<M>>,
        ) -> WidgetId<Button>,
    ) -> WidgetId<SegmentedControl<M>> {
        let count = self.labels.len();
        assert!(count > 0, "a segmented control needs at least one segment");
        for index in &self.selected {
            assert!(
                *index < count,
                "segment index {index} is out of range for {count} segments"
            );
        }
        let vertical = self.vertical;
        let control = self
            .node
            .modify_style(|style| {
                style.direction = if vertical { Direction::Column } else { Direction::Row };
                style.cross_align = Align::Stretch;
                style.gap = 0;
            })
            .build_widget(
                gui,
                SegmentedControl {
                    name: self.name,
                    multiple,
                    segments: Vec::new(),
                    mode: PhantomData::<M>,
                },
            );
        let segments: Vec<WidgetId<Button>> = self
            .labels
            .iter()
            .enumerate()
            .map(|(index, label)| {
                let builder = Button::segment_builder(label, segment_joined(index, count, vertical))
                    .parent(control)
                    .toggled(self.selected.contains(&index));
                build_segment(gui, index, builder, control)
            })
            .collect();
        if let Some(control) = gui.get_widget_mut(control) {
            control.segments = segments;
        }
        control
    }
}
impl SegmentedControlBuilder<SingleSelection> {
    /// Selects the segment at `index` at first. The default is the first segment.
    pub fn selected(mut self, index: usize) -> Self {
        self.selected = vec![index];
        self
    }
    /// Creates the segmented control, which calls `on_selected` with the index of the segment the user selects.
    ///
    /// # Panics
    ///
    /// Panics if it has no segments, or if the selected index is out of range.
    pub fn build<F>(self, gui: &mut Gui, on_selected: F) -> WidgetId<SegmentedControl<SingleSelection>>
    where
        F: Fn(EventContext<SegmentedControl<SingleSelection>>, usize) + 'static,
    {
        let on_selected = EventFn::new(on_selected);
        let mut group = None;
        self.finish(gui, false, |gui, _, builder, control| {
            let group = group.get_or_insert_with(|| {
                let on_selected = on_selected.clone();
                ExclusiveGroup::new(move |mut context, index| {
                    context.executor().queue_from(control, &on_selected, index);
                })
            });
            builder.build_in_group(gui, group)
        })
    }
}
impl SegmentedControlBuilder<MultipleSelection> {
    /// Selects the segments at `indices` at first. The default is none.
    pub fn selected(mut self, indices: impl IntoIterator<Item = usize>) -> Self {
        self.selected = indices.into_iter().collect();
        self
    }
    /// Creates the segmented control, which calls `on_toggled` with the index and new state of each segment the user
    /// selects or deselects.
    ///
    /// # Panics
    ///
    /// Panics if it has no segments, or if a selected index is out of range.
    pub fn build<F>(self, gui: &mut Gui, on_toggled: F) -> WidgetId<SegmentedControl<MultipleSelection>>
    where
        F: Fn(EventContext<SegmentedControl<MultipleSelection>>, usize, bool) + 'static,
    {
        let on_toggled = EventFn::new(move |context, (index, selected)| on_toggled(context, index, selected));
        self.finish(gui, true, |gui, index, builder, control| {
            let on_toggled = on_toggled.clone();
            builder.build_toggle(gui, move |mut context, selected| {
                context.executor().queue_from(control, &on_toggled, (index, selected));
            })
        })
    }
}
impl<M> Builder for SegmentedControlBuilder<M> {
    fn node_builder(&mut self) -> &mut NodeBuilder {
        &mut self.node
    }
}

/// The sides where the segment at `index` of `count` is joined to its neighbors, in a column if `vertical`.
fn segment_joined(index: usize, count: usize, vertical: bool) -> Sides {
    let (before, after) = (index > 0, index + 1 < count);
    if vertical {
        Sides {
            top: before,
            bottom: after,
            ..Sides::NONE
        }
    } else {
        Sides {
            left: before,
            right: after,
            ..Sides::NONE
        }
    }
}
