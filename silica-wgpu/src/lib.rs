//! Small wgpu helpers that silica draws with: the GPU context, typed buffers, quad batchers, textures and nine-slice
//! drawing.
//!
//! This crate depends only on `silica-color`, and knows nothing about widgets or layout. `silica-asset` builds on
//! it to load textures, and `silica-gui` uses it to render. It re-exports [`wgpu`] so dependents use the same
//! version.
//!
//! - [`Context`] owns the wgpu device and queue (and, for now, the window surface).
//! - [`Buffer`] and [`ResizableBuffer`] are vertex buffers typed by their element.
//! - [`Batcher`] and [`ImmediateBatcher`] collect instances (quads) and issue one draw call for each run of instances
//!   that share a texture.
//! - [`Texture`] pairs a wgpu texture with the bind group that samples it, created from a [`TextureConfig`].
//! - [`draw`] has [`draw::NineSlice`] and [`draw::draw_border`], which turn a rectangle into quads through the
//!   [`draw::DrawQuad`] trait.
//!
//! # Example
//!
//! Drawing code is written against [`draw::DrawQuad`], so it can be run without a GPU:
//!
//! ```
//! use euclid::{Box2D, SideOffsets2D, UnknownUnit, point2};
//! use silica_color::Rgba;
//! use silica_wgpu::{TextureRect, TextureSize, UvRect, draw::*};
//!
//! struct CountQuads(usize);
//! impl DrawQuad<i32, UnknownUnit> for CountQuads {
//!     fn draw_quad(&mut self, _rect: Box2D<i32, UnknownUnit>, _uv: UvRect, _color: Rgba) {
//!         self.0 += 1;
//!     }
//! }
//!
//! // A 16x16 image in a 64x64 texture, with 7-pixel corners that are never stretched.
//! let nine_slice = NineSlice::new(
//!     TextureSize::new(64, 64),
//!     TextureRect::new(point2(0, 0), point2(16, 16)),
//!     SideOffsets2D::new_all_same(7),
//! );
//! let mut counter = CountQuads(0);
//! nine_slice.draw(
//!     &mut counter,
//!     Box2D::new(point2(0, 0), point2(128, 32)),
//!     Rgba::WHITE,
//! );
//! assert_eq!(counter.0, 9);
//! ```

#![warn(missing_docs)]

mod batcher;
pub mod draw;
mod texture;

use std::{marker::PhantomData, sync::Arc};

use bytemuck::Pod;
use euclid::point2;
pub use wgpu;
use wgpu::wgt::WgpuHasDisplayHandle;

pub use crate::{batcher::*, texture::*};

/// The unit of texture coordinates, normalized so that 0 to 1 covers the whole texture.
pub struct Uv;
/// A rectangle in normalized texture coordinates.
pub type UvRect = euclid::Box2D<f32, Uv>;

impl Uv {
    /// An empty rectangle at the origin.
    pub const ZERO: UvRect = UvRect::new(point2(0.0, 0.0), point2(0.0, 0.0));
    /// The whole texture.
    pub const FULL: UvRect = UvRect::new(point2(0.0, 0.0), point2(1.0, 1.0));
    /// Converts a rectangle in texels to normalized coordinates for a texture of `texture_size`.
    pub fn normalize(rect: TextureRect, texture_size: TextureSize) -> UvRect {
        let size = texture_size.to_f32();
        rect.to_f32().scale(1.0 / size.width, 1.0 / size.height).cast_unit()
    }
    /// Mirrors `rect` horizontally and/or vertically, by swapping its edges.
    pub fn flip(mut rect: UvRect, flip_h: bool, flip_v: bool) -> UvRect {
        if flip_h {
            std::mem::swap(&mut rect.min.x, &mut rect.max.x);
        }
        if flip_v {
            std::mem::swap(&mut rect.min.y, &mut rect.max.y);
        }
        rect
    }
}

/// The window surface that frames are presented to.
pub type Surface = wgpu::Surface<'static>;
/// A size in physical pixels of the window surface.
pub type SurfaceSize = euclid::Size2D<u32, Surface>;

/// The global wgpu state: instance, adapter, device, queue, and the window surface with its configuration.
///
/// The surface format is always an sRGB format, so shaders output linear colors.
///
/// DESIGN.md plans to move the surface out (into `silica-window`), so that silica can render with a device that a
/// host such as a game engine owns (ROADMAP Phase 4.7).
pub struct Context {
    instance: wgpu::Instance,
    _adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: Surface,
    config: wgpu::SurfaceConfiguration,
}

