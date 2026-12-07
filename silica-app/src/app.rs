//! The app that [`run`](crate::run) runs: a window that shows a GUI, and the event loop that drives it.

use std::sync::Arc;

use silica_gui::{
    CursorIcon, EventExecutor, Gui, InputPurpose, NodeId, PhysicalPoint, PhysicalRect, TextInput, Themes, Variant,
    render::GuiResources,
};
use silica_wgpu::{TargetSize, wgpu};
use winit::{
    application::ApplicationHandler,
    dpi::{PhysicalPosition, PhysicalSize},
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoopProxy},
    keyboard::ModifiersState,
    window::{ImePurpose, Window, WindowAttributes, WindowId},
};

use crate::{SystemClipboard, input_events, surface::Surface, winit_cursor};

/// The variant of a winit theme.
fn variant(theme: winit::window::Theme) -> Variant {
    match theme {
        winit::window::Theme::Light => Variant::Light,
        winit::window::Theme::Dark => Variant::Dark,
    }
}

/// The system's light or dark preference for `window`, or light if the platform doesn't say.
fn system_variant(window: &Window) -> Variant {
    window.theme().map_or(Variant::Light, variant)
}

/// What to do after handling an event. Later variants take precedence when combining requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Request {
    None,
    Redraw,
    Exit,
}

/// What [`run`](crate::run) needs to start the app once the event loop has started.
pub(crate) struct Start<A> {
    pub themes: Themes,
    pub state: A,
    pub build: Box<dyn FnOnce(&mut Gui) -> NodeId>,
}

/// A window that shows a GUI, with app state of type `A` that event handlers reach with
/// [`EventContext::app`](silica_gui::EventContext::app).
///
/// The fields are in drop order: the program may crash on exit if the window is dropped before its surface.
struct App<A> {
    gui: Gui,
    /// The theme or themes the app is drawn with. With a pair, the GUI follows the system's light or dark preference.
    themes: Themes,
    resources: GuiResources,
    state: A,
    surface: Surface,
    accessibility: accesskit_winit::Adapter,
    window: Arc<Window>,
    cursor: CursorIcon,
    /// The text input last given to the platform's input method, while it is enabled.
    ime: Option<TextInput>,
}

impl<A: 'static> App<A> {
    /// Creates the window, connects it to AccessKit and the GPU, and builds the GUI.
    fn new(
        event_loop: &ActiveEventLoop,
        window_attributes: &WindowAttributes,
        proxy: EventLoopProxy<accesskit_winit::Event>,
        start: Start<A>,
    ) -> Self {
        // AccessKit must be connected to the window before it is first shown.
        let attributes = window_attributes.clone().with_visible(false);
        let window = Arc::new(event_loop.create_window(attributes).unwrap());
        let accessibility = accesskit_winit::Adapter::with_event_loop_proxy(event_loop, &window, proxy);
        window.set_visible(window_attributes.visible);
        let size = window.inner_size();
        let size = TargetSize::new(size.width, size.height);
        let surface = Surface::init(Box::new(event_loop.owned_display_handle()), window.clone(), size);

        let resources = GuiResources::new(surface.gpu(), surface.surface_format());
        let mut gui = Gui::new(start.themes.get(system_variant(&window)).clone());
        gui.set_roles(start.themes.roles())
            .expect("`Themes::with_roles` checked that every theme has the roles");
        gui.set_scale_factor(window.scale_factor() as f32);
        gui.set_clipboard(Box::new(SystemClipboard::new()));
        let root = (start.build)(&mut gui);
        gui.set_root(root);
        let mut app = App {
            gui,
            themes: start.themes,
            resources,
            state: start.state,
            surface,
            accessibility,
            window,
            cursor: CursorIcon::Default,
            ime: None,
        };
        // Some platforms never send an initial `Resized` (X11 without a window manager, for example), so the initial
        // size is applied here.
        app.resize(size);
        app.window.request_redraw();
        app
    }
    fn resize(&mut self, size: TargetSize) {
        self.surface.resize(size);
        self.gui
            .set_area(PhysicalRect::new(PhysicalPoint::origin(), size.to_i32().cast_unit()));
        self.resources.resize(self.surface.gpu(), size);
    }
    /// Runs the events raised by input or an accessibility action, applies the cursor and the input method, and says
    /// what to do next.
    fn after_events(&mut self, executor: EventExecutor) -> Request {
        executor.execute(&mut self.gui, &mut self.state);
        if self.gui.cursor() != self.cursor {
            self.cursor = self.gui.cursor();
            self.window.set_cursor(winit_cursor(self.cursor));
        }
        self.update_ime();
        if self.gui.exit_requested() {
            Request::Exit
        } else if self.gui.needs_redraw() {
            Request::Redraw
        } else {
            Request::None
        }
    }
    /// Enables the platform's input method while a text field has the focus, and tells it where the caret is and
    /// whether a password is typed.
    fn update_ime(&mut self) {
        let input = self.gui.text_input();
        if input == self.ime {
            return;
        }
        match input {
            Some(TextInput { area, purpose }) => {
                // The purpose first, so that an input method enabled for a password starts in that mode.
                if self.ime.map(|ime| ime.purpose) != Some(purpose) {
                    self.window.set_ime_purpose(match purpose {
                        InputPurpose::Normal => ImePurpose::Normal,
                        InputPurpose::Password => ImePurpose::Password,
                    });
                }
                if self.ime.is_none() {
                    self.window.set_ime_allowed(true);
                }
                self.window.set_ime_cursor_area(
                    PhysicalPosition::new(area.min_x(), area.min_y()),
                    PhysicalSize::new(area.width().max(1) as u32, area.height().max(1) as u32),
                );
            }
            None => self.window.set_ime_allowed(false),
        }
        self.ime = input;
    }
    /// Draws a frame and presents it, then gives assistive technology the new tree.
    fn render(&mut self) -> Request {
        let Some(frame) = self.surface.get_surface_texture(&self.window) else {
            return Request::Redraw;
        };
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.gui.prepare(self.surface.gpu(), &mut self.resources);
        let mut encoder = self
            .surface
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let background_color = self.gui.background_color();
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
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
        self.gui.render(&self.resources, &mut pass);
        drop(pass);
        self.surface.queue().submit([encoder.finish()]);
        self.window.pre_present_notify();
        self.surface.queue().present(frame);
        // Layout may have moved the caret.
        self.update_ime();
        let gui = &self.gui;
        self.accessibility.update_if_active(|| gui.accessibility_tree());
        Request::None
    }
    fn apply(&self, event_loop: &ActiveEventLoop, request: Request) {
        match request {
            Request::None => {}
            Request::Redraw => self.window.request_redraw(),
            Request::Exit => event_loop.exit(),
        }
    }
}

