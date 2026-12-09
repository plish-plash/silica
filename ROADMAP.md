# Silica Roadmap

Silica is a small, retained-mode GUI library for native desktop apps that can also be embedded in a game engine. It deliberately covers less than Qt or GTK, and in exchange it enforces good UI practice. See [DESIGN.md](DESIGN.md) for the principles and the visual design language, and [ARCHITECTURE.md](ARCHITECTURE.md) for the core concepts.

The phases are listed in the order they should be done. Within a phase, tasks are roughly in priority order. Phases 3 and 4 can overlap, but anything that changes the `Widget` trait (Phase 4) should land before the widget set grows (Phase 6). That way each change touches only a handful of widgets.

---

## Phase 0: Housekeeping and moving out the game engine

**Goal:** this repository contains only the GUI library, and its API can change freely without breaking the game.

### Move `silica-game` to its own repository
`silica-game` depends on `silica-asset`, `silica-env`, `silica-gui`, `silica-wgpu` and `silica-window`. Nothing in silica depends on `silica-game`. `silica-env` is used only by `silica-game`.

- [x] Create the new `silica-game` repository, keeping history if you want it (`git filter-repo --path silica-game --path silica-env`, or `git subtree split`).
- [x] Move `silica-game/` and its examples and assets (`examples/assets/theme` is a copy of a silica theme) into the new repository.
- [x] Decide where `silica-env` goes. **Recommendation: move it with the game.** Nothing in silica uses it, and `setup_env` has a game-specific working-directory hack (`silica-*` → `examples/`). If desktop apps later want crash logs, add a smaller, cleaner version to silica.
- [x] Point the game's dependencies at silica as git dependencies pinned to a commit (`silica-gui = { git = "...", rev = "..." }`). For local co-development, use a `[patch]` section in the game's workspace that points at a local checkout, rather than path dependencies committed to the repository.
- [x] Remove `silica-game` and `silica-env` from the silica workspace `members`.
- [x] Build both repositories and run every example in each.

### Housekeeping
- [x] Fix the README: it says "General-purpose", which contradicts the design goal. Give a one-paragraph pitch, link DESIGN.md and ROADMAP.md, and say how to run the examples.
- [x] Add CI (GitHub Actions or similar) that runs `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` on Windows, Linux and macOS.
- [x] Add a CI job that checks the core crates build for the web: `cargo check --target wasm32-unknown-unknown -p silica-color -p silica-layout -p silica-wgpu -p silica-gui`. If they don't build yet, record what fails and fix it in Phase 4.7.
  They already build, so the job has nothing to record.

**Done when:** the silica workspace has no game code and CI passes on three platforms.

---

## Phase 1: Write down the design

**Goal:** a new contributor (or you in six months) can understand how silica works and why, without reading every file.

- [x] Review [DESIGN.md](DESIGN.md) and confirm the decision log.
- [x] Add crate-level docs (`//!`) to every crate: what it is for, how it relates to the others, and a minimal example.
- [x] Add doc comments to every public item in `silica-gui` and `silica-layout`. Prioritize `Widget`, `InputAction`, `EventExecutor`, `EventContext`, `Style` and `Area`, since their semantics aren't obvious from their names.
- [x] Document the theme format (`config.yaml`): every key, which ones are optional, and what the fallbacks are. Ideally generate this from the config structs.
  It is in [silica-theme/src/format.md](silica-theme/src/format.md) (originally `theme/README.md`), which rustdoc also includes in the docs for `StandardTheme`. The config structs are private, so it is written by hand rather than generated; a comment on `StandardThemeConfig` asks for both to be kept in sync.
- [x] Enable `#![warn(missing_docs)]` in each crate as soon as that crate's docs are complete. CI runs clippy with `-D warnings`, so from then on an undocumented public item fails the build and the crate stays fully documented.
  Enabled in all six crates. CI also runs `cargo doc` with `-D warnings`, so broken doc links fail the build.
- [x] Turn `gallery` and `text` into documented examples, and add one that shows a realistic small app (a settings form, for instance).
  The new example is `settings`.

**Done when:** `cargo doc` produces useful output for every public item in the GUI crates, and the design principles have been confirmed.

---

## Phase 2: Testability

**Goal:** layout, input and events can be tested without a GPU or a window.

- [x] **Slim down `silica-asset`** into a general loader for apps that bundle assets (see ARCHITECTURE.md, Crates).
  - Remove the `silica-wgpu` dependency: `silica-asset` decodes PNGs into `Image`s, and the crates that need textures upload them.
  - Put zip archives (`ArchiveSource`) behind a cargo feature.

  `ArchiveSource` is behind the `zip` feature, which is off by default. `TextureAtlas` and the texture helpers on `Image` were only used by the game, so they were removed rather than moved; the game can keep its own copy.
- [x] **Create `silica-theme` and split theme data from GPU resources.** At the moment `Gui::new` needs an `Rc<dyn Theme>`, and the theme owns a wgpu `Texture`. Split this into:
  - theme *data* (palette, metrics, nine-slice rects, the theme file format and its loading, the font system), in a new `silica-theme` crate with no GPU types;
  - theme *GPU resources* (the uploaded atlas), which only the renderer in `silica-gui` needs.

  `Gui` should then be constructible in a test with fonts but no device. Move the theme format documentation (`theme/README.md`) into the crate's docs.

  `silica_theme::StandardTheme` holds the parsed config, the atlas as an `Image` and the `FontSystem`, and checks at load time that every rectangle is inside the atlas. The `Theme` trait (which draws) stays in `silica-gui` until Phase 5; its `texture()` became `atlas()`, and `Gui` uploads the atlas on its first `render`. `GuiResources` now owns the `TextureConfig`. The format documentation is `silica-theme/src/format.md`.
- [x] Add layout unit tests in `silica-layout`, covering:
  - every `Direction`, including the reverse directions;
  - `main_align` and `cross_align` for every `Align` value;
  - `grow`, including how remainder pixels are distributed;
  - min and max size, margin, border and padding;
  - `overflow`;
  - nodes that don't fit and become hidden;
  - `Stack` and `Grid` (uneven column widths, partial last row);
  - negative gaps, while they still exist.

  They are in `silica-layout/src/tests.rs`. Tests of behavior that ARCHITECTURE.md specifies but the code doesn't implement yet (remainder pixels from `grow`, grid row heights) are `#[ignore]`d with the Phase 3 item that fixes them; run them with `cargo test -p silica-layout -- --ignored`.
- [x] Add input tests in `silica-gui`: build a tree, feed synthetic `InputEvent`s, and assert on hover, press and click state, `Block`/`Grab` behavior, the unhandled event that is returned, and dispatch order between overlapping widgets.

  They are in `silica-gui/src/tests/input.rs`, with shared helpers (a test `Gui`, synthetic events, and a `Probe` widget that records what it sees) in `silica-gui/src/tests/mod.rs`.
- [x] Add event tests: callbacks are deferred, events queued by events run in the same `execute`, parameters are passed through correctly, and `request_redraw` / `request_layout` propagate.

  They are in `silica-gui/src/tests/events.rs`.
- [x] Add tree tests: `add_child` re-parenting, `delete` and `delete_children`, `clear`, stale `WidgetId`s.

  They are in `silica-gui/src/tests/tree.rs`, along with popups and layout invalidation by style changes.

Tests are concise and each checks one piece of functionality or one regression. Visual checks and whole-application behavior are checked by running the examples, not in CI, so there are no rendering snapshot tests for now.

**Done when:** `cargo test` covers layout, input and events, and every bug fixed in Phase 3 has a regression test.

---

## Phase 3: Correctness fixes

**Goal:** fix the bugs that are known now. Each fix comes with a test from Phase 2's harness.

- [x] **Redraw requests from callbacks are lost.** `GuiApp::input` reads `needs_redraw()` before `execute()` ([silica-app/src/app.rs](silica-app/src/app.rs)). Have `execute` return or keep the flag, and check it afterwards.
  `execute` now returns whether a redraw was requested during input or by a handler.
- [x] **`Label::set_text` doesn't invalidate layout**, so its measured size goes stale. A short-term fix is for the `WidgetId<Label>` setters to call `request_layout`. The long-term fix is the invalidation model in Phase 4.
- [x] **Label wrapping is inconsistent.** `measure` wraps to the available width, but `layout` clears the width when `align` is `None`, so the text is drawn unwrapped.
- [x] **Input ignores scrolling and clipping.** Hit-testing should apply the accumulated scroll offset and reject points outside the clip region.
- [x] **Nested scroll areas.** Accumulate offsets, intersect each scissor with its parent's clip and with the surface, and avoid the `to_u32()` panic on negative coordinates.
  Widgets that scroll their children now say so with `Widget::scroll_offset`, and `Gui` pushes the scroll area for them. A scroll area also no longer moves content that fits.
- [x] **`ScrollAreaBuilder` with both scrollbars** silently drops the vertical one. Support both, and remove the `todo!()`.
- [x] **Dangling ids after `delete` and `clear`.** Clean up `grabbed_node` and `popups`, or make dispatch and render tolerate missing nodes. Un-ignore `deleting_grabbing_popup_is_safe`.
  Deleting or detaching nodes now drops popups that were deleted and releases a grab held by a node that is no longer shown.
- [x] **Popups:** dispatch input to popups that don't grab, re-lay-out popups when the window resizes, and keep them inside the window bounds.
- [x] **Blank window if winit sends no initial `Resized`.** `GuiApp` only sets the layout area in `resize_window`, so if the platform doesn't report the initial size (as under Xvfb with no window manager), nothing but the background is drawn. Call `resize_window` with the initial size in `resumed`.
- [x] **`CursorLeft` isn't handled**, so hover gets stuck when the cursor leaves the window.
  `silica-app` sends the new `InputEvent::MouseOut`, after which the pointer is over no widget until it moves again.
- [x] **Ctrl hotkeys:** build `Hotkey` from the logical key, not from `event.text`.
- [x] **The glyph atlas is never trimmed.** Call `atlas.trim()` once per frame.
- [x] **Slider can divide by zero** when the track length equals the handle size.
- [x] **Unsafe tree mutation:** `set_node_children` overwrites existing children silently, and `add_child` allows cycles. Both should panic with a clear message (see ARCHITECTURE.md, Nodes and the tree).
  `set_node_children` is only reachable through builders, on new nodes; the case apps can hit is a builder child that already has a parent, which now panics too.
- [x] **`add_child` loses the parent link when re-parenting.** It records the new parent, then calls `remove_child` on the old parent, which removes the record again. The child is in the new parent's list, but `get_parent` returns `None`, and deleting the child later leaves its id in the new parent's list, so layout, input and rendering panic on it. Adding a child to the parent it already has does the same. Un-ignore `add_child_moves_parent_link`.
- [x] **Stale handles:** make every `Gui` accessor return `Option` (`get_style` and `get_area` currently `unwrap()`), and make the `WidgetId` convenience methods do nothing for deleted widgets.
  `set_style`, `modify_style`, `add_child` and `add_popup` also do nothing for deleted nodes, and `DropdownButton`'s `value` returns `Option`. `EventContext::widget` still panics; Phase 4.0 replaces it with a typed handle.
- [x] **`grow` loses remainder pixels.** Free space is divided by the number of growing children, and the remainder is dropped, so the last child stops short of the end. Distribute the leftover pixels (ARCHITECTURE.md, Style and layout). Un-ignore `grow_distributes_remainder_pixels`.
- [x] **Grid rows take their height from the first child**, so a taller child in another column is squashed. Un-ignore `grid_row_fits_tallest_child`.
- [x] **Hotkey presses are returned to the host as unhandled.** A button activated by its hotkey returns `Pass` unless the pointer is over it, so the key event is also given back to the host. Un-ignore `hotkey_is_handled`.
- [x] **Dropdown:** validate that `labels.len() == options.len()` and that the index is in range, and replace the placeholder arrow.
  `DropdownButton::create` takes options and labels as pairs, so they can't differ in length, and panics with a clear message for an index out of range. The arrow is a new `dropdown_arrow` theme image, drawn by `Theme::draw_dropdown_arrow`; the separator, which was drawn as a single pixel, is gone.

