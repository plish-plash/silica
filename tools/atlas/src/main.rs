//! The atlas tool: builds a theme's template atlas from SVG sources, and writes the theme's `config.yaml` with the
//! images' rectangles and their colors filled in.
//!
//! ```sh
//! cargo run -p silica-atlas -- silica-theme/themes/source/themes.yaml
//! ```
//!
//! Themes don't have to use it: a theme is just a `config.yaml`, an atlas and fonts (see the docs of
//! `silica_theme::Theme`), however they were made. The tool makes the common case easy: a few SVG shapes,
//! recolored for every visual and every theme from a palette that is perceptually uniform.
//!
//! # The source file
//!
//! A YAML file with these keys. Paths are relative to the file.
//!
//! - `atlas`: `output` (the PNG to write), `scale` (atlas pixels per SVG unit, which becomes the themes'
//!   `texture_scale`) and `images`, a map from names to images. An image has an `svg`, optional `insets` (in SVG units,
//!   one number, `[vertical, horizontal]` or `[top, right, bottom, left]`) that make it a nine-slice, and `flip: true`
//!   to mirror it upside down.
//! - `palette`: colors in Oklch. `hues` maps names to hue angles in degrees, and `gray` is always there too. A color is
//!   written as a hue name and an Oklch lightness from 0 (black) to 1 (white), such as `blue 0.47`. Since Oklch is
//!   perceptually uniform, the same lightness looks equally light in every hue. Every color but gray has the chroma
//!   `chroma`, whatever its hue and lightness, so a dark theme's colors are as far from gray as a light theme's. Colors
//!   outside sRGB are clipped per channel.
//! - `offsets`: named lists of how much lighter (positive) or darker (negative) each part of an image is than a base
//!   color, in lightness.
//! - `themes`: a map from names to themes. Each has an `output` (the `config.yaml` to write) and a `config`, which is
//!   written out as it is except:
//!   - a map with an `image` key gets that image's `rect` (and `insets`, for a nine-slice) in place of the key, and an
//!     `inner` key naming another image gets that image's rectangle, if both are nine-slices with the same insets;
//!   - a `colors` map below the top level (a look's part colors) with a `base` color and an `offsets` list name gets a
//!     color for each part in the list; its other keys override single parts, and `none` makes a part transparent;
//!   - palette colors such as `blue 0.47` become hex colors, and other strings, such as hex colors, are kept;
//!   - `texture_scale` is added after `texture`.
//!
//! # Templates
//!
//! Each image in the atlas is a template: its red, green, blue and alpha channels hold how much of the image's `fill`,
//! `border`, `highlight` and `shadow` cover each pixel, and silica paints each part in its color when drawing. The
//! parts are the SVG elements with those ids, drawn in document order. Each channel holds what is left visible of its
//! part after the parts above it, so the channels never overlap. An SVG without any of those ids is all `fill`.

#![warn(missing_docs)]

use std::{
    collections::BTreeMap,
    fmt::{self, Write as _},
    fs::File,
    io::BufWriter,
    path::{Path, PathBuf},
};

use resvg::{tiny_skia, usvg};
use serde::{
    Deserialize, Deserializer,
    de::{MapAccess, SeqAccess, Visitor},
};

/// The parts of a template image, in the order of the atlas's channels.
const PARTS: [&str; 4] = ["fill", "border", "highlight", "shadow"];

type Result<T, E = String> = std::result::Result<T, E>;

/// A YAML value, keeping the order of map keys.
#[derive(Clone, Debug)]
enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Seq(Vec<Value>),
    Map(Vec<(String, Value)>),
}

