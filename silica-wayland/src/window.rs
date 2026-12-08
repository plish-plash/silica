//! A surface with a GUI: a window, a layer surface or a lock surface, with the surfaces of its popups.

use silica_app::WindowId;
use silica_gui::{Gui, NodeId, PhysicalPoint, PhysicalRect, PhysicalSize, TextInput, render::GuiResources};
use silica_wgpu::{Presented, SurfaceTarget, TargetSize};
use smithay_client_toolkit::{
    session_lock::SessionLockSurface,
    shell::{
        WaylandSurface,
        wlr_layer::LayerSurface,
        xdg::{popup::Popup, window::Window},
    },
    shm::slot::Buffer,
};
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_protocols::xdg::{
    dialog::v1::client::xdg_dialog_v1::XdgDialogV1,
    foreign::zv2::client::{zxdg_exported_v2::ZxdgExportedV2, zxdg_imported_v2::ZxdgImportedV2},
};

use crate::{LayerOptions, gpu::GpuContext, protocols::SurfaceScale};

/// What kind of surface a window is.
pub(crate) enum Role {
    /// An ordinary window (`xdg_toplevel`).
    Toplevel(Window),
    /// A layer surface (`wlr-layer-shell`): a panel, an overlay.
    Layer(LayerSurface),
    /// A lock surface (`ext-session-lock`).
    Lock(SessionLockSurface),
}

impl Role {
    pub fn wl_surface(&self) -> &WlSurface {
        match self {
            Role::Toplevel(window) => window.wl_surface(),
            Role::Layer(layer) => layer.wl_surface(),
            Role::Lock(lock) => lock.wl_surface(),
        }
    }
}

/// How a surface's buffer is scaled: by its viewport, at a fractional scale, or by an integer buffer scale.
fn apply_scale(wl_surface: &WlSurface, scale: &SurfaceScale, factor: f64, logical: (u32, u32)) -> TargetSize {
    match &scale.viewport {
        Some(viewport) => {
            viewport.set_destination(logical.0.max(1) as i32, logical.1.max(1) as i32);
            TargetSize::new(
                (logical.0 as f64 * factor).round().max(1.0) as u32,
                (logical.1 as f64 * factor).round().max(1.0) as u32,
            )
        }
        None => {
            let factor = factor.round().max(1.0) as u32;
            wl_surface.set_buffer_scale(factor as i32);
            TargetSize::new((logical.0 * factor).max(1), (logical.1 * factor).max(1))
        }
    }
}

/// A popup on a surface of its own (`xdg_popup`). The fields are in drop order: the wgpu surface goes before the
/// Wayland one.
pub(crate) struct PopupSurface {
    /// The popup's node in the window's GUI.
    pub node: NodeId,
    /// Created when the popup is first configured.
    target: Option<SurfaceTarget>,
    scale: SurfaceScale,
    pub popup: Popup,
    /// Whether the popup is placed, and so drawn.
    placed: bool,
}

impl PopupSurface {
    pub fn new(node: NodeId, popup: Popup, scale: SurfaceScale) -> Self {
        PopupSurface {
            node,
            target: None,
            scale,
            popup,
            placed: false,
        }
    }
    /// Applies the compositor's placement, `position` and `size` in logical pixels in the parent surface's coordinates,
    /// at the window's scale `factor`. Returns the popup's rectangle in physical pixels, for [`Gui::place_popup`].
    pub fn configure(
        &mut self,
        gpu: &mut GpuContext,
        factor: f64,
        position: (i32, i32),
        size: (i32, i32),
    ) -> PhysicalRect {
        let logical = (size.0.max(1) as u32, size.1.max(1) as u32);
        let physical = apply_scale(self.popup.wl_surface(), &self.scale, factor, logical);
        match &mut self.target {
            Some(target) => target.resize(gpu.device(), physical),
            None => self.target = Some(gpu.create_target(self.popup.wl_surface(), physical)),
        }
        self.placed = true;
        let origin = PhysicalPoint::new(
            (position.0 as f64 * factor).round() as i32,
            (position.1 as f64 * factor).round() as i32,
        );
        PhysicalRect::new(origin, physical.to_i32().cast_unit())
    }
}

