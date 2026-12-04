//! Fonts: the font system that text is shaped with, and, with the `system` feature, the system's fonts.

#[cfg(feature = "system")]
use std::collections::HashSet;
use std::{cell::RefCell, rc::Rc};

use cosmic_text::fontdb;
use silica_asset::{AssetError, AssetSource};

/// No fallback families by name. For characters the text's family lacks, cosmic-text tries every loaded face, and the
/// loaded faces are the theme's own and the system fonts loaded for missing characters
/// ([`FontSystem::load_fallbacks`]). cosmic-text's platform lists would only reorder those by their names.
struct NoFallback;

impl cosmic_text::Fallback for NoFallback {
    fn common_fallback(&self) -> &[&'static str] {
        &[]
    }
    fn forbidden_fallback(&self) -> &[&'static str] {
        &[]
    }
    fn script_fallback(&self, _script: unicode_script::Script, _locale: &str) -> &[&'static str] {
        &[]
    }
}

/// Access to the fonts installed on the system, through fontconfig on Linux, DirectWrite on Windows and Core Text on
/// macOS.
///
/// A host that wants system fonts creates one and loads its themes with it ([`Theme::load_with`](crate::Theme::load_with),
/// [`Themes::built_in_with`](crate::Themes::built_in_with)). Those themes can then name system font families, and text
/// falls back to system fonts for characters the theme's fonts lack (such as CJK or emoji). Only the fonts that are
/// needed are loaded: the families a theme names, and one font for each script that text needs.
///
/// It can only be created with the `system` feature of `silica-theme`. Without it, nothing in silica touches the
/// system's fonts, which embedded apps such as games rely on (ARCHITECTURE.md, Theming).
///
/// Cloning is cheap and shares the same fonts.
#[derive(Clone)]
pub struct SystemFonts {
    #[cfg(feature = "system")]
    inner: Rc<RefCell<system::Inner>>,
    #[cfg(not(feature = "system"))]
    never: std::convert::Infallible,
}

/// The fonts of a font system that aren't loaded yet: the system fonts, and what has been checked and loaded from
/// them.
#[cfg(feature = "system")]
struct Fallback {
    system: SystemFonts,
    /// The language of the user's locale, which fonts for some scripts depend on (Chinese and Japanese, for example).
    language: Option<fontique::Language>,
    /// The characters already checked, so each is looked for once.
    checked: HashSet<char>,
    /// The system font files in the database.
    loaded: Loaded,
}

/// The system fonts loaded into a database, by file and index in it, so that each is loaded once.
#[derive(Default)]
struct Loaded(#[cfg(feature = "system")] HashSet<(fontique::SourceId, u32)>);

/// A font database being filled, before it becomes a [`FontSystem`].
#[derive(Default)]
pub(crate) struct FontLoader {
    pub db: fontdb::Database,
    loaded: Loaded,
}

impl FontLoader {
    /// Loads the font files at `paths` in `asset_source`.
    pub fn load_assets<'a, S: AssetSource>(
        &mut self,
        asset_source: &mut S,
        paths: impl IntoIterator<Item = &'a str>,
    ) -> Result<(), AssetError> {
        for path in paths {
            self.db.load_font_data(silica_asset::load_bytes(asset_source, path)?);
        }
        Ok(())
    }
    /// Loads the faces of the system family `name` from `system_fonts`, the one closest to each of `weights`. `name`
    /// can also be a generic family: `sans-serif`, `serif`, `monospace`, `system-ui`, `emoji`, ...
    ///
    /// Returns `false` if no such family is installed.
    pub fn load_system_family(&mut self, system_fonts: &SystemFonts, name: &str, weights: &[u16]) -> bool {
        #[cfg(feature = "system")]
        return system_fonts
            .inner
            .borrow_mut()
            .load_family(&mut self.db, &mut self.loaded.0, name, weights);
        #[cfg(not(feature = "system"))]
        {
            let _ = (name, weights);
            match system_fonts.never {}
        }
    }
    /// Makes the family of the first face the default sans-serif family, which text is drawn in unless it names
    /// another, so that its weights are matched within that family. Then makes the font system, which loads fonts
    /// from `system_fonts` for characters that the loaded fonts lack.
    pub fn finish(mut self, system_fonts: Option<&SystemFonts>) -> FontSystem {
        let family = self
            .db
            .faces()
            .next()
            .and_then(|face| face.families.first())
            .map(|(name, _)| name.clone());
        if let Some(family) = family {
            self.db.set_sans_serif_family(family);
        }
        FontSystem::with_system_fonts(self.db, self.loaded, system_fonts)
    }
}

struct Inner {
    text: RefCell<cosmic_text::FontSystem>,
    #[cfg(feature = "system")]
    fallback: Option<RefCell<Fallback>>,
}

