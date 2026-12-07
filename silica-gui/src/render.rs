use std::{num::NonZeroU64, ops::Range, rc::Rc};

use bytemuck::{Pod, Zeroable};
use euclid::{Box2D, point2, size2};
use glyphon::TextRenderer;
use silica_asset::Image;
use silica_layout::{PhysicalPoint, PhysicalRect, PhysicalVector, ScaleFactor};
use silica_theme::PartColors;
use silica_wgpu::{Gpu, ResizableBuffer, TargetSize, Texture, TextureConfig, UvRect, draw::DrawQuad, wgpu};

use crate::{ColorRole, Physical, Rgba, Theme};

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

/// A rectangle drawn from a template image in the theme's atlas: each part of the template painted in its color (see
/// [`PartColors`]).
#[derive(Clone, Copy)]
pub struct TemplateQuad {
    /// The rectangle to fill, in layout coordinates.
    pub rect: Box2D<i32, Physical>,
    /// The region of the theme's atlas to draw.
    pub uv: UvRect,
    /// The color of each part.
    pub colors: PartColors,
}

/// A quad as the GPU sees it: either a texture multiplied by a color (or a solid color), or a template whose channels
/// are painted in four colors.
#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct QuadInstance {
    rect: Box2D<i32, Physical>,
    uv: UvRect,
    /// The color the texture is multiplied by, or for a template, the color of each channel.
    colors: [Rgba; 4],
    /// Non-zero for a template.
    template: u32,
}

impl From<Quad> for QuadInstance {
    fn from(quad: Quad) -> Self {
        QuadInstance {
            rect: quad.rect,
            uv: quad.uv,
            colors: [quad.color, Rgba::NONE, Rgba::NONE, Rgba::NONE],
            template: 0,
        }
    }
}
impl From<TemplateQuad> for QuadInstance {
    fn from(quad: TemplateQuad) -> Self {
        let colors = quad.colors;
        QuadInstance {
            rect: quad.rect,
            uv: quad.uv,
            colors: [colors.fill, colors.border, colors.highlight, colors.shadow],
            template: 1,
        }
    }
}

/// Whether `format` stores colors as they are written, gamma-encoded, so silica encodes its linear colors as sRGB
/// itself: the integer formats that aren't sRGB. On sRGB formats the GPU encodes on write (and decodes to blend, so
/// blending is linear), and float formats are linear. On a target that stores gamma, blending happens in gamma space,
/// as it does for most game UIs.
fn stores_gamma(format: wgpu::TextureFormat) -> bool {
    use wgpu::TextureFormat::*;
    !format.is_srgb()
        && !matches!(
            format,
            R16Float | Rg16Float | Rgba16Float | R32Float | Rg32Float | Rgba32Float | Rg11b10Ufloat
        )
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Params {
    screen_resolution: TargetSize,
    /// Non-zero when the target stores gamma-encoded values (see `stores_gamma`), so the shader encodes its linear
    /// output as sRGB itself.
    encode_srgb: u32,
    _pad: u32,
}

struct QuadPipeline {
    pipeline: wgpu::RenderPipeline,
    params: Params,
    params_buffer: wgpu::Buffer,
    params_bind_group: wgpu::BindGroup,
}

impl QuadPipeline {
    fn new(gpu: Gpu, texture_config: &TextureConfig, format: wgpu::TextureFormat) -> Self {
        use wgpu::*;
        let device = gpu.device;

        let shader = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("silica shader"),
            source: ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });

        let vertex_buffer_layout = VertexBufferLayout {
            array_stride: std::mem::size_of::<QuadInstance>() as u64,
            step_mode: VertexStepMode::Instance,
            attributes: &vertex_attr_array![
                0 => Sint32x4,
                1 => Float32x4,
                2 => Float32x4,
                3 => Float32x4,
                4 => Float32x4,
                5 => Float32x4,
                6 => Uint32,
            ],
        };
        let uniforms_layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("silica uniforms bind group layout"),
            entries: &[BindGroupLayoutEntry {
                binding: 0,
                visibility: ShaderStages::VERTEX | ShaderStages::FRAGMENT,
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
                    format,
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
        let params = Params {
            screen_resolution: TargetSize::zero(),
            encode_srgb: stores_gamma(format) as u32,
            _pad: 0,
        };
        let params_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("silica uniforms"),
            size: std::mem::size_of::<Params>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue.write_buffer(&params_buffer, 0, bytemuck::bytes_of(&params));
        let params_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("silica uniforms bind group"),
            layout: &uniforms_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: params_buffer.as_entire_binding(),
            }],
        });
        QuadPipeline {
            pipeline,
            params,
            params_buffer,
            params_bind_group,
        }
    }
    fn resize(&mut self, gpu: Gpu, size: TargetSize) {
        if self.params.screen_resolution != size {
            self.params.screen_resolution = size;
            gpu.queue
                .write_buffer(&self.params_buffer, 0, bytemuck::bytes_of(&self.params));
        }
    }
    fn bind(&self, pass: &mut wgpu::RenderPass, buffer: &wgpu::Buffer) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.params_bind_group, &[]);
        pass.set_vertex_buffer(0, buffer.slice(..));
    }
}

