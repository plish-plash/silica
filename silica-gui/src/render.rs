use std::{num::NonZeroU64, ops::Range, rc::Rc};

use bytemuck::{Pod, Zeroable};
use euclid::{Box2D, point2, size2};
use glyphon::TextRenderer;
use silica_asset::Image;
use silica_layout::{PhysicalPoint, PhysicalRect, PhysicalVector, ScaleFactor};
use silica_wgpu::{
    BatcherPipeline, Context, ImmediateBatcher, SurfaceSize, Texture, TextureConfig, UvRect, draw::DrawQuad, wgpu,
};

use crate::{Physical, Rgba, theme::Theme};

/// A rectangle drawn by the GUI pipeline: a region of a texture, multiplied by a color.
///
/// Use [`GuiRenderer::UV_WHITE`] as the texture coordinates for a solid color.
#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub struct Quad {
    /// The rectangle to fill, in layout coordinates.
    pub rect: Box2D<i32, Physical>,
    /// The region of the texture to draw, or [`GuiRenderer::UV_WHITE`] for none.
    pub uv: UvRect,
    /// The color the texture is multiplied by (or the solid color).
    pub color: Rgba,
}

impl Quad {
    /// The same quad moved by `offset`.
    pub fn offset(mut self, offset: PhysicalVector) -> Self {
        self.rect = self.rect.translate(offset);
        self
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Params {
    screen_resolution: SurfaceSize,
    _pad: [u32; 2],
}

struct Viewport {
    params: Params,
    params_buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

impl Viewport {
    fn new(device: &wgpu::Device, uniforms_layout: &wgpu::BindGroupLayout) -> Self {
        let params = Params {
            screen_resolution: SurfaceSize::zero(),
            _pad: [0, 0],
        };
        let params_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("silica uniforms"),
            size: std::mem::size_of::<Params>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("silica uniforms bind group"),
            layout: uniforms_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: params_buffer.as_entire_binding(),
            }],
        });
        Viewport {
            params,
            params_buffer,
            bind_group,
        }
    }
    fn update(&mut self, queue: &wgpu::Queue, resolution: SurfaceSize) {
        if self.params.screen_resolution != resolution {
            self.params.screen_resolution = resolution;
            queue.write_buffer(&self.params_buffer, 0, bytemuck::bytes_of(&self.params));
        }
    }
}

struct QuadPipeline {
    pipeline: wgpu::RenderPipeline,
    viewport: Viewport,
}

impl QuadPipeline {
    fn new(context: &Context, texture_config: &TextureConfig) -> Self {
        use wgpu::*;
        let device = context.device();

        let shader = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("silica shader"),
            source: ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });

        let vertex_buffer_layout = VertexBufferLayout {
            array_stride: std::mem::size_of::<Quad>() as u64,
            step_mode: VertexStepMode::Instance,
            attributes: &vertex_attr_array![0 => Sint32x4, 1 => Float32x4, 2 => Float32x4],
        };
        let uniforms_layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("silica uniforms bind group layout"),
            entries: &[BindGroupLayoutEntry {
                binding: 0,
                visibility: ShaderStages::VERTEX,
                ty: BindingType::Buffer {
                    ty: BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: NonZeroU64::new(std::mem::size_of::<Params>() as u64),
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&uniforms_layout), Some(texture_config.bind_group_layout())],
            immediate_size: 0,
        });

        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("silica pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[Some(vertex_buffer_layout)],
                compilation_options: PipelineCompilationOptions::default(),
            },
            fragment: Some(FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(ColorTargetState {
                    format: context.surface_format(),
                    blend: Some(BlendState::ALPHA_BLENDING),
                    write_mask: ColorWrites::default(),
                })],
                compilation_options: PipelineCompilationOptions::default(),
            }),
            primitive: PrimitiveState {
                topology: PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let viewport = Viewport::new(device, &uniforms_layout);

        QuadPipeline { pipeline, viewport }
    }
    fn surface_resize(&mut self, context: &Context, size: SurfaceSize) {
        self.viewport.update(context.queue(), size);
    }
}
impl BatcherPipeline for QuadPipeline {
    fn bind(&self, pass: &mut wgpu::RenderPass) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.viewport.bind_group, &[]);
    }
    fn set_buffer(&self, pass: &mut wgpu::RenderPass, buffer: &wgpu::Buffer) {
        pass.set_vertex_buffer(0, buffer.slice(..));
    }
    fn set_texture(&self, pass: &mut wgpu::RenderPass, texture: &wgpu::BindGroup) {
        pass.set_bind_group(1, texture, &[]);
    }
    fn draw(&self, pass: &mut wgpu::RenderPass, range: Range<u32>) {
        pass.draw(0..4, range);
    }
}

/// The glyphon resources shared by every label.
pub struct TextResources {
    /// The cache of rasterized glyphs.
    pub swash_cache: glyphon::SwashCache,
    /// The texture atlas the glyphs are packed into. [`Gui::render`](crate::Gui::render) trims it at the end of each
    /// frame, so glyphs not drawn that frame are evicted.
    pub atlas: glyphon::TextAtlas,
    /// The size of the render target, in physical pixels.
    pub viewport: glyphon::Viewport,
}

