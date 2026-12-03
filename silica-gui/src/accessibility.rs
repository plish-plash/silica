//! Silica describes its widgets to assistive technology, such as screen readers, through
//! [AccessKit](https://accesskit.dev). [`Gui::accessibility_tree`] builds an AccessKit tree from the widget tree, and
//! [`Gui::handle_accessibility_action`] performs the actions assistive technology requests. The host connects them to
//! the platform: `silica-window` does this with `accesskit_winit`.
//!
//! Each node of the widget tree that is shown becomes an AccessKit node with the same id, under a node for the window.
//! Widgets fill in their role, state and actions in [`Widget::accessibility`]. Containers without a widget are
//! generic containers.
//!
//! # Names
//!
//! Every control needs a name that assistive technology can read. Silica makes sure it has one:
//!
//! - Buttons, tabs, check boxes and menu items without a name of their own are named after the text of the labels
//!   inside them.
//! - Where there is no such text, the name is a required parameter: a button can only be built after
//!   [`label`](crate::ButtonBuilder::label) or [`accessible_label`](crate::ButtonBuilder::accessible_label), and check
//!   boxes, sliders and dropdowns take a name when they are created.

pub use accesskit;
use accesskit::{Action, ActionRequest, Node as AccessNode, NodeId as AccessId, Rect as AccessRect, Role, TreeId};
use slotmap::{Key, KeyData};

use crate::{render::ScrollRegion, *};

/// The AccessKit id of the node for the window, which holds the root and the popups. Ids of widget nodes are never
/// zero, since slotmap versions of occupied slots are odd.
const WINDOW: AccessId = AccessId(0);

/// The AccessKit id of a node.
pub fn access_id(id: NodeId) -> AccessId {
    AccessId(id.data().as_ffi())
}
/// The node of an AccessKit id. The node may not exist.
fn node_id(id: AccessId) -> NodeId {
    KeyData::from_ffi(id.0).into()
}

/// Roles whose name, when they have none of their own, is the text inside them.
fn named_by_content(role: Role) -> bool {
    matches!(
        role,
        Role::Button
            | Role::CheckBox
            | Role::RadioButton
            | Role::Tab
            | Role::MenuItem
            | Role::MenuItemCheckBox
            | Role::MenuItemRadio
            | Role::Switch
    )
}

impl Gui {
    /// The whole accessibility tree, for the host to give to AccessKit: after each frame, and when AccessKit asks for
    /// the initial tree.
    ///
    /// Bounds are in physical pixels, in the coordinates of [`set_area`](Self::set_area), with scrolling applied. The
    /// whole tree is built each time; sending only what changed is a later optimization.
    pub fn accessibility_tree(&self) -> accesskit::TreeUpdate {
        let mut nodes = Vec::new();
        let mut window = AccessNode::new(Role::Window);
        window.set_bounds(access_rect(self.layout_area));
        let base = ScrollRegion::default();
        let tops = std::iter::once(self.root).chain(self.popups.iter().map(|popup| popup.node));
        for top in tops {
            if let Some((child, _)) = self.access_node(top, base, &mut nodes) {
                window.push_child(child);
            }
        }
        nodes.push((WINDOW, window));
        let focus = self
            .focused
            .filter(|id| self.is_focusable(*id) && self.is_shown(*id))
            .map_or(WINDOW, access_id);
        let mut tree = accesskit::TreeInfo::new(WINDOW);
        tree.toolkit_name = Some("silica".to_string());
        tree.toolkit_version = Some(env!("CARGO_PKG_VERSION").to_string());
        accesskit::TreeUpdate {
            nodes,
            tree: Some(tree),
            tree_id: TreeId::ROOT,
            focus,
        }
    }
    /// Adds the AccessKit nodes for `id` and its subtree to `nodes`, and returns the id of `id`'s node and the text of
    /// the labels in the subtree. Nodes that aren't visible are left out.
    fn access_node(
        &self,
        id: NodeId,
        region: ScrollRegion,
        nodes: &mut Vec<(AccessId, AccessNode)>,
    ) -> Option<(AccessId, String)> {
        let node = self.nodes.get(id)?;
        if node.area.hidden || node.style.visibility != Visibility::Visible {
            return None;
        }
        let mut access = AccessNode::new(Role::GenericContainer);
        access.set_bounds(access_rect(node.area.content_rect.translate(region.offset)));
        let mut text = Vec::new();
        let child_region = Gui::child_region(node, region);
        for child in self.children.get(id).into_iter().flatten() {
            if let Some((child_id, child_text)) = self.access_node(*child, child_region, nodes) {
                access.push_child(child_id);
                if !child_text.is_empty() {
                    text.push(child_text);
                }
            }
        }
        if let Some(widget) = node.widget.as_ref() {
            if widget.focusable() {
                access.add_action(Action::Focus);
            }
            widget.accessibility(&mut access);
        }
        if access.is_hidden() {
            text.clear();
        } else if access.role() == Role::Label
            && let Some(value) = access.value()
        {
            text.insert(0, value.to_string());
        }
        let text = text.join(" ");
        if access.label().is_none() && named_by_content(access.role()) && !text.is_empty() {
            access.set_label(text.clone());
        }
        let access_id = access_id(id);
        nodes.push((access_id, access));
        Some((access_id, text))
    }

    /// Performs an action that assistive technology requested, and returns the events it raised. Run them with
    /// [`EventExecutor::execute`], as for input.
    ///
    /// [`Focus`](Action::Focus) focuses a focusable widget; other actions go to the widget (see
    /// [`Widget::accessibility_action`]). Requests for nodes that no longer exist are ignored.
    pub fn handle_accessibility_action(&mut self, request: &ActionRequest) -> EventExecutor {
        let id = node_id(request.target_node);
        let mut executor = EventExecutor::new();
        if request.action == Action::Focus {
            self.set_focus(id);
        } else if let Some(node) = self.nodes.get_mut(id)
            && let Some(widget) = node.widget.as_mut()
        {
            executor.current = Some(CurrentWidget::of(id, widget.as_ref()));
            widget.accessibility_action(request, &mut executor, &node.area);
            executor.current = None;
        }
        executor.apply_requests(self);
        executor
    }
}

fn access_rect(rect: PhysicalRect) -> AccessRect {
    AccessRect::new(
        rect.min_x() as f64,
        rect.min_y() as f64,
        rect.max_x() as f64,
        rect.max_y() as f64,
    )
}
