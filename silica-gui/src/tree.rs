//! Building and changing the tree: nodes, widgets, children, popups and styles.

use std::marker::PhantomData;

use silica_layout::measure;

use crate::*;

impl Gui {
    /// Whether `id` is shown: it exists and is the root, a popup, or a descendant of one. (It may still be hidden by
    /// its style or for lack of space.)
    pub(crate) fn is_shown(&self, id: NodeId) -> bool {
        let mut node = id;
        loop {
            if !self.nodes.contains_key(node) {
                return false;
            }
            if node == self.root || self.popups.iter().any(|popup| popup.node == node) {
                return true;
            }
            match self.parents.get(node) {
                Some(parent) => node = *parent,
                None => return false,
            }
        }
    }
    /// Drops the references `Gui` keeps to nodes that were deleted or are no longer shown: popups, the pointer
    /// capture and the focus.
    pub(crate) fn forget_hidden_nodes(&mut self) {
        let (kept, deleted) = std::mem::take(&mut self.popups)
            .into_iter()
            .partition(|popup| self.nodes.contains_key(popup.node));
        self.popups = kept;
        for popup in deleted {
            self.give_back_focus(&popup);
        }
        if self.captured.is_some_and(|node| !self.is_shown(node)) {
            self.captured = None;
        }
        if self.focused.is_some_and(|node| !self.is_shown(node)) {
            self.set_focus_state(None, self.focus_visible);
        }
    }
    /// After `popup` stops being shown, gives the focus back to the widget that had it before, if the focus was in the
    /// popup (or nowhere).
    pub(crate) fn give_back_focus(&mut self, popup: &Popup) {
        let focus_in_popup = self
            .focused
            .is_none_or(|id| !self.nodes.contains_key(id) || self.is_inside(id, popup.node));
        if focus_in_popup {
            let prev = popup
                .prev_focus
                .filter(|id| self.is_shown(*id) && self.is_focusable(*id));
            self.set_focus_state(prev, self.focus_visible);
        }
    }

    /// The widget of `id`, or `None` if the node has been deleted.
    pub fn get_widget<W: Widget>(&self, id: WidgetId<W>) -> Option<&W> {
        self.nodes
            .get(id.into())
            .and_then(|node| node.widget.as_ref())
            .map(|widget| widget.as_any().downcast_ref().expect("WidgetId has incorrect type"))
    }
    /// The widget of `id` mutably, or `None` if the node has been deleted.
    ///
    /// This requests a redraw, since the widget may be changed. If the change can affect the widget's measured size,
    /// also call [`request_layout`](Self::request_layout).
    pub fn get_widget_mut<W: Widget>(&mut self, id: WidgetId<W>) -> Option<&mut W> {
        let widget = self
            .nodes
            .get_mut(id.into())
            .and_then(|node| node.widget.as_mut())
            .map(|widget| widget.as_any_mut().downcast_mut().expect("WidgetId has incorrect type"));
        if widget.is_some() {
            self.needs_redraw = true;
        }
        widget
    }
    /// Creates a detached node holding `widget`. Builders use this, and then add the node's surface, metric style and
    /// name.
    #[must_use]
    pub(crate) fn create_widget<W: Widget>(&mut self, style: Style, widget: W) -> WidgetId<W> {
        WidgetId(self.nodes.insert(Node::new(style, Some(Box::new(widget)))), PhantomData)
    }
    /// A builder for a container node, or for the node of a custom widget, with the default style and no children.
    /// See [`NodeBuilder`].
    pub fn node_builder() -> NodeBuilder {
        NodeBuilder::new()
    }
    /// Creates a detached container node. Builders use this.
    #[must_use]
    pub(crate) fn create_node(&mut self, style: Style) -> NodeId {
        self.nodes.insert(Node::new(style, None))
    }
    /// Gives a new node its children. Builders use this.
    ///
    /// # Panics
    ///
    /// Panics if `node` already has children, or a child already has a parent.
    pub(crate) fn set_node_children(&mut self, node: impl Into<NodeId>, children: Vec<NodeId>) {
        if !children.is_empty() {
            let node = node.into();
            assert!(
                !self.children.contains_key(node),
                "{node:?} already has children; set_node_children is only for new nodes"
            );
            for child in children.iter() {
                if let Some(parent) = self.parents.get(*child) {
                    panic!("{child:?} already has a parent ({parent:?}); a builder's children must be detached");
                }
                self.parents.insert(*child, node);
            }
            self.children.insert(node, children);
            self.needs_layout = true;
        }
    }
    /// Destroys `node` and its whole subtree, detaching it from its parent first. A deleted popup stops being shown,
    /// and a deleted node loses the pointer capture.
    ///
    /// Ids for the deleted nodes become stale: accessors return `None` for them and `WidgetId` methods do nothing.
    pub fn delete(&mut self, node: impl Into<NodeId>) {
        let node = node.into();
        if let Some(parent) = self.parents.remove(node) {
            self.remove_child(parent, node);
        }
        self.delete_children(node);
        self.nodes.remove(node);
        self.surfaces.remove(node);
        self.metric_styles.remove(node);
        self.names.remove(node);
        self.disabled.remove(node);
        self.labelled_by.remove(node);
        self.forget_hidden_nodes();
    }
    /// Destroys every child of `parent`, and their subtrees.
    pub fn delete_children(&mut self, parent: impl Into<NodeId>) {
        if let Some(children) = self.children.remove(parent.into()) {
            for child in children {
                self.delete_children(child);
                self.parents.remove(child);
                self.nodes.remove(child);
                self.surfaces.remove(child);
                self.metric_styles.remove(child);
                self.names.remove(child);
                self.disabled.remove(child);
                self.labelled_by.remove(child);
            }
            self.needs_layout = true;
            self.forget_hidden_nodes();
        }
    }