/// The event loop's handler: it starts the app when the event loop starts, and passes it the events.
pub(crate) struct Runner<A> {
    window_attributes: WindowAttributes,
    proxy: EventLoopProxy<accesskit_winit::Event>,
    start: Option<Start<A>>,
    app: Option<App<A>>,
    modifiers: ModifiersState,
}

impl<A> Runner<A> {
    pub fn new(
        window_attributes: WindowAttributes,
        proxy: EventLoopProxy<accesskit_winit::Event>,
        start: Start<A>,
    ) -> Self {
        Runner {
            window_attributes,
            proxy,
            start: Some(start),
            app: None,
            modifiers: ModifiersState::empty(),
        }
    }
}

impl<A: 'static> ApplicationHandler<accesskit_winit::Event> for Runner<A> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(start) = self.start.take() {
            self.app = Some(App::new(event_loop, &self.window_attributes, self.proxy.clone(), start));
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: accesskit_winit::Event) {
        let Some(app) = self.app.as_mut() else {
            return;
        };
        match event.window_event {
            accesskit_winit::WindowEvent::InitialTreeRequested => {
                let gui = &app.gui;
                app.accessibility.update_if_active(|| gui.accessibility_tree());
            }
            accesskit_winit::WindowEvent::ActionRequested(request) => {
                let executor = app.gui.handle_accessibility_action(&request);
                let request = app.after_events(executor);
                app.apply(event_loop, request);
            }
            accesskit_winit::WindowEvent::AccessibilityDeactivated => {}
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(app) = self.app.as_mut() else {
            return;
        };
        app.accessibility.process_event(&app.window, &event);
        let mut request = Request::None;
        match &event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                app.resize(TargetSize::new(size.width, size.height));
                app.window.request_redraw();
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                app.gui.set_scale_factor(*scale_factor as f32);
                app.window.request_redraw();
            }
            WindowEvent::ThemeChanged(theme) => {
                let theme = app.themes.get(variant(*theme)).clone();
                // `Themes::with_roles` checked every theme, so this doesn't fail. If it did, the current theme stays.
                if let Err(error) = app.gui.set_theme(theme) {
                    log::error!("{error}");
                }
                app.window.request_redraw();
            }
            WindowEvent::RedrawRequested => request = app.render(),
            _ => {
                // Kept for the key events that follow, and passed on to the GUI for the pointer events.
                if let WindowEvent::ModifiersChanged(modifiers) = &event {
                    self.modifiers = modifiers.state();
                }
                for input in input_events(&event, self.modifiers) {
                    let (executor, _) = app.gui.handle_input(input);
                    request = request.max(app.after_events(executor));
                }
            }
        }
        app.apply(event_loop, request);
    }
}
