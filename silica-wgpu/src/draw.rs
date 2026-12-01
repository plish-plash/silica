//! Turning rectangles into textured quads: borders and nine-slices.
//!
//! Everything here draws through the [`DrawQuad`] trait, so it works with any renderer (and in tests).

use euclid::{Box2D, SideOffsets2D, point2, vec2};
use silica_color::Rgba;

use crate::{Texture, TextureRect, TextureSize, Uv, UvRect};

/// Corner accessors for [`euclid::Box2D`].
pub trait RectExt<T, U> {
    /// The corner with the smallest x and y.
    fn top_left(&self) -> euclid::Point2D<T, U>;
    /// The corner with the largest x and smallest y.
    fn top_right(&self) -> euclid::Point2D<T, U>;
    /// The corner with the smallest x and largest y.
    fn bottom_left(&self) -> euclid::Point2D<T, U>;
    /// The corner with the largest x and y.
    fn bottom_right(&self) -> euclid::Point2D<T, U>;
}

impl<T, U> RectExt<T, U> for euclid::Box2D<T, U>
where
    T: Copy,
{
    fn top_left(&self) -> euclid::Point2D<T, U> {
        self.min
    }
    fn top_right(&self) -> euclid::Point2D<T, U> {
        point2(self.max.x, self.min.y)
    }
    fn bottom_left(&self) -> euclid::Point2D<T, U> {
        point2(self.min.x, self.max.y)
    }
    fn bottom_right(&self) -> euclid::Point2D<T, U> {
        self.max
    }
}

/// Something that can draw a textured, tinted rectangle.
pub trait DrawQuad<T, U> {
    /// Draws `rect`, sampling the texture at `uv` and multiplying the result by `color`.
    fn draw_quad(&mut self, rect: Box2D<T, U>, uv: UvRect, color: Rgba);
}

/// Draws a border of the given widths just **outside** `rect`, as up to four quads.
///
/// Sides with a width of zero are skipped, and nothing is drawn if `rect` is empty. The corners are covered by the top
/// and bottom quads.
pub fn draw_border<U>(
    drawer: &mut impl DrawQuad<i32, U>,
    mut rect: Box2D<i32, U>,
    border: SideOffsets2D<i32, U>,
    uv: UvRect,
    color: Rgba,
) {
    if rect.is_empty() {
        return;
    }
    rect = rect.outer_box(border);
    let tl = rect.top_left();
    let tr = rect.top_right();
    let bl = rect.bottom_left();
    let br = rect.bottom_right();
    if border.top > 0 {
        drawer.draw_quad(Box2D::new(tl, tr + vec2(0, border.top)), uv, color);
    }
    if border.bottom > 0 {
        drawer.draw_quad(Box2D::new(bl - vec2(0, border.bottom), br), uv, color);
    }
    if border.left > 0 {
        drawer.draw_quad(Box2D::new(tl, bl + vec2(border.left, 0)), uv, color);
    }
    if border.right > 0 {
        drawer.draw_quad(Box2D::new(tr - vec2(border.right, 0), br), uv, color);
    }
}

/// An image that stretches to any size without distorting its corners.
///
/// The image is split by its insets into a 3x3 grid. When it is drawn, the corners keep their size, the edges stretch
/// along one axis, and the center stretches along both. The target rectangle should be at least as large as the
/// insets.
#[derive(Clone, Copy)]
pub struct NineSlice<U> {
    uv_outer: UvRect,
    uv_inner: UvRect,
    insets: SideOffsets2D<i32, U>,
}

