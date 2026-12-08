//! The window surface and the GPU device of a desktop app.

use std::sync::Arc;

use silica_wgpu::{Gpu, TargetSize, wgpu};
use wgpu::wgt::WgpuHasDisplayHandle;

/// The wgpu instance, adapter, device and queue of a desktop app, and its window's surface with its configuration.
///
/// The surface format is an sRGB format if the surface supports one.
pub(crate) struct Surface {
    instance: wgpu::Instance,
    _adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
}

impl Surface {
    /// Creates a surface for `window`, and a device, choosing an adapter that can present to it.
    ///
    /// `size` is the initial surface size in physical pixels. Zero sizes are raised to 1.
    ///
    /// # Panics
    ///
    /// Panics if no suitable adapter or device is available.
    async fn init_async(
        display: Box<dyn WgpuHasDisplayHandle>,
        window: Arc<impl wgpu::DisplayAndWindowHandle + 'static>,
        mut size: TargetSize,
    ) -> Self {
        log::info!("Initializing wgpu...");
        size.width = size.width.max(1);
        size.height = size.height.max(1);

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle_from_env(display));

        let surface = instance.create_surface(window).unwrap();

        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await
            .expect("Failed to find an appropriate adapter");

        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: None,
                required_features: wgpu::Features::empty(),
                // Make sure we use the texture resolution limits from the adapter,
                // so we can support images the size of the swapchain.
                required_limits: wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
                default_queue: wgpu::QueueDescriptor::default(),
                experimental_features: wgpu::ExperimentalFeatures::disabled(),
                memory_hints: wgpu::MemoryHints::MemoryUsage,
                trace: wgpu::Trace::Off,
            })
            .await
            .expect("Failed to create device");

        let mut config = surface.get_default_config(&adapter, size.width, size.height).unwrap();
        // An sRGB format, so that the GPU encodes silica's linear colors and blends linearly. If the surface has none,
        // silica encodes its colors itself, and blending happens in gamma space.
        let capabilities = surface.get_capabilities(&adapter);
        if let Some(format) = capabilities
            .formats
            .iter()
            .copied()
            .find(|format| format.has_srgb_suffix())
        {
            config.format = format;
        }
        log::info!("Rendering to {:?}", config.format);
        surface.configure(&device, &config);

        Self {
            instance,
            _adapter: adapter,
            device,
            queue,
            surface,
            config,
        }
    }
    /// Blocking version of `init_async`.
    pub fn init(
        display: Box<dyn WgpuHasDisplayHandle>,
        window: Arc<impl wgpu::DisplayAndWindowHandle + 'static>,
        size: TargetSize,
    ) -> Self {
        pollster::block_on(Self::init_async(display, window, size))
    }

    /// The device and queue, for rendering.
    pub fn gpu(&self) -> Gpu<'_> {
        Gpu::new(&self.device, &self.queue)
    }
    /// The wgpu device.
    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }
    /// The wgpu queue.
    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }
    /// The format of the window surface. Pipelines that draw to it must use this format.
    pub fn surface_format(&self) -> wgpu::TextureFormat {
        self.config.format
    }

    /// Reconfigures the surface for a new window size in physical pixels.
    pub fn resize(&mut self, size: TargetSize) {
        self.config.width = size.width.max(1);
        self.config.height = size.height.max(1);
        self.surface.configure(&self.device, &self.config);
    }

    /// Gets the next frame to draw to.
    ///
    /// Returns `None` if no frame is available right now (the window is occluded, the surface timed out, or it had to
    /// be reconfigured or recreated). The caller should skip this frame and try again later.
    pub fn get_surface_texture(
        &mut self,
        window: &Arc<impl wgpu::DisplayAndWindowHandle + 'static>,
    ) -> Option<wgpu::SurfaceTexture> {
        match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => Some(frame),
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => None,
            wgpu::CurrentSurfaceTexture::Suboptimal(_) | wgpu::CurrentSurfaceTexture::Outdated => {
                self.surface.configure(&self.device, &self.config);
                None
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                unreachable!("No error scope registered, so validation errors will panic")
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                self.surface = self.instance.create_surface(window.clone()).unwrap();
                self.surface.configure(&self.device, &self.config);
                None
            }
        }
    }
}
