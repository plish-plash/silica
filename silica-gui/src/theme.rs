use euclid::{Box2D, SideOffsets2D};
use silica_asset::Image;
pub use silica_theme::StandardTheme;
use silica_theme::{AtlasRect, ButtonVisual, NineSliceRect, Palette};
use silica_wgpu::{Uv, draw::*};

use crate::{
    Color, FontSystem, Physical, PhysicalRect, Rgba, ScaleFactor, Size, ToPhysical,
    render::{GuiRenderer, Quad},
    widget::{ButtonState, ButtonStyle},
};

/// Draws widgets and resolves semantic colors. A [`Gui`](crate::Gui) has one theme, shared by every widget.
///
/// Silica provides [`StandardTheme`] (from `silica-theme`), which is loaded from files. ARCHITECTURE.md plans to
/// replace the widget-specific methods here with typed roles, so that new widgets don't need new methods (ROADMAP Phase
/// 5).
pub trait Theme {
    /// The fonts that labels are measured and drawn with.
    fn font_system(&self) -> &FontSystem;
    /// The atlas image that [`GuiRenderer::draw_theme_quad`] draws from. The renderer uploads it to a texture the
    /// first time the [`Gui`](crate::Gui) renders, so a theme needs no GPU device.
    fn atlas(&self) -> &Image;
    /// The color for a semantic color. [`Color::Custom`] returns its own value.
    fn color(&self, color: Color) -> Rgba;
    /// The color of a button's text and icons in `state`. Not used by the built-in widgets yet.
    fn button_foreground_color(&self, state: ButtonState) -> Rgba;
    /// Draws a recessed track, such as behind a slider. Not used by the built-in widgets yet.
    fn draw_gutter(&self, renderer: &mut GuiRenderer, rect: PhysicalRect);
    /// Draws the arrow of a dropdown button, centered in `rect`.
    fn draw_dropdown_arrow(&self, renderer: &mut GuiRenderer, rect: PhysicalRect);
    /// Draws the frame and background of a text field, filling `rect`.
    fn draw_text_field(&self, renderer: &mut GuiRenderer, rect: PhysicalRect);
    /// Draws the highlight behind selected text, filling `rect`.
    fn draw_text_selection(&self, renderer: &mut GuiRenderer, rect: PhysicalRect);
    /// Draws a text field's caret, filling `rect`.
    fn draw_caret(&self, renderer: &mut GuiRenderer, rect: PhysicalRect);
    /// Draws the indicator that the widget in `rect` has keyboard focus, after the widget and its children.
    fn draw_focus_indicator(&self, renderer: &mut GuiRenderer, rect: PhysicalRect);
    /// Draws a button-like widget filling `rect`, for its style, toggled state and interaction state.
    fn draw_button(
        &self,
        renderer: &mut GuiRenderer,
        rect: PhysicalRect,
        style: ButtonStyle,
        toggled: bool,
        state: ButtonState,
    );
}

/// A nine-slice from the atlas, whose corners are drawn at `scale`.
///
/// The atlas is drawn magnified at scales above 1, so it is less sharp than at 1. Loading atlases made for other scales
/// is part of the new theme format (ROADMAP Phase 5).
fn nine_slice(atlas: &Image, rect: &NineSliceRect, scale: ScaleFactor) -> NineSlice<Physical> {
    let insets = rect.insets;
    let insets = SideOffsets2D::new(insets.top, insets.right, insets.bottom, insets.left);
    NineSlice::new(atlas.size().cast_unit(), rect.rect.cast_unit(), insets).scaled(scale.get())
}

fn state_color(palette: &Palette, color: Rgba, state: ButtonState) -> Rgba {
    match state {
        ButtonState::Normal => color,
        ButtonState::Hover => color * palette.highlight_modifier,
        ButtonState::Press => color * 0.9,
        ButtonState::Disable => color.mul_alpha(0.5),
    }
}

/// Draws `image` from the atlas at its own size in logical pixels, centered in `rect`.
fn draw_centered_image(
    theme: &StandardTheme,
    renderer: &mut GuiRenderer,
    image: AtlasRect,
    rect: Box2D<i32, Physical>,
) {
    let scale = renderer.scale();
    let size = Size::new(image.width() as i32, image.height() as i32).to_physical(scale);
    let atlas_size = theme.atlas().size().cast_unit();
    let mut uv = Uv::normalize(image.cast_unit(), atlas_size);
    if scale.get() != 1.0 {
        uv = half_texel_inside(uv, atlas_size);
    }
    renderer.draw_theme_quad(Quad {
        rect: Box2D::from_origin_and_size(rect.center() - (size / 2), size),
        uv,
        color: Rgba::WHITE,
    });
}

fn draw_button_visual(
    theme: &StandardTheme,
    visual: &ButtonVisual,
    renderer: &mut GuiRenderer,
    rect: Box2D<i32, Physical>,
    state: ButtonState,
) {
    let atlas = theme.atlas();
    let draw_with_fallback = |renderer: &mut GuiRenderer, ns: Option<&NineSliceRect>| {
        if let Some(ns) = ns {
            nine_slice(atlas, ns, renderer.scale()).draw(renderer, rect, Rgba::WHITE);
        } else {
            let color = state_color(theme.palette(), Rgba::WHITE, state);
            nine_slice(atlas, &visual.normal, renderer.scale()).draw(renderer, rect, color);
        }
    };
    match state {
        ButtonState::Normal => nine_slice(atlas, &visual.normal, renderer.scale()).draw(renderer, rect, Rgba::WHITE),
        ButtonState::Hover => draw_with_fallback(renderer, visual.hover.as_ref()),
        ButtonState::Press => draw_with_fallback(renderer, visual.press.as_ref()),
        ButtonState::Disable => draw_with_fallback(renderer, visual.disable.as_ref()),
    }
}