impl<'de> Deserialize<'de> for Value {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ValueVisitor;
        impl<'de> Visitor<'de> for ValueVisitor {
            type Value = Value;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("any YAML value")
            }
            fn visit_unit<E>(self) -> Result<Value, E> {
                Ok(Value::Null)
            }
            fn visit_none<E>(self) -> Result<Value, E> {
                Ok(Value::Null)
            }
            fn visit_bool<E>(self, v: bool) -> Result<Value, E> {
                Ok(Value::Bool(v))
            }
            fn visit_i64<E>(self, v: i64) -> Result<Value, E> {
                Ok(Value::Int(v))
            }
            fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<Value, E> {
                i64::try_from(v).map(Value::Int).map_err(E::custom)
            }
            fn visit_f64<E>(self, v: f64) -> Result<Value, E> {
                Ok(Value::Float(v))
            }
            fn visit_str<E>(self, v: &str) -> Result<Value, E> {
                Ok(Value::Str(v.to_string()))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
                let mut values = Vec::new();
                while let Some(value) = seq.next_element()? {
                    values.push(value);
                }
                Ok(Value::Seq(values))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
                let mut entries = Vec::new();
                while let Some(entry) = map.next_entry()? {
                    entries.push(entry);
                }
                Ok(Value::Map(entries))
            }
        }
        deserializer.deserialize_any(ValueVisitor)
    }
}