/// The glyphon resources shared by all text.
pub struct TextResources {
    /// The cache of rasterized glyphs.
    pub swash_cache: glyphon::SwashCache,
    /// The texture atlas the glyphs are packed into. [`Gui::prepare`](crate::Gui::prepare) trims it at the start of
    /// each frame, so glyphs not drawn in the previous frame are evicted.
    pub atlas: glyphon::TextAtlas,
    /// The size of the render target, in physical pixels.
    pub viewport: glyphon::Viewport,
}

impl TextResources {
    fn new(gpu: Gpu, format: wgpu::TextureFormat) -> Self {
        let swash_cache = glyphon::SwashCache::new();
        let cache = glyphon::Cache::new(gpu.device);
        // `Web` passes the text color through as sRGB, for targets that store gamma-encoded values; `Accurate` converts
        // it to linear, for every other target. The mode doesn't change how text is blended: the GPU blends linearly
        // exactly when the target is sRGB.
        let color_mode = if stores_gamma(format) {
            glyphon::ColorMode::Web
        } else {
            glyphon::ColorMode::Accurate
        };
        let atlas = glyphon::TextAtlas::with_color_mode(gpu.device, gpu.queue, &cache, format, color_mode);
        let viewport = glyphon::Viewport::new(gpu.device, &cache);
        TextResources {
            swash_cache,
            atlas,
            viewport,
        }
    }
    fn resize(&mut self, gpu: Gpu, size: TargetSize) {
        self.viewport.update(
            gpu.queue,
            glyphon::Resolution {
                width: size.width,
                height: size.height,
            },
        );
    }
}

/// The GPU resources the GUI renders with, for one render target format: the quad pipeline, the texture
/// configuration and the text resources.
///
/// Create one with the format of the target you render the GUI into, and call [`resize`](Self::resize) whenever the
/// target's size changes, including once before the first frame.
///
/// Any color format works, and colors come out the same. On an sRGB format, which desktop apps use, blending is
/// linear. On a format that isn't sRGB, which games often use, silica encodes its colors as sRGB itself, and blending
/// happens in gamma space, as for the host's own drawing. Float (HDR) formats are taken to be linear.
pub struct GuiResources {
    format: wgpu::TextureFormat,
    size: TargetSize,
    texture_config: TextureConfig,
    quad_pipeline: QuadPipeline,
    text_resources: TextResources,
}

