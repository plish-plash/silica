//! What [`run_app`](crate::run_app) runs: the app, its window, and the event loop that drives them.

use std::sync::{Arc, Mutex};

use silica_app::{App, AppContext, Backend, Capabilities, MessageSender, WindowId, WindowOptions};
use silica_gui::{
    CursorIcon, EventExecutor, Gui, InputEvent, InputPurpose, KeyInput, KeyboardEvent as _, NodeId, PhysicalPoint,
    PhysicalRect, TextInput, Themes, Variant, render::GuiResources,
};
use silica_wgpu::TargetSize;
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoopProxy},
    keyboard::ModifiersState,
    window::{ImePurpose, Window, WindowAttributes},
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

/// The winit attributes of a window opened with `options`.
fn window_attributes(options: &WindowOptions) -> WindowAttributes {
    let logical = |size: silica_gui::LogicalSize| LogicalSize::new(size.width.max(1) as u32, size.height.max(1) as u32);
    let mut attributes = Window::default_attributes()
        .with_title(options.title.clone())
        .with_resizable(options.resizable);
    if let Some(size) = options.size {
        attributes = attributes.with_inner_size(logical(size));
    }
    if let Some(size) = options.min_size {
        attributes = attributes.with_min_inner_size(logical(size));
    }
    attributes = attributes.with_maximized(options.maximized);
    #[cfg(any(
        target_os = "linux",
        target_os = "dragonfly",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd"
    ))]
    if let Some(app_id) = &options.app_id {
        use winit::platform::{wayland::WindowAttributesExtWayland, x11::WindowAttributesExtX11};
        attributes = WindowAttributesExtWayland::with_name(attributes, app_id, "");
        attributes = WindowAttributesExtX11::with_name(attributes, app_id, "");
    }
    attributes
}

/// What the event loop's user events carry: AccessKit's events, and the app's messages.
pub(crate) enum UserEvent<M> {
    AccessKit(accesskit_winit::Event),
    App(M),
}

impl<M> From<accesskit_winit::Event> for UserEvent<M> {
    fn from(event: accesskit_winit::Event) -> Self {
        UserEvent::AccessKit(event)
    }
}

/// A window that shows a GUI.
///
/// The fields are in drop order: the program may crash on exit if the window is dropped before its surface.
struct AppWindow {
    id: WindowId,
    gui: Gui,
    resources: GuiResources,
    surface: Surface<Window>,
    accessibility: accesskit_winit::Adapter,
    window: Arc<Window>,
    cursor: CursorIcon,
    /// The text input last given to the platform's input method, while it is enabled.
    ime: Option<TextInput>,
}

impl AppWindow {
    /// Creates the window, connects it to AccessKit and the GPU, and builds its GUI.
    fn new<M: Send + 'static>(
        event_loop: &ActiveEventLoop,
        options: &WindowOptions,
        proxy: EventLoopProxy<UserEvent<M>>,
        themes: &Themes,
        id: WindowId,
        build: Box<dyn FnOnce(&mut Gui) -> NodeId + '_>,
    ) -> Self {
        // AccessKit must be connected to the window before it is first shown.
        let attributes = window_attributes(options).with_visible(false);
        let window = Arc::new(event_loop.create_window(attributes).unwrap());
        let accessibility = accesskit_winit::Adapter::with_event_loop_proxy(event_loop, &window, proxy);
        window.set_visible(true);
        let size = window.inner_size();
        let size = TargetSize::new(size.width, size.height);
        let surface = Surface::new(Box::new(event_loop.owned_display_handle()), window.clone(), size);

        let resources = GuiResources::new(surface.gpu(), surface.surface_format());
        let mut gui = Gui::new(themes.get(system_variant(&window)).clone());
        gui.set_roles(themes.roles())
            .expect("`Themes::with_roles` checked that every theme has the roles");
        gui.set_scale_factor(window.scale_factor() as f32);
        gui.set_clipboard(Box::new(SystemClipboard::new()));
        let root = build(&mut gui);
        gui.set_root(root);
        let mut app_window = AppWindow {
            id,
            gui,
            resources,
            surface,
            accessibility,
            window,
            cursor: CursorIcon::Default,
            ime: None,
        };
        // Some platforms never send an initial `Resized` (X11 without a window manager, for example), so the initial
        // size is applied here.
        app_window.resize(size);
        app_window.window.request_redraw();
        app_window
    }
    fn resize(&mut self, size: TargetSize) {
        self.surface.resize(size);
        self.gui
            .set_area(PhysicalRect::new(PhysicalPoint::origin(), size.to_i32().cast_unit()));
        self.resources.resize(size);
    }
    /// After the GUI may have changed, applies the cursor and the input method, and asks for a frame if it needs one.
    fn update(&mut self) {
        if self.gui.cursor() != self.cursor {
            self.cursor = self.gui.cursor();
            self.window.set_cursor(winit_cursor(self.cursor));
        }
        self.update_ime();
        if self.gui.needs_redraw() {
            self.window.request_redraw();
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
    fn render(&mut self) {
        self.gui.prepare(self.surface.gpu(), &mut self.resources);
        let (gui, resources, window) = (&self.gui, &self.resources, &self.window);
        let presented = self.surface.present(
            gui.background_color(),
            |pass| gui.render(resources, pass),
            || window.pre_present_notify(),
        );
        if !presented {
            self.window.request_redraw();
            return;
        }
        // Layout may have moved the caret.
        self.update_ime();
        let gui = &self.gui;
        self.accessibility.update_if_active(|| gui.accessibility_tree());
    }
}

/// The state the app's callbacks change through their [`AppContext`]: everything but the app.
struct Shared<M: 'static> {
    themes: Themes,
    proxy: EventLoopProxy<UserEvent<M>>,
    /// The app's window. This backend has at most one.
    window: Option<AppWindow>,
    /// The number of the next window's id.
    next_id: u64,
    exit: bool,
}

