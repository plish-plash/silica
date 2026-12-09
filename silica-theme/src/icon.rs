//! Icon images: SVGs or bitmaps, rasterized at the size they are drawn as masks of their coverage.

use std::{
    fmt,
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};

use resvg::{tiny_skia, usvg};
use silica_asset::Image;

/// The image of an icon: an SVG or a bitmap, drawn as a template in the foreground color.
///
/// Only the image's coverage (its alpha) is used, so its colors don't matter: a symbolic icon from a freedesktop icon
/// theme, drawn in one color with classes for recoloring, works as it is. Themes have SVG icons, which are sharp at any
/// size and scale; a bitmap is scaled to the size it is drawn at.
///
/// Cloning is cheap: the image is shared. Each image created has an id of its own, which `silica-gui` keys its
/// rasterized icons by, and which two icons are equal by.
#[derive(Clone)]
pub struct IconImage {
    id: u64,
    source: Rc<Source>,
}

// One per icon, behind an `Rc`, so the size of the smaller variant doesn't matter.
#[allow(clippy::large_enum_variant)]
enum Source {
    Svg(usvg::Tree),
    Bitmap(Image),
}

/// The error from [`IconImage::from_svg`]: the data isn't an SVG that can be drawn.
#[derive(Debug)]
pub struct IconError {
    message: String,
}

impl fmt::Display for IconError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "invalid SVG icon: {}", self.message)
    }
}
impl std::error::Error for IconError {}

impl IconImage {
    /// Parses an SVG icon. Text in it isn't drawn, and neither are images it embeds or links to.
    ///
    /// # Errors
    ///
    /// Returns an error if `data` isn't an SVG, or it has no size.
    pub fn from_svg(data: &[u8]) -> Result<Self, IconError> {
        let tree =
            usvg::Tree::from_data(data, &usvg::Options::default(), &usvg::Resolvers::default()).map_err(|error| {
                IconError {
                    message: error.to_string(),
                }
            })?;
        Ok(Self::new(Source::Svg(tree)))
    }
    /// An icon from a bitmap, such as a PNG icon of a freedesktop icon theme, scaled to the size it is drawn at. Only
    /// its alpha is used.
    pub fn from_bitmap(image: Image) -> Self {
        Self::new(Source::Bitmap(image))
    }
    fn new(source: Source) -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        IconImage {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            source: Rc::new(source),
        }
    }
    /// The icon's id, which no other icon image created by this program has.
    pub fn id(&self) -> u64 {
        self.id
    }
    /// Draws the icon `size` pixels square: as large as fits, keeping its proportions, in the middle. The image is
    /// white, with the icon's coverage in alpha, so it can be drawn in any color. `None` if `size` is 0 or the bitmap
    /// is empty.
    pub fn rasterize(&self, size: u32) -> Option<Image> {
        let mut pixmap = tiny_skia::Pixmap::new(size, size)?;
        let (width, height) = match &*self.source {
            Source::Svg(tree) => (tree.size().width(), tree.size().height()),
            Source::Bitmap(image) => (image.width() as f32, image.height() as f32),
        };
        if !(width > 0.0 && height > 0.0) {
            return None;
        }
        let scale = size as f32 / width.max(height);
        let transform = tiny_skia::Transform::from_scale(scale, scale).post_translate(
            (size as f32 - width * scale) / 2.0,
            (size as f32 - height * scale) / 2.0,
        );
        match &*self.source {
            Source::Svg(tree) => resvg::render(tree, transform, &mut pixmap.as_mut()),
            Source::Bitmap(image) => {
                let mut source = tiny_skia::Pixmap::new(image.width() as u32, image.height() as u32)?;
                // White, premultiplied by the image's alpha.
                for (pixel, color) in source.pixels_mut().iter_mut().zip(image.color_data()) {
                    *pixel = tiny_skia::PremultipliedColorU8::from_rgba(color.a, color.a, color.a, color.a)
                        .expect("white premultiplied by its alpha is valid");
                }
                let paint = tiny_skia::PixmapPaint {
                    quality: tiny_skia::FilterQuality::Bicubic,
                    ..Default::default()
                };
                pixmap.draw_pixmap(0, 0, source.as_ref(), &paint, transform, None);
            }
        }
        let mut image = Image::new(size as usize, size as usize);
        for (out, pixel) in image.color_data_mut().iter_mut().zip(pixmap.pixels()) {
            let alpha = pixel.alpha();
            *out = silica_color::Rgba8Gamma {
                r: 255,
                g: 255,
                b: 255,
                a: alpha,
            };
        }
        Some(image)
    }
}