impl GuiResources {
    /// Creates the resources for a render target of `format`.
    pub fn new(gpu: Gpu, format: wgpu::TextureFormat) -> Self {
        let texture_config = TextureConfig::new(gpu, wgpu::FilterMode::Linear);
        let quad_pipeline = QuadPipeline::new(gpu, &texture_config, format);
        let text_resources = TextResources::new(gpu, format);
        GuiResources {
            format,
            size: TargetSize::zero(),
            texture_config,
            quad_pipeline,
            text_resources,
        }
    }
    /// The render target size last given to [`resize`](Self::resize).
    pub fn size(&self) -> TargetSize {
        self.size
    }
    /// The render target format the resources were created for.
    pub fn format(&self) -> wgpu::TextureFormat {
        self.format
    }
    /// The texture configuration that textures drawn with [`GuiRenderer::draw_quad`] must be created with.
    pub fn texture_config(&self) -> &TextureConfig {
        &self.texture_config
    }
    /// Uploads `image` to a new texture that can be drawn with [`GuiRenderer::draw_quad`].
    pub fn upload_image(&self, gpu: Gpu, image: &Image) -> Texture {
        Texture::new_with_data(
            gpu,
            &self.texture_config,
            image.size().cast_unit(),
            wgpu::TextureFormat::Rgba8UnormSrgb,
            image.data(),
        )
    }
    /// Uploads a theme's atlas. Its channels are coverage, not colors, so they are stored as they are, without sRGB
    /// decoding.
    pub(crate) fn upload_atlas(&self, gpu: Gpu, image: &Image) -> Texture {
        Texture::new_with_data(
            gpu,
            &self.texture_config,
            image.size().cast_unit(),
            wgpu::TextureFormat::Rgba8Unorm,
            image.data(),
        )
    }
    /// Updates the resources for a new render target size, in physical pixels.
    pub fn resize(&mut self, gpu: Gpu, size: TargetSize) {
        self.size = size;
        self.quad_pipeline.resize(gpu, size);
        self.text_resources.resize(gpu, size);
    }
    /// The text resources.
    pub fn text_resources(&mut self) -> &mut TextResources {
        &mut self.text_resources
    }
}

/// A step of drawing a prepared frame.
enum Command {
    /// Clip what follows to this rectangle, in render target pixels.
    Scissor(Box2D<u32, Physical>),
    /// Draw a run of quads that sample the same texture.
    Quads {
        texture: wgpu::BindGroup,
        range: Range<u32>,
    },
    /// Draw the text prepared in a text renderer.
    Text(usize),
}

/// What [`Gui::prepare`](crate::Gui::prepare) records and [`Gui::render`](crate::Gui::render) draws: the quads in one
/// buffer, the text renderers, and the commands that draw them in order.
pub(crate) struct Frame {
    quads: Vec<QuadInstance>,
    buffer: ResizableBuffer<QuadInstance>,
    text_renderers: Vec<TextRenderer>,
    text_renderers_used: usize,
    commands: Vec<Command>,
}

impl Frame {
    pub fn new(gpu: Gpu) -> Self {
        Frame {
            quads: Vec::new(),
            buffer: ResizableBuffer::new(gpu),
            text_renderers: Vec::new(),
            text_renderers_used: 0,
            commands: Vec::new(),
        }
    }
    fn clear(&mut self) {
        self.quads.clear();
        self.text_renderers_used = 0;
        self.commands.clear();
    }
    /// Uploads the quads. Called at the end of preparing.
    pub fn upload(&mut self, gpu: Gpu) {
        self.buffer.set_data(gpu, &self.quads);
    }
    /// Draws the frame into `pass`.
    pub fn render(&self, resources: &GuiResources, pass: &mut wgpu::RenderPass) {
        let size = resources.size;
        pass.set_scissor_rect(0, 0, size.width, size.height);
        let mut bound = false;
        for command in &self.commands {
            match command {
                Command::Scissor(rect) => pass.set_scissor_rect(rect.min.x, rect.min.y, rect.width(), rect.height()),
                Command::Quads { texture, range } => {
                    if !bound {
                        resources.quad_pipeline.bind(pass, self.buffer.buffer());
                        bound = true;
                    }
                    pass.set_bind_group(1, texture, &[]);
                    pass.draw(0..4, range.clone());
                }
                Command::Text(index) => {
                    let text = &resources.text_resources;
                    self.text_renderers[*index]
                        .render(&text.atlas, &text.viewport, pass)
                        .unwrap();
                    // The text renderer bound its own pipeline.
                    bound = false;
                }
            }
        }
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

/// What [`Widget::draw`](crate::Widget::draw) draws with. [`Gui::prepare`](crate::Gui::prepare) creates one.
///
/// Drawing records quads and text in order, to be drawn by [`Gui::render`](crate::Gui::render) inside the host's
/// render pass. Everything drawn is offset and clipped by the innermost scroll area.
pub struct GuiRenderer<'a> {
    pub(crate) theme: Rc<Theme>,
    /// The color of text and icons, which widgets set for what they draw on (see [`DrawContext`](crate::DrawContext)).
    pub(crate) foreground: Rgba,
    pub(crate) theme_texture: wgpu::BindGroup,
    pub(crate) gpu: Gpu<'a>,
    pub(crate) resources: &'a mut GuiResources,
    pub(crate) frame: &'a mut Frame,
    pub(crate) scroll: Vec<ScrollRegion>,
    pub(crate) scale: ScaleFactor,
}

impl<'a> GuiRenderer<'a> {
    /// Texture coordinates that tell the shader to skip the texture and draw a solid color.
    pub const UV_WHITE: UvRect = UvRect::new(point2(-2.0, 0.0), point2(-2.0, 0.0));