impl TextResources {
    fn new(context: &Context) -> Self {
        let swash_cache = glyphon::SwashCache::new();
        let cache = glyphon::Cache::new(context.device());
        let atlas = glyphon::TextAtlas::new(context.device(), context.queue(), &cache, context.surface_format());
        let viewport = glyphon::Viewport::new(context.device(), &cache);
        TextResources {
            swash_cache,
            atlas,
            viewport,
        }
    }
    fn surface_resize(&mut self, context: &Context, size: SurfaceSize) {
        self.viewport.update(
            context.queue(),
            glyphon::Resolution {
                width: size.width,
                height: size.height,
            },
        );
    }
}

/// The GPU resources the GUI renders with: the quad pipeline, the texture configuration and the text resources.
///
/// Create one per render target format, and call [`surface_resize`](Self::surface_resize) whenever the target's size
/// changes, including once before the first frame.
pub struct GuiResources {
    texture_config: TextureConfig,
    quad_pipeline: QuadPipeline,
    text_resources: TextResources,
}

impl GuiResources {
    /// Creates the resources for the context's surface format.
    pub fn new(context: &Context) -> Self {
        let texture_config = TextureConfig::new(context, wgpu::FilterMode::Linear);
        let quad_pipeline = QuadPipeline::new(context, &texture_config);
        let text_resources = TextResources::new(context);
        GuiResources {
            texture_config,
            quad_pipeline,
            text_resources,
        }
    }

    /// The texture configuration that textures drawn with [`GuiRenderer::draw_quad`] must be created with.
    pub fn texture_config(&self) -> &TextureConfig {
        &self.texture_config
    }
    /// Uploads `image` to a new texture that can be drawn with [`GuiRenderer::draw_quad`].
    pub fn upload_image(&self, context: &Context, image: &Image) -> Texture {
        Texture::new_with_data(
            context,
            &self.texture_config,
            image.size().cast_unit(),
            wgpu::TextureFormat::Rgba8UnormSrgb,
            image.data(),
        )
    }

    /// Updates the resources for a new render target size, in physical pixels.
    pub fn surface_resize(&mut self, context: &Context, size: SurfaceSize) {
        self.quad_pipeline.surface_resize(context, size);
        self.text_resources.surface_resize(context, size);
    }

    /// The text resources.
    pub fn text_resources(&mut self) -> &mut TextResources {
        &mut self.text_resources
    }
}

/// The clip region and offset that apply to a node: the combination of every scroll area it is inside.
///
/// `offset` is added to layout coordinates to get the position on the render target. `clip` is in render target
/// coordinates; `None` means nothing clips.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct ScrollRegion {
    pub clip: Option<PhysicalRect>,
    pub offset: PhysicalVector,
}

impl ScrollRegion {
    /// The scroll region inside a scroll area whose content box is `content_rect` (in layout coordinates, seen through
    /// `self`) and which offsets its children by `offset`. The clips intersect and the offsets add up.
    pub fn enter(self, content_rect: PhysicalRect, offset: PhysicalVector) -> ScrollRegion {
        let clip = content_rect.translate(self.offset);
        let clip = match self.clip {
            Some(parent) => parent.intersection(&clip).unwrap_or_default(),
            None => clip,
        };
        ScrollRegion {
            clip: Some(clip),
            offset: self.offset + offset,
        }
    }
    /// Whether `point`, in render target coordinates, is visible: inside the clip, if there is one.
    pub fn contains(&self, point: PhysicalPoint) -> bool {
        self.clip.is_none_or(|clip| clip.contains(point))
    }
}

/// Draws the GUI into a render pass. [`Gui::render`](crate::Gui::render) creates one and passes it to each widget's
/// [`Widget::draw`](crate::Widget::draw).
///
/// Quads are batched, and drawn whenever the texture changes or something else (text, a change of clip rectangle)
/// needs to be drawn in order. Everything drawn is offset by the innermost scroll area.
pub struct GuiRenderer<'a, 'b> {
    pub(crate) theme: Rc<dyn Theme>,
    pub(crate) theme_texture: Texture,
    pub(crate) resources: &'a mut GuiResources,
    pub(crate) batcher: ImmediateBatcher<Quad>,
    pub(crate) context: &'a Context,
    pub(crate) pass: &'a mut wgpu::RenderPass<'b>,
    pub(crate) scroll: Vec<ScrollRegion>,
    pub(crate) scale: ScaleFactor,
}