**Done when:** every item above is fixed, with a regression test wherever the fix can be tested without a window or a GPU.

---

## Phase 3.5: Layout consistency

**Goal:** the measure and layout passes follow the same rules, and `Style` has one clear way to say each thing. Layout stays at two passes: one bottom-up measure and one top-down layout, with each widget measured once per pass.

These change `Style`, so they come before Phase 6 adds widgets that depend on it.

- [x] **`min_size` and `max_size` only affect measuring.** Stretching, `grow` and stack placement ignore them, so a child with a maximum size can be laid out larger and one with a minimum size smaller. Clamp the content box in `layout`, and place the clamped box with the parent's alignment.
- [x] **Measure and layout count gaps differently.** `measure` adds no gap after a child of zero size, while `layout` does, and a `Layout::None` child takes no space but still gets a gap on each side. Use one rule in both passes: gaps go between the children that take part in layout.
- [x] **"Unbounded" doesn't survive the box model.** Subtracting margin, border or padding from `i32::MAX` gives a large finite value, which widgets and `Box` then treat as a real limit. Use a constraint type in which each axis is either a size or unbounded, so arithmetic can't turn unbounded into a number.
  `measure` takes `SizeLimit`, whose axes are `Limit::Max(pixels)` or `Limit::Unbounded`. `Style::max_size` is a `SizeLimit` too, so it no longer uses `i32::MAX` for "no limit".
- [x] **Children are measured greedily, in order.** Each child is offered whatever the earlier ones left, which can be too little or even negative, so later children overflow their parent. Measure the children that don't grow first, then offer the growing ones the space that is left. Order then only decides placement, and `ScrollAreaBuilder` no longer needs to put the scrollbar first in a reversed direction.
  Each child that doesn't grow is offered the whole space less the gaps, so a row of them can overflow rather than squeezing the later ones.
- [x] **Two ways to hide a node.** `Style::hidden` keeps the node's space, and `Layout::None` takes none. Replace both with one field, such as `visibility: Visible | Hidden | Collapsed`, so `Layout` only says how children are arranged. A collapsed node takes no space and no gaps.
  `Style::visibility` is `Visible`, `Hidden` or `Collapsed`, and `Layout::None` is gone.
- [x] **Alignment comes from different places in different layouts.** A `Box` places every child by the parent's `cross_align`, and ignores the child's own. A `Stack` uses the parent's `main_align` on one axis and the child's own `cross_align` on the other, with `direction` choosing which. Use the parent's alignments everywhere, plus one optional per-child override (`align_self`) that works the same in every layout.
  In a grid, `cross_align` now places each child within its row, and the rows are packed at the start; to position a whole grid, align the grid node in its parent.
- [x] **No defined behavior when content doesn't fit.** A `Box` never gives a child less than its measured size, so overflow spills over the parent's siblings, unclipped, while a `Stack` shrinks children to its own size, which can hide them. Pick one policy and document it, for example: children keep their minimum size, overflow is clipped to the parent, and debug builds log a warning naming the node. Do this after the greedy measuring fix above, which changes how space is shared.
  Children keep their measured size (which is at least their minimum size). The parent sets `Area::overflowed`, `silica-gui` clips its children to its content box when drawing and for pointer input, and debug builds log a warning through the `log` crate.
- [x] **`Grid` overwrites its children's measured sizes** with the size of their column, so `Area::measured_size` no longer says what the child asked for. Keep the column sizes in the grid's own pass instead.
- [x] Document that the `shrink` parameter of `measure_and_layout` is for sizing a window to its content.
- [x] *(After Phase 5)* Make `Style::gap` unsigned. Negative gaps exist only so tabs can overlap, which the tab visual should handle once the theme is redesigned.

**Done when:** every item above is done, with a regression test for each behavior change.

---

## Phase 4: Foundations (changes to the `Widget` trait)

**Goal:** settle the core models now, while there are only six widgets to update. These are listed in dependency order. ARCHITECTURE.md describes the target for each.

Before 4.7, `silica-window` became `silica-app`, the desktop app layer: its generic `App` trait, meant for the game, was dropped, since the game will have its own windowing and embed `silica-gui` directly (ARCHITECTURE.md, Decision log). `silica_app::run` replaces `run_gui_app`.

### 4.0 Compile-time checking
These change callback signatures everywhere, so they come first.
- [x] Make event handlers typed (`EventFn<P>`), binding the handler and its parameter together when the event is queued. Remove the `Box<dyn Any>` parameters.
  `EventFn<P, W>` also names the type `W` of the widget that raises it (`()` for events no widget raises). `EventExecutor::queue` takes the handler by reference with its parameter.
- [x] Give event handlers a typed handle to the widget that raised the event, instead of `EventContext::widget::<T>()`.
  Handlers get an `EventContext<W>`, whose `widget()` returns a `WidgetId<W>`. A widget queues its own events with `queue`, which checks that the widget handling input is a `W`; `queue_from` names the source explicitly.
- [x] Replace the `EventContainer` type map with a single application state value passed to the event queue and reached with `ctx.app::<A>()`.
  `execute(&mut gui, &mut app)`, and `run_gui_app` takes the app state. The `settings` example keeps its settings there.
- [x] Use a typed key plus modifiers for shortcuts instead of `Hotkey { key: char }`.
  `Shortcut { modifiers, key }`, with `Modifiers::COMMAND` for the platform's command key. `silica-app` maps letters and digits by the keyboard layout, falling back to the physical key on non-Latin layouts.

### 4.1 Invalidation model
- [x] Give widgets a way to request redraw and layout for themselves, from inside and outside input handling. For example, `Gui` keeps dirty flags, and the `WidgetId` setters set them.
  `Gui` keeps both flags until it is laid out or rendered. During input, widgets call `request_redraw` or `request_layout` on the `EventExecutor`, which passes them on to `Gui`. Outside input, `get_widget_mut` requests a redraw, so every `WidgetId` setter does too (`Button::set_enabled` and `set_toggled` used to request nothing), and `Gui::request_layout(node)` requests layout. Showing or removing a popup requests a redraw.
- [x] Give the host an API it can use to ask whether a frame is needed, for timers, async results and animations.
  `Gui::needs_redraw`, which the host can ask at any time. `execute` no longer returns a flag.

### 4.2 Pointer model
- [x] Activate buttons on **release** inside the widget, so dragging off cancels the click. This is a desktop convention silica should enforce.
  A widget that consumes a press of the primary button captures the pointer until release: it sees every pointer event first, with `GuiInput::captured` set, and everyone else sees them blocked. This replaces `InputAction::Grab`. Popup menus are now *modal* popups (`add_popup(…, modal)`): they see every event first while open, and the tree below sees it blocked.
- [x] Mouse wheel: have `silica-app` produce `MouseWheel` events, and make `ScrollArea` handle them.
  `WheelDelta` is in lines or pixels. The topmost widget under the pointer gets the event first, then its ancestors, through the new `Widget::wheel`, until a scroll area that can scroll takes it. The scroll area and its scrollbars share a `ScrollState`, so the scrollbar follows the wheel and `set_scroll`. One line is `ScrollArea::LINE_HEIGHT` (48) logical pixels.
- [x] Double-click detection (`double_clicked` exists but is never set).
  `InputKind::PointerDown { clicks }` counts presses of the same button within `Gui::set_double_click_time` (500 ms by default) and 4 pixels. `Gui` reads the time with `web-time`, which works on the web too.
- [x] Cursor icons (text beam, resize, pointer), requested by widgets and applied by the host.
  `Widget::cursor` names a `CursorIcon`. `Gui::cursor` is the one chosen by the captor or the topmost widget under the pointer. `silica-app` applies it, and `silica_app::winit_cursor` converts it for other hosts. No built-in widget changes the cursor yet. Buttons keep the arrow, as is usual on the desktop; the text field (4.6) will be the first widget to use the text beam.
- [x] Use a better input representation than the single `GuiInput` snapshot, which mixes persistent state with per-event flags.
  `GuiInput` now has the event (`InputKind`: key, pointer move, leave, down, up or wheel), the pointer position in the widget's coordinates, `blocked` and `captured`. `Gui` keeps the persistent state (pointer position, capture, previous press). `MouseButtonEvent::button` returns a `PointerButton` instead of `is_primary_button`.

### 4.3 HiDPI
- [x] Handle the scale factor by laying out in integer physical pixels (see ARCHITECTURE.md, Units and scaling). Convert each logical style value to `round(value × scale)` physical pixels (at least 1 for a non-zero value) before measuring, and convert again, then lay out, on `ScaleFactorChanged`.
  `measure` converts each node's style with `ToPhysical` when it measures the node, and caches the result for `layout`. `Gui::set_scale_factor` requests layout when the scale changes; `silica-app` passes the window's scale at start and on `ScaleFactorChanged` (the new `App::scale_factor_changed`). `Area::scale` and `GuiRenderer::scale` give widgets and themes the scale for their own sizes, and `Area::border` is the physical border.
- [x] Give logical and physical sizes separate euclid unit types: logical in `Style` and theme metrics, physical in `Area`, hit-testing and drawing.
  The units are `Logical` and `Physical`. The aliases without a prefix (`Size`, `SideOffsets`, `Rect`, ...) are logical, since apps write styles, and the physical ones have a prefix (`PhysicalSize`, `PhysicalRect`, ...). `SizeLimit` is generic over its unit and logical by default, and `PhysicalSizeLimit` is the space offered while measuring. `Style::gap` is a plain `i32` in logical pixels. The split caught one real mix-up while it was being made: borders were drawn with the style's widths.
- [x] Specify font sizes and theme metrics in logical units, and shape text at its physical size. Scale nine-slice insets, and load or rasterize nine-slice textures at an appropriate scale.
  Label font sizes, widget minimum sizes, the slider handle, the wheel's line height and the theme's nine-slice insets and icons are logical. Labels reshape at the physical size when the scale changes. Scaled theme images sample half a texel inside their atlas rectangle, so the images next to them don't bleed in. Loading atlases made for other scales is moved to Phase 5, with the new theme format: the current themes only have 100% art, so for now it is magnified.

### 4.4 Focus and keyboard
- [x] A focus model: one focused widget, Tab and Shift+Tab traversal in tree order, and a visible focus indicator drawn by the theme.
  `Gui::focused`, `set_focus`, `clear_focus` and `move_focus`, and the new `Widget::focusable`. Key events go to the focused widget (with `GuiInput::focused`), then its ancestors (with `GuiInput::focus_within`), then Tab, then the whole tree, where buttons see their shortcuts. Clicking a focusable widget focuses it. The indicator shows after keyboard navigation and is drawn by `Theme::draw_focus_indicator`, for now a ring in the accent color. A modal popup takes the focus and keeps it inside, and gives it back when removed. Tab order is the visual order, so reversed-direction containers are visited last to first (which `TabsBuilder` needs). Focusing a widget from the keyboard scrolls it into view (added in 4.6).
- [x] Every interactive widget usable from the keyboard: Space/Enter for buttons, arrow keys for sliders and tabs, Escape to close popups.
  Space presses a button and activates it on release, and Enter activates it. Sliders take the arrow keys, Page Up and Page Down, Home and End. An exclusive group (tabs) is a single Tab stop, and the arrow keys select the previous or next button. A scroll area whose content doesn't fit is focusable, and scrolls with the arrow keys, Page Up and Page Down, Home and End while it or a widget in it has the focus. A dropdown opens with Space or Enter with the focus on the selected option; Up and Down move through the options, and Escape closes the menu. Testing in headless sway found that Space's own text reset a pressed button, and that the tab bar came after its content in Tab order.
- [x] Separate key events (with repeat) from text input events.
  `KeyboardEvent` reports the key, modifiers, press or release and repeat, and `InputEvent::Text` is a separate event that goes only to the focused widget. `silica-app` passes repeats on, and sends the text a key types (not for Ctrl, Alt or logo combinations, and without control characters). Widgets see `InputKind::Key(KeyInput)` and `InputKind::Text`. Key events no longer depend on where the pointer is: they used to be blocked until the pointer first entered the window.

