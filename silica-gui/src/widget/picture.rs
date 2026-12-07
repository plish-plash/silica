use euclid::point2;
use silica_wgpu::{Texture, UvRect, wgpu};

use crate::*;

/// A symbolic icon from the theme, drawn in the foreground color, so that it dims on a disabled button as a label does.
///
/// It is decoration: assistive technology doesn't see it, because what it means is said by the widget it is in (an
/// icon-only button's name, for example) or the text next to it. It is [`MetricRole::ICON_SIZE`] square, and the icon
/// is drawn at its own size in the middle. Create one with [`Icon::builder`]; buttons show one with
/// [`Button::icon_builder`] or [`icon`](ButtonBuilder::<PushButton>::icon).
pub struct Icon {
    role: IconRole,
}

impl Icon {
    /// A builder for an icon showing `role`.
    pub fn builder(role: IconRole) -> IconBuilder {
        IconBuilder {
            node: Gui::node_builder().metric_style(MetricStyle::square(MetricRole::ICON_SIZE)),
            role,
        }
    }
}
impl Widget for Icon {
    fn draw(&mut self, context: &mut DrawContext) {
        let rect = context.area().content_rect;
        context.draw_icon(self.role, rect);
    }
    fn accessibility(
        &self,
        node: &mut accessibility::accesskit::Node,
        _context: &mut accessibility::AccessibilityContext,
    ) {
        node.set_hidden();
    }
}
impl WidgetId<Icon> {
    /// Shows another icon. Does nothing if the icon has been deleted.
    pub fn set_icon(&self, gui: &mut Gui, role: IconRole) {
        if let Some(icon) = gui.get_widget_mut(*self) {
            icon.role = role;
        }
    }
}

/// Builds an [`Icon`]. Create one with [`Icon::builder`].
#[must_use]
pub struct IconBuilder {
    node: NodeBuilder,
    role: IconRole,
}

impl IconBuilder {
    /// Creates the icon.
    pub fn build(self, gui: &mut Gui) -> WidgetId<Icon> {
        self.node.build_widget(gui, Icon { role: self.role })
    }
}
impl Builder for IconBuilder {
    fn node_builder(&mut self) -> &mut NodeBuilder {
        &mut self.node
    }
}

/// An image that is content, such as a photo, a thumbnail or an app's own artwork, drawn with its own colors.
///
/// Its natural size is the image's size, a pixel to a logical pixel, so it is drawn larger on high-resolution screens.
/// Offered less space, it shrinks to fit, keeping its proportions, and it is drawn as large as fits in its area, in the
/// middle. Assistive technology reads its alt text, unless it is decorative. Create one with [`Picture::builder`] or
/// [`Picture::decorative_builder`]. For the app's interface, such as on buttons, use an [`Icon`], which follows the
/// theme.
pub struct Picture {
    image: Image,
    /// What assistive technology reads for it, or `None` for a decorative picture, which it doesn't see.
    alt_text: Option<String>,
    /// The texture the image was uploaded to, and the format of the render target it was uploaded for.
    texture: Option<(wgpu::TextureFormat, Texture)>,
}

