# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project

Silica is a small retained-mode GUI library in Rust (a Cargo workspace) for native desktop apps, built on wgpu, winit and glyphon. It can also be embedded in a game engine. Its defining goal is to **enforce good UI practice at the cost of generality**. Before changing APIs, read [DESIGN.md](DESIGN.md), which has the principles and the visual design language, [ARCHITECTURE.md](ARCHITECTURE.md), which has the target design of each part and the decision log, and [ROADMAP.md](ROADMAP.md), which has the phased plan. DESIGN.md and ARCHITECTURE.md describe the *intended* design; their "Current state" notes say where the code still differs.

Two goals constrain the design: silica should eventually work as a Linux desktop toolkit that follows the user's system theme, and an embedded app (a game) must stay self-contained. So anything that reads from the system (theme directories, desktop settings, system fonts) must be opt-in behind a cargo feature and never required.

The game engine that uses silica (`silica-game`, with `silica-env`) lives in its own repository and depends on silica as a git dependency pinned to a commit. Nothing in this workspace should depend on it or contain game-specific code. Embedding support is tested here through silica's own examples (ROADMAP Phase 4.7).

## Commands

Run everything from the workspace root.

```sh
cargo build --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo +nightly fmt            # must be nightly: stable rustfmt errors on the unstable options in rustfmt.toml
cargo test --workspace        # only doctests so far
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps   # broken doc links fail CI
cargo check --target wasm32-unknown-unknown -p silica-color -p silica-layout -p silica-wgpu -p silica-asset -p silica-theme -p silica-gui   # core crates must keep building for the web
cargo test -p silica-layout <test_name>   # a single test in one crate
cargo check -p silica-gui --all-targets   # one crate on its own, without features unified from the others

cargo run -p silica-app --example gallery   # widget showcase
cargo run -p silica-app --example text      # scroll area with long text
cargo run -p silica-app --example settings  # a small preferences window
cargo run -p silica-app --example embed     # a host with its own loop and scene, embedding the GUI

cargo run -p silica-atlas -- silica-theme/themes/source/themes.yaml   # regenerate the built-in themes' atlas and config.yaml files
```

To check examples with real input (clicks, drags, the wheel, keys, HiDPI scales) and screenshots, without touching the desktop session, run them in a headless sway with `tools/headless/start.sh`; [tools/headless/README.md](tools/headless/README.md) shows how to drive them. Do this after changes to input, layout or drawing, rather than only launching the examples. `tools/headless/atspi.sh` prints the accessibility tree that screen readers see, for changes to accessibility.

CI (`.github/workflows/ci.yml`) runs `cargo +nightly fmt --check`, then clippy with `-D warnings` and the tests on Linux, Windows and macOS, the wasm check above, `cargo check -p <crate> --all-targets` for each crate separately, and `cargo doc` with `-D warnings`. Run the same commands locally before pushing; in particular, format with nightly, because stable `cargo fmt` errors on the unstable options in `rustfmt.toml`.

## Architecture

How the crates depend on each other:
- `silica-wgpu`, `silica-layout` and `silica-asset` each depend only on `silica-color`. `silica-asset` has no GPU types; zip archives are behind its `zip` feature.
- `silica-theme` depends on `silica-asset` and `silica-color`.
- `silica-gui` depends on all five.
- `silica-app` is built on `silica-gui`.
- `tools/atlas` (`silica-atlas`) is a command-line tool, not a library: it rasterizes SVGs with `resvg`, which nothing else depends on.

 `silica-gui` re-exports `silica_color::*` and `silica_layout::*`, so examples only need `use silica_gui::*`.

Key ideas that span several files:

- **Tree storage.** `Gui` (`silica-gui/src/lib.rs`, with the tree operations in `tree.rs`) stores nodes in a `SlotMap<NodeId, Node>`, with parent and child links in separate `SecondaryMap`s. `silica_layout::Node<Id, W>` is generic, and `silica-gui` instantiates it with `Box<dyn Widget>`. `WidgetId<T>` is a typed `NodeId` that is downcast through `Any`. Typed widget APIs are written as `impl WidgetId<Button> { fn set_enabled(&self, gui: &mut Gui, …) }`.
- **Layout** (`silica-layout`) runs in two passes: `measure` bottom-up, then `layout` top-down, over integer physical pixels. The euclid units are `Logical` and `Physical`: the type aliases without a prefix (`Size`, `SideOffsets`, `SizeLimit`, ...) are logical, and the `Physical` ones (`PhysicalSize`, `PhysicalRect`, `PhysicalSizeLimit`, ...) are physical. `Style` is logical, and `measure` converts each node's style with `ToPhysical` at the scale factor before measuring it (ARCHITECTURE.md, Units and scaling); `Area`, pointer positions and everything drawn or hit-tested is physical. Widgets get the scale as a `measure` parameter and in `Area::scale`. Any tree or style change sets `needs_layout`, and the whole tree is re-laid-out before rendering. The space offered while measuring is a `PhysicalSizeLimit`, in which each axis is a pixel count or `Unbounded`; children that don't fit overflow the parent and are clipped to its content box (ARCHITECTURE.md, Style and layout). `Area.content_rect` is the content box, and `Area.background_rect` is the padding box.
- **Input** (`silica-gui/src/input.rs`). `Gui::handle_input` turns each host event into a `GuiInput` (an `InputKind` plus the pointer in the widget's coordinates, `blocked` and `captured`) and dispatches it depth-first, children first and in reverse order, so the topmost widget sees it first. Widget methods get a context (`MeasureContext`, `InputContext`, `DrawContext`, `AccessibilityContext`, in `silica-gui/src/context.rs` and `accessibility.rs`) with the widget's area, the theme and what it can request. Each widget returns `InputAction::{Pass, Block}`. Widgets after a `Block` still see the event, with `input.blocked = true`, so they can clear hover. A widget that blocks a primary press captures the pointer until release, and modal popups see every event first. The wheel bubbles from the topmost hit widget through `Widget::wheel`. Key events go first to the focused widget (`GuiInput::focused`) and its ancestors (`focus_within`), then Tab moves focus, then the whole tree sees them (button shortcuts); text and IME preedits (`InputKind::Text`, `InputKind::Preedit`) go only to the focused widget, and while a widget that takes text (`Widget::text_input_area`) has the focus, keys without Ctrl/Alt/logo don't reach shortcuts. `TextField` (`silica-gui/src/widget/text.rs`) wraps cosmic-text's `Editor`; copy and paste go through `Gui::clipboard` (a `Clipboard` trait the host installs). Widgets ask scroll areas to show part of them with `InputContext::request_reveal` (`Widget::reveal_rect`, `Widget::scroll_to_reveal`). Widgets opt into focus with `Widget::focusable`, and the theme draws the focus indicator. `Gui` keeps the persistent state (pointer, capture, focus, click counting, the cursor from `Widget::cursor`). Events nobody consumed are returned to the caller (this is the hook for embedding in a game). Input is generic over the `KeyboardEvent` and `MouseButtonEvent` traits; `silica-app` implements them for winit.
- **Deferred events** (`silica-gui/src/events.rs`). Widgets never call app code during dispatch. They queue typed `EventFn<P, W>`s (parameter `P`, raised by a widget of type `W`) on the `EventExecutor`, and the host then calls `executor.execute(&mut gui, &mut app_state)`. Callbacks get an `EventContext<W>` with `gui()`, `widget()` (a `WidgetId<W>`) and `app::<A>()`. Keyboard shortcuts are `Shortcut { modifiers, key }`.
- **Invalidation.** `Gui` keeps `needs_redraw` and `needs_layout` until it is rendered or laid out, and the host asks `gui.needs_redraw()` whether a frame is needed. During input, widgets request through their `InputContext`, which passes requests to the `EventExecutor`. Outside input, `get_widget_mut` requests a redraw, and setters that can change a size call `gui.request_layout(node)`.
- **Accessibility** (`silica-gui/src/accessibility.rs`). `Gui::accessibility_tree` builds an AccessKit tree from the widget tree (`Widget::accessibility` fills in each node, and can add nodes of its own, like a text field's text runs, through `AccessibilityContext`), and `Gui::handle_accessibility_action` performs requested actions (`Widget::accessibility_action`). Controls must have a name: `ButtonBuilder` only builds once named (a type parameter), and check boxes, sliders and dropdowns take one. `silica-app` connects it to winit with `accesskit_winit`.
- **Rendering** (`silica-gui/src/render.rs`). The host's device and queue are borrowed as `silica_wgpu::Gpu`. `Gui::prepare` (outside the render pass) lays out, walks the tree and records a command list (quad runs per texture, text, scissor changes) in a `Frame`, uploading all quads at once; `Gui::render` (inside the host's pass) replays it. Widgets draw with `GuiRenderer` (`draw_theme_quad`, `draw_text`); the `Gui` pools glyphon text renderers. `GuiResources` are per target format, sRGB or not. Scroll areas push a scissor and offset on `GuiRenderer.scroll`. The embedding contract is in the `silica_gui` crate docs.
- **Theming.** Theme *data* lives in `silica-theme`, which has no GPU types: `Theme::light()`/`dark()` are built in (files in `silica-theme/themes`, embedded with `include_bytes!`), and `Theme::load` reads `config.yaml` (format in `silica-theme/src/format.md`), decodes the atlas PNG into an `Image` and loads the fonts into a `FontSystem`, from any `AssetSource` (including `MemorySource`). Atlas images are templates: the channels hold the coverage of four parts (fill, border, highlight, shadow), painted in each image's `PartColors` by the quad shader (`GuiRenderer::draw_template`), and `texture_scale` says how many atlas pixels make a logical pixel. The built-in themes' atlas and `config.yaml` files are generated by the atlas tool (`tools/atlas`) from `silica-theme/themes/source`; edit the sources and regenerate, never the generated files. A theme is data: colors and visuals named by typed roles (`ColorRole`, `VisualRole`, in `silica-theme/src/roles.rs`), which fall back along their dot-separated names (`button.publish` → `button`). A visual has a `Look` for each `VisualState` (interaction and toggled), and missing states are derived by the theme's `StateRules`. Widgets draw roles with `DrawContext::draw_visual` (`silica-gui/src/theme.rs`), which returns the foreground for what is drawn on it; `DrawContext::set_foreground` passes it to the widget's children, so labels dim on disabled buttons. Button-like widgets use roles named `button.*`, and `ButtonBuilder::role`/`kind` choose a button's look and what it is. `Gui` uploads the theme's atlas on its first `render`, so a `Gui` can be built in tests without a device. Style colors are still the semantic `Color` enum, mapped to color roles. ARCHITECTURE.md plans surface and metric roles and app theme extensions, and DESIGN.md's visual design language says how themes should look, so avoid adding new literal colors or appearance constants.
- **Hosting.** `silica-app` is the desktop app layer: `silica_app::run` opens a window with a GUI (`app.rs`), `input.rs` converts winit events (public, for other winit hosts) and `clipboard.rs` is the system clipboard. Hosts that own their render loop, like the game, embed `silica-gui` directly. The window surface and device are `silica-app`'s private `Surface`.

## Conventions

- Dependency versions and shared package metadata (version, edition, license) live in the workspace `Cargo.toml`. Crates refer to them with `workspace = true`, and each crate enables the features it uses itself (for example `bytemuck = { workspace = true, features = ["derive"] }`), never relying on another crate to enable them.
- Every crate has `#![warn(missing_docs)]`, and CI denies warnings, so every new public item needs a doc comment. Doc comments say what an item means and its contract (panics, units, what `None` means), and point to the ROADMAP phase where behavior is known to be wrong or temporary.
- The theme format is documented in `silica-theme/src/format.md`, which rustdoc includes in the docs of `Theme`. Update it whenever the config structs in `silica-theme/src/lib.rs` change.
- Rust edition 2024, maximum line width 120. Imports are grouped as std, external, then crate, and merged per crate (enforced by `cargo +nightly fmt`).
- Built-in widgets use only `Gui`'s public API (`children`, `reveal`, `set_focus_from_keyboard`, ...), never its private fields, so that anything they do, a custom widget in another crate can do too. Each widget, or closely related group, has its own file in `silica-gui/src/widget/`.
- Widgets come with builders (`ButtonBuilder`, `LabelBuilder`, `NodeBuilder`) that repeat the `style` / `modify_style` / `parent` / `child` methods. Follow that pattern for new widgets.
- Colors are linear `Rgba`. `silica-app` picks an sRGB surface format, so the GPU encodes and blends linearly; on a host's target that isn't sRGB, silica encodes in its shader and glyphon uses `ColorMode::Web` (`stores_gamma` in `silica-gui/src/render.rs`). Gamma-encoded `Rgba8Gamma` is used only for image and hex input (see the `silica-color` crate docs).