impl<U> NineSlice<U> {
    /// Creates a nine-slice from the texel rectangle `rect` in a texture of `texture_size`, with `insets` (in texels)
    /// marking the size of the corners.
    pub fn new(texture_size: TextureSize, rect: TextureRect, insets: SideOffsets2D<u32, Texture>) -> Self {
        let uv_outer = Uv::normalize(rect, texture_size);
        let uv_inner = Uv::normalize(rect.inner_box(insets), texture_size);
        NineSlice {
            uv_outer,
            uv_inner,
            insets: SideOffsets2D::new(
                insets.top as i32,
                insets.right as i32,
                insets.bottom as i32,
                insets.left as i32,
            ),
        }
    }
    /// Draws the nine-slice stretched over `rect`, tinted with `color`.
    pub fn draw(&self, drawer: &mut impl DrawQuad<i32, U>, rect: Box2D<i32, U>, color: Rgba) {
        let rect_center = rect.inner_box(self.insets);
        drawer.draw_quad(
            Box2D::new(rect.min, rect_center.min),
            UvRect::new(self.uv_outer.min, self.uv_inner.min),
            color,
        );
        drawer.draw_quad(
            Box2D::new(point2(rect_center.min.x, rect.min.y), rect_center.top_right()),
            UvRect::new(
                point2(self.uv_inner.min.x, self.uv_outer.min.y),
                self.uv_inner.top_right(),
            ),
            color,
        );
        drawer.draw_quad(
            Box2D::new(
                point2(rect_center.max.x, rect.min.y),
                point2(rect.max.x, rect_center.min.y),
            ),
            UvRect::new(
                point2(self.uv_inner.max.x, self.uv_outer.min.y),
                point2(self.uv_outer.max.x, self.uv_inner.min.y),
            ),
            color,
        );
        drawer.draw_quad(
            Box2D::new(point2(rect.min.x, rect_center.min.y), rect_center.bottom_left()),
            UvRect::new(
                point2(self.uv_outer.min.x, self.uv_inner.min.y),
                self.uv_inner.bottom_left(),
            ),
            color,
        );
        drawer.draw_quad(
            Box2D::new(rect_center.min, rect_center.max),
            UvRect::new(self.uv_inner.min, self.uv_inner.max),
            color,
        );
        drawer.draw_quad(
            Box2D::new(rect_center.top_right(), point2(rect.max.x, rect_center.max.y)),
            UvRect::new(
                self.uv_inner.top_right(),
                point2(self.uv_outer.max.x, self.uv_inner.max.y),
            ),
            color,
        );
        drawer.draw_quad(
            Box2D::new(
                point2(rect.min.x, rect_center.max.y),
                point2(rect_center.min.x, rect.max.y),
            ),
            UvRect::new(
                point2(self.uv_outer.min.x, self.uv_inner.max.y),
                point2(self.uv_inner.min.x, self.uv_outer.max.y),
            ),
            color,
        );
        drawer.draw_quad(
            Box2D::new(rect_center.bottom_left(), point2(rect_center.max.x, rect.max.y)),
            UvRect::new(
                self.uv_inner.bottom_left(),
                point2(self.uv_inner.max.x, self.uv_outer.max.y),
            ),
            color,
        );
        drawer.draw_quad(
            Box2D::new(rect_center.max, rect.max),
            UvRect::new(self.uv_inner.max, self.uv_outer.max),
            color,
        );
    }
    /// Draws only the top and middle rows of the nine-slice, with the middle row stretched to the bottom of `rect`.
    ///
    /// This is for shapes that are open at the bottom, such as an active tab joining the panel below it.
    pub fn draw_top(&self, drawer: &mut impl DrawQuad<i32, U>, rect: Box2D<i32, U>, color: Rgba) {
        let rect_center = rect.inner_box(self.insets);
        drawer.draw_quad(
            Box2D::new(rect.min, rect_center.min),
            UvRect::new(self.uv_outer.min, self.uv_inner.min),
            color,
        );
        drawer.draw_quad(
            Box2D::new(point2(rect_center.min.x, rect.min.y), rect_center.top_right()),
            UvRect::new(
                point2(self.uv_inner.min.x, self.uv_outer.min.y),
                self.uv_inner.top_right(),
            ),
            color,
        );
        drawer.draw_quad(
            Box2D::new(
                point2(rect_center.max.x, rect.min.y),
                point2(rect.max.x, rect_center.min.y),
            ),
            UvRect::new(
                point2(self.uv_inner.max.x, self.uv_outer.min.y),
                point2(self.uv_outer.max.x, self.uv_inner.min.y),
            ),
            color,
        );
        drawer.draw_quad(
            Box2D::new(
                point2(rect.min.x, rect_center.min.y),
                point2(rect_center.min.x, rect.max.y),
            ),
            UvRect::new(
                point2(self.uv_outer.min.x, self.uv_inner.min.y),
                self.uv_inner.bottom_left(),
            ),
            color,
        );
        drawer.draw_quad(
            Box2D::new(rect_center.min, point2(rect_center.max.x, rect.max.y)),
            UvRect::new(self.uv_inner.min, self.uv_inner.max),
            color,
        );
        drawer.draw_quad(
            Box2D::new(rect_center.top_right(), rect.max),
            UvRect::new(
                self.uv_inner.top_right(),
                point2(self.uv_outer.max.x, self.uv_inner.max.y),
            ),
            color,
        );
    }
}