    /// Appends `child` to `parent`'s children. If `child` already has a parent, it is moved.
    ///
    /// Does nothing if either node has been deleted.
    ///
    /// # Panics
    ///
    /// Panics if `child` is `parent` or one of its ancestors, since that would make a cycle.
    pub fn add_child(&mut self, parent: impl Into<NodeId>, child: impl Into<NodeId>) {
        self.attach(parent.into(), None, child.into());
    }
    /// Inserts `child` among `parent`'s children at `index`. If `child` already has a parent, it is moved; `index`
    /// counts the children without it.
    ///
    /// Does nothing if either node has been deleted.
    ///
    /// # Panics
    ///
    /// Panics if `index` is greater than the number of children, or if `child` is `parent` or one of its ancestors,
    /// since that would make a cycle.
    pub fn insert_child(&mut self, parent: impl Into<NodeId>, index: usize, child: impl Into<NodeId>) {
        self.attach(parent.into(), Some(index), child.into());
    }
    /// Attaches `child` to `parent` at `index`, or last for `None`. See [`insert_child`](Self::insert_child).
    fn attach(&mut self, parent: NodeId, index: Option<usize>, child: NodeId) {
        if !self.nodes.contains_key(parent) || !self.nodes.contains_key(child) {
            return;
        }
        let count = self.children(parent).iter().filter(|c| **c != child).count();
        let index = index.unwrap_or(count);
        assert!(
            index <= count,
            "child index {index} is out of range for {parent:?}, which has {count} other children"
        );
        let mut ancestor = Some(parent);
        while let Some(node) = ancestor {
            assert!(
                node != child,
                "can't add {child:?} as a child of {parent:?}: it is that node or one of its ancestors"
            );
            ancestor = self.parents.get(node).copied();
        }
        if let Some(prev_parent) = self.parents.remove(child)
            && let Some(siblings) = self.children.get_mut(prev_parent)
        {
            siblings.retain(|c| *c != child);
        }
        self.parents.insert(child, parent);
        let siblings = self.children.entry(parent).unwrap().or_default();
        siblings.insert(index, child);
        self.needs_layout = true;
        self.forget_hidden_nodes();
    }
    /// Detaches `child` from `parent`. The child stays allocated and can be attached again. If the child or one of its
    /// descendants had captured the pointer, the capture is released.
    pub fn remove_child(&mut self, parent: impl Into<NodeId>, child: impl Into<NodeId>) {
        if let Some(children) = self.children.get_mut(parent.into()) {
            let child = child.into();
            children.retain(|c| *c != child);
            self.parents.remove(child);
            self.needs_layout = true;
            self.forget_hidden_nodes();
        }
    }
    /// The children of `parent`, in order. Empty if it has none or has been deleted.
    pub fn children(&self, parent: impl Into<NodeId>) -> &[NodeId] {
        self.children.get(parent.into()).map_or(&[], Vec::as_slice)
    }
    /// The parent of `child`, or `None` if it is detached or is the root.
    pub fn get_parent(&self, child: impl Into<NodeId>) -> Option<NodeId> {
        self.parents.get(child.into()).copied()
    }

