//! Where icons come from: the host's icon provider, then the theme with the app's extensions.

use std::{collections::HashMap, rc::Rc};

use silica_layout::ScaleFactor;
use silica_theme::{IconImage, IconRole, Theme};

/// Icons that a host puts in front of the theme's, such as the icons of the user's freedesktop icon theme, which
/// `silica-wayland` provides. Install one with [`Gui::set_icon_provider`](crate::Gui::set_icon_provider).
///
/// An icon is looked up by its role's name and then each name it falls back to ([`IconRole::fallbacks`]). For each
/// name, the provider is asked before the theme, so a provider's icon replaces the theme's and the app's of the same
/// name, but an app's own icon (`myapp-frobnicate`) is found before a provider's icon of a shorter name (`myapp`, which
/// in an icon theme is the app's launcher icon). Whatever the provider lacks, the theme has: every icon in the app's
/// [`RoleSet`](crate::RoleSet) is checked to be in the theme, so the provider never has to have any.
///
/// Icons are drawn as templates in the foreground color, so a provider should only return symbolic icons, drawn in one
/// color: only their coverage is used, and a full-color icon would become a silhouette.
pub trait IconProvider {
    /// The icon named exactly `name` (without falling back along its dashes, which the GUI does), to be drawn `size`
    /// logical pixels square at `scale`, so `size` times `scale` physical pixels. `None` if the provider doesn't have
    /// it.
    ///
    /// The GUI keeps what this returns, found or not, until the provider or the theme is replaced, so it is called
    /// once for each name, size and scale.
    fn icon(&self, name: &str, size: u32, scale: ScaleFactor) -> Option<IconImage>;
}

/// The GUI's icon provider, and the icon it found for each role, size and scale, provider and theme together.
#[derive(Default)]
pub(crate) struct IconLookup {
    provider: Option<Rc<dyn IconProvider>>,
    found: HashMap<(IconRole, u32, u32), Option<IconImage>>,
}

impl IconLookup {
    pub fn provider(&self) -> Option<&Rc<dyn IconProvider>> {
        self.provider.as_ref()
    }
    pub fn set_provider(&mut self, provider: Option<Rc<dyn IconProvider>>) {
        self.provider = provider;
        self.clear();
    }
    /// Forgets the icons found, when the theme changes.
    pub fn clear(&mut self) {
        self.found.clear();
    }
    /// The icon for `role`, `size` logical pixels square at `scale`: for each name it falls back to, the provider's,
    /// then `theme`'s.
    pub fn find(&mut self, theme: &Theme, role: IconRole, size: u32, scale: ScaleFactor) -> Option<IconImage> {
        let provider = &self.provider;
        self.found
            .entry((role, size, scale.get().to_bits()))
            .or_insert_with(|| {
                role.fallbacks().find_map(|name| {
                    provider
                        .as_ref()
                        .and_then(|provider| provider.icon(name, size, scale))
                        .or_else(|| theme.icon_named(name).cloned())
                })
            })
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    /// A provider with one icon, which counts how often it is asked.
    struct OneIcon {
        name: &'static str,
        icon: IconImage,
        asked: Cell<u32>,
    }
    impl IconProvider for OneIcon {
        fn icon(&self, name: &str, _size: u32, _scale: ScaleFactor) -> Option<IconImage> {
            self.asked.set(self.asked.get() + 1);
            (name == self.name).then(|| self.icon.clone())
        }
    }

    #[test]
    fn providers_come_before_the_theme_for_each_name() {
        let svg =
            br#"<svg width="16" height="16" xmlns="http://www.w3.org/2000/svg"><rect width="8" height="8"/></svg>"#;
        let theme = Theme::light();
        let provided = IconImage::from_svg(svg).unwrap();
        let provider = Rc::new(OneIcon {
            name: "edit",
            icon: provided.clone(),
            asked: Cell::new(0),
        });
        let mut lookup = IconLookup::default();
        lookup.set_provider(Some(provider.clone()));
        let scale = ScaleFactor::identity();
        // The theme's edit-clear is found before the provider's edit.
        let clear = IconRole::new("edit-clear-all");
        assert_eq!(
            lookup.find(&theme, clear, 16, scale).as_ref(),
            theme.icon(IconRole::EDIT_CLEAR)
        );
        // The provider has no go-up, so the theme's is found, but it has edit, which the theme doesn't.
        assert_eq!(
            lookup.find(&theme, IconRole::GO_UP, 16, scale).as_ref(),
            theme.icon(IconRole::GO_UP)
        );
        assert_eq!(
            lookup.find(&theme, IconRole::new("edit-frobnicate"), 16, scale),
            Some(provided)
        );
        // Each role is looked up once for a size and scale.
        let asked = provider.asked.get();
        lookup.find(&theme, IconRole::GO_UP, 16, scale);
        assert_eq!(provider.asked.get(), asked);
        lookup.find(&theme, IconRole::GO_UP, 16, ScaleFactor::new(2.0));
        assert_eq!(provider.asked.get(), asked + 1);
    }
}