/// A surface with a GUI. The fields are in drop order: popups before their window, and wgpu surfaces before Wayland
/// ones.
pub(crate) struct AppWindow {
    pub id: WindowId,
    /// The popups on surfaces of their own, in the order they opened, so that a popup opened from inside another comes
    /// after it.
    pub popups: Vec<PopupSurface>,
    target: SurfaceTarget,
    accessibility: accesskit_unix::Adapter,
    resources: GuiResources,
    pub gui: Gui,
    /// The window this one belongs to, and whether it blocks it.
    pub parent: Option<WindowId>,
    pub modal: bool,
    /// The size in logical pixels: from the last configure, or what the window asks for until then.
    pub logical_size: (u32, u32),
    /// The size an ordinary window takes when the compositor leaves it to the window.
    pub default_size: (u32, u32),
    /// Along which axes the window is sized to fit its GUI: a layer surface's axes of size 0 that aren't stretched,
    /// and both axes of an ordinary window opened without a size.
    pub fit_content: (bool, bool),
    /// How a layer surface is placed.
    pub layer_options: Option<LayerOptions>,
    /// Whether the user can resize an ordinary window.
    pub resizable: bool,
    /// Whether the compositor chose the size of an ordinary window in its last configure.
    pub sized_by_compositor: bool,
    /// The scale factor: physical pixels per logical pixel.
    pub scale: f64,
    pub configured: bool,
    /// Waiting for a frame callback before drawing again.
    pub frame_pending: bool,
    /// Whether the surface takes keyboard input (windows, lock surfaces, and layer surfaces that ask for it).
    pub wants_keyboard: bool,
    /// The text input last given to the input method, while it is enabled.
    pub ime: Option<TextInput>,
    pub exported: Option<ZxdgExportedV2>,
    pub imported: Option<ZxdgImportedV2>,
    pub dialog: Option<XdgDialogV1>,
    /// The buffers of the window's icon, which must outlive it.
    pub icon_buffers: Vec<Buffer>,
    scale_objects: SurfaceScale,
    pub role: Role,
}