impl Value {
    fn map(entries: Vec<(&str, Value)>) -> Value {
        Value::Map(entries.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
    }
    fn ints(values: impl IntoIterator<Item = i64>) -> Value {
        Value::Seq(values.into_iter().map(Value::Int).collect())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    atlas: AtlasSource,
    palette: PaletteSource,
    #[serde(default)]
    offsets: BTreeMap<String, BTreeMap<String, f64>>,
    themes: BTreeMap<String, ThemeSource>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AtlasSource {
    output: String,
    scale: f32,
    images: BTreeMap<String, ImageSource>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImageSource {
    svg: String,
    #[serde(default)]
    insets: Option<Insets>,
    #[serde(default)]
    flip: bool,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(untagged)]
enum Insets {
    All(f32),
    Pair([f32; 2]),
    Sides([f32; 4]),
}

impl Insets {
    /// Top, right, bottom and left.
    fn sides(self) -> [f32; 4] {
        match self {
            Insets::All(all) => [all; 4],
            Insets::Pair([vertical, horizontal]) => [vertical, horizontal, vertical, horizontal],
            Insets::Sides(sides) => sides,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PaletteSource {
    chroma: f32,
    hues: BTreeMap<String, f32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ThemeSource {
    output: String,
    config: Value,
}

/// A template image: four channels of coverage, `width` × `height`, row by row.
struct Template {
    width: u32,
    height: u32,
    pixels: Vec<[u8; 4]>,
}

/// Where an image was put in the atlas, in atlas pixels.
struct Placed {
    rect: [u32; 4],
    insets: Option<[u32; 4]>,
}

fn main() {
    let Some(source) = std::env::args().nth(1) else {
        eprintln!("usage: silica-atlas <source.yaml>");
        std::process::exit(2);
    };
    if let Err(error) = run(Path::new(&source)) {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

fn run(source_path: &Path) -> Result<()> {
    let text =
        std::fs::read_to_string(source_path).map_err(|e| format!("can't read {}: {e}", source_path.display()))?;
    let source: Source = serde_saphyr::from_str(&text).map_err(|e| format!("{}: {e}", source_path.display()))?;
    let dir = source_path.parent().unwrap_or(Path::new("."));
    let scale = source.atlas.scale;
    if !(scale > 0.0 && scale.is_finite()) {
        return Err(format!("atlas scale {scale} is not a positive number"));
    }

    let mut templates = Vec::new();
    for (name, image) in &source.atlas.images {
        let path = dir.join(&image.svg);
        let mut template = render_template(&path, scale).map_err(|e| format!("image {name}: {e}"))?;
        if image.flip {
            template.flip();
        }
        templates.push((name.as_str(), image, template));
    }
    let (atlas, placed) = pack(&templates, scale);
    let atlas_path = tidy(&dir.join(&source.atlas.output));
    write_png(&atlas_path, &atlas)?;
    println!("wrote {}", atlas_path.display());

    let palette = Palette::new(&source.palette)?;
    for (name, theme) in &source.themes {
        let resolver = Resolver {
            palette: &palette,
            offsets: &source.offsets,
            images: &placed,
            scale,
        };
        let config = resolver
            .resolve(&theme.config, true)
            .map_err(|e| format!("theme {name}: {e}"))?;
        let mut out = format!(
            "# Generated by the atlas tool (tools/atlas) from {}. Edit that file instead, and run\n# `cargo run -p silica-atlas -- <path to it>`.\n",
            relative(source_path, &dir.join(&theme.output))
        );
        write_yaml(&mut out, &config, 0);
        let output = tidy(&dir.join(&theme.output));
        std::fs::write(&output, out).map_err(|e| format!("can't write {}: {e}", output.display()))?;
        println!("wrote {}", output.display());
    }
    Ok(())
}

/// `path` with `name/..` pairs removed, for messages.
fn tidy(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            std::path::Component::ParentDir
                if matches!(out.components().next_back(), Some(std::path::Component::Normal(_))) =>
            {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// `path` relative to the directory of `from`, for the header of a generated file.
fn relative(path: &Path, from: &Path) -> String {
    let base: PathBuf = from.parent().map(Path::to_path_buf).unwrap_or_default();
    let canonical = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let (path, base) = (canonical(path), canonical(&base));
    let common = path
        .components()
        .zip(base.components())
        .take_while(|(a, b)| a == b)
        .count();
    let mut result = PathBuf::new();
    for _ in base.components().skip(common) {
        result.push("..");
    }
    for component in path.components().skip(common) {
        result.push(component);
    }
    result.display().to_string()
}

impl Template {
    fn flip(&mut self) {
        let width = self.width as usize;
        let rows: Vec<&[[u8; 4]]> = self.pixels.chunks(width).rev().collect();
        self.pixels = rows.concat();
    }
}

/// Renders the SVG at `path` at `scale` into a template.
fn render_template(path: &Path, scale: f32) -> Result<Template> {
    let data = std::fs::read(path).map_err(|e| format!("can't read {}: {e}", path.display()))?;
    let tree = usvg::Tree::from_data(&data, &usvg::Options::default(), &usvg::Resolvers::default())
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let size = tree.size();
    let width = (size.width() * scale).ceil() as u32;
    let height = (size.height() * scale).ceil() as u32;
    let root = tiny_skia::Transform::from_scale(scale, scale);

    // The coverage of each part on its own, in document order, bottom first.
    let mut parts: Vec<(usize, Vec<f32>)> = Vec::new();
    let mut nodes = Vec::new();
    collect_parts(tree.root(), &mut nodes);
    let new_pixmap = || tiny_skia::Pixmap::new(width, height).ok_or("the SVG is empty".to_string());
    if nodes.is_empty() {
        let mut pixmap = new_pixmap()?;
        resvg::render(&tree, root, &mut pixmap.as_mut());
        parts.push((0, coverage(&pixmap)));
    }
    for (part, node) in nodes {
        let mut pixmap = new_pixmap()?;
        if let Some(bbox) = node.abs_layer_bounding_box() {
            // `render_node` skips the node's ancestors' transforms and moves the node to the pixmap's origin; undo
            // both.
            let transform = root
                .pre_concat(parent_transform(node))
                .pre_translate(bbox.x(), bbox.y());
            resvg::render_node(node, transform, &mut pixmap.as_mut());
        }
        parts.push((part, coverage(&pixmap)));
    }

    // Each channel keeps what is left of its part after the parts drawn above it.
    let count = (width * height) as usize;
    let mut channels = vec![[0.0f32; 4]; count];
    let mut remaining = vec![1.0f32; count];
    for (part, alpha) in parts.iter().rev() {
        for i in 0..count {
            let visible = alpha[i] * remaining[i];
            channels[i][*part] += visible;
            remaining[i] -= visible;
        }
    }
    let pixels = channels
        .iter()
        .map(|c| c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8))
        .collect();
    Ok(Template { width, height, pixels })
}

/// The nodes under `group` whose id names a part, with the part's channel, in document order.
fn collect_parts<'a>(group: &'a usvg::Group, out: &mut Vec<(usize, &'a usvg::Node)>) {
    for node in group.children() {
        if let Some(part) = PARTS.iter().position(|part| *part == node.id()) {
            out.push((part, node));
        } else if let usvg::Node::Group(group) = node {
            collect_parts(group, out);
        }
    }
}

/// The transform of `node`'s parent, from the SVG's coordinates.
fn parent_transform(node: &usvg::Node) -> tiny_skia::Transform {
    match node {
        usvg::Node::Group(group) => {
            let own = group.transform().invert().unwrap_or_default();
            group.abs_transform().pre_concat(own)
        }
        other => other.abs_transform(),
    }
}

/// The alpha of each pixel, from 0 to 1.
fn coverage(pixmap: &tiny_skia::Pixmap) -> Vec<f32> {
    pixmap.pixels().iter().map(|p| p.alpha() as f32 / 255.0).collect()
}

/// Packs the templates into rows, in name order, with a gap between them so that filtering never mixes neighbors.
fn pack(templates: &[(&str, &ImageSource, Template)], scale: f32) -> (Template, BTreeMap<String, Placed>) {
    let gap = scale.ceil() as u32;
    let row_width = ((64.0 * scale) as u32).max(templates.iter().map(|t| t.2.width).max().unwrap_or(0));
    let (mut x, mut y, mut row_height) = (0, 0, 0);
    let mut positions = Vec::new();
    for (_, _, template) in templates {
        if x > 0 && x + template.width > row_width {
            x = 0;
            y += row_height + gap;
            row_height = 0;
        }
        positions.push((x, y));
        x += template.width + gap;
        row_height = row_height.max(template.height);
    }
    let width = row_width;
    let height = y + row_height;
    let mut atlas = Template {
        width,
        height,
        pixels: vec![[0; 4]; (width * height) as usize],
    };
    let mut placed = BTreeMap::new();
    for ((name, image, template), (x, y)) in templates.iter().zip(positions) {
        for row in 0..template.height {
            let src = (row * template.width) as usize;
            let dst = ((y + row) * width + x) as usize;
            atlas.pixels[dst..dst + template.width as usize]
                .copy_from_slice(&template.pixels[src..src + template.width as usize]);
        }
        let insets = image
            .insets
            .map(|insets| insets.sides().map(|side| (side * scale).round() as u32));
        placed.insert(
            name.to_string(),
            Placed {
                rect: [x, y, x + template.width, y + template.height],
                insets,
            },
        );
    }
    (atlas, placed)
}

fn write_png(path: &Path, image: &Template) -> Result<()> {
    let error = |e: &dyn fmt::Display| format!("can't write {}: {e}", path.display());
    let file = File::create(path).map_err(|e| error(&e))?;
    let mut encoder = png::Encoder::new(BufWriter::new(file), image.width, image.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| error(&e))?;
    writer
        .write_image_data(image.pixels.as_flattened())
        .map_err(|e| error(&e))
}

/// The palette: hues, and the chroma of every color but gray.
struct Palette<'a> {
    source: &'a PaletteSource,
}

impl<'a> Palette<'a> {
    fn new(source: &'a PaletteSource) -> Result<Self> {
        if source.hues.contains_key("gray") {
            return Err("palette: gray is always in the palette, and isn't a hue".to_string());
        }
        Ok(Palette { source })
    }
    /// The color written as `hue lightness`, or `None` if `name` isn't of that form. An error if it is, but names no
    /// color.
    fn get(&self, name: &str) -> Option<Result<[u8; 3]>> {
        let (hue, lightness) = parse_color(name)?;
        Some(self.color(hue, lightness))
    }
    /// The color of `hue` (or gray) at `lightness`, as gamma-encoded sRGB.
    fn color(&self, hue: &str, lightness: f64) -> Result<[u8; 3]> {
        if !(0.0..=1.0).contains(&lightness) {
            return Err(format!("{hue} {lightness}: lightness is from 0 to 1"));
        }
        let lightness = lightness as f32;
        let (chroma, angle) = if hue == "gray" {
            (0.0, 0.0)
        } else {
            let angle = self
                .source
                .hues
                .get(hue)
                .ok_or_else(|| format!("no hue named {hue} in the palette"))?;
            (self.source.chroma, *angle)
        };
        Ok(oklch_to_srgb(lightness, chroma, angle))
    }
}

/// A color written as a name and a lightness, such as `blue 0.47`, or `None` if `text` isn't one.
fn parse_color(text: &str) -> Option<(&str, f64)> {
    let (name, lightness) = text.split_once(' ')?;
    let lightness = lightness.parse().ok()?;
    name.chars()
        .all(|c| c.is_ascii_lowercase())
        .then_some((name, lightness))
}

/// Converts Oklch (lightness from 0 to 1, chroma, hue in degrees) to gamma-encoded sRGB, clipping each channel.
fn oklch_to_srgb(lightness: f32, chroma: f32, hue: f32) -> [u8; 3] {
    let rgba = color::OpaqueColor::<color::Oklch>::new([lightness, chroma, hue]).to_rgba8();
    [rgba.r, rgba.g, rgba.b]
}

fn hex([r, g, b]: [u8; 3]) -> Value {
    Value::Str(format!("#{r:02x}{g:02x}{b:02x}"))
}

/// Fills in a theme's `config` from the atlas and the palette.
struct Resolver<'a> {
    palette: &'a Palette<'a>,
    offsets: &'a BTreeMap<String, BTreeMap<String, f64>>,
    images: &'a BTreeMap<String, Placed>,
    scale: f32,
}

impl Resolver<'_> {
    fn resolve(&self, value: &Value, top: bool) -> Result<Value> {
        match value {
            Value::Str(s) => match self.palette.get(s) {
                Some(color) => Ok(hex(color?)),
                None => Ok(value.clone()),
            },
            Value::Seq(values) => Ok(Value::Seq(
                values.iter().map(|v| self.resolve(v, false)).collect::<Result<_>>()?,
            )),
            Value::Map(entries) => {
                let mut out = Vec::new();
                for (key, value) in entries {
                    match (key.as_str(), value) {
                        ("image", Value::Str(name)) => out.extend(self.image(name)?),
                        ("inner", Value::Str(name)) => out.push((key.clone(), self.inner(entries, name)?)),
                        ("colors", Value::Map(colors)) if !top => {
                            out.push((key.clone(), self.colors(colors).map_err(|e| format!("colors: {e}"))?))
                        }
                        _ => out.push((
                            key.clone(),
                            self.resolve(value, false).map_err(|e| format!("{key}: {e}"))?,
                        )),
                    }
                    if top && key == "texture" {
                        out.push(("texture_scale".to_string(), Value::Float(self.scale as f64)));
                    }
                }
                Ok(Value::Map(out))
            }
            _ => Ok(value.clone()),
        }
    }
    /// The keys that place image `name`: its rectangle, and its insets if it is a nine-slice.
    fn image(&self, name: &str) -> Result<Vec<(String, Value)>> {
        let placed = self
            .images
            .get(name)
            .ok_or_else(|| format!("no image named {name} in the atlas"))?;
        let [x0, y0, x1, y1] = placed.rect.map(i64::from);
        let mut out = vec![(
            "rect".to_string(),
            Value::map(vec![("min", Value::ints([x0, y0])), ("max", Value::ints([x1, y1]))]),
        )];
        if let Some([top, right, bottom, left]) = placed.insets.map(|i| i.map(i64::from)) {
            // The shortest form the theme format accepts.
            let insets = if top == right && top == bottom && top == left {
                Value::Int(top)
            } else if top == bottom && right == left {
                Value::ints([top, right])
            } else {
                Value::ints([top, right, bottom, left])
            };
            out.push(("insets".to_string(), insets));
        }
        Ok(out)
    }
    /// The rectangle of image `name`, the inner image of a look whose keys are `entries`. Both must be nine-slices with
    /// the same insets.
    fn inner(&self, entries: &[(String, Value)], name: &str) -> Result<Value> {
        let find = |name: &str| {
            self.images
                .get(name)
                .ok_or_else(|| format!("no image named {name} in the atlas"))
        };
        let inner = find(name)?;
        let outer = match entries.iter().find(|(key, _)| key == "image") {
            Some((_, Value::Str(outer))) => find(outer)?,
            _ => return Err(format!("inner: {name} needs an image")),
        };
        if inner.insets.is_none() || inner.insets != outer.insets {
            return Err(format!(
                "inner: {name} must be a nine-slice with the same insets as its image"
            ));
        }
        let [x0, y0, x1, y1] = inner.rect.map(i64::from);
        Ok(Value::map(vec![
            ("min", Value::ints([x0, y0])),
            ("max", Value::ints([x1, y1])),
        ]))
    }
    /// A `colors` map: a color for each part, from a base color and a list of offsets, and overrides.
    fn colors(&self, entries: &[(String, Value)]) -> Result<Value> {
        let get = |key: &str| entries.iter().find(|(k, _)| k == key).map(|(_, v)| v);
        let mut parts: Vec<(String, Value)> = Vec::new();
        let mut set = |part: &str, value: Value| {
            if let Some(entry) = parts.iter_mut().find(|(k, _)| k == part) {
                entry.1 = value;
            } else {
                parts.push((part.to_string(), value));
            }
        };
        match (get("base"), get("offsets")) {
            (Some(Value::Str(base)), Some(Value::Str(offsets))) => {
                let (hue, lightness) =
                    parse_color(base).ok_or_else(|| format!("base {base} isn't a palette color such as gray 1.0"))?;
                let offsets = self
                    .offsets
                    .get(offsets)
                    .ok_or_else(|| format!("no offsets named {offsets}"))?;
                for part in PARTS {
                    if let Some(offset) = offsets.get(part) {
                        set(part, hex(self.palette.color(hue, lightness + offset)?));
                    }
                }
            }
            (None, None) => {}
            _ => return Err("base and offsets go together, and both are names".to_string()),
        }
        for (key, value) in entries {
            match key.as_str() {
                "base" | "offsets" => {}
                part if PARTS.contains(&part) => match value {
                    Value::Str(s) if s == "none" => set(part, Value::Str("#00000000".to_string())),
                    _ => set(part, self.resolve(value, false)?),
                },
                other => return Err(format!("{other} isn't a part ({})", PARTS.join(", "))),
            }
        }
        parts.sort_by_key(|(k, _)| PARTS.iter().position(|p| p == k));
        Ok(Value::Map(parts))
    }
}

/// Whether `value` is short and flat enough to write on one line, in flow style.
fn is_flow(value: &Value) -> bool {
    match value {
        Value::Seq(values) => values.iter().all(|v| !matches!(v, Value::Map(_)) && is_flow(v)),
        Value::Map(entries) => entries.iter().all(|(_, v)| match v {
            Value::Map(_) => false,
            Value::Seq(values) => values.iter().all(|v| !matches!(v, Value::Map(_) | Value::Seq(_))),
            _ => true,
        }),
        _ => true,
    }
}

fn scalar(value: &Value) -> String {
    match value {
        Value::Null => "null".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Int(i) => i.to_string(),
        Value::Float(f) => format!("{f:?}"),
        Value::Str(s) => {
            let plain = !s.is_empty()
                && s.chars().all(|c| c.is_alphanumeric() || "._-/ ".contains(c))
                && !s.starts_with(' ')
                && !s.ends_with(' ')
                && !matches!(s.as_str(), "null" | "true" | "false" | "~")
                && s.parse::<f64>().is_err();
            if plain { s.clone() } else { format!("{s:?}") }
        }
        Value::Seq(values) => format!("[{}]", values.iter().map(scalar).collect::<Vec<_>>().join(", ")),
        Value::Map(entries) => {
            let entries: Vec<String> = entries.iter().map(|(k, v)| format!("{k}: {}", scalar(v))).collect();
            format!("{{ {} }}", entries.join(", "))
        }
    }
}

/// Writes `value` as YAML, in block style except for values that fit on one line.
fn write_yaml(out: &mut String, value: &Value, indent: usize) {
    let pad = "  ".repeat(indent);
    match value {
        Value::Map(entries) => {
            for (key, value) in entries {
                let nested = !is_flow(value);
                if nested || (matches!(value, Value::Map(_)) && scalar(value).len() + pad.len() + key.len() > 110) {
                    let _ = writeln!(out, "{pad}{key}:");
                    write_yaml(out, value, indent + 1);
                } else {
                    let _ = writeln!(out, "{pad}{key}: {}", scalar(value));
                }
            }
        }
        Value::Seq(values) => {
            for value in values {
                let _ = writeln!(out, "{pad}- {}", scalar(value));
            }
        }
        other => {
            let _ = writeln!(out, "{pad}{}", scalar(other));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_colors() {
        let source = PaletteSource {
            chroma: 0.1,
            hues: BTreeMap::from([("green".to_string(), 142.0)]),
        };
        let palette = Palette::new(&source).unwrap();
        assert_eq!(palette.get("gray 1.0").unwrap().unwrap(), [255, 255, 255]);
        assert_eq!(palette.get("gray 0.0").unwrap().unwrap(), [0, 0, 0]);
        let green = palette.get("green 0.6").unwrap().unwrap();
        assert!(green[1] > green[0] && green[1] > green[2], "{green:?}");
        assert!(palette.get("blue 0.5").unwrap().is_err());
        assert!(palette.get("gray 1.5").unwrap().is_err());
        assert!(palette.get("#ffffff").is_none());
        // A dark color has the same chroma, so it isn't grayer than a light one.
        let dark = palette.get("green 0.3").unwrap().unwrap();
        assert!(dark[1] > dark[0] && dark[1] > dark[2], "{dark:?}");
    }

    #[test]
    fn colors_from_base_offsets_and_overrides() {
        let source = PaletteSource {
            chroma: 0.1,
            hues: BTreeMap::new(),
        };
        let palette = Palette::new(&source).unwrap();
        let offsets = BTreeMap::from([(
            "light".to_string(),
            BTreeMap::from([
                ("highlight".to_string(), 0.0),
                ("border".to_string(), -0.5),
                ("shadow".to_string(), -1.0),
            ]),
        )]);
        let images = BTreeMap::new();
        let resolver = Resolver {
            palette: &palette,
            offsets: &offsets,
            images: &images,
            scale: 1.0,
        };
        let entries = [
            ("base", "gray 1.0"),
            ("offsets", "light"),
            ("shadow", "none"),
            ("fill", "#123456"),
        ]
        .map(|(k, v)| (k.to_string(), Value::Str(v.to_string())));
        let Value::Map(parts) = resolver.colors(&entries).unwrap() else {
            panic!("not a map")
        };
        let parts: Vec<(&str, &str)> = parts
            .iter()
            .map(|(k, v)| match v {
                Value::Str(s) => (k.as_str(), s.as_str()),
                _ => panic!("not a string"),
            })
            .collect();
        assert_eq!(
            parts,
            [
                ("fill", "#123456"),
                ("border", "#636363"),
                ("highlight", "#ffffff"),
                ("shadow", "#00000000")
            ]
        );
        assert!(
            resolver
                .colors(&[("base".to_string(), Value::Str("gray 1.0".to_string()))])
                .is_err()
        );
    }

    #[test]
    fn parts_do_not_overlap() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../silica-theme/themes/source/button.svg");
        let template = render_template(&path, 2.0).unwrap();
        assert_eq!((template.width, template.height), (32, 32));
        for pixel in &template.pixels {
            let sum: u32 = pixel.iter().map(|&c| c as u32).sum();
            assert!(sum <= 257, "{pixel:?}");
        }
        // The middle is all fill, the top edge border, and the bottom edge shadow.
        assert_eq!(template.pixels[16 * 32 + 16], [255, 0, 0, 0]);
        assert_eq!(template.pixels[16], [0, 255, 0, 0]);
        assert_eq!(template.pixels[31 * 32 + 16], [0, 0, 0, 255]);
    }
}