/// A shared handle to a font system: the loaded fonts and the shaping caches.
///
/// Cloning is cheap and shares the same fonts. The theme owns the font system, and every label keeps a handle.
///
/// Text should be passed to [`load_fallbacks`](Self::load_fallbacks) before it is shaped, so that fonts for its
/// characters are loaded if the host enabled system fonts.
#[derive(Clone)]
pub struct FontSystem(Rc<Inner>);

impl FontSystem {
    /// The user's locale (for example `en-US`), used for text shaping. Falls back to `en-US`, with a warning, if it
    /// can't be found.
    pub fn get_system_locale() -> String {
        sys_locale::get_locale().unwrap_or_else(|| {
            log::warn!("failed to get system locale, falling back to en-US");
            "en-US".to_string()
        })
    }
    /// Creates a font system with the fonts in `db` and the user's locale. System fonts are not loaded.
    pub fn new(db: fontdb::Database) -> Self {
        Self::with_system_fonts(db, Loaded::default(), None)
    }
    fn with_system_fonts(db: fontdb::Database, loaded: Loaded, system_fonts: Option<&SystemFonts>) -> Self {
        let locale = Self::get_system_locale();
        #[cfg(feature = "system")]
        let fallback = system_fonts.map(|system| {
            RefCell::new(Fallback {
                system: system.clone(),
                language: fontique::Language::parse(&locale).ok(),
                checked: HashSet::new(),
                loaded,
            })
        });
        #[cfg(not(feature = "system"))]
        let _ = (system_fonts, loaded);
        let text = cosmic_text::FontSystem::new_with_locale_and_db_and_fallback(locale, db, NoFallback);
        FontSystem(Rc::new(Inner {
            text: RefCell::new(text),
            #[cfg(feature = "system")]
            fallback,
        }))
    }
    /// Creates a font system with the fonts loaded from `paths` in `asset_source`. The family of the first font is
    /// the default sans-serif family, which text is drawn in unless it names another, so that its weights are matched
    /// within that family.
    pub fn with_font_assets<'a, S: AssetSource>(
        asset_source: &mut S,
        paths: impl IntoIterator<Item = &'a str>,
    ) -> Result<Self, AssetError> {
        let mut loader = FontLoader::default();
        loader.load_assets(asset_source, paths)?;
        Ok(loader.finish(None))
    }
    /// Borrows the font system mutably.
    ///
    /// # Panics
    ///
    /// Panics if it is already borrowed.
    pub fn borrow_mut(&self) -> std::cell::RefMut<'_, cosmic_text::FontSystem> {
        self.0.text.borrow_mut()
    }
    /// Loads system fonts for the characters of `text` that the loaded fonts lack, if the font system has system fonts
    /// (see [`SystemFonts`]); otherwise does nothing. Call it with text before shaping it, so that the fonts are there
    /// when it is shaped. Each character is only looked for once, so calling it again with the same text is cheap.
    ///
    /// # Panics
    ///
    /// Panics if the font system is borrowed ([`borrow_mut`](Self::borrow_mut)).
    pub fn load_fallbacks(&self, text: &str) {
        #[cfg(feature = "system")]
        if let Some(fallback) = &self.0.fallback {
            fallback.borrow_mut().load(&mut self.0.text.borrow_mut(), text);
        }
        #[cfg(not(feature = "system"))]
        let _ = text;
    }
}

impl SystemFonts {
    /// Connects to the system's fonts.
    ///
    /// This is quick on Linux and Windows, where the system keeps an index of its fonts. On macOS it reads every
    /// installed font, so it takes longer the more fonts are installed. Create one and share it (cloning is cheap).
    #[cfg(feature = "system")]
    #[allow(
        clippy::new_without_default,
        reason = "creating one reaches the system, so it should be explicit"
    )]
    pub fn new() -> Self {
        SystemFonts {
            inner: Rc::new(RefCell::new(system::Inner::new())),
        }
    }
}

#[cfg(feature = "system")]
impl Fallback {
    /// Loads fonts for the characters of `text` that no face in `font_system` covers.
    fn load(&mut self, font_system: &mut cosmic_text::FontSystem, text: &str) {
        for c in text.chars() {
            if c.is_control() || c.is_whitespace() || !self.checked.insert(c) || covers(font_system, c) {
                continue;
            }
            let loaded = self.system.inner.borrow_mut().load_fallback(
                font_system,
                &mut self.loaded.0,
                c,
                self.language.as_ref(),
            );
            if !loaded {
                log::debug!("no system font has the character {c:?} (U+{:04X})", c as u32);
            }
        }
    }
}

/// Whether a face in `font_system` has a glyph for `c`.
#[cfg(feature = "system")]
fn covers(font_system: &mut cosmic_text::FontSystem, c: char) -> bool {
    let mut buffer = [0; 4];
    let c = &*c.encode_utf8(&mut buffer);
    let ids: Vec<fontdb::ID> = font_system.db().faces().map(|face| face.id).collect();
    ids.into_iter()
        .any(|id| font_system.get_font_supported_codepoints_in_word(id, fontdb::Weight::NORMAL, c) == Some(1))
}