/// The backend the app's callbacks see: the shared state, and the event loop to open windows on.
struct Context<'a, M: 'static> {
    event_loop: &'a ActiveEventLoop,
    shared: &'a mut Shared<M>,
}

impl<A: App> Backend<A> for Context<'_, A::Message> {
    fn open_window(
        &mut self,
        options: &WindowOptions,
        build: Box<dyn FnOnce(&mut Gui) -> NodeId + '_>,
    ) -> Option<WindowId> {
        if self.shared.window.is_some() {
            return None;
        }
        let id = WindowId::from_raw(self.shared.next_id);
        self.shared.next_id += 1;
        let shared = &mut *self.shared;
        let window = AppWindow::new(
            self.event_loop,
            options,
            shared.proxy.clone(),
            &shared.themes,
            id,
            build,
        );
        shared.window = Some(window);
        Some(id)
    }
    fn close_window(&mut self, window: WindowId) {
        if self.shared.window.as_ref().is_some_and(|open| open.id == window) {
            self.shared.window = None;
        }
    }
    fn windows(&self) -> Vec<WindowId> {
        self.shared.window.iter().map(|window| window.id).collect()
    }
    fn gui(&mut self, window: WindowId) -> Option<&mut Gui> {
        self.shared
            .window
            .as_mut()
            .filter(|open| open.id == window)
            .map(|open| &mut open.gui)
    }
    fn set_title(&mut self, window: WindowId, title: &str) {
        if let Some(open) = self.shared.window.as_ref().filter(|open| open.id == window) {
            open.window.set_title(title);
        }
    }
    fn set_maximized(&mut self, window: WindowId, maximized: bool) {
        if let Some(open) = self.shared.window.as_ref().filter(|open| open.id == window) {
            open.window.set_maximized(maximized);
        }
    }
    fn set_fullscreen(&mut self, window: WindowId, fullscreen: bool) {
        if let Some(open) = self.shared.window.as_ref().filter(|open| open.id == window) {
            open.window
                .set_fullscreen(fullscreen.then_some(winit::window::Fullscreen::Borderless(None)));
        }
    }
    fn sender(&self) -> MessageSender<A::Message> {
        let proxy = Mutex::new(self.shared.proxy.clone());
        MessageSender::new(move |message| {
            let proxy = proxy.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            proxy
                .send_event(UserEvent::App(message))
                .map_err(|closed| match closed.0 {
                    UserEvent::App(message) => message,
                    UserEvent::AccessKit(_) => unreachable!("only the app's message was sent"),
                })
        })
    }
    fn capabilities(&self) -> Capabilities {
        Capabilities::default()
    }
    fn exit(&mut self) {
        self.shared.exit = true;
    }
}

/// The event loop's handler: it starts the app when the event loop starts, and passes it and its window the events.
pub(crate) struct Runner<A: App> {
    app: A,
    shared: Shared<A::Message>,
    started: bool,
    modifiers: ModifiersState,
}