impl Picture {
    /// A builder for a picture showing `image`. `alt_text` is what assistive technology reads instead of it: what the
    /// picture shows, as far as it matters to the user.
    pub fn builder(image: Image, alt_text: &str) -> PictureBuilder {
        PictureBuilder {
            node: Gui::node_builder(),
            image,
            alt_text: Some(alt_text.to_string()),
        }
    }
    /// A builder for a decorative picture showing `image`, which assistive technology doesn't see, because it adds
    /// nothing a user of one would miss.
    pub fn decorative_builder(image: Image) -> PictureBuilder {
        PictureBuilder {
            node: Gui::node_builder(),
            image,
            alt_text: None,
        }
    }
    /// The image's size scaled down to fit `space`, keeping its proportions; or its natural `size` if that fits.
    fn fit(size: PhysicalSize, space: PhysicalSize) -> PhysicalSize {
        if size.width <= 0 || size.height <= 0 {
            return PhysicalSize::zero();
        }
        let scale = (space.width as f32 / size.width as f32)
            .min(space.height as f32 / size.height as f32)
            .min(1.0);
        (size.to_f32() * scale).round().to_i32()
    }
    /// The image's natural size in physical pixels at `scale`.
    fn natural_size(&self, scale: ScaleFactor) -> PhysicalSize {
        PhysicalSize::new(
            (self.image.width() as i32).to_physical(scale),
            (self.image.height() as i32).to_physical(scale),
        )
    }
}
impl Widget for Picture {
    fn measure(&mut self, available_space: PhysicalSizeLimit, context: &mut MeasureContext) -> PhysicalSize {
        let natural = self.natural_size(context.scale());
        let space = PhysicalSize::new(
            available_space.width.bound().unwrap_or(natural.width),
            available_space.height.bound().unwrap_or(natural.height),
        );
        Self::fit(natural, space)
    }
    fn draw(&mut self, context: &mut DrawContext) {
        let area = context.area().content_rect;
        // As large as fits, keeping its proportions, in the middle.
        let natural = PhysicalSize::new(self.image.width() as i32, self.image.height() as i32);
        let scale = (area.width() as f32 / natural.width.max(1) as f32)
            .min(area.height() as f32 / natural.height.max(1) as f32);
        let size = (natural.to_f32() * scale).round().to_i32();
        let rect = PhysicalRect::new(area.center() - size / 2, size);
        let renderer = context.renderer();
        let format = renderer.target_format();
        if self.texture.as_ref().is_none_or(|(uploaded, _)| *uploaded != format) {
            self.texture = Some((format, renderer.upload_image(&self.image)));
        }
        if let Some((_, texture)) = &self.texture {
            renderer.draw_quad(
                texture,
                render::Quad {
                    rect: rect.to_box2d(),
                    uv: UvRect::new(point2(0.0, 0.0), point2(1.0, 1.0)),
                    color: Rgba::WHITE,
                },
            );
        }
    }
    fn accessibility(
        &self,
        node: &mut accessibility::accesskit::Node,
        _context: &mut accessibility::AccessibilityContext,
    ) {
        match &self.alt_text {
            Some(alt_text) => {
                node.set_role(accessibility::accesskit::Role::Image);
                node.set_label(alt_text.as_str());
            }
            None => node.set_hidden(),
        }
    }
}
impl WidgetId<Picture> {
    /// Shows another image, which may have another size. Does nothing if the picture has been deleted.
    pub fn set_image(&self, gui: &mut Gui, image: Image) {
        if let Some(picture) = gui.get_widget_mut(*self) {
            picture.image = image;
            picture.texture = None;
            gui.request_layout(*self);
        }
    }
}

/// Builds a [`Picture`]. Create one with [`Picture::builder`] or [`Picture::decorative_builder`].
///
/// ```no_run
/// # use silica_gui::*;
/// # fn example(gui: &mut Gui, png: &[u8]) -> WidgetId<Picture> {
/// let image = Image::read(std::io::Cursor::new(png)).unwrap();
/// Picture::builder(image, "The view from the summit").build(gui)
/// # }
/// ```
#[must_use]
pub struct PictureBuilder {
    node: NodeBuilder,
    image: Image,
    alt_text: Option<String>,
}

impl PictureBuilder {
    /// Creates the picture.
    pub fn build(self, gui: &mut Gui) -> WidgetId<Picture> {
        let picture = Picture {
            image: self.image,
            alt_text: self.alt_text,
            texture: None,
        };
        self.node.build_widget(gui, picture)
    }
}
impl Builder for PictureBuilder {
    fn node_builder(&mut self) -> &mut NodeBuilder {
        &mut self.node
    }
}
