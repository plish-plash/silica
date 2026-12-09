//! The icons of the user's freedesktop icon theme, as the GUIs' icon provider.

use std::{cell::RefCell, collections::HashMap, fs::File, io::BufReader, path::PathBuf, sync::Arc};

use icon::{FileType, Icons, Theme};
use silica_gui::{IconImage, IconProvider, Image, ScaleFactor};

/// The symbolic icons of an installed icon theme (the freedesktop icon theme specification), found with the `icon`
/// crate, which follows the theme's inheritance down to `hicolor`.
///
/// For each name, it looks for `name-symbolic`, then `name` if that icon is drawn in one color
/// ([`IconImage::is_one_color`]): GUIs draw icons as templates in the foreground color, so a full-color icon would
/// become a silhouette, and the theme's icon is used instead. Only the coverage of an icon is used, so the colors and
/// recoloring classes of symbolic icons don't matter.
pub(crate) struct SystemIcons {
    theme: Arc<Theme>,
    /// Each file loaded so far, shared by every window: `None` if it couldn't be read or isn't drawn in one color.
    loaded: RefCell<HashMap<PathBuf, Option<IconImage>>>,
}

impl SystemIcons {
    /// The icon theme with the internal name (its directory's name) `name`, such as `Adwaita` or `Papirus`. Looks for
    /// the installed themes in the standard directories, so a theme installed since the last call is found. `None`,
    /// with a warning, if it isn't installed.
    pub fn new(name: &str) -> Option<Self> {
        Self::from_icons(&Icons::new(), name)
    }
    /// The icon theme `name` among `icons`.
    fn from_icons(icons: &Icons, name: &str) -> Option<Self> {
        let Some(theme) = icons.theme(name) else {
            log::warn!("the icon theme {name} isn't installed, so only the app's own icons are shown");
            return None;
        };
        Some(SystemIcons {
            theme,
            loaded: RefCell::default(),
        })
    }
    /// The icon in `path`, if it can be read and, unless it is `symbolic`, is drawn in one color.
    fn load(&self, path: PathBuf, file_type: FileType, symbolic: bool) -> Option<IconImage> {
        self.loaded
            .borrow_mut()
            .entry(path)
            .or_insert_with_key(|path| {
                let icon = match file_type {
                    FileType::Svg => {
                        let data = std::fs::read(path).ok()?;
                        IconImage::from_svg(&data)
                            .inspect_err(|error| log::warn!("can't use the icon {}: {error}", path.display()))
                            .ok()?
                    }
                    FileType::Png => {
                        let file = File::open(path).ok()?;
                        let image = Image::read(BufReader::new(file))
                            .inspect_err(|error| log::warn!("can't use the icon {}: {error}", path.display()))
                            .ok()?;
                        IconImage::from_bitmap(image)
                    }
                    FileType::Xpm => return None,
                };
                (symbolic || icon.is_one_color()).then_some(icon)
            })
            .clone()
    }
}

impl IconProvider for SystemIcons {
    fn icon(&self, name: &str, size: u32, scale: ScaleFactor) -> Option<IconImage> {
        // Icon themes have whole scales: at a fractional one, the next larger is scaled down.
        let scale = (scale.get().ceil() as u32).max(1);
        let symbolic = format!("{name}-symbolic");
        [(symbolic.as_str(), true), (name, false)]
            .into_iter()
            .find_map(|(name, symbolic)| {
                let file = self.theme.find_icon(name, size, scale)?;
                self.load(file.path().to_owned(), file.file_type(), symbolic)
            })
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use icon::IconSearch;

    use super::*;

    fn svg(color: &str, second: Option<&str>) -> String {
        let second = second.map_or(String::new(), |color| {
            format!(r#"<rect x="8" width="8" height="16" fill="{color}"/>"#)
        });
        let first = format!(r#"<rect width="8" height="16" fill="{color}"/>"#);
        format!(r#"<svg width="16" height="16" xmlns="http://www.w3.org/2000/svg">{first}{second}</svg>"#)
    }

    /// Writes a small icon theme named `SilicaTest` in `root`.
    fn write_theme(root: &Path) {
        let theme = root.join("SilicaTest");
        let index = "[Icon Theme]\nName=Silica test\nDirectories=16x16/actions,symbolic/actions\n\n\
                     [16x16/actions]\nSize=16\nType=Fixed\n\n\
                     [symbolic/actions]\nSize=16\nMinSize=8\nMaxSize=512\nType=Scalable\n";
        let files = [
            ("index.theme", index.to_string()),
            // A symbolic icon is used whatever its colors, and before the full-color one of the same name.
            ("symbolic/actions/both-symbolic.svg", svg("#444", Some("#f44336"))),
            ("16x16/actions/both.svg", svg("#444", Some("#4285f4"))),
            // Without a symbolic icon, a plain one is used only if it is one color.
            ("16x16/actions/plain.svg", svg("#444", None)),
            ("16x16/actions/colorful.svg", svg("#444", Some("#4285f4"))),
            ("16x16/actions/broken.svg", "not an svg".to_string()),
        ];
        for (path, contents) in files {
            let path = theme.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, contents).unwrap();
        }
    }

    #[test]
    fn symbolic_and_one_color_icons_only() {
        let root = std::env::temp_dir().join(format!("silica-icon-theme-{}", std::process::id()));
        write_theme(&root);
        let icons = IconSearch::new_from(vec![root.clone()]).search().icons();
        let result = std::panic::catch_unwind(|| {
            assert!(SystemIcons::from_icons(&icons, "NotInstalled").is_none());
            let theme = SystemIcons::from_icons(&icons, "SilicaTest").unwrap();
            let find = |name| theme.icon(name, 16, ScaleFactor::new(1.5));
            let both = find("both").unwrap();
            assert!(!both.is_one_color(), "the symbolic icon is found first");
            assert!(find("plain").is_some());
            assert!(find("colorful").is_none());
            assert!(find("broken").is_none());
            assert!(find("missing").is_none());
            // Each file is loaded once.
            assert_eq!(find("both"), Some(both));
        });
        std::fs::remove_dir_all(&root).unwrap();
        if let Err(panic) = result {
            std::panic::resume_unwind(panic);
        }
    }
}