### 4.5 Accessibility
- [x] Integrate AccessKit. Each widget reports its role, label, state and actions, and `silica-app` connects AccessKit to winit.
  `Gui::accessibility_tree` builds an AccessKit tree from the widget tree (generic containers for nodes without a widget, under a window node that also holds the popups), and `Gui::handle_accessibility_action` performs requested actions through the new `Widget::accessibility` and `Widget::accessibility_action`. Buttons are buttons, toggle buttons, check boxes, radio buttons, tabs (in a tab list) or menu items; dropdowns are combo boxes with the selected option as value; sliders and scrollbars report their value; scroll areas their scroll position. Actions: click, focus, expand, increment, decrement, set value and scroll. `silica-app` creates the `accesskit_winit` adapter before showing the window, and sends the tree after each frame; `App` has `accessibility_tree` and `accessibility_action`. The whole tree is sent each time; sending only what changed can come with the dirty-subtree work in Phase 6. `tools/headless/atspi.sh` checks the tree that screen readers see on Linux, with a private AT-SPI bus.
- [x] Make accessible names mandatory where they can't be inferred. For example, an icon-only button must have a label.
  A button is named by the text of the labels inside it. `ButtonBuilder` is `ButtonBuilder<Unnamed>` until `label` or `accessible_label` makes it `ButtonBuilder<Named>`, and only that has `build`, so a button without a name doesn't compile (a `compile_fail` doctest checks this). `Button::create_checkbox`, `Slider::create` and `DropdownButton::create` take a name.

### 4.6 Text input
- [x] A single-line text field: caret, selection, clipboard, IME, undo.
  `TextField`, built with `TextFieldBuilder::new(name)` (the accessible name is required) and `build(gui, on_changed)`, on cosmic-text's `Editor`. Caret movement by characters and words (`Modifiers::WORD`: Ctrl, or Option on macOS), Home and End, deletion by characters and words, Shift to select, select all, click, Shift+click, drag, and double- and triple-click selection. Copy, cut and paste go through `Gui::clipboard`: a `Clipboard` trait that hosts implement, defaulting to a `MemoryClipboard`; `silica-app` installs `SystemClipboard` (`arboard`, with Wayland data control). Undo and redo keep snapshots, with typing grouped by words. IME: `InputEvent::Preedit` shows the composition at the caret, underlined, and commits arrive as text; `Gui::text_input_area` tells the host when to enable the input method and where the caret is, and `silica-app` does this. While a text field has the focus, keys without Ctrl, Alt or the logo key don't reach shortcuts. A single-line field scrolls to follow the caret, and `on_submit` handles Enter. The theme draws the field, the selection and the caret (`draw_text_field`, `draw_text_selection`, `draw_caret`), for now with palette colors.
  Screen readers get a text run for each line as shown (characters, their positions and widths, word starts), and the caret and selection as a text selection, so they can read by character, word and line and follow the caret; they can also move the caret and select (`SetTextSelection`). Widgets add nodes of their own like the runs through the new `AccessibilityContext` that `Widget::accessibility` receives.
  Not done: the caret doesn't blink (hosts have no timers yet).
- [x] A multi-line text field, built on the same foundation.
  `TextFieldBuilder::multi_line(rows)`: Enter starts a new line, the text wraps to the field's width, Up and Down move between lines, and the field is at least `rows` lines tall and grows with its text. In a scroll area, the scroll area follows the caret: widgets can ask for their `Widget::reveal_rect` to be scrolled into view with `EventExecutor::request_reveal`, which scroll areas handle in `Widget::scroll_to_reveal`. Keyboard focus changes use the same mechanism, which closes the 4.4 gap.

### 4.7 Embedding API
- [x] Let `Gui` render with a borrowed device, queue and target format, instead of a `silica_wgpu::Context` that owns the window surface. Split rendering into a prepare step (outside the render pass) and a render step (inside it).
  `GuiResources::new(gpu, format)` with a borrowed `silica_wgpu::Gpu { device, queue }`, `Gui::prepare(gpu, &mut resources)` before the pass and `Gui::render(&resources, &mut pass)` inside it. Prepare records commands (quad runs per texture, text, scissor changes) and uploads all quads at once; widgets draw text with `GuiRenderer::draw_text`, and the `Gui` pools the glyphon text renderers. Targets that aren't sRGB, as games often use, get the same colors: the quad shader encodes sRGB and glyphon uses its `Web` color mode (checked on an `Rgba8Unorm` surface in headless sway). Float (HDR) targets are taken to be linear. A render test of glyphon's color modes showed that the mode only decides whether the text color is converted to linear (`Accurate`, for sRGB targets) or passed through (`Web`, for targets that store gamma); blending is linear exactly when the target is sRGB.
- [x] Move `Context` (which owns the surface) out of `silica-wgpu` and into `silica-app`, and remove the blocking `pollster` start-up from the core crates.
  It is the private `Surface` of `silica-app`, which now picks an sRGB format from the surface's capabilities rather than forcing the sRGB variant of the default (which fails where the variant isn't supported), and otherwise falls back to the default. `silica-wgpu` no longer depends on `pollster` or `log`, and its batchers, which nothing in silica used any more, are gone.
- [x] Add a memory asset source to `silica-asset`, so apps can load themes and fonts from embedded or prefetched bytes. This also removes the last obstacle to building for the web.
  `MemorySource`, holding static or owned bytes by path.
- [x] Built-in themes: embed the light and dark themes in `silica-theme` with `include_bytes!`, so apps (and the examples) need no theme files. The examples then no longer have to run from the workspace root.
  `StandardTheme::light()` and `dark()`. The theme files moved to `silica-theme/themes`, with the font, which both used, embedded once. `silica_app::run` takes a theme instead of a directory.
- [x] Document the embedding contract: who owns the render pass, how unhandled input is returned, how the game asks for redraws, and how to stay self-contained (a built-in or embedded theme, bundled fonts, and `silica-theme` without the `system` feature).
  In the `silica_gui` crate docs (Embedding), and ARCHITECTURE.md, Embedding.
- [x] Keep at least one embedding example in silica (a colored wgpu scene with a GUI overlay), so embedding is tested without the game.
  `silica-app`'s `embed` example: its own winit loop, device and surface (preferring a format that isn't sRGB), a triangle scene, and a GUI panel whose events change the host's state; clicks the GUI returns unhandled change the scene.

**Done when:** every existing widget is keyboard-operable, exposed to AccessKit and correct at 150% scale, and an example shows the embedding API working with its own window, device and scene.

---

## Phase 5: Theme redesign

**Goal:** themes are data-driven, new widgets don't require changing the `Theme` trait, and the theme (not the widgets) owns appearance.

See ARCHITECTURE.md, Theming, for the target design, and DESIGN.md, Visual design language, for how themes should look.

The tasks are grouped in the order they will be done, about one commit per group. The atlas tool comes before typed roles, so the built-in themes are generated in the new format rather than converted by hand; the roles work may still change the tool. Roles come before surfaces and metrics, which are kinds of role, and the redraw waits until everything it uses exists. Runtime switching and extensions come last, once the format is stable.

### 1. Widget contexts

