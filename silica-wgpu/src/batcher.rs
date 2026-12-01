use std::ops::Range;

use bytemuck::Pod;

use crate::{Buffer, Context, ResizableBuffer, Texture};

struct DrawCall {
    buffer: Option<wgpu::Buffer>,
    texture: wgpu::BindGroup,
    range: Range<u32>,
}

/// A render pipeline that a [`Batcher`] or [`ImmediateBatcher`] can issue draw calls with.
///
/// The batcher decides when to draw. The pipeline decides how to bind its state, buffer and texture.
pub trait BatcherPipeline {
    /// Sets the pipeline and any bind groups that don't change between draw calls.
    fn bind(&self, pass: &mut wgpu::RenderPass);
    /// Binds the instance buffer.
    fn set_buffer(&self, pass: &mut wgpu::RenderPass, buffer: &wgpu::Buffer);
    /// Binds the texture bind group.
    fn set_texture(&self, pass: &mut wgpu::RenderPass, texture: &wgpu::BindGroup);
    /// Draws the instances in `range`.
    fn draw(&self, pass: &mut wgpu::RenderPass, range: Range<u32>);
}

/// Collects instances of `T` for a whole frame, then draws them all at once.
///
/// Instances that share a texture are drawn in one call. Use this when the draw calls can be recorded after all the
/// instances are known. Compare [`ImmediateBatcher`], which draws as it goes.
pub struct Batcher<T> {
    buffer: ResizableBuffer<T>,
    buffer_data: Vec<T>,
    buffer_data_dirty: bool,
    draw_calls: Vec<DrawCall>,
    current_texture: Option<wgpu::BindGroup>,
    last_index: usize,
}

impl<T: Pod> Batcher<T> {
    /// Creates an empty batcher.
    pub fn new(context: &Context) -> Self {
        Batcher {
            buffer: ResizableBuffer::new(context),
            buffer_data: Vec::new(),
            buffer_data_dirty: false,
            draw_calls: Vec::new(),
            current_texture: None,
            last_index: 0,
        }
    }
    fn flush(&mut self) {
        if let Some(texture) = self.current_texture.clone()
            && self.last_index < self.buffer_data.len()
        {
            self.draw_calls.push(DrawCall {
                buffer: None,
                texture,
                range: (self.last_index as u32)..(self.buffer_data.len() as u32),
            });
            self.last_index = self.buffer_data.len();
        }
    }
    /// Removes every queued instance and draw call, ready for the next frame.
    pub fn clear(&mut self) {
        self.buffer_data.clear();
        self.buffer_data_dirty = true;
        self.draw_calls.clear();
        self.current_texture = None;
        self.last_index = 0;
    }
    /// Sets the texture for the instances queued after this.
    pub fn set_texture(&mut self, texture: &Texture) {
        let texture = texture.bind_group();
        if self.current_texture.as_ref() != Some(texture) {
            self.flush();
            self.current_texture = Some(texture.clone());
        }
    }
    /// Queues one instance, drawn with the current texture. Call [`set_texture`](Self::set_texture) first.
    pub fn queue(&mut self, instance: T) {
        self.buffer_data.push(instance);
        self.buffer_data_dirty = true;
    }
    /// Queues a draw call for instances in a buffer the caller owns.
    pub fn queue_buffer(&mut self, texture: &Texture, buffer: &wgpu::Buffer, range: Range<u32>) {
        self.flush();
        self.draw_calls.push(DrawCall {
            buffer: Some(buffer.clone()),
            texture: texture.bind_group().clone(),
            range,
        })
    }
    /// Uploads the queued instances if they changed, and records every draw call into `pass`.
    pub fn draw(&mut self, context: &Context, pass: &mut wgpu::RenderPass, pipeline: &impl BatcherPipeline) {
        self.flush();
        if self.buffer_data_dirty {
            self.buffer.set_data(context, &self.buffer_data);
            self.buffer_data_dirty = false;
        }
        pipeline.bind(pass);
        let mut reset_buffer = true;
        for DrawCall { buffer, texture, range } in self.draw_calls.iter() {
            if let Some(buffer) = buffer {
                pipeline.set_buffer(pass, buffer);
                reset_buffer = true;
            } else if reset_buffer {
                pipeline.set_buffer(pass, self.buffer.buffer());
                reset_buffer = false;
            }
            pipeline.set_texture(pass, texture);
            pipeline.draw(pass, range.clone());
        }
    }
}

/// Draws instances of `T` into a render pass as they are queued, flushing whenever the texture changes.
///
/// Use this when other draw calls (such as text) must be interleaved with the quads in order, as `silica-gui`
/// does. Instances are written to the buffer once, in [`finish`](Self::finish), before the pass is submitted, so
/// the draw calls recorded during the pass refer to data that is uploaded later in the same submission. When the
/// buffer is full, it is uploaded and replaced with one twice the size.
pub struct ImmediateBatcher<T> {
    buffer: Buffer<T>,
    buffer_data: Vec<T>,
    buffer_range: Range<u32>,
    current_texture: Option<wgpu::BindGroup>,
}

impl<T: Pod> ImmediateBatcher<T> {
    /// Creates a batcher with a small initial buffer.
    pub fn new(context: &Context) -> Self {
        ImmediateBatcher {
            buffer: Buffer::new(context, ResizableBuffer::<T>::INITIAL_CAPACITY),
            buffer_data: Vec::new(),
            buffer_range: 0..0,
            current_texture: None,
        }
    }
    /// Sets the texture for the instances queued after this, first drawing the instances queued with the previous
    /// one.
    pub fn set_texture(&mut self, pass: &mut wgpu::RenderPass, pipeline: &impl BatcherPipeline, texture: &Texture) {
        let texture = texture.bind_group();
        if self.current_texture.as_ref() != Some(texture) {
            self.draw(pass, pipeline);
            self.current_texture = Some(texture.clone());
        }
    }
    /// Queues one instance, drawn with the current texture. Call [`set_texture`](Self::set_texture) first.
    pub fn queue(
        &mut self,
        context: &Context,
        pass: &mut wgpu::RenderPass,
        pipeline: &impl BatcherPipeline,
        instance: T,
    ) {
        if self.buffer_data.len() >= self.buffer.capacity() {
            self.buffer.set_data(context, &self.buffer_data);
            self.draw(pass, pipeline);
            self.buffer = Buffer::new(context, self.buffer.capacity() * 2);
            self.buffer_data.clear();
            self.buffer_range = 0..0;
        }
        self.buffer_data.push(instance);
        self.buffer_range.end += 1;
    }
    /// Records a draw call for the instances queued since the last one. Call this before drawing anything else
    /// into the pass, so that the order is kept.
    pub fn draw(&mut self, pass: &mut wgpu::RenderPass, pipeline: &impl BatcherPipeline) {
        if let Some(texture) = self.current_texture.as_ref()
            && !self.buffer_range.is_empty()
        {
            pipeline.bind(pass);
            pipeline.set_buffer(pass, self.buffer.buffer());
            pipeline.set_texture(pass, texture);
            pipeline.draw(pass, self.buffer_range.clone());
        }
        self.buffer_range.start = self.buffer_range.end;
    }
    /// Uploads the instances queued during the frame and resets the batcher for the next one. Call this after
    /// the last [`draw`](Self::draw) and before submitting the pass.
    pub fn finish(&mut self, context: &Context) {
        self.buffer.set_data(context, &self.buffer_data);
        self.buffer_data.clear();
        self.buffer_range = 0..0;
    }
}