impl AppWindow {
    /// A window with `gui` on the surface of `role`, at `logical_size` until it is configured.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: WindowId,
        role: Role,
        gui: Gui,
        gpu: &mut GpuContext,
        scale_objects: SurfaceScale,
        accessibility: accesskit_unix::Adapter,
        logical_size: (u32, u32),
        scale: f64,
    ) -> Self {
        let target = gpu.create_target(role.wl_surface(), TargetSize::new(1, 1));
        let resources = GuiResources::new(gpu.gpu(), target.format());
        AppWindow {
            id,
            popups: Vec::new(),
            target,
            accessibility,
            resources,
            gui,
            parent: None,
            modal: false,
            logical_size,
            default_size: logical_size,
            fit_content: (false, false),
            layer_options: None,
            resizable: true,
            sized_by_compositor: false,
            scale,
            configured: false,
            frame_pending: false,
            wants_keyboard: true,
            ime: None,
            exported: None,
            imported: None,
            dialog: None,
            icon_buffers: Vec::new(),
            scale_objects,
            role,
        }
    }
    pub fn wl_surface(&self) -> &WlSurface {
        self.role.wl_surface()
    }
    /// Whether `wl_surface` is this window's surface or one of its popups'. If it is a popup's, its node.
    pub fn owns(&self, wl_surface: &WlSurface) -> Option<Option<NodeId>> {
        if self.wl_surface() == wl_surface {
            return Some(None);
        }
        self.popups
            .iter()
            .find(|popup| popup.popup.wl_surface() == wl_surface)
            .map(|popup| Some(popup.node))
    }
    /// Whether the scale is fractional, through a viewport.
    pub fn has_viewport(&self) -> bool {
        self.scale_objects.viewport.is_some()
    }
    /// Applies a new logical size or scale: configures the surface and tells the GUI its area.
    pub fn reconfigure(&mut self, gpu: &GpuContext) {
        let size = apply_scale(
            self.role.wl_surface(),
            &self.scale_objects,
            self.scale,
            self.logical_size,
        );
        self.target.resize(gpu.device(), size);
        self.gui.set_scale_factor(self.scale as f32);
        self.gui
            .set_area(PhysicalRect::new(PhysicalPoint::origin(), size.to_i32().cast_unit()));
        self.resources.resize(size);
        self.gui.request_redraw();
    }
    /// Applies a new scale factor. An ordinary window that fits its GUI is measured again, since text doesn't scale
    /// exactly, and takes the new size if the compositor leaves its size to it.
    pub fn set_scale(&mut self, scale: f64, gpu: &GpuContext) {
        self.scale = scale;
        self.gui.set_scale_factor(scale as f32);
        if let Role::Toplevel(toplevel) = &self.role
            && self.fit_content == (true, true)
        {
            let toplevel = toplevel.clone();
            let size = self.fitted_size();
            self.default_size = size;
            if !self.resizable {
                toplevel.set_min_size(Some(size));
                toplevel.set_max_size(Some(size));
            }
            if !self.sized_by_compositor {
                self.logical_size = size;
            }
        }
        if self.configured {
            self.reconfigure(gpu);
        }
    }
    /// The size the GUI fits in along the axes it is fitted to, in logical pixels, given the window's size along the
    /// others.
    pub fn fitted_size(&mut self) -> (u32, u32) {
        let scale = self.scale;
        let limit = |fit: bool, logical: u32| {
            if fit || logical == 0 {
                silica_gui::Limit::Unbounded
            } else {
                silica_gui::Limit::Max((logical as f64 * scale).round() as i32)
            }
        };
        let measured: PhysicalSize = self.gui.measure_root(silica_gui::PhysicalSizeLimit::new(
            limit(self.fit_content.0, self.logical_size.0),
            limit(self.fit_content.1, self.logical_size.1),
        ));
        let logical = |physical: i32| (physical as f64 / scale).ceil().max(1.0) as u32;
        (
            if self.fit_content.0 {
                logical(measured.width)
            } else {
                self.logical_size.0
            },
            if self.fit_content.1 {
                logical(measured.height)
            } else {
                self.logical_size.1
            },
        )
    }
    /// Draws a frame on the window's surface and each placed popup's, and gives assistive technology the new tree.
    /// Returns whether the window's frame was presented; if not, it should be drawn again soon.
    pub fn draw(&mut self, gpu: &mut GpuContext) -> bool {
        self.gui.prepare(gpu.gpu(), &mut self.resources);
        let (gui, resources) = (&self.gui, &self.resources);
        let background = gui.background_color();
        let presented = self
            .target
            .present(gpu.gpu(), background, |pass| gui.render(resources, pass), || {});
        if presented == Presented::Lost {
            gpu.replace_surface(&mut self.target, self.role.wl_surface());
        }
        for popup in &mut self.popups {
            let (Some(target), true) = (&mut popup.target, popup.placed) else {
                continue;
            };
            let node = popup.node;
            let result = target.present(
                gpu.gpu(),
                background,
                |pass| gui.render_popup(node, resources, pass),
                || {},
            );
            if result == Presented::Lost {
                gpu.replace_surface(target, popup.popup.wl_surface());
            }
        }
        self.accessibility.update_if_active(|| gui.accessibility_tree());
        if presented != Presented::Yes {
            self.gui.request_redraw();
        }
        presented == Presented::Yes
    }
    /// Gives assistive technology the whole tree, if it asks for one.
    pub fn update_accessibility(&mut self) {
        let gui = &self.gui;
        self.accessibility.update_if_active(|| gui.accessibility_tree());
    }
    /// Tells assistive technology whether the window has the keyboard focus.
    pub fn set_focused(&mut self, focused: bool) {
        self.accessibility.update_window_focus_state(focused);
    }
}

impl Drop for AppWindow {
    fn drop(&mut self) {
        // A popup must be destroyed before the popup it was opened from, and all before the window.
        while self.popups.pop().is_some() {}
        if let Some(exported) = self.exported.take() {
            exported.destroy();
        }
        if let Some(imported) = self.imported.take() {
            imported.destroy();
        }
        if let Some(dialog) = self.dialog.take() {
            dialog.destroy();
        }
    }
}
