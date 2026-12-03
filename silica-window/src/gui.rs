use std::{path::PathBuf, rc::Rc, sync::Arc};

use silica_asset::DirectorySource;
use silica_gui::{
    CursorIcon, EventExecutor, Gui, NodeId, PhysicalPoint, PhysicalRect, render::GuiResources, theme::StandardTheme,
};
use silica_wgpu::{Context, SurfaceSize, wgpu};
use winit::{
    dpi::{PhysicalPosition, PhysicalSize},
    window::{Window, WindowAttributes},
};

use crate::{App, AppRequest, InputEvent, SystemClipboard, winit_cursor};

/// An [`App`] whose window shows only a GUI, with app state of type `A` that event handlers reach with
/// [`EventContext::app`](silica_gui::EventContext::app). Run it with [`run_gui_app`].
///
/// Its [`Param`](App::Param) is the theme directory, the app state, and a function that builds the GUI and returns the
/// root node.
pub struct GuiApp<A> {
    window: Arc<Window>,
    gui: Gui,
    resources: GuiResources,
    state: A,
    cursor: CursorIcon,
    /// The text input area last given to the platform's input method, while it is enabled.
    ime_area: Option<PhysicalRect>,
}

impl<A: 'static> GuiApp<A> {
    /// Enables the platform's input method while a text field has the focus, and tells it where the caret is.
    fn update_ime(&mut self) {
        let area = self.gui.text_input_area();
        if area == self.ime_area {
            return;
        }
        match area {
            Some(area) => {
                if self.ime_area.is_none() {
                    self.window.set_ime_allowed(true);
                }
                self.window.set_ime_cursor_area(
                    PhysicalPosition::new(area.min_x(), area.min_y()),
                    PhysicalSize::new(area.width().max(1) as u32, area.height().max(1) as u32),
                );
            }
            None => self.window.set_ime_allowed(false),
        }
        self.ime_area = area;
    }
    /// Runs the events raised by input or an accessibility action, applies the cursor, and says what the host should
    /// do.
    fn after_events(&mut self, executor: EventExecutor) -> AppRequest {
        executor.execute(&mut self.gui, &mut self.state);
        if self.gui.cursor() != self.cursor {
            self.cursor = self.gui.cursor();
            self.window.set_cursor(winit_cursor(self.cursor));
        }
        self.update_ime();
        if self.gui.exit_requested() {
            AppRequest::Exit
        } else if self.gui.needs_redraw() {
            AppRequest::Redraw
        } else {
            AppRequest::None
        }
    }
}
impl<A: 'static> App for GuiApp<A> {
    type Param = (PathBuf, A, Box<dyn FnOnce(&mut Gui) -> NodeId>);
    fn start(window: Arc<Window>, context: &Context, (theme, state, build_gui): Self::Param) -> Self {
        let resources = GuiResources::new(context);
        let theme = StandardTheme::load(&mut DirectorySource::new(theme)).unwrap_or_else(|e| panic!("{e}"));
        let mut gui = Gui::new(Rc::new(theme));
        gui.set_scale_factor(window.scale_factor() as f32);
        gui.set_clipboard(Box::new(SystemClipboard::new()));
        let root = build_gui(&mut gui);
        gui.set_root(root);
        GuiApp {
            window,
            gui,
            resources,
            state,
            cursor: CursorIcon::Default,
            ime_area: None,
        }
    }
    fn resize_window(&mut self, context: &Context, size: SurfaceSize) {
        self.gui
            .set_area(PhysicalRect::new(PhysicalPoint::origin(), size.to_i32().cast_unit()));
        self.resources.surface_resize(context, size);
    }
    fn accessibility_tree(&mut self) -> silica_gui::accessibility::accesskit::TreeUpdate {
        self.gui.accessibility_tree()
    }
    fn accessibility_action(&mut self, request: silica_gui::accessibility::accesskit::ActionRequest) -> AppRequest {
        let executor = self.gui.handle_accessibility_action(&request);
        self.after_events(executor)
    }
    fn scale_factor_changed(&mut self, scale: f64) {
        self.gui.set_scale_factor(scale as f32);
    }
    fn input(&mut self, event: InputEvent) -> AppRequest {
        let (executor, _) = self.gui.handle_input(event);
        self.after_events(executor)
    }
    fn render(
        &mut self,
        context: &Context,
        view: &wgpu::TextureView,
        encoder: &mut wgpu::CommandEncoder,
    ) -> AppRequest {
        let background_color = self.gui.background_color();
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: background_color.r as f64,
                        g: background_color.g as f64,
                        b: background_color.b as f64,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        self.gui.render(context, &mut pass, &mut self.resources);
        drop(pass);
        // Layout may have moved the caret.
        self.update_ime();
        AppRequest::None
    }
}

/// Opens a window that shows a GUI, and runs until the window is closed or a handler calls
/// [`Gui::request_exit`].
///
/// The theme is loaded from the directory `theme`, relative to the current directory. `state` is the app state, which
/// event handlers reach with [`EventContext::app`](silica_gui::EventContext::app); pass `()` if the app has none. `f`
/// builds the tree and returns the root node.
///
/// # Panics
///
/// Panics if the theme can't be loaded, or if [`run_app`](crate::run_app) panics.
pub fn run_gui_app<A, F>(window_attributes: WindowAttributes, theme: &str, state: A, f: F)
where
    A: 'static,
    F: FnOnce(&mut Gui) -> NodeId + 'static,
{
    crate::run_app::<GuiApp<A>>(window_attributes, (theme.into(), state, Box::new(f)));
}