    pub(crate) fn new(
        theme: Rc<Theme>,
        theme_texture: wgpu::BindGroup,
        gpu: Gpu<'a>,
        resources: &'a mut GuiResources,
        frame: &'a mut Frame,
        scale: ScaleFactor,
    ) -> Self {
        frame.clear();
        // Free the space of glyphs that weren't drawn in the previous frame.
        resources.text_resources.atlas.trim();
        let foreground = crate::theme::role_color(&theme, ColorRole::FOREGROUND);
        GuiRenderer {
            theme,
            foreground,
            theme_texture,
            gpu,
            resources,
            frame,
            scroll: Vec::new(),
            scale,
        }
    }
    /// The scale factor the GUI is drawn at. Themes and widgets convert their logical sizes with it.
    pub fn scale(&self) -> ScaleFactor {
        self.scale
    }
    /// The theme, for drawing with.
    pub fn theme(&self) -> &Rc<Theme> {
        &self.theme
    }
    /// The color of text and icons where the renderer is drawing: the theme's foreground, unless a widget around it set
    /// another (see [`DrawContext::set_foreground`](crate::DrawContext::set_foreground)).
    pub fn foreground(&self) -> Rgba {
        self.foreground
    }
    /// Draws a solid color: `quad.uv` should be [`UV_WHITE`](Self::UV_WHITE). The theme's atlas holds templates, which
    /// are drawn with [`draw_template`](Self::draw_template).
    pub fn draw_theme_quad(&mut self, quad: Quad) {
        let texture = self.theme_texture.clone();
        self.push_quad(texture, quad.into());
    }
    /// Draws a template image from the theme's atlas, painting each of its parts in its color.
    pub fn draw_template(&mut self, quad: TemplateQuad) {
        let texture = self.theme_texture.clone();
        self.push_quad(texture, quad.into());
    }
    /// Uploads `image` to a texture for [`draw_quad`](Self::draw_quad), for a widget that shows an image that is
    /// content. Keep the texture and draw it in later frames, along with the [`target_format`](Self::target_format) it
    /// was uploaded for: a host that renders to targets of another format draws with other resources, which need their
    /// own texture.
    pub fn upload_image(&mut self, image: &Image) -> Texture {
        self.resources.upload_image(self.gpu, image)
    }
    /// The format of the render target the frame is drawn to, which [`upload_image`](Self::upload_image)'s textures are
    /// for.
    pub fn target_format(&self) -> wgpu::TextureFormat {
        self.resources.format()
    }
    /// Draws a quad from another texture, such as an image that is content. The texture must have been created with
    /// [`GuiResources::texture_config`], for example by [`GuiResources::upload_image`].
    pub fn draw_quad(&mut self, texture: &Texture, quad: Quad) {
        self.push_quad(texture.bind_group().clone(), quad.into());
    }
    fn push_quad(&mut self, texture: wgpu::BindGroup, mut quad: QuadInstance) {
        let index = self.frame.quads.len() as u32;
        quad.rect = quad.rect.translate(self.scroll_offset());
        self.frame.quads.push(quad);
        if let Some(Command::Quads { texture: last, range }) = self.frame.commands.last_mut()
            && *last == texture
            && range.end == index
        {
            range.end += 1;
            return;
        }
        self.frame.commands.push(Command::Quads {
            texture,
            range: index..index + 1,
        });
    }
    /// Draws text: shapes and uploads `text_areas`, offset by the current scroll area, to be drawn in order with the
    /// quads.
    ///
    /// # Panics
    ///
    /// Panics if the glyph atlas is full.
    pub fn draw_text<'t>(&mut self, text_areas: impl IntoIterator<Item = glyphon::TextArea<'t>>) {
        let index = self.frame.text_renderers_used;
        if index == self.frame.text_renderers.len() {
            let renderer = TextRenderer::new(
                &mut self.resources.text_resources.atlas,
                self.gpu.device,
                wgpu::MultisampleState::default(),
                None,
            );
            self.frame.text_renderers.push(renderer);
        }
        self.frame.text_renderers_used += 1;
        let offset = self.scroll_offset();
        let text = &mut self.resources.text_resources;
        self.frame.text_renderers[index]
            .prepare(
                self.gpu.device,
                self.gpu.queue,
                &mut self.theme.font_system().borrow_mut(),
                &mut text.atlas,
                &text.viewport,
                text_areas.into_iter().map(|mut area| {
                    area.left += offset.x as f32;
                    area.top += offset.y as f32;
                    // Labels use unbounded bounds, which must stay unbounded.
                    area.bounds.left = area.bounds.left.saturating_add(offset.x);
                    area.bounds.right = area.bounds.right.saturating_add(offset.x);
                    area.bounds.top = area.bounds.top.saturating_add(offset.y);
                    area.bounds.bottom = area.bounds.bottom.saturating_add(offset.y);
                    area
                }),
                &mut text.swash_cache,
            )
            .unwrap();
        self.frame.commands.push(Command::Text(index));
    }