impl GuiRenderer<'_, '_> {
    /// The scale factor the GUI is drawn at. Themes and widgets convert their logical sizes with it.
    pub fn scale(&self) -> ScaleFactor {
        self.scale
    }
    /// Texture coordinates that tell the shader to skip the texture and draw a solid color.
    pub const UV_WHITE: UvRect = UvRect::new(point2(-2.0, 0.0), point2(-2.0, 0.0));
    pub(crate) fn finish(&mut self) {
        self.batcher.draw(self.pass, &self.resources.quad_pipeline);
        self.batcher.finish(self.context);
        // Free the space of glyphs that weren't drawn this frame.
        self.resources.text_resources.atlas.trim();
    }
    /// The theme, for drawing with.
    pub fn theme(&self) -> Rc<dyn Theme> {
        self.theme.clone()
    }
    /// Draws a quad from the theme's texture, or a solid color.
    pub fn draw_theme_quad(&mut self, quad: Quad) {
        self.batcher
            .set_texture(self.pass, &self.resources.quad_pipeline, &self.theme_texture);
        self.batcher.queue(
            self.context,
            self.pass,
            &self.resources.quad_pipeline,
            quad.offset(self.scroll_offset()),
        );
    }
    /// Draws a quad from another texture, such as an image that is content. The texture must have been created with
    /// [`GuiResources::texture_config`], for example by [`GuiResources::upload_image`].
    pub fn draw_quad(&mut self, texture: &Texture, quad: Quad) {
        self.batcher
            .set_texture(self.pass, &self.resources.quad_pipeline, texture);
        self.batcher.queue(
            self.context,
            self.pass,
            &self.resources.quad_pipeline,
            quad.offset(self.scroll_offset()),
        );
    }
    /// Creates a glyphon text renderer for this target. Widgets that draw text keep one each.
    pub fn create_text_renderer(&mut self) -> TextRenderer {
        TextRenderer::new(
            &mut self.resources.text_resources.atlas,
            self.context.device(),
            wgpu::MultisampleState::default(),
            None,
        )
    }
    /// Shapes and uploads text for `text_renderer`, offset by the current scroll area. Call
    /// [`draw_text`](Self::draw_text) afterwards to draw it.
    ///
    /// # Panics
    ///
    /// Panics if the glyph atlas is full.
    pub fn prepare_text<'a>(
        &mut self,
        text_renderer: &mut TextRenderer,
        text_areas: impl IntoIterator<Item = glyphon::TextArea<'a>>,
    ) {
        let offset = self.scroll_offset();
        text_renderer
            .prepare(
                self.context.device(),
                self.context.queue(),
                &mut self.theme.font_system().borrow_mut(),
                &mut self.resources.text_resources.atlas,
                &self.resources.text_resources.viewport,
                text_areas.into_iter().map(|mut area| {
                    area.left += offset.x as f32;
                    area.top += offset.y as f32;
                    area
                }),
                &mut self.resources.text_resources.swash_cache,
            )
            .unwrap();
    }
    /// Draws the quads queued so far, then the text prepared in `text_renderer`.
    ///
    /// # Panics
    ///
    /// Panics if glyphon fails to render.
    pub fn draw_text(&mut self, text_renderer: &TextRenderer) {
        self.batcher.draw(self.pass, &self.resources.quad_pipeline);
        text_renderer
            .render(
                &self.resources.text_resources.atlas,
                &self.resources.text_resources.viewport,
                self.pass,
            )
            .unwrap();
    }

    fn region(&self) -> ScrollRegion {
        self.scroll.last().copied().unwrap_or_default()
    }
    fn scroll_offset(&self) -> PhysicalVector {
        self.region().offset
    }
    fn set_scissor_rect(&mut self) {
        let res = self.resources.text_resources.viewport.resolution();
        let target = PhysicalRect::new(point2(0, 0), size2(res.width as i32, res.height as i32));
        // Clamp to the render target, which wgpu requires, so the rectangle is never negative.
        let rect = match self.region().clip {
            Some(clip) => clip.intersection(&target).unwrap_or_default(),
            None => target,
        };
        let rect = rect.to_u32();
        self.pass
            .set_scissor_rect(rect.origin.x, rect.origin.y, rect.size.width, rect.size.height);
    }
    /// Clips everything drawn after this to `clip`, and offsets it by `offset`, until the matching
    /// [`pop_scroll_area`](Self::pop_scroll_area).
    ///
    /// `clip` is in layout coordinates, so it is moved by the enclosing scroll areas' offsets and intersected with
    /// their clips; `offset` is added to theirs. [`Gui`](crate::Gui) calls this for widgets that return
    /// [`Widget::scroll_offset`](crate::Widget::scroll_offset), and pops any scroll areas a widget pushed after drawing
    /// its children.
    pub fn push_scroll_area(&mut self, clip: PhysicalRect, offset: PhysicalVector) {
        self.batcher.draw(self.pass, &self.resources.quad_pipeline);
        let region = self.region().enter(clip, offset);
        self.scroll.push(region);
        self.set_scissor_rect();
    }
    /// Ends the innermost scroll area, restoring the previous clip and offset.
    pub fn pop_scroll_area(&mut self) {
        self.batcher.draw(self.pass, &self.resources.quad_pipeline);
        self.scroll.pop();
        self.set_scissor_rect();
    }
}
impl DrawQuad<i32, Physical> for GuiRenderer<'_, '_> {
    fn draw_quad(&mut self, rect: Box2D<i32, Physical>, uv: UvRect, color: Rgba) {
        self.draw_theme_quad(Quad { rect, uv, color });
    }
}
