# Theme format

A theme is a directory (or a zip archive, or a subdirectory of either) holding:

- `config.yaml`, described below;
- a texture atlas PNG with every image the theme draws;
- the font files.

`StandardTheme::load` reads it from any `silica_asset::AssetSource`. Paths inside `config.yaml` are relative to the theme's root. The built-in themes (`StandardTheme::light` and `dark`) are complete examples of the format: their files are in the `themes` directory of `silica-theme`, and they share an atlas layout and a font.

Loading fails if a file is missing, a key is missing or has the wrong type, or an image or nine-slice rectangle is empty or not inside the atlas, or a nine-slice's insets are larger than its rectangle.

This format will be replaced when themes move to typed roles (ARCHITECTURE.md, Theming, and ROADMAP Phase 5). Until then, this file is the reference. Keep it in sync with the config structs in `silica-theme/src/lib.rs`.

## Top-level keys

Every key is required unless it is marked optional.

| Key | Type | Used for |
|---|---|---|
| `fonts` | list of paths | Font files (TTF or OTF) to load. System fonts are not loaded, so this must include every font the app uses. |
| `texture` | path | The atlas PNG. Every `rect` below is a rectangle in this image. |
| `palette` | [palette](#palette) | Semantic colors. |
| `gutter` | [nine-slice](#nine-slice) | Not drawn by any built-in widget yet. Still required. |
| `button` | [button visual](#button-visual) | Normal buttons that are off, slider and scrollbar handles, and check boxes that are off. |
| `button_toggled` | [button visual](#button-visual) | Normal buttons that are on, and the box of a check box that is on. |
| `button_confirm` | [button visual](#button-visual), optional | `ButtonStyle::Confirm` buttons. Falls back to `button`. |
| `button_delete` | [button visual](#button-visual), optional | `ButtonStyle::Delete` buttons. Falls back to `button`. |
| `tab` | [button visual](#button-visual) | Tabs that aren't active. |
| `tab_active` | [nine-slice](#nine-slice) | The active tab. It has no hover or press look. |
| `checkmark` | [image](#image) | The check mark, drawn at its size in the atlas, centered on a check box that is on. |
| `dropdown_arrow` | [image](#image) | The arrow at the right of a dropdown button, drawn at its size in the atlas. |

## Palette

All keys are required.

| Key | Type | Used for |
|---|---|---|
| `background_color` | color | `Color::Background`: the window background (hosts clear to it), and `ButtonStyle::Flat` buttons when not hovered. |
| `border_color` | color | `Color::Border`: node borders, which is the default `Style::border_color`. |
| `gutter_color` | color | `Color::Gutter`: the track behind sliders and scrollbars. |
| `text_color` | color | `Color::Foreground`: label text, and separators. |
| `accent_color` | color | `Color::Accent`. No built-in widget uses it yet. |
| `accent_background_color` | color | The background of `ButtonStyle::Flat` buttons (menu items) when hovered or pressed. |
| `highlight_modifier` | number | How much brighter a hovered button is when its visual has no `hover` image: its red, green and blue are multiplied by this. Above 1 brightens. |

## Value types

### Color

A gamma-encoded (sRGB) color, the way colors are written in design tools. Any of:

- a hex string, `"#rrggbb"` or `"#aarrggbb"` (quote it, since `#` starts a YAML comment);
- an integer, `0xAARRGGBB`;
- a list of three or four bytes, `[r, g, b]` or `[r, g, b, a]`.

Alpha defaults to opaque.

### Image

A rectangle in the atlas, in pixels, as minimum (inclusive) and maximum (exclusive) corners:

```yaml
checkmark:
  rect: { min: [48, 0], max: [64, 16] }
```

### Nine-slice

An image that is stretched to any size without stretching its corners. `insets` gives the size of the corners, in pixels, on each side. The edges stretch along one axis and the center along both.

```yaml
tab_active:
  rect: { min: [16, 32], max: [32, 48] }
  insets: { top: 9, right: 7, bottom: 5, left: 7, _unit: null }
```

All four sides and `_unit: null` are required. (`_unit` is an artifact of how the geometry library serializes offsets.)

### Button visual

A nine-slice for each state. Only `normal` is required.

| Key | When it is drawn | If it is missing |
|---|---|---|
| `normal` | Enabled, with the pointer elsewhere. | Required. |
| `hover` | The pointer is over the button. | `normal`, with red, green and blue multiplied by the palette's `highlight_modifier`. |
| `press` | The button is being pressed. | `normal`, with red, green and blue multiplied by 0.9. |
| `disable` | The button is disabled. | `normal`, at half opacity. |

```yaml
button:
  normal:
    rect: { min: [0, 0], max: [16, 16] }
    insets: { top: 7, right: 7, bottom: 7, left: 7, _unit: null }
  press:
    rect: { min: [16, 0], max: [32, 16] }
    insets: { top: 7, right: 7, bottom: 7, left: 7, _unit: null }
```

## Things the theme doesn't control yet

Sizes and spacing are still hard-coded in the widgets: the button minimum size (128 × 32) and label font size (20), the default label font size (18), the slider minimum size and handle length (32), tab gaps, and menu borders. Button labels don't use the theme's state colors, so disabled buttons don't dim their text. ROADMAP Phase 5 moves all of these into the theme.