#[cfg(feature = "system")]
mod system {
    use std::{collections::HashSet, sync::Arc};

    use cosmic_text::fontdb;
    use fontique::{
        Collection, CollectionOptions, FallbackKey, FamilyId, FontInfo, FontStyle, FontWeight, FontWidth,
        GenericFamily, Language, Script, SourceCache, SourceId,
    };
    use unicode_script::UnicodeScript;

    /// The system's fonts, and which of them have been loaded into a font system.
    pub(super) struct Inner {
        collection: Collection,
        cache: SourceCache,
    }

    impl Inner {
        pub fn new() -> Self {
            Inner {
                collection: Collection::new(CollectionOptions {
                    shared: false,
                    system_fonts: true,
                }),
                cache: SourceCache::default(),
            }
        }
        /// The family `name`, or the first family of the generic family `name`.
        fn family_id(&mut self, name: &str) -> Option<FamilyId> {
            match GenericFamily::parse(name) {
                Some(generic) => self.collection.generic_families(generic).next(),
                None => self.collection.family_id(name),
            }
        }
        pub fn load_family(
            &mut self,
            db: &mut fontdb::Database,
            loaded: &mut HashSet<(SourceId, u32)>,
            name: &str,
            weights: &[u16],
        ) -> bool {
            let Some(family) = self.family_id(name).and_then(|id| self.collection.family(id)) else {
                return false;
            };
            let mut found = false;
            for weight in weights {
                if let Some(font) = family.match_font(
                    FontWidth::NORMAL,
                    FontStyle::Normal,
                    FontWeight::new(*weight as f32),
                    false,
                ) {
                    found |= self.load_font(db, loaded, font, None);
                }
            }
            found
        }
        /// Loads the file of `font` into `db` if it has a glyph for `c` (or `c` is `None`), unless it is in `loaded`.
        /// Returns whether the font is in `db` now.
        fn load_font(
            &mut self,
            db: &mut fontdb::Database,
            loaded: &mut HashSet<(SourceId, u32)>,
            font: &FontInfo,
            c: Option<char>,
        ) -> bool {
            let Some(data) = font.load(Some(&mut self.cache)) else {
                return false;
            };
            if let Some(c) = c {
                let has_glyph = font
                    .charmap_index()
                    .charmap(data.as_ref())
                    .is_some_and(|charmap| charmap.map(c).is_some_and(|glyph| glyph != 0));
                if !has_glyph {
                    return false;
                }
            }
            if loaded.insert((font.source().id(), font.index())) {
                log::debug!("loading the system font {:?}", font.source().kind());
                // A collection file holds several fonts, and fontdb loads them all. Only the one that was matched is
                // kept: the others (other languages' versions of CJK fonts, for example) would be matched as well.
                for (index, id) in db
                    .load_font_source(fontdb::Source::Binary(Arc::new(data)))
                    .into_iter()
                    .enumerate()
                {
                    if index as u32 != font.index() {
                        db.remove_face(id);
                    }
                }
            }
            true
        }
        /// Loads a font that has a glyph for `c`: the system's fallback for its script and `language`, or else a font
        /// of the generic families. Returns whether one was found.
        pub fn load_fallback(
            &mut self,
            font_system: &mut cosmic_text::FontSystem,
            loaded: &mut HashSet<(SourceId, u32)>,
            c: char,
            language: Option<&Language>,
        ) -> bool {
            let mut candidates: Vec<FamilyId> = Vec::new();
            let script = c.script();
            if !matches!(
                script,
                unicode_script::Script::Common | unicode_script::Script::Inherited | unicode_script::Script::Unknown
            ) && let Ok(script) = Script::parse(script.short_name())
            {
                candidates.extend(self.collection.fallback_families(FallbackKey::new(script, language)));
            }
            // Symbols and emoji have no script of their own. On Linux, the generic families are fontconfig's sorted
            // lists, so they reach every font it would fall back to. The emoji family comes first for the emoji
            // blocks: it is near the end of the others, and finding it there means opening every family before it.
            let generics = if ('\u{1F000}'..='\u{1FAFF}').contains(&c) {
                [GenericFamily::Emoji, GenericFamily::SansSerif, GenericFamily::SystemUi]
            } else {
                [GenericFamily::SansSerif, GenericFamily::Emoji, GenericFamily::SystemUi]
            };
            for generic in generics {
                candidates.extend(self.collection.generic_families(generic));
            }
            let mut seen = HashSet::new();
            for id in candidates {
                if !seen.insert(id) {
                    continue;
                }
                let Some(family) = self.collection.family(id) else {
                    continue;
                };
                let font = family
                    .match_font(FontWidth::NORMAL, FontStyle::Normal, FontWeight::NORMAL, false)
                    .or(family.default_font());
                if let Some(font) = font
                    && self.load_font(font_system.db_mut(), loaded, font, Some(c))
                {
                    return true;
                }
            }
            false
        }
    }
}