impl Context {
    /// Creates a context that renders to `window`, choosing an adapter that can present to it.
    ///
    /// `size` is the initial surface size in physical pixels. Zero sizes are raised to 1.
    ///
    /// # Panics
    ///
    /// Panics if no suitable adapter or device is available.
    pub async fn init_async(
        display: Box<dyn WgpuHasDisplayHandle>,
        window: Arc<impl wgpu::DisplayAndWindowHandle + 'static>,
        mut size: SurfaceSize,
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
                experimental_features: wgpu::ExperimentalFeatures::disabled(),
                memory_hints: wgpu::MemoryHints::MemoryUsage,
                trace: wgpu::Trace::Off,
            })
            .await
            .expect("Failed to create device");

        let mut config = surface.get_default_config(&adapter, size.width, size.height).unwrap();
        if !config.format.is_srgb() {
            config.format = config.format.add_srgb_suffix();
            config.view_formats.push(config.format);
        }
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
    /// Blocking version of [`Context::init_async`].
    pub fn init(
        display: Box<dyn WgpuHasDisplayHandle>,
        window: Arc<impl wgpu::DisplayAndWindowHandle + 'static>,
        size: SurfaceSize,
    ) -> Self {
        pollster::block_on(Self::init_async(display, window, size))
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
    pub fn resize(&mut self, size: SurfaceSize) {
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

/// Writes elements of type `T` directly into a [`Buffer`] through the queue. Created by [`Buffer::write`].
pub struct BufferWriter<T> {
    view: wgpu::QueueWriteBufferView,
    offset: usize,
    _type: PhantomData<T>,
}

impl<T: Pod> BufferWriter<T> {
    /// Whether the buffer has no room for more elements.
    pub fn is_full(&self) -> bool {
        self.offset >= self.view.len()
    }
    /// Appends one element.
    ///
    /// # Panics
    ///
    /// Panics if the buffer is full.
    pub fn push(&mut self, value: T) {
        let bytes = bytemuck::bytes_of(&value);
        self.view
            .slice(self.offset..(self.offset + bytes.len()))
            .copy_from_slice(bytes);
        self.offset += bytes.len();
    }
}
impl<T: Pod> Extend<T> for BufferWriter<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        for item in iter.into_iter() {
            self.push(item);
        }
    }
}

/// A fixed-capacity GPU vertex buffer holding elements of type `T`.
pub struct Buffer<T> {
    buffer: wgpu::Buffer,
    _type: PhantomData<T>,
}

impl<T: Pod> Buffer<T> {
    /// Creates a buffer with room for `capacity` elements.
    ///
    /// # Panics
    ///
    /// Panics if `capacity` is zero.
    pub fn new(context: &Context, capacity: usize) -> Self {
        assert!(capacity > 0);
        let buffer = context.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (capacity * std::mem::size_of::<T>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Buffer {
            buffer,
            _type: PhantomData,
        }
    }
    /// The underlying wgpu buffer.
    pub fn buffer(&self) -> &wgpu::Buffer {
        &self.buffer
    }
    /// The number of elements the buffer can hold.
    pub fn capacity(&self) -> usize {
        self.buffer.size() as usize / std::mem::size_of::<T>()
    }
    /// Uploads `data` to the start of the buffer. Does nothing if `data` is empty.
    ///
    /// # Panics
    ///
    /// wgpu panics if `data` is larger than the buffer.
    pub fn set_data(&mut self, context: &Context, data: &[T]) {
        if data.is_empty() {
            return;
        }
        context.queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(data));
    }
    /// Starts writing the whole buffer element by element, without an intermediate `Vec`.
    pub fn write(&mut self, context: &Context) -> BufferWriter<T> {
        BufferWriter {
            view: context
                .queue
                .write_buffer_with(&self.buffer, 0, self.buffer.size().try_into().unwrap())
                .unwrap(),
            offset: 0,
            _type: PhantomData,
        }
    }
}

/// A GPU vertex buffer that grows when it is given more data than it can hold.
pub struct ResizableBuffer<T>(Buffer<T>, usize);

impl<T: Pod> ResizableBuffer<T> {
    const INITIAL_CAPACITY: usize = 64;
    /// Creates an empty buffer with a small initial capacity.
    pub fn new(context: &Context) -> Self {
        ResizableBuffer(Buffer::new(context, Self::INITIAL_CAPACITY), 0)
    }
    /// The underlying wgpu buffer.
    pub fn buffer(&self) -> &wgpu::Buffer {
        self.0.buffer()
    }
    /// The number of elements uploaded by the last [`set_data`](Self::set_data).
    pub fn len(&self) -> usize {
        self.1
    }
    /// Whether the last upload was empty.
    pub fn is_empty(&self) -> bool {
        self.1 == 0
    }
    /// Uploads `data`, replacing the buffer with a larger one (rounded up to a power of two) if it doesn't fit.
    pub fn set_data(&mut self, context: &Context, data: &[T]) {
        if data.len() > self.0.capacity() {
            self.0 = Buffer::new(context, data.len().next_power_of_two());
        }
        self.0.set_data(context, data);
        self.1 = data.len();
    }
}