- [x] Pass `Widget` methods a context argument, as `Widget::accessibility` already gets `AccessibilityContext`. Most methods took the same few arguments (`input`, `executor` and `area`, or `renderer` and `area`), so bundling them lets later additions (the theme's roles, the focus state) reach widgets without changing every widget's signature.
  `measure` gets a `MeasureContext` (the scale and the theme), `input`, `wheel` and `accessibility_action` an `InputContext` (the area, the theme, and queuing and requests), and `draw` a `DrawContext` (the renderer and the area). `silica-layout`'s `LayoutWidget` has a `Context` type that its `measure` passes through to every widget.

### 2. Templates and the atlas tool

- [x] Draw theme images as templates, coloring each part (highlight, fill, border, shadow) when drawing (DESIGN.md, Theme images). Each look's part colors are written next to it in the theme file.
  The atlas's red, green, blue and alpha channels hold the coverage of the fill, border, highlight and shadow, and the quad shader paints each in its color. The atlas is uploaded without sRGB decoding, since it holds coverage.
- [x] Write the atlas tool: it rasterizes a few SVG sources into a template atlas and its part of the theme file, and computes the part colors from a few base colors stepped in Oklch (as `button_colors.txt` described, starting from the colors in `palette.png`, which are gone). Document it as optional. The first version reproduces the current look.
  `tools/atlas` (`cargo run -p silica-atlas -- silica-theme/themes/source/themes.yaml`) reads the sources in `silica-theme/themes/source`, and writes the atlas the two built-in themes share and both `config.yaml` files. Colors are written as a hue and an Oklch lightness (`blue 0.47`), with a chroma proportional to the lightness and the same for every hue, and a button's parts are lightness offsets from a base color. Hex colors still work. The built-in themes' colors are close to the old ones, but no longer match `palette.png` exactly.
- [x] Make nine-slices sharp on HiDPI screens (moved from Phase 4.3). First check whether one atlas for high scales, scaled down when drawing, looks good enough at 100%; if not, let themes ship an atlas for each scale and draw with the closest one.
  One atlas is enough. Themes give their atlas's `texture_scale`, and the built-in atlas is made at 2: in headless sway, it matches the old 100% art at 100%, and is sharper at 150% and 200%.

### 3. Typed roles

- [x] Replace the `Theme` trait methods for specific widgets (`draw_button(style, state)`) with typed roles of four kinds: color, surface, visual and metric. Visual roles have states (normal, hover, press, disabled, focused, toggled), and missing states are derived.
  The `Theme` trait is gone: themes are data, `silica_theme::Theme` (formerly `StandardTheme`), and widgets draw roles with `DrawContext::draw_visual`. `ColorRole` and `VisualRole` are typed constants; surface and metric roles come with groups 4 and 5. A visual has a look for each of normal, hover, press and disabled, untoggled and toggled; missing ones are derived by the theme's `states` rules. A look is a template image (a nine-slice, or an icon drawn at its own size in the foreground color) or a solid color. Focus is still drawn as a ring in the accent color until the redraw in group 6.
- [x] Fall back along the role name (`button.publish` → `button`).
  Every button-like widget's role starts with `button.` (`button.tab`, `button.checkbox`, `button.handle`, ...), so a theme that defines only `button` draws all of them like buttons. Built-in roles must be defined (after falling back) when a theme loads.
- [x] Define a new theme file format for the above, document it, and generate the light and dark themes in it with the atlas tool.
  Each look lists its part colors as literals rather than deriving them from color roles, which keeps derived colors and the Oklch math in the atlas tool, out of silica. A theme author who adds a visual role defines any matching color role alongside it.
- [x] Make buttons role-based (`button.confirm`, `button.delete`, or an app's own role) instead of using the closed `ButtonStyle` enum.
  `ButtonBuilder::role` sets the visual role, and `ButtonBuilder::kind` (`ButtonKind`: button, check box, tab, menu item) what assistive technology calls the button and whether it shows a check mark.
- [x] Add a default button role in the accent color, for the button Enter triggers.
  `VisualRole::BUTTON_DEFAULT`. Enter doesn't trigger it yet: that comes with dialogs (Phase 7).
- [x] Use the theme's foreground state colors so disabled buttons dim their labels. Remove `draw_gutter` or use it.
  Widgets set the foreground for their children (`DrawContext::set_foreground`), and a button sets its look's, faded like the look when disabled. Labels, icons and text fields draw in it. `draw_gutter` is gone.

### 4. Surfaces

- [x] Move the semantic color type out of `silica-layout` and into `silica-theme`. Replace `Style::background_color`, `border_color` and `border` with surface roles (`panel`, `popup`, `field`), drawn as nine-slices whose border is the node's border in layout. Make separators the only other source of borders. `silica-layout` then no longer depends on `silica-color`.
  The `Color` enum is gone, replaced by `ColorRole`. `SurfaceRole` has `panel` (tab pages, scroll area frames), `popup` (the dropdown menu), `field` (text fields) and `track` (slider and scrollbar tracks). A surface is a nine-slice, whose insets must be whole logical pixels, or a solid color without a border. Nodes get one with `NodeBuilder::surface` or `Gui::set_surface`, which sets `silica_layout::Node::border`. The built-in surfaces use a square `frame.svg`. Nine-slices now sample their stretched parts half a texel inside, so the frame's edge doesn't smear across a large panel.
- [x] Remove the ways around the theme from UI-building APIs (`Color::Custom`, `LabelBuilder::color`). Keep literal colors only in APIs where the color is content (an image or swatch, for example).
  `LabelBuilder::color` and `Label::set_text_and_color` take a `ColorRole`, and `Separator::new` too. Rich text spans (`set_rich_text`) still carry glyphon attributes, colors included, as content.

### 5. Metrics

- [x] Move hard-coded metrics into the theme: button minimum size, label font sizes, slider handle size, padding, gaps. Express them in a base grid unit, with one standard control height (DESIGN.md, Metrics).
  `MetricRole`s, with a `metrics` section in the theme file: `grid`, `control.height`, `button.min_width` and `button.padding`, `field.min_width` and `field.padding`, `caret.width`, `tab.gap`, `separator.width`, and the type scale `font.small`/`body`/`heading`/`title`. Labels take a font role (`LabelBuilder::font`, replacing `font_size`); button and dropdown labels use `font.body`, so they are 18 rather than 20. Widgets hold the roles: they resolve some in `measure`, `draw` and `input`, and name others in a node's `MetricStyle`, whose minimum sizes are a floor (`silica_layout::Node::min_size`) and whose spacing replaces the style's. The values are the old ones; the 4-pixel grid and 28-pixel controls come with the redraw in group 6. The scroll wheel's line height and the slider's keyboard steps stay in code: they are behavior, not appearance.

### 6. The built-in themes

- [x] Tabs: the tab bar sits on the panel with no gap, and the active tab extends its look down over the panel's top border (from the theme's `panel` surface), instead of overlapping it with a negative gap. A tab view always has its panel: `TabsBuilder` takes the content when it is created. Then make `Style::gap` unsigned (the Phase 3.5 item).
  `TabsBuilder::new` takes the content. `Style::gap` is a `u32`.
- [x] Font roles: a kind of role with a size, a line height and a weight, replacing the `font.*` metrics and the text field's fixed line height.
  `FontRole` and a `fonts` section in the theme file; the font files are now `font_files`. `LabelBuilder::font` takes a `FontRole`, and `line_height` and `font_weight` are gone from it.
- [x] Pips: toggle and exclusive buttons draw a `pip` visual at their leading edge, in a square the size of the control height, kept when off. Check boxes keep their check mark. Dropdowns keep their normal look while open.
  The slot is the button's first child, inserted with the new `Gui::insert_child`.
- [x] Focus: `focus` (rounded) and `focus.square` visual roles, drawn over the focused widget, which names the one matching its shape.
  `Widget::focus_role`, `VisualRole::FOCUS` by default; text fields and scroll areas use `FOCUS_SQUARE`. The built-in rings are 2 logical pixels wide, just inside the control's border.
- [x] Tracks: a `track` visual role that the slider draws itself, a flat rounded rectangle, replacing the `track` surface.
- [x] A `separator` color role for separators.
- [x] Redraw the light and dark themes in the visual design language (DESIGN.md): raised controls, panels and popups, inset fields, flat rounded tracks, rounded corners only on button-like widgets, no drop shadows. Draw the states it describes: hover lightens the fill, pressed is inset, disabled is flat, toggled on shows a pip in the text color, focus is an inner border in the accent color, and selection is an accent fill. Then try the focus border, the 28-pixel control height and the type scale, and settle them.
  All three are kept: the focus ring is 2 pixels wide, inside the control's border. The active tab's sides stop where they meet the panel's border, and its bottom corners are transparent, so the panel's highlight or side border shows there.
- [x] Replace Rubik with Inter (static Regular and Semibold), and define the type scale (`font.small`, `font.body`, `font.heading`, `font.title`).
  The 18pt optical size of Inter's static fonts. The first font file's family is the default sans-serif family, so weights are matched within it.
- [x] Ship a light and a dark theme that are both complete, and check that they meet WCAG contrast ratios: 4.5:1 for text, and 3:1 for each control's border or background.
  A test in `silica-theme` checks both themes: text on the background, the selection, every button and field, each control's border or fill against the window, and the focus indicator against each button. The dark theme's control borders are its lightest part, to reach 3:1.

### 7. Variants and switching

- [x] Give each theme a variant (`light` or `dark`), and let a theme come as a light and dark pair.
  A required `variant` key in the theme file, `Theme::variant`, and `Themes`: one theme, or a pair checked by `Themes::pair` to have the right variants. `Themes::built_in()` is the built-in pair.
- [x] Switch themes at runtime with `Gui::set_theme`: validate the new theme against the app's role set (keeping the old theme on failure), then reshape all text and lay out again. Widgets hold roles, never values resolved from the theme.
  `Gui::set_theme` tells every widget (`Widget::theme_changed`; labels and text fields take the new font system and reshape), recomputes surface borders, re-uploads the atlas at the next frame and lays out again. Validating against a role set, and returning an error, comes with role sets in group 8.
- [x] Follow the system's light or dark preference in `silica-app` (winit's `Window::theme` and `ThemeChanged`), switching at runtime.
  `silica_app::run` takes `impl Into<Themes>`; with a pair it starts with `Window::theme` (light if the platform doesn't say) and switches on `ThemeChanged`. The gallery, settings and text examples use the built-in pair.

### 8. Extensions and role sets

- [x] Theme extensions: apps load extension files on top of the base theme. A value can be a literal, a reference to another role, or a map of values for each variant.
  `Extension::load` or `from_bytes`, applied with `Theme::extend` (an extended copy; `Theme` is now cheap to clone) or `Themes::extend`. References resolve against the theme and the extension, falling back along names, and cycles are errors. Surfaces and visuals can only be references, since an extension can't add to the atlas. The settings example adds `status.ok`.
- [x] Role sets: apps declare the roles they use, and theme loading fails with an error naming each missing role.
  `RoleSet` constants, checked by `Theme::check_roles`, by `Themes::with_roles` (every theme of a pair, before the app starts) and by `Gui::set_roles`. `Gui::set_theme` now checks the new theme against the GUI's role set, returns `MissingRoles` and keeps the current theme on failure. `silica-app` gives its `Gui` the roles its `Themes` were checked against.

### 9. System fonts

- [x] Fonts: a theme lists bundled font files, system font families, or both. Add the `system` cargo feature to `silica-theme`, and only with it (and when the host enables it) load system fonts and fall back to them for missing characters. Without it, loading a theme that names a system font fails with an error naming the font.
  `font_files` and `system_fonts` in the theme file (generic names such as `sans-serif` work too). The host creates a `SystemFonts` and loads themes with it (`Theme::load_with`, `light_with`, `dark_with`, `Themes::built_in_with`); `silica-gui` and `silica-app` forward the `system` feature. Fonts are found with `fontique` (fontconfig, DirectWrite, Core Text) rather than fontdb's `load_system_fonts`, and only the needed faces are loaded: a named family's faces at the weights the font roles use, and a fallback font per script for characters no loaded font has, before text is shaped (`FontSystem::load_fallbacks`). The text example shows a line in several scripts, drawn with system fonts when run with `--features system`.

### 10. The custom widget guide

- [x] Write the custom widget guide (see ARCHITECTURE.md, Custom widgets), now that the `Widget` trait and theme API are stable.
  The `custom_widget` example is the guide, as commented code that CI compiles: a toggle switch, from its state to its builder. Writing it showed that a widget in another crate can't add inherent methods to `WidgetId<W>` (Rust's orphan rule), so the rule in ARCHITECTURE.md now says to use a trait there. No built-in widget has appearance constants: the remaining constants (the slider's key steps, the wheel's line height, the drag distance) are behavior.

**Done when:** a new widget can be added and themed without touching the `Theme` trait, and no widget contains appearance constants.

---

## Phase 6: Widget set

**Goal:** enough widgets for typical small desktop tools. Each widget ships with docs, tests, keyboard support and accessibility.

- [x] Reduce builder boilerplate: share `style`, `modify_style`, `parent` and `child` through a trait or macro instead of copying them into every builder. Do this first: `TextFieldBuilder` added another copy, and every widget below would add one more.
  Two traits: `Builder` (`style`, `modify_style`, `metric_style`, `parent`), implemented by returning the builder's `NodeBuilder`, and `ContainerBuilder` (`child`, `children`) for builders whose node holds children (`NodeBuilder`, `ButtonBuilder`, `ScrollAreaBuilder`). Builders are created by their widget's type (`Button::builder()`, `Label::builder(text)`, `TextField::builder(name)`) and plain containers' by `Gui::node_builder()`; the builders' `new` and the widgets' own constructors are no longer public, so built-in widgets can't be embedded in other widgets. `Slider`, `DropdownButton` and `Separator` got builders (replacing `Slider::create` and `DropdownButton::create`; `Separator::builder().color(role)` replaces `Separator::new`). `ScrollAreaBuilder`'s style and parent are now its frame's, and its scrollbars are created in `build`. `TabsBuilder` keeps its `new` until the tab view below replaces it.
  Buttons have a builder per kind (`Button::builder(label)`, `toggle_builder(label)`, `checkbox_builder(name)`, `radio_builder(label)`, `content_builder(name)`), and the type parameter of `ButtonBuilder` is the kind, so each has only its own methods and one `build`. The label or name is a parameter, which replaces the `Named`/`Unnamed` typestate and `accessible_label`; only a content button has children (a `compile_fail` doctest checks this). Tabs and menu items have crate-private builders, `ButtonKind` is crate-private, and `create_checkbox` is gone. The label is created in `build`, so the builders need no `Gui`.
- [x] Radio buttons (built on `ExclusiveGroup`) and a proper tab view that switches content itself.
  Radio buttons became a `SegmentedControl`: buttons joined in a row or column (`vertical`), whose selected segment has the selection color. `SegmentedControl::builder` is single selection, with one Tab stop and the arrow keys, and `multiple_builder` lets each segment be on or off on its own, which replaces toggle buttons (and with them the pip). Segments are drawn as `button.segment` with `draw_visual_joined`: a look can name an `inner` image of the same size and insets, whose cells are drawn along the sides joined to a neighbor (`NineSlice::draw_joined`), here a square `button_inner`. Each segment after the first is drawn over the one before by the `segment.overlap` metric, the width of the inner image's edge on each side (`[1, 1, 2, 1]`: the border, and at the bottom the shadow too), so pressed segments flip like other buttons. Pressed looks keep their border in place, with the shadow and the highlight inside it, so a pressed segment lines up with its neighbors in a row or a column. `TabView::builder().page(label, page)` switches pages itself, stacked in the panel with the inactive ones hidden, so the panel is as large as the largest page; `TabView::event_builder(content)` shares one content and calls a handler. `ExclusiveGroup` and `TabsBuilder` are gone from the public API.
- [x] Spin box / number field.
  `SpinBox::builder(name, range)` with `value`, `step` and `decimals`: a frameless text field and two small flat buttons (a crate-private `Stepper` button kind, not focusable and hidden from assistive technology) inside a `field` frame. Typing is committed on Enter, when the field loses the focus, or when the value steps: rounded to the decimals and clamped to the range, or reverted if it isn't a number; the handler gets each committed value that changed. Up and Down step, Page Up and Page Down step ten times, and the wheel steps only while the spin box has the focus. Assistive technology sees a `SpinButton` with its value and range, and can increment, decrement and set it. Groundwork for fields with buttons inside, such as a search field: crate-private `TextFieldBuilder::frameless` and `on_focus_lost`; `Widget::focus_changed` gets a `FocusContext` to queue events, which `Gui` keeps until the next `execute`; `Widget::shows_focus_for_descendants` draws the focus indicator around a widget instead of the field inside it; `InputContext::focus_within`. The theme has `arrow.up.small`, `arrow.down.small`, `spin.min_width` and `spin.button_width`.