    fn region(&self) -> ScrollRegion {
        self.scroll.last().copied().unwrap_or_default()
    }
    fn scroll_offset(&self) -> PhysicalVector {
        self.region().offset
    }
    fn set_scissor_rect(&mut self) {
        let size = self.resources.size;
        let target = PhysicalRect::new(point2(0, 0), size2(size.width as i32, size.height as i32));
        // Clamp to the render target, which wgpu requires, so the rectangle is never negative.
        let rect = match self.region().clip {
            Some(clip) => clip.intersection(&target).unwrap_or_default(),
            None => target,
        };
        self.frame.commands.push(Command::Scissor(rect.to_box2d().to_u32()));
    }
    /// Clips everything drawn after this to `clip`, and offsets it by `offset`, until the matching
    /// [`pop_scroll_area`](Self::pop_scroll_area).
    ///
    /// `clip` is in layout coordinates, so it is moved by the enclosing scroll areas' offsets and intersected with
    /// their clips; `offset` is added to theirs. [`Gui`](crate::Gui) calls this for widgets that return
    /// [`Widget::scroll_offset`](crate::Widget::scroll_offset), and pops any scroll areas a widget pushed after drawing
    /// its children.
    pub fn push_scroll_area(&mut self, clip: PhysicalRect, offset: PhysicalVector) {
        let region = self.region().enter(clip, offset);
        self.scroll.push(region);
        self.set_scissor_rect();
    }
    /// Ends the innermost scroll area, restoring the previous clip and offset.
    pub fn pop_scroll_area(&mut self) {
        self.scroll.pop();
        self.set_scissor_rect();
    }
}
impl DrawQuad<i32, Physical> for GuiRenderer<'_> {
    fn draw_quad(&mut self, rect: Box2D<i32, Physical>, uv: UvRect, color: Rgba) {
        self.draw_theme_quad(Quad { rect, uv, color });
    }
}
impl DrawQuad<i32, Physical, PartColors> for GuiRenderer<'_> {
    fn draw_quad(&mut self, rect: Box2D<i32, Physical>, uv: UvRect, colors: PartColors) {
        self.draw_template(TemplateQuad { rect, uv, colors });
    }
}