    /// Shows `popup` above the rest of the GUI, at its measured size, with its top-left corner at `point` or as close
    /// to it as fits inside the area set by [`set_area`](Self::set_area).
    ///
    /// Popups are drawn after the root, in the order they were added, and receive input before it, the most recent
    /// first. They are laid out again whenever the tree is, so they stay inside the area when it changes.
    ///
    /// A `modal` popup, such as a menu, receives every event first while it is shown, and everything below it sees the
    /// events blocked, so nothing below reacts. The popup decides when to close, for example when the user clicks
    /// outside it or presses Escape. The focus moves to the first focusable widget in it, and stays inside it, and when
    /// the popup is removed, the widget that had the focus before gets it back.
    ///
    /// Does nothing if the node has been deleted.
    pub fn add_popup(&mut self, popup: impl Into<NodeId>, point: PhysicalPoint, modal: bool) {
        let node = popup.into();
        if !self.nodes.contains_key(node) {
            return;
        }
        self.popups.push(Popup {
            node,
            point,
            modal,
            prev_focus: self.focused,
        });
        self.layout_popup(self.popups.len() - 1);
        if modal && let Some(first) = self.focus_order().first() {
            self.set_focus_state(Some(*first), self.focus_visible);
        }
        self.needs_redraw = true;
    }
    pub(crate) fn layout_popup(&mut self, index: usize) {
        let Popup { node, point, .. } = self.popups[index];
        let bounds = self.layout_area;
        let mut context = MeasureContext::new(self.scale, self.theme.clone());
        let units = self.units();
        let size = measure(
            &mut self.nodes,
            &self.children,
            node,
            bounds.size.into(),
            units,
            &mut context,
        )
        .min(bounds.size);
        let origin = PhysicalPoint::new(
            point.x.min(bounds.max_x() - size.width).max(bounds.min_x()),
            point.y.min(bounds.max_y() - size.height).max(bounds.min_y()),
        );
        silica_layout::layout(&mut self.nodes, &self.children, node, PhysicalRect::new(origin, size));
    }
    /// Stops showing `popup`. The node is not deleted.
    pub fn remove_popup(&mut self, popup: impl Into<NodeId>) {
        let popup = popup.into();
        if let Some(index) = self.popups.iter().position(|p| p.node == popup) {
            let removed = self.popups.remove(index);
            self.give_back_focus(&removed);
            self.needs_redraw = true;
            self.forget_hidden_nodes();
        }
    }

    /// The style of `node`, or `None` if it has been deleted.
    pub fn get_style(&self, node: impl Into<NodeId>) -> Option<&Style> {
        self.nodes.get(node.into()).map(|node| &node.style)
    }
    /// The surface `node` is drawn with, or `None` if it has none or has been deleted.
    pub fn surface(&self, node: impl Into<NodeId>) -> Option<SurfaceRole> {
        self.surfaces.get(node.into()).copied()
    }
    /// Sets the surface `node` is drawn with: the theme draws it behind the node's content, over its border and
    /// padding, and its border becomes the node's border in layout. `None` removes it, leaving no border and drawing
    /// nothing. Requests layout. Does nothing if the node has been deleted.
    ///
    /// A container with a surface and no widget blocks pointer input to whatever is behind it.
    pub fn set_surface(&mut self, node: impl Into<NodeId>, surface: Option<SurfaceRole>) {
        let node = node.into();
        let Some(entry) = self.nodes.get_mut(node) else {
            return;
        };
        entry.border = surface.map_or(LogicalSideOffsets::zero(), |role| {
            let [top, right, bottom, left] = self.theme.surface_border(role).unwrap_or_else(|| {
                log::warn!("the theme has no surface for {role:?}");
                [0; 4]
            });
            LogicalSideOffsets::new(top, right, bottom, left)
        });
        match surface {
            Some(role) => self.surfaces.insert(node, role),
            None => self.surfaces.remove(node),
        };
        self.needs_layout = true;
    }
    /// Replaces the style of `node`, and requests layout. Does nothing if the node has been deleted.
    pub fn set_style(&mut self, node: impl Into<NodeId>, style: Style) {
        self.modify_style(node, |s| *s = style);
    }
    /// Changes the style of `node` in place, and requests layout. Does nothing if the node has been deleted.
    pub fn modify_style<F>(&mut self, node: impl Into<NodeId>, f: F)
    where
        F: FnOnce(&mut Style),
    {
        if let Some(node) = self.nodes.get_mut(node.into()) {
            f(&mut node.style);
            self.needs_layout = true;
        }
    }
    /// The area computed for `node` by the last layout, or `None` if it has been deleted.
    pub fn get_area(&self, node: impl Into<NodeId>) -> Option<&Area> {
        self.nodes.get(node.into()).map(|node| &node.area)
    }
}