- [x] Progress bar.
  `ProgressBar::builder(name)` with a value from 0 to 1, and `value`/`set_value` on its `WidgetId`. It draws `track.progress` (which falls back to the slider's `track`) and over it the `progress` bar: a flat outlined rounded rectangle in the default button's colors, as long as the progress but at least as long as it is tall, so its rounded ends keep their shape. Not focusable; assistive technology reads a `ProgressIndicator` as a percentage. A bar for a task of unknown length, which moves, waits for timers (Phase 7).
- [x] Group box: like a tab view with one tab, whose title is a tab styled like a panel (DESIGN.md, Surfaces and borders).
  `GroupBox::builder(title)`, whose children are stacked in a column inside a panel, spaced by the new `group.padding` and `group.gap` metrics. The title is drawn with the new `group.title` visual, a small square-cornered panel joined to the panel below (`group_title.svg`, the active tab with square corners), over the panel's top border, in `font.heading`. Assistive technology sees a group named by the title. `set_title` changes it. The settings example groups its Appearance page.
- Tooltip, tree view and table: deferred to Future work.
- [x] List view, built from a data source rather than a node per row, so that virtualization can be added later without changing the API, and with a choice of layouts (rows, or a grid, as in a file manager's icon view). Virtualization and dirty-subtree layout are deferred to Future work.
  `ListView::builder(name, build_row)` (single selection) and `multiple_builder` (Ctrl/Command+click, Shift+click, Shift and Ctrl with the arrow keys, Space, Ctrl+A); the list owns its `Vec<T>`, builds each item's content with `build_row`, and its handle has `set_items`, `insert`, `remove` and `set_item`, which keep the selection on the same items. `ListLayout::Rows` or `ListLayout::Grid`, for which `silica-layout`'s grid gained `Columns::Fill` (as many equal columns as fit, worked out from the width), replacing `Grid(usize)` with `Grid(Columns)`. Home, End, Page Up and Page Down, and Enter or a double-click to activate (`on_activated`); the list scrolls to the current item. Rows are drawn as the new `list.row` visual, padded by `list.row_padding`. Assistive technology sees a list box with options named by their labels. The new `list` example shows both layouts. Hosts report the modifier keys held with the new `InputEvent::ModifiersChanged` (`silica_app::input_events` converts winit's), so a modifier applies to pointer events only while it is held; before, `Gui` only learned modifiers from key events, and winit reports a modifier key's release before the change, so Shift and Ctrl stuck until the next key. The current row's outline is `focus.square`, which now draws its ring at the edge of something square with no border of its own (a list row, or a scroll area inside its panel); text fields and spin boxes use the new `focus.square.field`, inside the field's frame.
- [x] Splitter.
  `Splitter::builder(name, first, second)`, side by side or `vertical`, with an optional `position` (the first pane's size in logical pixels, so it keeps its size when the splitter is resized; otherwise its natural size) and `on_moved` (at the end of a drag, or after each key). The divider is a line in the `separator` color with the new `splitter.handle` (or `splitter.handle.column`) in its middle, `splitter.width` thick and grabbed anywhere along it, with a resize cursor. It is focusable: the arrow keys along its axis move it by `Splitter::KEY_STEP`, Home and End to either end. Assistive technology sees a splitter with its position. The `list` example puts its lists in a splitter.
- [x] Image / icon widget.
  Two widgets, since chrome and content differ: `Icon::builder(IconRole)`, a symbolic icon from the theme drawn in the foreground color (so it dims on a disabled button) in an `icon.size` square, and decorative; and `Picture::builder(image, alt_text)` (or `decorative_builder`), an `Image` that is content, drawn with its own colors at its natural size (a pixel to a logical pixel), shrinking to fit with its proportions, uploaded to its own texture with the new `GuiRenderer::upload_image`. `IconRole` is a new kind of role, named as in the freedesktop icon naming specification and falling back along dashes (`edit-clear-all` → `edit-clear`); themes have an `icons:` section, and the built-in ones a starter set of twelve on a 16-unit canvas with 1.5-unit strokes. `RoleSet` gained `icons`. Buttons show icons with `Button::icon_builder(name, icon)` (icon-only, square, named) and `.icon(role)` on push buttons. The new `icons` example shows them all. App icons are `Picture`s for now; symbolic icons of an app's own come with Phase 8's icon themes.
- [x] Password field: a `TextField` that masks its text.
  `TextField::password_builder(name)`, whose `TextFieldBuilder<Password>` has no `multi_line` (`TextField::builder` now gives a `TextFieldBuilder<PlainText>`). The field shows a mask character (•) for each character, including while an input method composes, and keeps its text beside the masked buffer, changing both with each edit, so editing, selection, undo and clicks work as in any field. Ctrl+C and Ctrl+X do nothing, so a password never reaches the clipboard; pasting works. The mask is one word, so word motions and a double-click take all of it rather than give away where the words are. Assistive technology sees a `PasswordInput` whose value and text runs are the mask. The gallery has one.

---

## Phase 6.5: API consistency

**Goal:** close the gaps a design review found between the principles in DESIGN.md and the public API, before Phase 7 builds dialogs and menus on it. Inside a widget, silica already enforces good practice; these items carry it to how apps put widgets together (spacing, labels, disabled states) and make widgets that do the same job have the same API.

The items are roughly in priority order. The glyphon types that were in the public API (`LabelBuilder::font_family`, `font_stretch` and `font_style`, and `pub use glyphon`) went with the switch to parley (Future work).

- [x] **Semantic spacing for app layouts.** Widgets have no appearance constants, but app layouts do: the `settings` example sets gaps of 16, 12 and 8 and a padding of 16 with literal numbers, and `Style::gap` is a plain `u32`, so nothing keeps them on the theme's grid (DESIGN.md, Metrics) or consistent between apps. The metric roles are all for widgets' insides. Add metric roles for spacing between things, named by what they separate (for example related controls, groups, sections, and a window's or page's padding), make them easy to use in a `MetricStyle`, and use them in the examples instead of literals. Then decide whether `Style`'s own lengths stay as an escape hatch (a slider's minimum width is a real need) or become grid units.
  `Style`'s lengths are in grid units (`Size`, `SideOffsets` and `SizeLimit` now have the `Grid` unit; the logical types are `LogicalSize`, `LogicalSideOffsets`, ...), with no escape hatch: `silica-layout` converts them with `Units` (the scale factor and the grid unit), and `Gui` takes the grid from the theme (`Theme::grid`, which loading checks is a whole number of pixels). A `MetricStyle`'s gap, margin and padding go into new logical lengths on the `Node` (`gap`, `margin`, `padding`, beside `border` and `min_size`) instead of into the style, since metrics such as a field's padding aren't whole grid units; `MetricStyle::new().gap(role).padding(role)` builds one. The new roles are `spacing.related` (8), `spacing.unrelated` (12), `spacing.section` (16), `window.padding` and `panel.padding` (16), and every example uses them. A splitter sets its pane's size with the new `Node::fixed_size` (`Gui::set_fixed_size`), in logical pixels, for sizes that come from input, rather than writing into the pane's style. The tests' GUI uses a grid of 1 pixel, through a theme extension, so their styles stay in pixels.
- [x] **A check box's label belongs to it.** A check box has no text of its own, so the `settings` example writes each name twice, as the row's label and as the check box's accessible name, and clicking the label does nothing. On every desktop platform, clicking a check box's label toggles it, and it makes the control easier to hit (DESIGN.md, principle 9). Give check boxes a label that is part of the control and of its hit area, which also names it.
  `Button::checkbox_builder(label)` takes the label, shown after the box, `spacing.related` apart, and the label names the check box. The check box's node holds a `control.height` square, where the box is drawn, and the label; the pointer is over it anywhere on the box or the label, but not in the space after the label when the check box is stretched. The focus indicator stays around the box. The `settings` example's check boxes no longer have a separate row label.
- [x] **A form layout.** Rows of a label and a control are the most common layout in small tools, and the `settings` example builds them by hand with a growing label, so the controls don't line up in a column. Add a form widget that aligns labels in one column and controls in another, spaced by the theme, and ties each label to its control: the control is named by its label (AccessKit's `labelled_by`), so the name isn't written twice, and clicking the label focuses or operates the control.
  `Form::builder().row(control).row_with(control, after).unlabeled(check_box).build(gui)`, a two-column grid (`Columns::Fixed` grids now size each row to its tallest child), spaced by `spacing.unrelated`. The label is the control's name, the other way round from the plan: `Gui` now keeps names (`Gui::name`, `set_name`, `NodeBuilder::name`) instead of each widget, so a form reads the name the control's builder took, and a control keeps its name outside a form. `row` takes a `WidgetId<W: Named>`, implemented by the controls whose builders take a name (and by the custom widget guide's switch), so a row for an unnamed control doesn't compile; the label also tells assistive technology it labels the control (`Gui::set_labelled_by`). Clicking a label focuses the control, or the first focusable widget inside it (`Gui::set_focus_within`). `Button::set_accessible_label` is gone, and picture alt text and group box titles are names too. The `settings` and `custom_widget` examples use forms.
- [x] **Every input widget can be disabled.** Only buttons and segmented controls have `set_enabled`; text fields, sliders, dropdowns, spin boxes, list views, splitters and tab views don't, although DESIGN.md says how a disabled control looks. Add `enabled` to their builders and `enabled`/`set_enabled` to their handles, drawn with the disabled state and not focusable while disabled.
  Done for every node at once rather than per widget: `Gui` keeps the enabled state (`Gui::enabled`, `Gui::set_enabled`, and `Builder::enabled` on every builder), inherited by descendants, so a container disables everything in it. `Gui` applies it: disabled widgets see only blocked pointer events (consumed over them), aren't focusable, don't capture the pointer, are skipped by the wheel, are drawn by `draw_visual` in the disabled state with their content's foreground faded by the theme's disabled tint, and are disabled with no actions for assistive technology. Disabling takes the focus and capture from inside. `ButtonState::Disable` and the per-widget `set_enabled` methods are gone. A disabled field surface (a text field's or spin box's frame) is drawn with the theme's `disabled` state rule, flat and faded like a disabled button; other surfaces, such as a panel, keep their look. The gallery shows a disabled text field and slider.
- [x] **A button role type.** `ButtonBuilder::role` takes any `VisualRole`, so `VisualRole::TRACK` compiles as a button's look, and nothing stops a delete button from being the default, or several buttons from being default (DESIGN.md, principle 9). Give buttons their own role type, limited to `button.*` roles (an app's `button.publish` too), and make the default button a property of the dialog or window that Enter triggers, rather than a look; a delete button can then be refused as the default. Do this before Phase 7's dialogs, which build on it.
  `ButtonRole` (in `silica-theme`, `CONFIRM`, `DELETE`, or `ButtonRole::new("button.publish")`, a `const fn` that rejects names outside `button.*` and the roles of other kinds of button, `button.default` among them), taken by `role` on push and content buttons only. `Gui::set_default_button(Option<WidgetId<Button>>)` makes one push button the default, drawn as `button.default` and reported as AccessKit's `DefaultButton`; it panics for a check box or a destructive role (`button.delete` or one named after it). Enter triggers it when nothing used the key first: a focused list, multi-line field or button uses Enter, a single-line field without `on_submit` doesn't (Enter is no longer kept from shortcuts while a field has the focus). The gallery's default button uses it; the `settings` example keeps Save as a confirm button with Ctrl+S, for Phase 7's dialogs to give a default.
- [x] **Check boxes get their own handle.** Every button kind's handle is a `WidgetId<Button>`, so `set_toggled` compiles on a push button and makes it a toggle button, which the design rules out, and check box handlers get an `EventContext<Button>`. Keep the kind in the handle (a `WidgetId<CheckBox>`, say), as `SegmentedControl<M>` and `ListView<T, M>` already do. (`Button::set_accessible_label`, which could remove a required name, went with the form layout: names are on the nodes, and can be replaced but not removed.)
  `Button<K = PushButton>` is generic over its kind, like `ButtonBuilder<K>`: push and content buttons are `WidgetId<Button>`, check boxes `WidgetId<Button<CheckBox>>` with `toggled`/`set_toggled` (a `compile_fail` doctest checks that a push button has no `set_toggled`), and their handlers get an `EventContext<Button<CheckBox>>`. Tabs, segments, menu items and steppers have crate-private kinds, and `ExclusiveGroup<K>` is generic too. `Gui::set_default_button` takes a `WidgetId<Button>`, so a check box can't be the default at compile time.
- [x] **Setters for everything apps can read.** `DropdownButton` has `value` but no way to change the selection from code. `ScrollAreaBuilder::build` returns the frame's `NodeId`, so the `WidgetId<ScrollArea>` methods can't be reached. Add `set_value` (or `set_selected`) to dropdowns, and return a handle from the scroll area's builder that can scroll.
  Dropdowns have `set_value(&T)` (the first equal option; nothing if none is), `selected_index` and `set_selected_index` (panics out of range, like the builder and `SegmentedControl::set_selected`); neither calls the handler. The scroll area is now the frame: `ScrollAreaBuilder::build` returns a `WidgetId<ScrollArea>` with `scroll` and `set_scroll`, and the viewport inside it, which offsets and clips the content and takes the wheel, the scrolling keys and the focus, is a crate-private `Viewport` (assistive technology's scroll view). The other widgets already had a setter for each getter. Because the frame became a widget, which would have made it flat when disabled, the disabled look now applies to `field` surfaces only, rather than to every widget's surface: a tab view's panel, which was flattened, keeps its look too.
- [x] **Choices return the app's values.** `DropdownButton<T>` returns the app's own option type, but `SegmentedControl` returns an index, so the `settings` example maps it back (`TextSize::ALL[index]`). DESIGN.md treats the two as one choice, picked by the number of options, so switching between them should change one line rather than the handler. Make single-selection segmented controls generic over the option type, as dropdowns are.
  `SegmentedControl<T, M = SingleSelection>` is generic over the option type, like `ListView<T, M>`, and both builders take `(option, label)` pairs, as `DropdownButton::builder` does (the `segment`/`segments` label methods are gone). A single-selection control is built and read like a dropdown: `selected_index` and a new `value(T)` on the builder, a handler that gets the option, and `value`, `set_value`, `selected_index` and `set_selected_index` on the handle (renamed from `selected`/`set_selected`), so switching between the two changes only the type's name. Multiple selection is generic too, so its handler gets the option and its new state: the builder has `selected_indices` (renamed from `selected`) and `values`, and the handle `values` and `set_value_selected` beside the index-based `is_selected`/`set_selected`. Dropdown builders got `value(T)` too, so the `settings` example sets both from its state without indices.
- [x] **One way to give a number.** A `Slider` is a value from 0 to 1, with no range or step, so the `settings` example converts minutes to and from it; a `SpinBox` takes a `RangeInclusive<f64>`, a step and decimals; a `ProgressBar` is 0 to 1; a `Splitter`'s position is in logical pixels. Give sliders a range and a step like spin boxes (a slider of minutes should snap to whole minutes). App-facing setters should take logical units: `ScrollArea::scroll` and `set_scroll` are in physical pixels, and `set_scroll` takes a `vertical: bool` where an axis would be clearer.
  App-facing numbers are `f64`. `Slider::builder(name, range)` takes a `RangeInclusive<f64>` (panicking if it is empty or not finite, like a spin box's), and `SliderBuilder::step` makes the value snap to steps counted from the start of the range (the end is always a value too); the arrow keys move by a step, or a twentieth of the range without one, and Page Up and Page Down by a fifth of the range in whole steps. Assistive technology gets the range and step. The `settings` example's slider is `1.0..=60.0` with a step of 1, with no conversions. A progress bar stays a fraction from 0 to 1, now `f64`. The scroll position wasn't in physical pixels but a fraction typed as physical: `scroll(gui, Axis)` and `set_scroll(gui, Axis, f64)` take a new `silica_layout::Axis` and keep the fraction, which needs no units and makes scrolling to either end simple; `ScrollState` (now `f64`, so a position set is read back exactly) became crate-private. A splitter's position was already in logical pixels.
- [x] **Smaller API cleanups.**
  - `Label::set_text_and_color(text, Option<ColorRole>)`, where `None` means the default color: split it into `set_text` and `set_color`.
  - Widgets have `create` shortcuts beside their builders (`Label::create`, `Button::create`, `Separator::create`), and `Gui::create_widget` and `create_node` are public, although builders are meant to be the one way to create a widget (ARCHITECTURE.md, Decision log), and `create_widget` skips surfaces and metric styles. Make the `Gui` methods crate-private, and either drop the shortcuts or record them as an accepted exception.
  - Setters that take an index (`SegmentedControl::set_selected`, a dropdown's selected index) panic when it is out of range. Decide whether that is a construction bug, as tree corruption is, or should be ignored like a stale handle, and do the same everywhere.

  `Label::set_color(Option<ColorRole>)` and `color` replace `set_text_and_color`; the `settings` example has a small `unsaved` closure for its status line. The `create` shortcuts are gone, with every use replaced by a builder one-liner, and `Gui::create_widget` and `create_node` are crate-private (the decision log says why). Out-of-range indices panic on handles as in builders, like slice indexing, while getters that return `Option` return `None` and value-based setters ignore a value with no match (ARCHITECTURE.md, Indices). That was already true almost everywhere; `ListView::remove` and `set_item`, which ignored a bad index, and `Gui::insert_child`, which put the child last, now panic too. Selection by index has the same names everywhere: `selected_index`/`set_selected_index` for one selection (dropdowns, segmented controls, tab views and list views, and their builders), and `selected_indices`/`set_selected_indices` for several (list views and segmented controls, and their builders), where tab views and list views had `selected`/`set_selected`. Multiple-selection list views and segmented controls both have `is_index_selected` and `set_index_selected` for one item, leaving the others as they are (the segmented control's were `is_selected` and `set_selected`).

**Done when:** every item above is done, and the `settings` example has no lengths in pixels, writes each control's name once, and needs no conversions between the GUI's values and its own.

---

## Phase 7: Desktop application features

**Goal:** silica can build a complete small desktop application, not just a single window, and on Linux it feels native: menus and dropdowns extend past the window, and the clipboard, drag and drop, input methods and dialogs work the way the desktop expects.

**Two backends, one app API.** winit can't do what a native Wayland app needs. It has no `xdg_popup`, and a Wayland client can't place its own windows, so a menu can never extend past the window. It can receive file drops but not start drags, and it can't parent a window to another app's (`xdg-foreign`), as a portal backend's dialog needs. Its clipboard goes through arboard, which on Wayland uses data-control: a privileged protocol that some compositors (GNOME) lack, and not how a focused app should use the clipboard. So silica gets two backends behind one API:
- `silica-wayland`: a complete Wayland backend on smithay-client-toolkit and calloop, for apps that should feel native on Linux. It grows out of Quartz's `silica-shell`, which already hosts layer-shell and session-lock surfaces through silica-gui's embedding contract.
- `silica-winit` (today's `silica-app`): for simple, single-window, cross-platform apps, with no platform-specific code. Popups and dialogs stay inside its window. Cross-platform apps accept that their menus can't extend past it.
- `silica-app`: the API apps are written against, so an app can move between backends without being rewritten. What a backend can't do either degrades (a popup stays inside the window) or is an extension of one backend (layer-shell surfaces exist only in `silica-wayland`).

Embedded hosts (a game) keep embedding `silica-gui` directly, as now.

### 1. Popups in surfaces of their own
- [x] Let `Gui` draw a popup on a surface of its own, without knowing what the surface is. Popups are nodes drawn above the root inside the GUI's area now. This needs:
  - a draw target per surface (the root, and each popup the host gave a surface), each prepared and rendered on its own;
  - input routed by surface, with positions relative to it;
  - a placement request: when a popup opens, `Gui` asks the host to place it against an anchor rectangle, with the same constraints as `xdg_positioner` (flip, slide, resize). The host either gives it a surface and reports where it ended up and its size, or refuses, and then the popup is kept inside the GUI's area as now. `Gui::add_popup` then takes the anchor instead of the absolute physical point it takes now, which is the one place apps can position something by coordinates (DESIGN.md, principle 4);
  - modal popups' grab handed to the host (an `xdg_popup` grab), and closing a popup when the host dismisses it (the compositor's `popup_done`).
- [x] Update the embedding contract (the `silica_gui` crate docs and ARCHITECTURE.md, Embedding). A host that never gives popups a surface, as embedded hosts and `silica-winit` don't, needs no changes.

### 2. The app API (`silica-app`)
- [x] Split today's `silica-app`: the winit host becomes `silica-winit`, and `silica-app` keeps the API apps use. Update ARCHITECTURE.md's crate table, and replace the decision-log entry that says the app layer's features "all need winit anyway" with this one and its reasons (the paragraph above).
  `silica-winit` has the old host, its winit conversions and clipboard, and every example; `silica-app` depends only on `silica-gui`. Windows are opened with `silica-app`'s `WindowOptions` (title, size, minimum size, resizable) instead of winit's attributes. The decision-log entry was already replaced.
- [x] An `App` trait with messages from other threads: `type Message: Send`, a `message(&mut self, gui, message)` callback, and a `MessageSender` that both backends implement (a calloop channel in `silica-wayland`, winit's `EventLoopProxy` in `silica-winit`, whose user event also carries AccessKit's). Apps without messages keep a simple `run`.
  Callbacks get an `AppContext` rather than a `Gui`, since an app can have several windows: `start` opens the first, and `message(&mut self, context, message)` reaches each window's GUI through it. Backends implement `silica_app::Backend` behind the context, and a `MessageSender` wraps a function each backend gives it. `silica_winit::run_app(themes, app)` runs an `App`; `silica_winit::run(options, themes, state, build)` stays for the simple case, as a private `App` whose `App::execute` gives handlers the app's own state. The `messages` example is a stopwatch ticked by a thread.
- [x] Unhandled input returned to the app (keys no widget used, at least), as ARCHITECTURE.md already promises.
  `App::unhandled_key(context, window, key)`, with releases included.
- [x] Logging as a standard feature of apps: `run` installs a logger unless the app installs its own, so silica's `log` messages (layout overflow warnings, the surface format it picked, clipboard errors) and the app's own appear without setup. By default it shows warnings and errors on stderr, and `RUST_LOG` filters it. No example installs a logger now, so none of these messages are printed. Embedded hosts keep installing their own, and `silica-gui` only ever calls `log`.
  `silica_app::install_logger`, which backends call when they start an app: `env_logger`, at `warn` unless `RUST_LOG` says otherwise, kept out if the program installed a logger first.
- [x] Windows and what the backend offers: opening and closing windows, popups with surfaces of their own, modal dialogs, and a way to ask whether the backend supports more than one window.
  `AppContext::open_window`, `close_window`, `windows` and `gui`; `App::close_requested`, which closes the window by default; and `AppContext::capabilities`, whose `Capabilities` say whether the backend has more than one window and popup surfaces (neither in `silica-winit`). Modal dialogs are left to task 6, whose dialogs need them.

### 3. The Wayland backend (`silica-wayland`)
- [x] Move Quartz's `silica-shell` into silica as `silica-wayland`. Share the code both backends would copy: presenting to a wgpu surface (sRGB format, resizing, recovering a lost surface), and the keyboard rules (when a key types text; shortcut keys from the layout first, then the physical key, so Ctrl+C works on Cyrillic layouts), in `silica-gui` or `silica-wgpu`.
  `silica-wayland` is on smithay-client-toolkit 0.21 and calloop, and builds only on Linux and the BSDs (elsewhere it is an empty crate, so the workspace still builds). It loads `libwayland-client` at run time and links `libxkbcommon`. Presenting is `silica_wgpu::SurfaceTarget` (with `request_device` and `Presented`), which `silica-winit`'s `Surface` wraps too; the keyboard rules are `Key::for_shortcut` and `typed_text` in `silica-gui`. The window-opening app that `run` wraps is `silica_app::SingleWindow`, shared by both backends.
- [x] Ordinary windows (`xdg_toplevel`): title, app ID, minimum size, resizing, maximized and fullscreen states, close requests, several windows.
  `WindowOptions` gains `maximized`, `app_id` and `parent` (with `modal`), and `AppContext` gains `set_title`, `set_maximized` and `set_fullscreen` (`silica-winit` has them too). A window without a size is sized to its content: `Gui::measure_root` measures the root for a limit, and the window keeps fitting its content at each new scale until the compositor gives it a size of its own. A window with a modal parent blocks the parent's input until it closes.
- [x] Popups (`xdg_popup`) for task 1, parented to windows and to layer surfaces (a panel's menus), with the grab and dismissal.
  Each `PopupEvent::Opened` becomes an `xdg_positioner` from the popup's anchor and constraints, and a popup surface (parented to the window's `xdg_surface`, or with `get_popup` to a layer surface); its configure is `Gui::place_popup`, and `popup_done` is `Gui::dismiss_popup`. Modal popups take an `xdg_popup` grab with the last input serial. Popups of popups (submenus) aren't tried until menus exist (task 6).
- [x] Match `silica-winit` where they overlap: AccessKit (through `accesskit_unix`, which needs no winit), cursor shapes (`wp_cursor_shape_v1`, falling back to the cursor theme), input methods (`zwp_text_input_v3`), fractional scaling (`wp_fractional_scale_v1` and `wp_viewporter`), key repeat, and following the light or dark variant.
  The light or dark variant comes from the settings portal's `color-scheme` (over D-Bus with zbus), followed while the app runs. Cursor shapes and the theme fallback are smithay-client-toolkit's `ThemedPointer`. Input methods are untested, since headless sway has none, and text fields in popup surfaces report their area to the input method in the window's coordinates (wrong, but harmless until fields appear in popups).
- [x] Clipboard and primary selection through `wl_data_device` and the primary-selection protocol, with the seat's serial, instead of arboard.
  `Clipboard::primary_text` and `set_primary_text` (empty by default) in `silica-gui`: a text field's selection becomes the primary selection when a drag or a keyboard or double-click selection ends (never a password field's), and a middle click pastes it. Reading another app's offer gives up after half a second.
- Drag and drop moved to task 7, since `silica-gui` needs a design for it first. The data-device handlers are in place, and ignore drags.
- [x] Desktop protocols: `xdg-activation` (being activated, and getting tokens for apps the program starts), `xdg-dialog-v1` (modal dialogs, task 6), `xdg-foreign` (parenting a window to another app's) and `xdg-toplevel-icon`.
  Windows activate themselves with `XDG_ACTIVATION_TOKEN` when they open (and remove it from the environment); `request_activation_token`, `export_window`, `set_foreign_parent` and `set_window_icon` are on the backend's `Wayland` extension (`context.wayland()`, through `silica_wayland::WaylandExt`), and modal windows with a parent are marked with `xdg-dialog-v1`. `xdg-foreign` and the icon are untested.
- [x] Shell surfaces as an extension of this backend: layer-shell and session-lock, as `silica-shell` has them now, which can be sized to their content.
  `run_shell` runs a `ShellApp` (an `App` told about outputs, closed layer surfaces and the lock's state); `Wayland::create_layer_surface` takes `LayerOptions`, whose size along an unanchored axis left unset fits the content, and whose `ExclusiveZone::OwnSize` reserves the surface's height or width (replacing `silica-shell`'s raw number). `lock` builds one surface for each output; outputs added while locked get none yet. `add_timer` is a calloop timer until task 6 gives every backend timers.
- [x] An example, and tests in `tools/headless`.
  `windows` (several windows, a title that follows a text field, a dropdown list as an `xdg_popup` past the window, maximized and fullscreen, and a modal dialog) and `panel` (a layer-shell panel on each output, with a dropdown, a clock and a notification bubble sized to its text). `vpointer` can press the middle and right buttons, for the primary selection. Only one seat is used.

### 4. Client-side decorations
- [x] Draw the title bar and window frame in `silica-wayland` when the compositor doesn't: when it has no `xdg-decoration`, or chooses client-side decorations. GNOME's Mutter has no server-side decorations, and Niri prefers client-side ones unless configured otherwise. Use server-side decorations whenever the compositor offers them.
  Windows ask for server-side decorations, and frame themselves when the compositor says client-side (or has no `xdg-decoration`) and they aren't fullscreen. `SILICA_DECORATIONS=client` asks for client-side ones, to test the frame on a compositor with server-side decorations (sway).
  - The title bar is part of the window's tree, drawn by `silica-gui` from the theme, so it follows the theme and assistive technology sees it. New roles: a `titlebar` surface, a `button.titlebar` visual, and `window-close`, `window-maximize`, `window-restore` and `window-minimize` icons in the built-in themes.
    `TitleBar` (`silica-gui/src/widget/titlebar.rs`) is a widget any backend can use: its title is ellipsized when it doesn't fit, and its buttons and gestures queue `WindowRequest`s that the host takes with `Gui::take_window_requests`. The frame is a column with a `window` surface (the panel's, square-cornered) holding the title bar and the app's root; the title bar's bottom border is a groove (a border line over a highlight line). The `titlebar.padding`, `titlebar.button_size` and `window.resize_border` metrics size it. Buttons the compositor can't act on (its `wm_capabilities`) or that a window that can't be resized can't use are hidden. There's no inactive-window look yet.
  - Dragging the title bar moves the window (`xdg_toplevel.move`), a double-click maximizes it, a right-click opens the compositor's window menu (`show_window_menu`), and the edges and corners resize it (`xdg_toplevel.resize`) with resize cursors.
    Maximizing and the window menu are tested only in unit tests: sway offers neither.
  - Shadows and the resize border lie outside the window geometry (`xdg_surface.set_window_geometry`). Maximized and tiled windows drop them, and their rounded corners.
    The frame has no shadow or rounded corners. The resize border is transparent and outside the geometry when the surface can be transparent; when it can't (wgpu's GL backend, as in headless sway), half of it is a grab zone inside the frame's edge instead. Maximized, tiled and fullscreen windows have none.
  - Decide whether apps can put controls in the title bar, as GTK's header bars do. Start without.
    Not arbitrary controls: Phase 7.6 adds the app action bar, a few commands in the title bar.
- [x] `silica-winit` keeps winit's decorations.

### 5. The winit backend (`silica-winit`)
- [x] One window, on every platform winit supports, with no platform-specific code. Popups (menus, dropdown lists) and dialogs stay inside the window. Its winit event conversions stay public, and the `embed` example stays with it.
  Most of this came with task 2. From `silica-wayland`, it gained what was simple to share: a window opened without a size is fitted to its GUI before it is shown, and fitted again when the scale changes while it still has that size (`WindowOptions::size` now says `None` fits, on both backends); on Linux and the BSDs, `SystemClipboard` has the primary selection (arboard's, which under Wayland needs the compositor's data control protocol to have it), and the window takes the activation token the program was started with. The only platform-specific code is those last two and the app ID, behind `cfg`s for what winit and arboard expose on Linux. The `list` and `text` examples, whose content scrolls, now give their window a size.

### 6. Application features
These go through the app API, so both backends have them, each in its own way.
- [x] Multiple windows, which can be sized to fit their content (as dialogs and small tool windows usually are) rather than given a size. Only in `silica-wayland`. Sizing to content needs `Gui` to measure its root for a given limit.
  `silica-wayland` opened several windows and fitted them to their content in task 3, and `silica-winit` fits its one window since task 5. A fitted window now also follows its content: while it still has the size it was fitted to (the user hasn't resized it, and it isn't maximized, fullscreen or tiled), it is fitted again whenever its GUI's size changes, on both backends, so a dialog grows when it shows more. A window that can't be resized takes the new size as its minimum and maximum. The `windows` example's dialog has a "Show details" check box that shows and hides a list.
- [x] Commands (ARCHITECTURE.md, Commands and action bars): an action defined once with its name, icon, shortcut, enabled state and handler, from which buttons and menu items are built. A command's shortcut works while it is enabled, replacing buttons' own shortcuts.
  `Command::builder(name)` builds a command in a window's `Gui` (a `CommandId`); `Button::command_builder(command)` builds a push button showing its icon and name, enabled and disabled with it, and giving assistive technology its shortcut. Shortcuts are checked after the focused widget and Tab, not while typing in a text field or under a modal popup, and two commands in a window can't share one. `ButtonBuilder::shortcut` and the shortcut parameter of `ButtonState::handle_input` are gone, and `Shortcut` shows as the platform writes it ("Ctrl+S", "⌘S"). Menu items come with context menus. The `settings` example's Save is a command.
- [x] Action bars, instead of a menu bar (DESIGN.md, principle 12): a selection action bar along the top of a list view while something is selected, and the app action bar, a few app-wide commands (mostly icons) in the title bar (`TitleBar`, with client-side decorations), or along the top of the window where silica draws no title bar (server-side decorations, `silica-winit`).
  `ActionBar` is a row of command buttons with no background or border, which apps also place as toolbars (`ActionBar::builder`). `set_selection_actions` on a list view's handle puts one above a list, always shown, with its commands enabled only while something is selected, so the list doesn't move and the bar shows what a selection allows. `Gui::set_app_actions` takes at most four commands (checked when it compiles), shown as icons where they have one; both backends show them through `silica-gui`'s `WindowFrame`, in the `TitleBar` or along the top of the window. The `list` example's Add is an app action and its Remove a selection action, and the `windows` example's New Window is an app action.
- [x] Split buttons, for variations of one action: the button runs the main command, and an arrow beside it lists the others.
  `SplitButton::builder(command).variation(…)` looks like a segmented control of two segments: the command's button and a dropdown's arrow, which opens a menu of the variations below the split button. Each menu item shows its command's icon, name and shortcut (in `foreground.dim`, a new optional color role that falls back to `foreground`), and is enabled with it; items without an icon leave its space when others have one. The dropdown's menu became a shared crate-private `PopupMenu`, which context menus will use. The `gallery` example has a Save split button with Save As and Export.
- [x] Context menus of commands, one level deep: `xdg_popup`s that can extend past the window in `silica-wayland`, popups inside the window in `silica-winit`. Opened with the secondary button, the Menu key or Shift+F10.
  `Gui::set_context_menu(node, commands)` gives any node one, deleted with the node. A secondary press opens the menu of the nearest node with one above what it hit, at the pointer, after the widgets' own events for the press; the Menu key (the new `Key::ContextMenu`) or Shift+F10 opens it below the focused widget's `reveal_rect` (a list's current row), and AccessKit's show context menu action does too. Not under a modal popup, on a disabled node or while a text field has the focus. A list's selection actions are its context menu, and the secondary button selects an unselected row alone first. The menu is the split button's `PopupMenu`, and opens like any popup, so on `silica-wayland` it can extend past the window. The `list` example's Remove is in its context menu.
- [x] Roles belong to commands, not buttons: push buttons are gray, and the buttons of a command with a role take its color, so the few actions worth telling apart stand out. The default button is the affirmative action, so there is no confirm role.
  `CommandBuilder::role` takes a `CommandRole` (in `silica-theme`, replacing `ButtonRole`, which push buttons took): `DELETE` (red), and three that themes may leave out, falling back to `button`: `WARNING` (orange) for risky actions, `CREATE` (teal) for making something new and `SEND` (indigo) for sending something out of the app; or an app's own. Command buttons and both parts of a split button take the role, so role looks (and `button`'s) have `inner` images; menu items don't. `button.default` is green, which tells it apart from the blue selection. Before this, the built-in themes' palette made chroma proportional to lightness, so the dark theme's colors were nearly gray; every color now has chroma 0.08, and the dark theme's colors are as far from its background as the light theme's are from its own. `SILICA_THEME=light` or `dark` runs any app in one theme of a pair.
- [ ] Modal dialogs: message box, confirmation (with the destructive action styled as `Delete`). Enter triggers the default button (the dialog property from Phase 6.5). Silica orders a dialog's buttons by the platform's convention (the confirming button last on GNOME and macOS, first on Windows), so apps don't. In `silica-wayland`, a window of its own marked modal with `xdg-dialog-v1`; in `silica-winit`, a modal popup inside the window.
- [ ] Native file open and save dialogs: the FileChooser portal in `silica-wayland`, with the window exported through `xdg-foreign` as the dialog's parent; `rfd` in `silica-winit`.
- [ ] Timers that widgets can ask for, through the host: the text field's caret blinks, and a spin box's buttons repeat while they are held. Calloop timers in `silica-wayland`, `ControlFlow::WaitUntil` in `silica-winit`.

### 7. Drag and drop
- [ ] Drag and drop in `silica-gui`, designed before either backend: what a widget offers when a drag starts from it and what it accepts (text, files, the app's own data), how a drop target shows that it accepts, how a drag is cancelled, and a keyboard alternative for every drag (cut and paste, or a command), so that a drag is never the only way to do something. Add that rule to DESIGN.md's principles.
- [ ] `silica-wayland`, as source and target, through `wl_data_device`, so a file manager can drag files out to other apps.
- [ ] `silica-winit`: dropping files onto the window (winit can't start drags), and drags inside the window.

**Done when:** an example with an app action bar, a list with a selection action bar and a context menu, a split button, a dropdown list that extends past the window, a confirmation dialog and a file dialog runs on `silica-wayland` in headless sway, with client-side and with server-side decorations, and the same app runs on `silica-winit` with everything inside its window. Quartz then uses `silica-wayland` and has no host of its own.

---

## Phase 8: Linux desktop integration

**Goal:** silica works as a toolkit for Linux desktop applications. Apps follow the user's theme and desktop preferences without bundling a theme, and users can install their own themes.

Everything here is behind the `system` feature of `silica-theme` (see ARCHITECTURE.md, Theming), so embedded apps never touch the system.

- [ ] System themes: find installed themes in the standard data directories (system-wide and per-user), so users can install custom themes. Decide the directory layout and how themes are named.
- [ ] A per-user setting, shared by all silica apps, for the chosen theme, and a way to change it (a small settings app or a command-line tool). Apps switch at runtime when it changes.
- [ ] Desktop preferences from the XDG desktop portal (color scheme, accent color, contrast), applied on top of the system theme and followed at runtime.
- [ ] Use the desktop's configured UI font (through fontconfig) when the system theme asks for the system font.
- [ ] Icons from the user's icon theme (the freedesktop icon theme specification), looked up by the same `IconRole` names, with the theme's own icons as the fallback. This needs icons loaded at runtime into a texture of their own, apart from the theme's atlas, and rasterizing SVG icons. The same mechanism can give apps symbolic icons of their own.
- [ ] Theme authoring guide, and a tool that checks a theme defines every built-in role, so theme authors find mistakes before users do.

---

## Known bugs

To be fixed later; not tied to a phase.

- [x] A vertical slider has 0 at the top, but the Down arrow lowers its value, so the handle moves up. Down and Page Down should move the handle down.
  A vertical slider now has 0 at the bottom, so dragging up, Up and Page Up raise the value and move the handle up. A scrollbar keeps 0 at the top, since its value is the scroll position.
- [x] The handle of a splitter whose panes are stacked (`splitter.handle.column`) sits 1 pixel above the divider's line. Visuals without insets are centered as a whole image, including the shadow row below the outline, so the outline is off center by the shadow; making the image taller doesn't help. Center on the outline instead, for example by offsetting such visuals by their shadow.
  The image is 9 units tall with an empty top row, which balances the shadow row at the bottom, so its 7-unit outline (as wide as the side-by-side handle's) is centered on the line, checked at scales 1, 1.5 and 2. The `list` example has a splitter of each kind.

## Future work

Not scheduled into a phase; to be decided when it would help.

- [ ] Tooltip, after Phase 7's timers (moved from Phase 6). It should appear once the pointer has rested over a widget for a moment and hide on a press, a key or the pointer leaving, which needs a wakeup while no input arrives. Sketch: a `tooltip(text)` method on the `Builder` trait, a non-modal popup near the pointer that never takes the focus, and the text as the widget's AccessKit description.
- [ ] Virtualize the list view, so that only the rows in view have nodes (moved from Phase 6). Long lists are legitimate where the order means something (logs, message history, file manager folders), but the simple list view builds every row. Do it with the next item, once a benchmark of a long list shows where the simple version gets slow.
- [ ] Re-lay-out only dirty subtrees instead of the whole tree (moved from Phase 4.1, then from Phase 6), measured against a benchmark of a long list or a large table. A node's measured size can be reused while it and its descendants are unchanged and it is offered the same `SizeLimit`. Until then, laying out the whole tree is cheap for the trees silica builds: a `TextLayout` keeps its shaped text, so laying out an unchanged label again only breaks its lines, and not even that if its width is the same. `Gui::request_layout` already takes the node, so callers won't change.
- [ ] Tree view (moved from Phase 6). Complex, and not needed for typical small tools.
- [ ] Table (moved from Phase 6). Complex, and not needed for typical small tools.
- [x] Tell the selection color and the default button's fill apart. They are nearly the same light blue (the selection is blue 0.84 and the default button blue 0.88 in the light theme, 0.36 and 0.32 in the dark one), so a selected segment and a default button, or selected text next to one, look almost alike without quite matching. Pick distinct colors, or make them the same on purpose.
  The default button is green (Phase 7.6, command roles), and the selection stays blue.
- [ ] Hide a scroll area's scrollbars while its content fits, and show them again when it doesn't. They are always shown now, which lists make more visible: a short list still has a full-length scrollbar beside it. The space a scrollbar takes then changes with the content, so the content box must be laid out again when one appears or disappears (or the space kept, with only the scrollbar hidden).
- [x] Improve the slider. Grabbing the handle should move it relative to the pointer, keeping the handle where it was grabbed, rather than jumping its center to the pointer; a press on the track away from the handle can still jump. And the handle needs a graphic of some kind (grip lines, for example), so it reads as something to drag rather than a small button.
  A press on the handle keeps the spot grabbed under the pointer while dragging, and a press on the track elsewhere still brings the handle's middle to the pointer. A slider's handle draws grip lines across the way it moves, in the button border's color and the handle's state: the new `grip` visual (three vertical lines) on a horizontal slider and `grip.column` (three horizontal lines, falling back to `grip`) on a vertical one. A scrollbar's handle stays plain, since its length shows how much is visible.
- [x] Replace glyphon (cosmic-text) with parley for text layout and editing. parley uses fontique, which silica already uses for system fonts, so font fallback would need no glue; it has ICU4X line breaking and bidi, rich text spans and inline boxes (icons in text), and is actively developed. But it has no rasterizer or renderer: silica would rasterize glyphs itself (swash or skrifa) into its own atlas, including color emoji and subpixel positioning, and draw them with its quads, which would also replace glyphon's separate text renderers. The text field, labels and text rendering would be rewritten, the ICU data adds to the binary, and its API changes often.
  Text is laid out with parley 0.14 and drawn as quads from a glyph atlas that silica fills itself: skrifa reads outlines (with light hinting), COLR color glyphs and CBDT/sbix bitmaps, zeno rasterizes them, and etagere packs them. Glyphs are placed at four horizontal subpixel positions; synthesized bold and italic come from parley. The atlas is one sRGB texture, and when it is full, glyphs unused in the frame are evicted, or it starts over at twice the size. swash wasn't used because it pins an older skrifa; glifo needs vello_cpu and is experimental. COLRv1 gradients are drawn in the average color of their stops for now. A `FontSystem` holds parley's contexts over a fontique collection, so `load_fallbacks` is gone: fallback happens while shaping, and fontique reads a font only when text needs it. Labels lay out a public `TextLayout`, which custom widgets can use with `GuiRenderer::draw_text`; `LabelBuilder` lost `font_family`, `font_stretch` and `font_style`, `align` takes a `TextAlign`, and rich text is `(&str, SpanStyle)` spans of weight, italic and a color role. `TextField` wraps parley's `PlainEditor`, keeping password masking, undo, IME composition and the accessibility text runs. Not yet: underline and strikethrough in rich text, and inline boxes (icons in text).
- [ ] Remember window size and position between runs (moved from Phase 7).
- [x] Tell input methods when a password field has the focus, with winit's `set_ime_purpose(ImePurpose::Password)`, so that they don't learn from or suggest what is typed. A widget needs a way to give the purpose of its text input (like `Widget::text_input_area`), which `silica-app` passes to winit.
  `Widget::text_input_purpose` returns an `InputPurpose` (`Normal`, `Password`), and `Gui::text_input` (replacing `text_input_area`) returns a `TextInput` with the caret's area and the purpose, so a host gets both from one call. `silica-app` sets winit's purpose before enabling the input method, and again when the focus moves between fields of different purposes.
- [ ] A way to show a password field's text, such as a button beside it that reveals it. While it is revealed, assistive technology should see a `TextInput` rather than a `PasswordInput`.
- [x] Clear a password field's text from memory when it is replaced or the field is dropped (with `zeroize`, for example), rather than leaving it in freed `String`s; undo snapshots and the strings passed to handlers hold copies too.
  The field's text, its undo and redo snapshots, the builder's starting text and the cleaned copy of each insertion are `Zeroizing<String>`s (the `zeroize` crate). An edit builds a new string of the right capacity rather than editing in place, which could reallocate and leave the old buffer uncleared. `TextField<K>` is generic over its kind, like `Button<K>`: a `TextField<Password>`'s handlers and `text` give the app a `Zeroizing<String>` (re-exported by `silica-gui`), cleared when the app drops it, and a plain field keeps `String`. What silica can't clear: the strings of the host's text and preedit events, a value set by assistive technology, and what the app copies out of the `Zeroizing`.
- [ ] State synchronization. Each handler updates the app's state and then every widget that shows it, by hand: in the `settings` example, every control's handler also sets the status label. That is the model of GTK and Qt, and it works, but it is the largest ergonomic cost compared with reactive Rust toolkits (iced, Xilem, Slint, Floem). Consider something small that fits the retained tree, such as a value in the app's state that several widgets observe, or record in the decision log why silica doesn't.
- [ ] Single-line labels that end in an ellipsis when they don't fit, rather than wrapping, for text whose width comes from outside: list rows, tabs, a dropdown button's text, file names. The title bar's title does this already (the private `TitleText` in `silica-gui/src/widget/titlebar.rs`, a binary search over character boundaries, done again only when the width changes); move that into `TextLayout` or a shared helper and add an option to `LabelBuilder`. The full text should stay the accessible name, and should show in a tooltip once there are tooltips.
- [ ] Keyboard mnemonics: Alt and an underlined letter activates a button, a command in an action bar or the control a label belongs to, as on Windows and Linux desktops. It needs the label association from Phase 6.5 and the commands from Phase 7.6, and the underline shown only while Alt is held.
- [ ] Revisit how action bars are laid out (Phase 7.6). Along the top of a window without a title bar, the app action bar has the window padding around it, so the space between it and the content is twice the window padding; it may need a metric of its own with separate sides. And a list's selection action bar sits outside the list's frame, above it; it may belong inside the frame, joined to the rows like a header, so that it reads as part of the list.
- [ ] A command palette: a search field over every command in the window, with their shortcuts, for apps with more commands than their action bars and context menus show. The first apps built with silica likely won't have enough commands to need one; it would list the commands from Phase 7.6.

## Non-goals

See DESIGN.md, Scope. In short: no imitation of native widget appearance, no CSS-like styling, no absolute positioning, no animation framework, no rich text editing beyond multi-line plain text with attributes, and no mobile platforms. The web isn't a supported target, but the core crates are kept buildable for it.