impl IconImage {
    /// Whether the icon is drawn in one color: every pixel it covers by more than half has the same color, give or take
    /// a little. Drawn as a template, such an icon loses nothing, so a provider of icons that may be in full color,
    /// such as the icons of an icon theme without `-symbolic` in their names, uses this to skip the others, which would
    /// become silhouettes. An SVG is drawn at twice its size to check.
    pub fn is_one_color(&self) -> bool {
        /// How far each channel may be from the first pixel's, out of 255.
        const TOLERANCE: u8 = 24;
        let pixmap = match &*self.source {
            Source::Svg(tree) => {
                let size = tree.size();
                let (width, height) = ((size.width() * 2.0).ceil() as u32, (size.height() * 2.0).ceil() as u32);
                let Some(mut pixmap) = tiny_skia::Pixmap::new(width, height) else {
                    return true;
                };
                resvg::render(tree, tiny_skia::Transform::from_scale(2.0, 2.0), &mut pixmap.as_mut());
                pixmap
            }
            Source::Bitmap(image) => {
                let Some(mut pixmap) = tiny_skia::Pixmap::new(image.width() as u32, image.height() as u32) else {
                    return true;
                };
                for (pixel, color) in pixmap.pixels_mut().iter_mut().zip(image.color_data()) {
                    *pixel = tiny_skia::ColorU8::from_rgba(color.r, color.g, color.b, color.a).premultiply();
                }
                pixmap
            }
        };
        let mut covered = pixmap
            .pixels()
            .iter()
            .filter(|pixel| pixel.alpha() > 128)
            .map(|pixel| pixel.demultiply());
        let Some(first) = covered.next() else {
            return true;
        };
        covered.all(|color| {
            [
                (color.red(), first.red()),
                (color.green(), first.green()),
                (color.blue(), first.blue()),
            ]
            .into_iter()
            .all(|(a, b)| a.abs_diff(b) <= TOLERANCE)
        })
    }
}

impl PartialEq for IconImage {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}
impl Eq for IconImage {}
impl fmt::Debug for IconImage {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let kind = match &*self.source {
            Source::Svg(_) => "svg",
            Source::Bitmap(_) => "bitmap",
        };
        write!(f, "IconImage({kind} #{})", self.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A red rectangle twice as wide as it is tall.
    const WIDE: &[u8] = br#"<svg width="16" height="8" xmlns="http://www.w3.org/2000/svg">
        <rect width="16" height="8" fill="red"/></svg>"#;

    #[test]
    fn rasterized_as_coverage_and_centered() {
        let icon = IconImage::from_svg(WIDE).unwrap();
        let image = icon.rasterize(32).unwrap();
        assert_eq!((image.width(), image.height()), (32, 32));
        let pixel = |x: usize, y: usize| image.color_data()[y * 32 + x];
        // A 2:1 image fills the width, and is centered vertically: 8 rows empty above and below.
        assert_eq!(pixel(0, 7).a, 0);
        assert_eq!(
            pixel(0, 8),
            silica_color::Rgba8Gamma {
                r: 255,
                g: 255,
                b: 255,
                a: 255
            }
        );
        assert_eq!(pixel(31, 23).a, 255);
        assert_eq!(pixel(31, 24).a, 0);
        assert!(icon.rasterize(0).is_none());
    }

    #[test]
    fn bitmaps_are_scaled() {
        let mut bitmap = Image::new(2, 2);
        for pixel in bitmap.color_data_mut() {
            pixel.a = 255;
        }
        let icon = IconImage::from_bitmap(bitmap);
        let image = icon.rasterize(8).unwrap();
        assert_eq!(image.color_data()[4 * 8 + 4].a, 255);
    }

    #[test]
    fn colors_are_counted() {
        let svg = |body: &str| {
            let svg = format!(r#"<svg width="16" height="16" xmlns="http://www.w3.org/2000/svg">{body}</svg>"#);
            IconImage::from_svg(svg.as_bytes()).unwrap()
        };
        // Anti-aliased edges don't count as another color.
        assert!(
            svg(r##"<circle cx="8" cy="8" r="5" fill="#444"/><circle cx="3" cy="3" r="2" fill="#444"/>"##)
                .is_one_color()
        );
        assert!(
            !svg(r##"<rect width="8" height="16" fill="#444"/><rect x="8" width="8" height="16" fill="#4285f4"/>"##)
                .is_one_color()
        );
        // Classes recolor a symbolic icon, which is one color however its style sheet colors it.
        let styled = r##"<style>.ColorScheme-Text { color:#444444; }</style>
            <path style="fill:currentColor" class="ColorScheme-Text" d="M2,2 H14 V14 H2 Z"/>"##;
        assert!(svg(styled).is_one_color());
        assert!(svg("").is_one_color());
    }

    #[test]
    fn invalid_svgs_are_errors() {
        assert!(IconImage::from_svg(b"not an svg").is_err());
        let a = IconImage::from_svg(WIDE).unwrap();
        assert_ne!(a, IconImage::from_svg(WIDE).unwrap());
        assert_eq!(a, a.clone());
    }
}