impl<A: App> Runner<A> {
    pub fn new(themes: Themes, proxy: EventLoopProxy<UserEvent<A::Message>>, app: A) -> Self {
        Runner {
            app,
            shared: Shared {
                themes,
                proxy,
                window: None,
                next_id: 1,
                exit: false,
            },
            started: false,
            modifiers: ModifiersState::empty(),
        }
    }
    /// Calls the app back with a context, then applies what it changed: redraws the window if its GUI needs it, and
    /// exits if the app asked to or has no window left.
    fn call(&mut self, event_loop: &ActiveEventLoop, f: impl FnOnce(&mut A, &mut AppContext<A>)) {
        let mut context = Context {
            event_loop,
            shared: &mut self.shared,
        };
        f(&mut self.app, &mut AppContext::new(&mut context));
        self.update(event_loop);
    }
    /// Runs the events that input in the window raised, then applies what they changed, as [`call`](Self::call) does.
    fn execute(&mut self, event_loop: &ActiveEventLoop, executor: EventExecutor) {
        if let Some(window) = self.shared.window.as_mut() {
            self.app.execute(executor, &mut window.gui);
        }
        self.update(event_loop);
    }
    fn update(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(window) = self.shared.window.as_mut() {
            window.update();
        }
        let exit_requested = self
            .shared
            .window
            .as_ref()
            .is_some_and(|window| window.gui.exit_requested());
        if self.shared.exit || exit_requested || self.shared.window.is_none() {
            self.shared.window = None;
            event_loop.exit();
        }
    }
}

impl<A: App> ApplicationHandler<UserEvent<A::Message>> for Runner<A> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if !self.started {
            self.started = true;
            self.call(event_loop, |app, context| app.start(context));
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent<A::Message>) {
        match event {
            UserEvent::App(message) => self.call(event_loop, |app, context| app.message(context, message)),
            UserEvent::AccessKit(event) => {
                let Some(window) = self.shared.window.as_mut() else {
                    return;
                };
                match event.window_event {
                    accesskit_winit::WindowEvent::InitialTreeRequested => {
                        let gui = &window.gui;
                        window.accessibility.update_if_active(|| gui.accessibility_tree());
                    }
                    accesskit_winit::WindowEvent::ActionRequested(request) => {
                        let executor = window.gui.handle_accessibility_action(&request);
                        self.execute(event_loop, executor);
                    }
                    accesskit_winit::WindowEvent::AccessibilityDeactivated => {}
                }
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: winit::window::WindowId, event: WindowEvent) {
        let Some(window) = self.shared.window.as_mut() else {
            return;
        };
        window.accessibility.process_event(&window.window, &event);
        let id = window.id;
        match &event {
            WindowEvent::CloseRequested => self.call(event_loop, |app, context| app.close_requested(context, id)),
            WindowEvent::Resized(size) => {
                window.resize(TargetSize::new(size.width, size.height));
                window.window.request_redraw();
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                window.gui.set_scale_factor(*scale_factor as f32);
                window.window.request_redraw();
            }
            WindowEvent::ThemeChanged(theme) => {
                let theme = self.shared.themes.get(variant(*theme)).clone();
                // `Themes::with_roles` checked every theme, so this doesn't fail. If it did, the current theme stays.
                if let Err(error) = window.gui.set_theme(theme) {
                    log::error!("{error}");
                }
                window.window.request_redraw();
            }
            WindowEvent::RedrawRequested => window.render(),
            _ => {
                // Kept for the key events that follow, and passed on to the GUI for the pointer events.
                if let WindowEvent::ModifiersChanged(modifiers) = &event {
                    self.modifiers = modifiers.state();
                }
                for input in input_events(&event, self.modifiers) {
                    let Some(window) = self.shared.window.as_mut() else {
                        return;
                    };
                    let (executor, unhandled) = window.gui.handle_input(input);
                    self.execute(event_loop, executor);
                    // Keys no widget used go to the app.
                    if let Some(InputEvent::Keyboard(keyboard)) = unhandled
                        && let Some(key) = keyboard.key()
                    {
                        let key = KeyInput {
                            key,
                            modifiers: keyboard.modifiers(),
                            pressed: keyboard.is_pressed(),
                            repeat: keyboard.is_repeat(),
                        };
                        self.call(event_loop, |app, context| app.unhandled_key(context, id, key));
                    }
                }
            }
        }
    }
}
