use std::io::{BufRead, Error as IoError, ErrorKind, Seek};

use png::*;
use silica_color::Rgba32Gamma;
use silica_wgpu::{Context, Texture, TextureConfig, TextureRect, Uv, UvRect, wgpu};

/// A position in an image, in pixels.
pub type ImagePoint = euclid::Point2D<u32, Image>;
/// A size of an image, in pixels.
pub type ImageSize = euclid::Size2D<u32, Image>;

/// An 8-bit RGBA image in memory, gamma-encoded (sRGB), stored row by row.
pub struct Image {
    size: ImageSize,
    data: Vec<u8>,
}

impl Image {
    /// The texture format of textures created from images.
    pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

    /// Creates a transparent black image.
    pub fn new(width: usize, height: usize) -> Self {
        Image {
            size: ImageSize::new(width as u32, height as u32),
            data: vec![0; width * height * 4],
        }
    }
    /// Decodes a PNG.
    ///
    /// Every color type is accepted. Greyscale, RGB and paletted images are given an alpha channel (opaque unless the
    /// image has transparency), and grayscale is expanded to RGBA. Bit depths below 8 are expanded to 8.
    ///
    /// # Panics
    ///
    /// Panics if the image has 16 bits per channel.
    pub fn read<R: BufRead + Seek>(reader: R) -> Result<Self, DecodingError> {
        let mut decoder = Decoder::new(reader);
        decoder.set_transformations(Transformations::ALPHA);
        let mut image_reader = decoder.read_info()?;
        let mut data = vec![0; image_reader.output_buffer_size().unwrap()];
        let info = image_reader.next_frame(&mut data)?;
        data.truncate(info.buffer_size());
        assert_eq!(info.bit_depth, BitDepth::Eight);
        match info.color_type {
            ColorType::Rgba => {}
            ColorType::GrayscaleAlpha => {
                data = data
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .flat_map(|x| [x[0], x[0], x[0], x[1]])
                    .collect();
            }
            _ => {
                return Err(DecodingError::IoError(IoError::new(
                    ErrorKind::Unsupported,
                    format!("unsupported color type {:?}", info.color_type),
                )));
            }
        }
        Ok(Image {
            size: ImageSize::new(info.width, info.height),
            data,
        })
    }

    /// The width in pixels.
    pub fn width(&self) -> usize {
        self.size.width as usize
    }
    /// The height in pixels.
    pub fn height(&self) -> usize {
        self.size.height as usize
    }
    /// The size in pixels.
    pub fn size(&self) -> ImageSize {
        self.size
    }
    /// The raw bytes: four per pixel (R, G, B, A), row by row.
    pub fn data(&self) -> &[u8] {
        &self.data
    }
    /// The raw bytes, mutably.
    pub fn data_mut(&mut self) -> &mut [u8] {
        &mut self.data
    }
    /// The pixels as colors, row by row.
    pub fn color_data(&self) -> &[Rgba32Gamma] {
        bytemuck::cast_slice(&self.data)
    }
    /// The pixels as colors, mutably.
    pub fn color_data_mut(&mut self) -> &mut [Rgba32Gamma] {
        bytemuck::cast_slice_mut(&mut self.data)
    }

    /// Uploads the image to a new texture of the same size.
    pub fn create_texture(&self, context: &Context, config: &TextureConfig) -> Texture {
        Texture::new_with_data(context, config, self.size().cast_unit(), Self::FORMAT, &self.data)
    }
    /// Copies part of the image into `texture` and returns the destination's normalized texture coordinates.
    ///
    /// The pixels starting at `source` are written to `rect` in the texture (by default, the image's size at the
    /// texture's origin).
    pub fn write_to_texture(
        &self,
        context: &Context,
        source: ImagePoint,
        texture: &Texture,
        rect: Option<TextureRect>,
    ) -> UvRect {
        const BPP: u32 = 4;
        let rect = rect.unwrap_or(TextureRect::from_size(self.size().cast_unit()));
        let offset = (source.x + (source.y * self.size.width)) * BPP;
        texture.write_data(context, rect, &self.data, offset as u64, self.size.width * BPP);
        Uv::normalize(rect, texture.size())
    }
}
