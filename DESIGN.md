# Silica Design

This document describes the **intended design** of silica: what it is for, the principles it enforces, and how its parts work. Where the code doesn't match the design yet, a **Current state** note says so and names the [ROADMAP](ROADMAP.md) phase that will close the gap. Settled decisions and their reasons are listed in the [Decision log](#decision-log) at the end.

## Purpose

Silica is a retained-mode GUI library for building native desktop applications in Rust. Its scope is much smaller than Qt or GTK. It can also be embedded in a host application that owns the window and the render loop, such as a game engine. A longer-term aim is for silica to work as a toolkit for Linux desktop applications that follow the user's system theme.

Silica's distinguishing trait is that it **enforces good UI practice**. Where there is a well-established right way to build an interface, silica makes that way the easy one and makes the alternatives hard or impossible. It accepts not being fully general-purpose in exchange.

## Scope

**Targets:** Windows, macOS and Linux desktops, either as standalone applications (through `silica-app`) or embedded in a host that already owns a window and a wgpu device.

**Non-goals:**

- CSS-like styling or arbitrary per-widget appearance. Appearance comes from themes (see [Theming](#theming)).
- Absolute positioning in layouts.
- An animation framework. Simple state transitions (hover, press) are in scope.
- Rich text editing beyond multi-line plain text with attributes.
- Mobile platforms.
- Imitating the native appearance of other toolkits (Windows, macOS, GTK). Silica themes can follow system preferences such as dark mode and the accent color, but silica draws its own widgets.
- **The web, as a supported target.** However, the core crates (`silica-color`, `silica-layout`, `silica-wgpu`, `silica-gui`) are kept compatible with `wasm32-unknown-unknown`, and CI checks that they build for it. A web host is not provided. See the decision log for what this costs.

---

## Design principles

Each principle says what is enforced and why. The rest of this document describes how.

### 1. Meaning over appearance
Code that builds the UI says what things *are*, never what they look like. Colors, visuals, fonts and sizes are named by their role (`background`, `accent`, `button.delete`, `status.warning`), and the theme decides how each role looks.

**Chrome is semantic; content is data.** The interface itself (panels, buttons, text, borders) uses roles only. A literal color may appear in the API only where the color *is* the content: an image, a swatch showing a color the user picked, a series in a chart of user data.

*Why:* apps look consistent, every theme (light, dark, high contrast) works everywhere, and the interface communicates intent rather than decoration.

### 2. Themes own appearance; apps extend themes
No theme can predict every role an application needs. Instead of letting apps bypass the theme, silica lets apps **extend** it: an app ships a small theme extension that defines its own roles (`status.warning`, `chess.square.dark`), with values for each kind of base theme. UI code still uses roles only, and the app still controls its own appearance.

Theme metrics (minimum sizes, padding, font sizes) also live in the theme. Widgets contain no appearance constants.

### 3. Catch mistakes early
A mistake should be caught at the earliest possible point, in this order of preference:

1. **At compile time.** This is the default. Typed handles, typed events, typed roles, and builders whose required inputs are parameters of `build`.
2. **At load time**, for things that are data and so can't be checked by the compiler, such as theme files. Loading fails with a clear error naming what is missing.
3. **Never during interaction or drawing.** No user mistake should cause a panic or silent misbehavior while the UI is running.

The limit is ergonomics: compile-time checking must not make the API cumbersome or prevent apps from using their own types. Where silica accepts a run-time check for this reason, it is listed in the decision log.

### 4. Layout by constraints, never by coordinates
Widgets are placed by containers using direction, alignment, gap, grow and minimum and maximum sizes. There is no absolute positioning.

*Why:* layouts adapt to window size, translated text, font size and display scale.

### 5. Retained tree, typed handles
The app builds a tree of nodes and changes it through typed handles (`WidgetId<T>`). It never holds references to widgets.

*Why:* this avoids conflicts with Rust's borrow rules, and slotmap keys are versioned, so a handle to a deleted widget is detected instead of pointing at a new one.

### 6. Deferred side effects
Widget callbacks never run while input is being dispatched. They are queued and run afterwards, with mutable access to the GUI and to application state.

*Why:* the tree is never changed while it is being traversed, and callbacks can freely change any part of the UI.

### 7. Everything works from the keyboard
Every interactive widget can be focused and operated without a pointer. Tab order follows tree order, so it always matches the visual order of the layout.

### 8. Accessible by default
Every widget exposes its role, name, state and actions to assistive technology (through AccessKit). Where a widget would otherwise have no accessible name (an icon-only button, for example), the builder requires one.

> **Current state:** as described. Buttons are named by the labels inside them, and `ButtonBuilder` can only build once it has a label or an accessible label, which the compiler checks. Check boxes, sliders and dropdowns take a name when they are created. The whole accessibility tree is rebuilt after each frame.

### 9. Platform conventions win
Silica follows established desktop behavior rather than inventing its own:

- Buttons activate on pointer **release** inside the widget, so dragging off cancels.
- Escape closes popups and dialogs. Enter triggers the default action.
- Destructive actions use a distinct role (`button.delete`) and are never the default action of a dialog.
- Interactive widgets have a theme-defined minimum size, so they are easy to hit.

### 10. Resolution independence
All sizes that apps and themes write (styles, metrics, font sizes) are in logical units. Silica applies the display scale factor, and lays out and draws in whole physical pixels, so edges stay sharp at every scale. See [Units and scaling](#units-and-scaling).

### 11. Platform-agnostic core
`silica-gui` doesn't depend on a windowing library. Input arrives through small traits, rendering uses wgpu, and `silica-app` is just one possible host.

*Why:* silica can be embedded in a host that owns the window, such as a game engine. This also keeps the core crates usable on the web.

### 12. Small scope, done properly
It's better to have fewer widgets that are complete (keyboard, accessibility, display scaling, theming, tests) than many that are partial.

---

## Architecture

| Crate | Responsibility | Depends on | Builds for wasm |
|---|---|---|---|
| `silica-color` | Linear `Rgba` and gamma-encoded `Rgba32Gamma` colors. | – | yes |
| `silica-layout` | Generic layout engine: layout `Style`, `Area`, box/stack/grid layouts. Knows nothing about colors or drawing. | – | yes |
| `silica-wgpu` | Typed buffers, quad batchers, nine-slice drawing, textures. | color | yes |
| `silica-asset` | Loading assets that apps bundle: sources (directory, memory, subdirectory, and zip archives behind a cargo feature) and decoding (YAML, and PNG into CPU images). No GPU types. | color | yes |
| `silica-theme` | Theme data: typed roles, the theme file format, loading, extensions, variants, validation and fonts. The built-in themes. System theme discovery behind the `system` cargo feature. No GPU types. | color, asset | yes, without `system` |
| `silica-gui` | Widget tree, input routing, focus, events, the renderer (which draws theme roles and uploads theme images), built-in widgets. | color, layout, wgpu, theme | yes |
| `silica-app` | The desktop app layer, built on winit: the window, the event loop and `run`, and the platform integration (input and input methods, cursor, clipboard, accessibility). Later also multiple windows, menus and dialogs (Phase 7). Its conversions from winit events are public, for other winit hosts. Enables system themes. | gui, wgpu, theme | no |

> **Current state:** `silica-theme` holds the current theme format (`StandardTheme`) and the font system, but none of the role-based design below yet (Phase 5); the `Theme` trait that draws widgets is still in `silica-gui`. `silica-layout` depends on `silica-color` because the semantic `Color` enum and the visual fields (`background_color`, `border_color`) live in its `Style`; these move to `silica-theme` in Phase 5. CI checks that the core crates build for wasm.

---

## Core concepts

### Nodes and the tree
- A **node** is an entry in the tree. It has a layout style, an optional surface role (its background and border), a computed `Area`, and optionally a **widget**. A node without a widget is a plain container.
- Nodes are stored in a `SlotMap` and identified by `NodeId`. `WidgetId<T>` is a typed `NodeId` that can only point at a widget of type `T`. Only `Gui` creates `WidgetId`s, so their type is always correct.
- Trees are built with builders (`NodeBuilder`, `ButtonBuilder`, `LabelBuilder`, …) and changed through `Gui` (`add_child`, `remove_child`, `delete`, style changes).
- **Ownership:** a node removed from its parent is *detached*, not destroyed. It stays allocated, and the app may attach it again later. This is how content is swapped, for example between tabs. `Gui::delete` destroys a node and its whole subtree.
- When a node is deleted or detached, `Gui` clears every reference it holds to it: focus, pointer capture, popups.
- **Stale handles:** `Gui` accessors return `Option`, which is `None` for a deleted node. The convenience methods on `WidgetId<T>` (such as `label.set_text(gui, …)`) do nothing for a deleted node. This is deliberate: deferred callbacks can legitimately outlive the widget they refer to, as when a popup closes.
- Tree operations that would corrupt the tree (adding a node as its own descendant, for example) panic with a clear message. These are programming errors in tree construction, not interaction-time failures.
- **Popups** are nodes drawn above the root at a given point, outside normal layout. They are kept inside the window bounds and laid out again when the window resizes.

> **Current state:** Visual properties are still raw fields on `Style` (Phase 5).

### The `Widget` trait
A widget implements four responsibilities. The contracts are part of the design. The exact signatures will change in Phases 4 and 5.

- **`measure(available_space) -> Size`:** returns the widget's intrinsic content size.
  - It is called once per layout pass, and must return the same result for the same input.
  - The available space is a `SizeLimit`: each axis is either a number of pixels or unbounded, so arithmetic on it can't turn "unbounded" into a large number. A widget must still return a finite size for an unbounded axis.
  - The widget must not assume that the final layout area equals the size it returned.
- **`layout(area)`:** called once per layout pass with the final `Area`. Widgets cache anything that depends on their final size here.
- **Input:** called for every routed event, including events another widget has already consumed (so the widget can clear its hover state). Returns whether it consumed the event. See [Input](#input).
- **`draw(renderer, area)`:** draws within the node's area, using theme roles.

A widget also declares whether it can take focus and what it exposes to accessibility.

### Style and layout
- **Box model**, from the outside in: margin → border → padding → content.
  - `Area.background_rect` is the padding box. The surface (background and border) is drawn here.
  - `Area.content_rect` is the content box. Widgets draw into it.
- **Two passes**, each visiting every node once:
  - `measure` runs bottom-up. A node's size is the larger of its children's combined size and its widget's intrinsic size, clamped to `min_size` and `max_size`, plus the box offsets.
  - `layout` runs top-down. Each container assigns rectangles to its children.
- **One set of rules for both passes:**
  - Gaps go between the children that take part in layout, which are all but the collapsed ones.
  - In a box or grid, the children that don't grow are measured first, each in the whole space less the gaps. The children that grow then share what is left. Order only decides placement.
  - A child is never given less than its measured size or more than its `max_size`. A child held back by its maximum size is placed in its space by the parent's alignment.
- **Layouts:**
  - `Box`: children in a row or column, with `direction`, `gap`, `main_align`, `cross_align` and per-child `grow`. Extra space is shared equally between children that grow, and leftover pixels are distributed so none are lost.
  - `Stack`: children overlap, each aligned within the parent.
  - `Grid(columns)`: children fill the grid in order. Each column is as wide as its widest child, and each row is as tall as the tallest child.
- **Alignment:** a container's `main_align` and `cross_align` place its children in every layout. A child can override the cross alignment with `align_self`, which works the same in every layout.
- **Overflow:** when `overflow` is set on an axis, children are measured unbounded on that axis and don't contribute to the parent's size on it. Scroll areas use this.
- **Content that doesn't fit:** children keep their measured size and overflow the parent's content box. The parent records this in its `Area`, the overflowing parts are clipped to the content box when drawing and for pointer input, and debug builds log a warning naming the parent.
- **Visibility:** a node is `Visible`, `Hidden` (not shown, but keeps its space) or `Collapsed` (not shown, and takes no space and no gaps). A node is also hidden if it receives no more space than its box offsets.
- **Surfaces:** a container's background and border come from a **surface role** (`panel`, `group`, `popup`, `field`, …), not from colors set in code. The theme defines each surface's background, border color and border width. `Gui` feeds the border width into layout.

> **Current state:** `Style` has raw `background_color`, `border_color` and `border` fields (Phase 5). Tabs use a negative gap as a workaround.

### Units and scaling
Layout runs in **integer physical pixels**.

- Style values and theme metrics are written in integer logical units, and font sizes in logical units that may be fractional. Before measuring, each value is converted once to `round(value × scale)` physical pixels. A non-zero value is at least 1 pixel, so a 1-unit border never disappears.
- Measuring, layout, `Area`, hit-testing and drawing all use the converted values. Pointer positions from the host are already in physical pixels. Text is shaped at its physical size, so the text that is measured is the text that is drawn.
- Each value is rounded on its own, so sizes don't scale exactly: at 150%, a 1-unit gap is 2 pixels, not 1.5. This is deliberate. Sharp, consistent edges matter more than exact proportions.
- Logical and physical sizes have different types (euclid unit parameters), so mixing them up is a compile-time error. The types apps use for styles have no prefix (`Size`, `SideOffsets`), and physical ones do (`PhysicalSize`, `PhysicalRect`).
- A change of scale factor converts every value again and lays out the whole tree, including reshaping text.

> **Current state:** as described. Nine-slice images are drawn with their corners scaled, but from an atlas made for 100%, so they are magnified and slightly soft at higher scales. Themes will be able to provide images for other scales in the new theme format (Phase 5).

### Invalidation
There are two kinds of invalidation:

- **Redraw:** the appearance changed, but sizes didn't.
- **Layout:** a measured size may have changed. Layout implies redraw.

How a change is signaled:

- **During input,** a widget signals through its context.
- **Outside input** (in callbacks, timers, or app code), every change goes through `Gui`, because the `WidgetId<T>` methods take `&mut Gui`. Getting a widget mutably marks a redraw. Widget methods that can change a size (`set_text`, for example) also request layout for that node.
- **The host asks `Gui`** whether a frame is needed, after input, after running events, or at any other time. The host never has to guess.

Layout currently covers the whole tree. A later optimization can limit it to the changed node and its ancestors, up to the first ancestor whose size can't change.

> **Current state:** as described, except that layout always covers the whole tree. `request_layout` already names the node, so limiting layout later won't change any callers (ROADMAP Phase 6).

### Input
The host converts platform events into silica input events and passes them to `Gui`. Each event is routed in one of two ways.

**Pointer events:**
- Hit-testing happens in visual space: scroll offsets and clip regions are applied. The topmost widget is tried first: depth-first, children before parents, later children before earlier ones.
- A widget returns `Pass` (not consumed) or `Block` (consumed). Widgets later in the routing still see a consumed event, marked as blocked, so they can update their hover state without reacting to it.
- Pressing on a widget **captures** the pointer until release, so drags continue outside the widget. A click activates on release, and only if the pointer is still inside the widget.
- A modal popup **grabs** input: while it is open, it receives all input, and a click outside it closes it.
- Moving the pointer out of the window clears hover state. The wheel scrolls the innermost scroll area under the pointer.

**Keyboard events:**
- `Gui` keeps at most one **focused** widget. Clicking a focusable widget focuses it, and Tab and Shift+Tab move focus in tree order. The theme draws a focus indicator after keyboard navigation.
- Key events are routed in this order:
  1. the focused widget;
  2. its ancestors, so containers, dialogs and popups can handle Escape, Enter and arrow keys;
  3. keyboard shortcuts;
  4. if nobody handled the event, it is returned to the host.
- Text input (including IME composition) goes only to the focused widget, separately from key events.
- Shortcuts use a typed key (not a character) plus modifiers. Shortcuts without a modifier are suppressed while a text input has focus, so typing never triggers them.
- While a modal popup or dialog is open, focus stays inside it.

**Unhandled input:** any event that no widget consumed is returned to the host. This lets a game, for example, use clicks that didn't land on the GUI.

- Widgets choose the cursor shown over them (a text beam over text, a resize arrow over a splitter). The host applies it.
- A second press of the same button close by, soon after the first, counts as a double click, and a third as a triple click.

> **Current state:** pointer routing is as described. The wheel goes to the topmost widget under the pointer that consumes pointer events, then bubbles up through its ancestors until a scroll area that can scroll takes it. Key events are routed as described; shortcuts are seen by every widget after the focus chain and Tab, and buttons handle their own. Tab order follows the visual order, so the children of a box or grid with a reversed direction are visited last to first. The focus indicator is a ring in the theme's accent color until themes have a focus visual (Phase 5). Shortcuts without Ctrl, Alt or the logo key aren't routed while a text field has focus. Focusing a widget from the keyboard scrolls it into view, and text fields keep their caret in view.

### Events and callbacks
Widgets don't call application code directly. They queue an event, and the host runs the queue after dispatch.

- **Typed events.** An event handler has a parameter type known at compile time: `EventFn<P>`. A slider's handler receives an `f32`, a toggle's receives a `bool`, and a dropdown's receives the app's own option type `T`. When an event is queued, the handler and its parameter are bound together, so there is no run-time downcast.
- **The event context.** Each handler receives an `EventContext`, which provides:
  - `gui()`: mutable access to the `Gui`;
  - a typed handle to the widget that raised the event;
  - `app::<A>()`: mutable access to the application's state (see below).
- **Application state.** The host passes one application state value when it runs the queue. Handlers reach it with `ctx.app::<A>()`. **This is the one deliberate run-time type check in the event system.** Checking it at compile time would need a type parameter on `Gui`, on every widget and on every handle, which would make the whole API cumbersome. A mismatch can only come from the host passing the wrong type, and the first handler that runs reports it with a message naming both types.
- Handlers may queue more events. The queue runs until it is empty.

- **Raising events.** A widget queues its own events from `Widget::input` with `EventExecutor::queue`, without naming itself: the source is the widget handling input. A handler can raise further events from the same widget the same way, or name any widget as the source with `queue_from`. Events that no widget raises (`EventFn<P>`, with no widget type) have no source.

> **Current state:** as described.

### Rendering
- Rendering is split into two steps, following the usual wgpu pattern:
  - **prepare**, outside the render pass: lay out if needed, shape text, upload buffers and glyphs;
  - **render**, inside a render pass that the host provides: record draw calls.
- `Gui` borrows the host's wgpu device and queue. It owns only its own resources: pipelines, the glyph atlas and theme textures.
- The tree is drawn in order (root, then popups). Each node draws its surface, then its widget, then its children.
- Quads are batched into one instanced pipeline, with a new draw call each time the texture changes. Text is drawn by glyphon.
- Scroll areas clip and offset their subtree. Clip regions nest: each one is intersected with its parent's and with the render target.

> **Current state:** as described. `Gui::prepare` records the frame as a list of commands (runs of quads that share a texture, text, scissor changes) and uploads the quads in one buffer; `Gui::render` replays them. Text renderers are pooled by the `Gui`, not owned by widgets. The target format may be sRGB or not: on a target that isn't, the quad shader encodes sRGB and glyphon uses its matching color mode.

### Theming
A theme is data: a configuration file, a texture atlas and fonts, loaded from any `AssetSource` by `silica-theme`. `silica-theme` has no GPU types, so a `Gui` can be built in tests without a device; `silica-gui` uploads the atlas and draws the roles. The theme defines **roles** of four kinds:

| Kind | Examples | Value |
|---|---|---|
| Color | `background`, `foreground`, `accent`, `border` | an `Rgba` |
| Surface | `panel`, `group`, `popup`, `field` | background, border color, border width |
| Visual | `button`, `button.confirm`, `button.delete`, `tab`, `checkmark` | a nine-slice or image, for each state |
| Metric | `button.min_size`, `font.body`, `spacing.gap` | a size or number in logical units |

**Roles in code are typed constants**, such as `ColorRole::ACCENT` or `VisualRole::BUTTON_DELETE`. Each kind has its own type, so a color role can't be passed where a visual is expected.

**States.** A visual role defines its look for normal, hover, press, disabled and focused, with toggled as a modifier. A missing state is derived from the normal look by rules the theme sets (tint, fade).

**Fallback along the role name.** A role whose name extends a built-in role falls back to it. For example, an app can use `button.publish`, which looks like `button` until a theme or extension defines it.

**Variants.** Every theme declares its variant (`light` or `dark`, with high contrast possible later). A theme can come as a light and dark pair, so that an app can follow the system's preference.

**Theme extensions.** An app adds its own roles with an extension file loaded on top of the base theme. A value may be:

- a literal (`"#c03030"`);
- a reference to another role (`accent`), so it follows whichever theme is loaded;
- a map of values for each variant.

```yaml
# app/theme/status.yaml: a theme extension
colors:
  status.error:
    light: "#b42318"
    dark: "#f97066"
  status.warning:
    light: "#9a6700"
    dark: "#d29922"
  status.ok: accent            # follows the base theme's accent color
visuals:
  button.publish: button.confirm
```

**Validation.** The app declares the roles it uses as a role set in code, and passes the role set when the theme loads. Loading fails, naming each missing role, if the base theme and its extensions don't define (or fall back to a definition of) every role in the set. A role can therefore never be missing while the UI is running.

**Where themes come from.**

- **Built-in.** `silica-theme` embeds a light and a dark theme with `include_bytes!`. They need no files and are always available.
- **Bundled with the app.** An app can ship its own theme, loaded from any asset source, including bytes embedded with `include_bytes!`. Embedded hosts such as games do this (or use a built-in theme) to stay self-contained.
- **From the system** (Linux). Themes installed on the system or by the user, in standard data directories, so users can install custom themes. The user chooses a theme in a setting shared by all silica apps, and desktop preferences (light or dark, accent color, contrast) apply on top. Apps don't need to bundle a theme. This is only available with the `system` cargo feature of `silica-theme`.

**Switching at runtime.** `Gui::set_theme` replaces the theme while the app runs, for example when the user picks another theme or the desktop switches between light and dark. The new theme is validated against the app's role set first, and if that fails, the old theme stays and the error is returned. After switching, all text is reshaped and the whole tree is laid out again. To make this possible, widgets hold roles and resolve them when measuring and drawing; they never keep values resolved from the theme.

**Fonts.** A theme lists font files that it bundles, system font families, or both. A theme that bundles its fonts never touches system fonts, so a bundled or built-in theme works the same everywhere. System fonts, including fallback to them for characters the theme's fonts don't cover, are loaded only with the `system` feature and only when the host enables them. Loading a theme that names a system font without them fails, naming the font. System fonts are never required: some antivirus software flags games that load them on Windows.

> **Current state:** a `Theme` trait with methods for specific widgets (`draw_button`); a fixed palette of five colors plus `Color::Custom` for anything else; metrics hard-coded in widgets; no extensions, validation, variants, runtime switching or system themes; fonts are always bundled (Phases 5 and 8). The light and dark themes are built in (`StandardTheme::light` and `dark`). The current `config.yaml` format will be replaced; until then it is documented in the docs of `silica_theme::StandardTheme` ([source](silica-theme/src/format.md)).

### Embedding
Silica can run inside a host that owns the window, such as a game engine. The responsibilities are split as follows.

**The host owns** the window, the event loop, the wgpu device and queue, the frame, the render pass and timing. Silica never blocks, never starts threads, and never takes over the event loop.

**Silica owns** the tree, layout, input routing, focus, its own GPU resources and its accessibility tree.

**On each input event**, the host:
1. converts the event and passes it to `Gui`;
2. uses the event itself if silica returns it unhandled;
3. runs the event queue with its application state;
4. asks `Gui` whether a frame is needed.

**On each frame**, the host:
1. tells `Gui` the area it covers and the scale factor;
2. calls prepare, then calls render inside its render pass. A game usually draws the GUI last, on top of the scene.

**Self-contained.** An embedded app takes nothing from the system. It uses a built-in theme or one it embeds, with bundled fonts, and builds `silica-theme` without the `system` feature, so silica can't read system theme directories, settings or fonts.

`silica-app` is itself a host that follows this contract. Silica keeps one embedding example (a wgpu scene with a GUI overlay), so the contract is tested without the game.

> **Current state:** as described. The contract is documented in the `silica_gui` crate docs (Embedding), and the `embed` example in `silica-app` follows it with its own winit loop, device and scene. There is no `system` feature yet (Phase 5), so silica never reads from the system.

---

## Custom widgets

Custom widgets follow the same rules as the built-in ones:

- **Appearance:** draw with theme roles only. App-specific roles come from the app's theme extension. Literal colors only for content.
- **Size:** follow the `measure` contract. Take sizes from theme metrics rather than constants.
- **Invalidation:** request layout when the measured size may change, and redraw when the appearance changes.
- **Mutation:** expose changes as methods on `WidgetId<YourWidget>` that take `&mut Gui`, so invalidation and stale handles are handled consistently.
- **Events:** expose callbacks as typed `EventFn<P>`.
- **Keyboard and accessibility:** declare focusability, handle the keyboard equivalents of every pointer action, and report the role, name and state.
- **Builders:** make every required input a parameter of `build` (for example, the click handler, or the accessible label of an icon-only button), so it can't be forgotten.

A step-by-step guide will be written once the `Widget` trait and theme API are stable (after Phase 5).

---

## Decision log

| Decision | Reason |
|---|---|
| Themes are extended by apps; there are no ways around the theme in UI code. | Themes can't predict every role an app needs. Extensions keep UI code semantic and still give apps control over their own appearance. |
| Literal colors are allowed only for content. | A color that *is* the data (a user's chosen color, an image) has no meaningful role. |
| Roles are typed constants; theme data is checked when it loads. | Theme files are data, so the compiler can't check them. Load time is the earliest possible point. |
| Event parameters are typed (`EventFn<P>`). | Removes the run-time downcast with no cost to ergonomics, and apps can still use their own parameter types. |
| Widgets queue their own events without naming themselves, and the source's type is checked when the event is queued. | A widget doesn't know its own id while handling input, and passing it in would add a parameter to every `input`. A mismatch is a bug in the widget, not the app, and panics the first time the event is raised, like other construction bugs. |
| App state is reached with one run-time type check (`ctx.app::<A>()`). | A compile-time check would put a type parameter on `Gui`, every widget and every handle. The check is in one place and fails on first use with a clear message. |
| `Gui` accessors return `Option`; `WidgetId` convenience methods do nothing for deleted widgets. | Deferred callbacks can legitimately outlive their widget, so this isn't treated as an error. |
| Corrupting tree operations (cycles) panic. | These are construction bugs, found immediately in development, and silently ignoring them would hide them. |
| Detached nodes stay allocated until `delete`. | Lets apps swap content (tabs, pages) without rebuilding it. |
| Tab order is tree order; there are no manual tab indices. | Keeps keyboard order consistent with the visual layout. |
| Shortcuts without a modifier are suppressed while a text input has focus. | Typing must never trigger commands. |
| Buttons activate on release. | Platform convention; dragging off cancels. |
| The semantic color type moves from `silica-layout` to `silica-theme`; container appearance becomes surface roles. | Layout shouldn't know about appearance, and containers should be semantic too. |
| Layout runs in integer physical pixels. Logical values from styles and themes are rounded to whole pixels once, before layout. | Integer layout has no floating-point error, and keeps every edge on a pixel, so borders and text are sharp at any scale. Laying out in logical units would put edges between pixels at fractional scales (1 unit is 1.5 pixels at 150%), so it would need floating-point layout plus pixel snapping. The cost is that sizes don't scale exactly proportionally. |
| Theme data lives in its own crate, `silica-theme`, with no GPU types. `silica-gui` only draws. | A `Gui` can be built in tests without a device. Roles, the file format, validation and their documentation have a home, and the GPU split is enforced by the crate boundary instead of by discipline. |
| `silica-asset` is a general loader for apps that bundle assets. Code written only for the game engine moves to the game's repository. | The game no longer lives here. Everything silica exports should be something silica uses, documents and supports. |
| Themes can be switched at runtime, so widgets never keep values resolved from the theme. | Following the system's light or dark preference, and letting users change theme without restarting apps. Designing for it now costs little; retrofitting it would touch every widget. |
| On Linux, apps can use the system theme, including themes users install, instead of bundling one. | Silica aims to be usable as a Linux desktop toolkit, where apps should look consistent and follow the user's choice. |
| Access to the system (theme directories, settings, fonts) is behind a cargo feature and is never required. Built-in and embedded themes need nothing from the system. | Embedded apps such as games must be self-contained, and loading system fonts has caused games built with silica to be flagged by antivirus software on Windows. A cargo feature makes this a compile-time guarantee. |
| The desktop host is an app layer (`silica-app`), not a generic winit wrapper. It has no trait for apps that take over the render loop: hosts that own the loop embed `silica-gui` directly. | The game engine has its own windowing, so a generic winit layer would have had no other user, and the app layer's features (multiple windows, menus, dialogs, accessibility, input methods) all need winit anyway. Its winit event conversions stay public for other winit hosts, and can become their own crate if one needs them without the app layer. |
| Colors are linear. Desktop apps render to an sRGB surface, so the GPU encodes colors and blends linearly. On a host's target that isn't sRGB, silica encodes colors itself, and blending happens in gamma space. | Linear blending is correct, and an sRGB surface gets it for free. A host's target is the host's choice; matching it keeps the GUI's colors right and its blending consistent with the host's own drawing. Float (HDR) targets are taken to be linear. glyphon's color modes follow the same rule: they only decide whether the text color is converted to linear, which a render test confirmed. |
| Rendering borrows the host's device and is split into prepare and render. | Hosts (games especially) own the device and the frame. This is the usual wgpu integration pattern. |
| The web isn't a supported target, but the core crates stay wasm-compatible. | The core crates already build for `wasm32-unknown-unknown`, and CI checks that they keep doing so. Keeping them that way should cost only that check and a memory asset source. Supporting the web would also need a web host (canvas, async startup) and fetch-based asset loading, which are out of scope for now. |