impl Theme for StandardTheme {
    fn font_system(&self) -> &FontSystem {
        StandardTheme::font_system(self)
    }
    fn atlas(&self) -> &Image {
        StandardTheme::atlas(self)
    }
    fn color(&self, color: Color) -> Rgba {
        let palette = self.palette();
        match color {
            Color::Background => palette.background_color,
            Color::Border => palette.border_color,
            Color::Gutter => palette.gutter_color,
            Color::Accent => palette.accent_color,
            Color::Foreground => palette.text_color,
            Color::Custom(rgba) => rgba,
        }
    }
    fn button_foreground_color(&self, state: ButtonState) -> Rgba {
        state_color(self.palette(), self.palette().text_color, state)
    }
    fn draw_text_field(&self, renderer: &mut GuiRenderer, rect: PhysicalRect) {
        // A flat fill in the gutter color inside a 1-pixel border, so that it doesn't look like a button. The theme
        // format has no text field visual yet (ROADMAP Phase 5).
        let palette = self.palette();
        renderer.draw_theme_quad(Quad {
            rect: rect.to_box2d(),
            uv: GuiRenderer::UV_WHITE,
            color: palette.gutter_color,
        });
        let width = 1.to_physical(renderer.scale());
        draw_border(
            renderer,
            rect.to_box2d().inner_box(SideOffsets2D::new_all_same(width)),
            SideOffsets2D::new_all_same(width),
            GuiRenderer::UV_WHITE,
            palette.border_color,
        );
    }
    fn draw_text_selection(&self, renderer: &mut GuiRenderer, rect: PhysicalRect) {
        renderer.draw_theme_quad(Quad {
            rect: rect.to_box2d(),
            uv: GuiRenderer::UV_WHITE,
            color: self.palette().accent_background_color,
        });
    }
    fn draw_caret(&self, renderer: &mut GuiRenderer, rect: PhysicalRect) {
        renderer.draw_theme_quad(Quad {
            rect: rect.to_box2d(),
            uv: GuiRenderer::UV_WHITE,
            color: self.palette().text_color,
        });
    }
    fn draw_focus_indicator(&self, renderer: &mut GuiRenderer, rect: PhysicalRect) {
        // A ring in the accent color just outside the widget. The theme format has no focus visual yet (ROADMAP
        // Phase 5).
        let width = 2.to_physical(renderer.scale());
        let color = self.palette().accent_color;
        draw_border(
            renderer,
            rect.to_box2d(),
            SideOffsets2D::new_all_same(width),
            GuiRenderer::UV_WHITE,
            color,
        );
    }
    fn draw_dropdown_arrow(&self, renderer: &mut GuiRenderer, rect: PhysicalRect) {
        draw_centered_image(self, renderer, *self.dropdown_arrow(), rect.to_box2d());
    }
    fn draw_gutter(&self, renderer: &mut GuiRenderer, rect: PhysicalRect) {
        nine_slice(self.atlas(), self.gutter(), renderer.scale()).draw(renderer, rect.to_box2d(), Rgba::WHITE);
    }
    fn draw_button(
        &self,
        renderer: &mut GuiRenderer,
        rect: PhysicalRect,
        style: ButtonStyle,
        toggled: bool,
        state: ButtonState,
    ) {
        let rect = rect.to_box2d();
        match style {
            ButtonStyle::Normal => {
                if toggled {
                    draw_button_visual(self, self.button_toggled(), renderer, rect, state);
                } else {
                    draw_button_visual(self, self.button(), renderer, rect, state);
                }
            }
            ButtonStyle::Confirm => draw_button_visual(self, self.button_confirm(), renderer, rect, state),
            ButtonStyle::Delete => draw_button_visual(self, self.button_delete(), renderer, rect, state),
            ButtonStyle::Flat => {
                let palette = self.palette();
                let color = if state == ButtonState::Hover || state == ButtonState::Press {
                    state_color(palette, palette.accent_background_color, state)
                } else {
                    palette.background_color
                };
                renderer.draw_theme_quad(Quad {
                    rect,
                    uv: GuiRenderer::UV_WHITE,
                    color,
                });
            }
            ButtonStyle::Tab => {
                if toggled {
                    nine_slice(self.atlas(), self.tab_active(), renderer.scale()).draw(renderer, rect, Rgba::WHITE);
                } else {
                    draw_button_visual(self, self.tab(), renderer, rect, state);
                }
            }
            ButtonStyle::Checkbox => {
                if toggled {
                    draw_button_visual(self, self.button_toggled(), renderer, rect, state);
                    draw_centered_image(self, renderer, *self.checkmark(), rect);
                } else {
                    draw_button_visual(self, self.button(), renderer, rect, state);
                }
            }
        };
    }
}
