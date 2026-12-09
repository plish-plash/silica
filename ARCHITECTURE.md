# Silica Architecture

This document describes how silica's parts work: the crates, the core concepts, and the contracts that widgets and hosts follow. It implements the principles and the visual design language in [DESIGN.md](DESIGN.md). It describes the **intended** design: where the code doesn't match it yet, a **Current state** note says so and names the [ROADMAP](ROADMAP.md) phase that will close the gap. Settled decisions for both documents, and their reasons, are listed in the [Decision log](#decision-log) at the end.

## Crates

| Crate | Responsibility | Depends on | Builds for wasm |
|---|---|---|---|
| `silica-color` | Linear `Rgba` and gamma-encoded `Rgba8Gamma` colors. | – | yes |
| `silica-layout` | Generic layout engine: layout `Style`, `Area`, box/stack/grid layouts. Knows nothing about colors or drawing. | – | yes |
| `silica-wgpu` | Typed buffers, quad batchers, nine-slice drawing, textures. | color | yes |
| `silica-asset` | Loading assets that apps bundle: sources (directory, memory, subdirectory, and zip archives behind a cargo feature) and decoding (YAML, and PNG into CPU images). No GPU types. | color | yes |
| `silica-theme` | Theme data: typed roles, the theme file format, loading, extensions, variants, validation and fonts. The built-in themes. System theme discovery behind the `system` cargo feature. No GPU types. | color, asset | yes, without `system` |
| `silica-gui` | Widget tree, input routing, focus, events, the renderer (which draws theme roles and uploads theme images), built-in widgets. | color, layout, wgpu, theme | yes |
| `silica-app` | The API desktop apps are written against, implemented by both backends: the `App` trait and `run`, messages from other threads (`MessageSender`), unhandled input, windows, popups, dialogs, file dialogs and timers, and a way to ask what the backend supports ([Desktop backends](#desktop-backends)). | gui, theme | no |
| `silica-wayland` | The native Linux backend, on smithay-client-toolkit and calloop: windows (`xdg_toplevel`), popups on surfaces of their own (`xdg_popup`), client-side decorations when the compositor has no server-side ones, input and input methods, cursor shapes, fractional scaling, clipboard and drag and drop (`wl_data_device`), accessibility (`accesskit_unix`), `xdg-activation`, `xdg-dialog-v1` and `xdg-foreign`. Layer-shell and session-lock surfaces, for panels and lock screens, are an extension only it offers. Enables system themes. | app, gui, wgpu, theme | no |
| `silica-winit` | The cross-platform backend, on winit: one window, fitted to its GUI unless the app gives a size, with popups and dialogs inside it, and no platform-specific code beyond the Linux app ID, activation token and primary selection that winit and arboard expose. Its conversions from winit events are public, for other winit hosts. Enables system themes. | app, gui, wgpu, theme | no |

> **Current state:** `silica-theme` has every kind of role, variants, extensions and role sets, but not yet system theme discovery (Phase 8). `silica-app` has the `App` trait, messages, unhandled keys, windows, dialogs (`Dialog`, in `silica-gui`, which `silica-wayland` shows in windows of their own) file dialogs (`FileDialog`, in `silica-gui`, which both backends show, through the portal or rfd) widget timers (`Widget::timer`, which both backends wake for) and tooltips (`Gui::set_tooltip`), and drag and drop (`Gui::start_drag`, `Gui::set_drop_target`), inside a window, or through the platform in `silica-wayland`. `silica-wayland` has windows, popups, the clipboard and primary selection, accessibility, input methods, fractional scaling, client-side decorations (without shadows) and layer-shell and session-lock surfaces, and drag and drop.

---

## Core concepts

### Nodes and the tree
- A **node** is an entry in the tree. It has a layout style, an optional surface role (its background and border), a computed `Area`, and optionally a **widget**. A node without a widget is a plain container.
- Nodes are stored in a `SlotMap` and identified by `NodeId`. `WidgetId<T>` is a typed `NodeId` that can only point at a widget of type `T`. Only `Gui` creates `WidgetId`s, so their type is always correct.
- Trees are built with builders and changed through `Gui` (`add_child`, `remove_child`, `delete`, style changes). Each widget type creates its builder (`Button::builder()`, `Label::builder(text)`, …), and `Gui::column()`, `row()`, `grid(columns)` and `stack()` create a plain container's, a `LayoutBuilder` with the container's alignment and its gap and padding from metric roles. The builder is the only way to create a widget: widgets' own constructors aren't public, so a built-in widget is always a node of the tree, never a value held inside another widget. The methods every builder shares come from two traits: `Builder`, which a builder implements by returning the `NodeBuilder` it wraps, and `ContainerBuilder` (`child`, `children`), only for builders whose node holds children. `Builder`'s methods say only how the node sits in its parent (`grow`, `align_self`, minimum and maximum sizes, `visibility`) and set its state and place in the tree (`enabled`, `tooltip`, `drop_target`, `parent`): a widget's look and insides are its own, so an app can't replace a button's alignment or a list's direction. The widget's builder sets its style and metric style on the `NodeBuilder` (`NodeBuilder::new()`, `modify_style`, `metric_style`), which custom widgets use too. Later, apps show and hide nodes with `Gui::set_visibility`; `Gui::modify_style` is for a widget's own nodes.
- **Names:** a node can have a name of its own, which assistive technology reads for it. `Gui` keeps names beside the nodes, as it keeps surfaces and metric styles: builders of controls without text of their own take a name and set it with `NodeBuilder::name`, and `Gui::name` reads it back, so a `Form` can show it as the control's label. A name can be replaced (`Gui::set_name`) but not removed. Widgets that are named by their content (a button by its label) have none.
- **Enabled state:** `Gui` keeps whether each node is enabled (`Gui::set_enabled`, `Builder::enabled`), and a node is enabled only if all its ancestors are, so disabling a container disables everything in it. `Gui` applies it to every widget, so widgets have no code for it: a disabled widget sees only pointer events, blocked, which `Gui` consumes over it; it can't take the focus (disabling takes the focus and the pointer capture from anything inside); `draw_visual` draws its visuals in the disabled state, its field surface (a text field's frame) is drawn with the theme's disabled state rule, flat and faded like a disabled button, and the foreground of its content is faded by the same rule; and assistive technology sees it disabled, with no actions.
- **Ownership:** a node removed from its parent is *detached*, not destroyed. It stays allocated, and the app may attach it again later. This is how content is swapped, for example between tabs. `Gui::delete` destroys a node and its whole subtree.
- When a node is deleted or detached, `Gui` clears every reference it holds to it: focus, pointer capture, popups. Deleting a node also deletes its surface, metric style, name and enabled state.
- **Stale handles:** `Gui` accessors return `Option`, which is `None` for a deleted node. The convenience methods on `WidgetId<T>` (such as `label.set_text(gui, …)`) do nothing for a deleted node. This is deliberate: deferred callbacks can legitimately outlive the widget they refer to, as when a popup closes.
- Tree operations that would corrupt the tree (adding a node as its own descendant, for example) panic with a clear message. These are programming errors in tree construction, not interaction-time failures.
- **Indices:** methods that take an index into what the app gave a widget (options, items, tabs, segments, a node's children) panic when it is out of range, as slice indexing does, in builders and on handles alike: the app knows how many there are, so a wrong index is a bug in the app. Getters that return `Option` anyway return `None` instead, as `slice::get` does (`ListView::item`). Setters that take a value rather than an index (`set_value`) search for it, and do nothing if there is no match, so apps whose options change can use them without checking first.
- **Popups** are nodes drawn above the root, outside normal layout, placed against an anchor (`PopupAnchor`: below or beside the node that opened them, or at the pointer), never at coordinates. `Gui` asks the host to give a popup a surface of its own, with the same placement constraints as Wayland's `xdg_positioner` (flip, slide, resize; `PopupPlacement`), so a menu can extend past the window. The host either does, and tells `Gui` where the popup ended up and its size, or refuses, and then the popup is kept inside its parent surface (the GUI's area, or the popup its anchor is in) and laid out again when that resizes. Popups opened from inside a popup close with it, before it. Embedded hosts and `silica-winit` never give popups surfaces, and need no code for them.

> **Current state:** `silica-wayland` gives popups `xdg_popup` surfaces, parented to windows and to layer surfaces. A popup opened from a popup that has a surface is untested: menus have no submenus, and nothing else opens one yet.

### The `Widget` trait
Four methods are the core of every widget, and their contracts are part of the design. Only `draw` is required; the others have defaults.

Most methods get a **context** besides their own arguments: what the widget can see and do at that point (its area, the theme, the scale, and the requests it can make). New things reach widgets by being added to a context, without changing every widget's signature.

- **`measure(available_space, context) -> Size`:** returns the widget's intrinsic content size.
  - It is called once per layout pass, and must return the same result for the same input.
  - The available space is a `SizeLimit`: each axis is either a number of pixels or unbounded, so arithmetic on it can't turn "unbounded" into a large number. A widget must still return a finite size for an unbounded axis.
  - The widget must not assume that the final layout area equals the size it returned.
- **`layout(area)`:** called once per layout pass with the final `Area`. Widgets cache anything that depends on their final size here.
- **`input(event, context)`:** called for every routed event, including events another widget has already consumed (so the widget can clear its hover state). Returns whether it consumed the event. See [Input](#input).
- **`draw(context)`:** draws within the node's area, using theme roles.

The other methods are optional, each for one concern, and their defaults suit a widget that doesn't take part in it:

- **Focus:** `focusable`, `focus_changed`, and how the theme shows the focus (`focus_role`, `focus_rect`, `shows_focus_for_descendants`). See [Input](#input).
- **Scrolling:** `scroll_offset` for a widget that scrolls its children, `wheel`, and revealing a part of a widget (`reveal_rect`, `scroll_to_reveal`).
- **Accessibility:** `accessibility` describes the widget, and `accessibility_action` performs what assistive technology asks.
- **Text input:** `text_input_area`, for a widget that takes text, so that shortcuts stay out of typing and the host enables the input method, and `text_input_purpose`, which tells the input method whether the text is a password.
- **Popups:** `dismissed` tells the widget of a popup's node that the host dismissed the popup, or the popup it was opened from closed, so that what opened it can clean up.
- **Timers:** `timer` is called once when the timer the widget asked for (`request_timer` on its input or focus context) is due, for what happens over time without input, such as a caret blinking or a held button repeating. A widget has one timer at a time, and asks again to be called again. The host wakes the GUI for them (`Gui::next_timer`, `Gui::handle_timers`); a host that doesn't never calls `timer`, so a widget must work without it.
- **Others:** `cursor` chooses the pointer's cursor, and `theme_changed` tells a widget that keeps something from the theme (a label's font system) to take the new theme's.

### Style and layout
- **Box model**, from the outside in: margin → border → padding → content.
  - `Area.background_rect` is the padding box, and `Area::border_rect` the border box. The surface is drawn over the border box.
  - `Area.content_rect` is the content box. Widgets draw into it.
- **Two passes**, each visiting every node once:
  - `measure` runs bottom-up. A node's size is the larger of its children's combined size and its widget's intrinsic size, clamped to its minimum and `max_size`, plus the box offsets. The minimum is the larger of `Style::min_size` and the node's own `min_size`, which `Gui` sets from the theme's metrics (see [Theming](#theming)).
- **Sizes in the style are in grid units**, the theme's base grid unit (4 logical pixels in the built-in themes), so a layout written in code keeps to the theme's grid (DESIGN.md, Metrics). There is no way to write a length in pixels in a style, and no spacing at all: gaps, margins and padding come only from the theme, as the node's own lengths in logical pixels, which `silica-layout` keeps on the `Node` beside its border, with a `MetricStyle`'s minimum size (see [Theming](#theming)). Apps space their layouts with the spacing roles (`spacing.related`, `spacing.unrelated`, `spacing.section`, `window.padding`, `panel.padding`), named by what each space separates, rather than with numbers.
- **A fixed size** on a node (`Gui::set_fixed_size`) is for a size that comes from input rather than appearance, such as a splitter's pane, whose size is where the divider was dragged: in logical pixels, and it overrides the node's minimum and maximum sizes.
  - `layout` runs top-down. Each container assigns rectangles to its children.
- **One set of rules for both passes:**
  - Gaps go between the children that take part in layout, which are all but the collapsed ones.
  - In a box or grid, the children that don't grow are measured first, each in the whole space less the gaps. The children that grow then share what is left. Order only decides placement.
  - A child is never given less than its measured size or more than its `max_size`. A child held back by its maximum size is placed in its space by the parent's alignment.
- **Layouts:**
  - `Box`: children in a row or column, with `direction`, `gap`, `main_align`, `cross_align` and per-child `grow`. Extra space is shared equally between children that grow, and leftover pixels are distributed so none are lost.
  - `Stack`: children overlap, each aligned within the parent.
  - `Grid(columns)`: children fill the grid in order, in `Columns::Fixed(n)` columns, each as wide as its widest child, or `Columns::Fill`, as many columns as fit, all as wide as the widest child (a file manager's icon view). With a fixed number of columns, each row is as tall as its tallest child, as in a table or a form; filled rows are all as tall as the tallest child.
- **Alignment:** a container's `main_align` and `cross_align` place its children in every layout. A child can override the cross alignment with `align_self`, which works the same in every layout.
- **Overflow:** when `overflow` is set on an axis, children are measured unbounded on that axis and don't contribute to the parent's size on it. Scroll areas use this.
- **Content that doesn't fit:** children keep their measured size and overflow the parent's content box. The parent records this in its `Area`, the overflowing parts are clipped to the content box when drawing and for pointer input, and debug builds log a warning naming the parent.
- **Visibility:** a node is `Visible`, `Hidden` (not shown, but keeps its space) or `Collapsed` (not shown, and takes no space and no gaps). A node is also hidden if it receives no more space than its box offsets.
- **Surfaces:** a container's background and border come from a **surface role** (`panel`, `popup`, `field`, `track`), not from colors or widths set in code. `Style` has no colors and no border. The theme draws each surface as a nine-slice or a solid color, and `Gui` feeds the nine-slice's border (the part outside its middle, in whole logical pixels) into layout as the node's border, which `silica-layout` keeps on the `Node` rather than in its `Style`. Separators are widgets (DESIGN.md, Surfaces and borders).

### Units and scaling
Layout runs in **integer physical pixels**.

- Style values are written in integer grid units, theme metrics in integer logical units, and font sizes in logical units that may be fractional. A grid unit is a whole number of logical pixels (the theme's `grid` metric), so a style value is a whole number of logical pixels too. Before measuring, each value is converted once to `round(logical value × scale)` physical pixels. A non-zero value is at least 1 pixel, so a 1-unit border never disappears.
- Measuring, layout, `Area`, hit-testing and drawing all use the converted values. Pointer positions from the host are already in physical pixels. Text is shaped at its physical size, so the text that is measured is the text that is drawn.
- Each value is rounded on its own, so sizes don't scale exactly: at 150%, a 1-unit gap is 2 pixels, not 1.5. This is deliberate. Sharp, consistent edges matter more than exact proportions.
- Grid, logical and physical sizes have different types (euclid unit parameters), so mixing them up is a compile-time error. The types apps use for styles, in grid units, have no prefix (`Size`, `SizeLimit`); logical and physical ones do (`LogicalSize`, `PhysicalSize`, `PhysicalRect`). `silica-layout` converts with `Units`, the scale factor and the grid unit, which `Gui` takes from the theme.
- A change of scale factor, or of the theme's grid unit, converts every value again and lays out the whole tree, including reshaping text.

- Theme images are drawn at their size in the atlas divided by the atlas's scale (atlas pixels per logical pixel), times the display scale. The built-in atlas has a scale of 2, so it is reduced at 100% and drawn at its own size at 200%.

### Invalidation
There are two kinds of invalidation:

- **Redraw:** the appearance changed, but sizes didn't.
- **Layout:** a measured size may have changed. Layout implies redraw.

How a change is signaled:

- **During input,** a widget signals through its context.
- **Outside input** (in callbacks, timers, or app code), every change goes through `Gui`, because the `WidgetId<T>` methods take `&mut Gui`. Getting a widget mutably marks a redraw. Widget methods that can change a size (`set_text`, for example) also request layout for that node.
- **The host asks `Gui`** whether a frame is needed, after input, after running events, or at any other time. The host never has to guess.

Layout covers the whole tree. A later optimization can limit it to the changed node and its ancestors, up to the first ancestor whose size can't change (ROADMAP Phase 6). `request_layout` already names the node, so this won't change any callers.

### Input
The host converts platform events into silica input events and passes them to `Gui`. Each event is routed in one of two ways.

**Pointer events:**
- Hit-testing happens in visual space: scroll offsets and clip regions are applied. The topmost widget is tried first: depth-first, children before parents, later children before earlier ones.
- A widget returns `Pass` (not consumed) or `Block` (consumed). Widgets later in the routing still see a consumed event, marked as blocked, so they can update their hover state without reacting to it.
- Pressing on a widget **captures** the pointer until release, so drags continue outside the widget. A click activates on release, and only if the pointer is still inside the widget.
- A modal popup **grabs** input: while it is open, it receives all input, and a click outside it closes it. A popup on a surface of its own takes the host's grab instead (an `xdg_popup` grab), and closes when the host dismisses it: the host calls `Gui::dismiss_popup`, and the popup's widget is told (`Widget::dismissed`), so that what opened it can clean up.
- Each surface (the root's, and each popup's) gets its own pointer events, in positions relative to it (`Gui::handle_input`, `Gui::handle_popup_input`). `Gui` routes them in the root surface's coordinates, adding where the popup's surface is, so routing is the same on every surface: a press on the window outside a menu on its own surface is outside the menu.
- Moving the pointer out of the window clears hover state.
- The wheel goes to the topmost widget under the pointer that consumes pointer events, then bubbles up through its ancestors until a scroll area that can scroll takes it. So it scrolls the innermost scroll area under the pointer.

**Keyboard events:**
- `Gui` keeps at most one **focused** widget. Clicking a focusable widget focuses it, and Tab and Shift+Tab move focus in tree order. That is also the visual order: the children of a box or grid with a reversed direction are visited last to first. Focusing a widget from the keyboard scrolls it into view, and the theme draws a focus indicator after keyboard navigation.
- Key events are routed in this order:
  1. the focused widget;
  2. its ancestors, so containers, dialogs and popups can handle Escape, Enter and arrow keys;
  3. Tab and Shift+Tab, which move the focus;
  4. the shortcuts of enabled commands, unless a modal popup is open;
  5. every widget, so the default button sees Enter;
  6. if nobody handled the event, it is returned to the host.
- Text input (including IME composition) goes only to the focused widget, separately from key events.
- Shortcuts use a typed key (not a character) plus modifiers. Shortcuts without Ctrl, Alt or the logo key are suppressed while a text input has focus, so typing never triggers them; Enter still goes on to the default button if the field doesn't use it. Text fields keep their caret in view.
- While a modal popup or dialog is open, focus stays inside it.
- Widgets are told when they gain or lose the focus, and can queue events then, such as a spin box's field committing what was typed. Focus can change during input, in a handler or from app code, so `Gui` keeps those events and they run with the next events the host executes.
- A widget built around a focusable one, such as a spin box around its text field, can ask for the focus indicator to be drawn around itself instead (`Widget::shows_focus_for_descendants`).

**Unhandled input:** any event that no widget consumed is returned to the host. This lets a game, for example, use clicks that didn't land on the GUI.

- Widgets choose the cursor shown over them (a text beam over text, a resize arrow over a splitter). The host applies it.
- A second press of the same button close by, soon after the first, counts as a double click, and a third as a triple click.

**Drag and drop:**
- **What a drag carries** is `DragData`: text, files, a value of the app's own type, or several of them, so that each place it can be dropped takes the one it understands (planets dragged from a list carry themselves for another list and their names for a text field). A value never leaves the app; text and files can.
- **Drop targets accept one kind** (`DragKind`: text, files, or a value type), and their handlers get it typed. `Gui` keeps them per node (`Gui::set_drop_target`, `Builder::drop_target`, a `DropTarget`), as it keeps tooltips and context menus, so any node can take drops without a widget of its own. A widget that takes drops itself, as a text field takes text, says so with `Widget::drop_kind` and takes them in `Widget::accept_drop`. The target is the topmost node under the pointer, or its nearest ancestor, that accepts what is dragged and is enabled.
- **A drop target shows that it accepts** with a ring, drawn while what is dragged is over it: the `drop` visual in the shape of its focus indicator (`drop`, `drop.square`, `drop.square.field`), green in the built-in themes, so it isn't mistaken for the focus. The cursor shows whether a drop would be taken (`CursorIcon::Copy`, `CursorIcon::NoDrop`).
- **A drag starts** when the pointer moves `Gui::drag_distance` from a press on a widget that offers something (`InputContext::start_drag`, or `Gui::start_drag` from a handler). From then until the release, the pointer carries it: widgets see pointer events blocked, so they clear their hover state, and the source no longer has the capture. Releasing it over a target drops it; **Escape, or releasing it where nothing accepts it, cancels it.**
- **The keyboard alternative** (DESIGN.md, principle 7): a drag source and a drop target each name the command that does the same, such as Copy for dragging a list's items or Add Files for dropping files on a list, and work only while it is enabled. A text field's alternative is paste, which it has itself.
- **Drags from elsewhere** come from the host: `Gui::drag_enter` with the kinds offered, `drag_motion` (which returns the kind the target there accepts, so the host can tell the source), and `drag_leave` or `drag_drop` with the data the host read.
- **Where the host can't tell**, as winit reports only that files are over the window, `Gui::drag_anywhere` makes the window's one node that accepts the drag its target, ring and all; with several, none takes it, since the user couldn't choose between them.
- **Who runs a drag.** Without help, the GUI runs a drag that starts in it, inside its window. A host can run them instead (`HostCapabilities::platform_drags`), so that they can leave the window: it takes each drag that starts (`HostRequest::Drag`) and hands it to the platform, which brings it back to any of the app's GUIs as a drag from elsewhere. A drag isn't taken back by the node it started from or the nodes around it, so a list doesn't take its own items. `silica-wayland` runs drags through `wl_data_device`, offering text, `text/uri-list` for files and a type private to the process for app values, which only the app's own windows accept, and which never go through a pipe: a drop of the app's own drag uses its data directly.

### Events and callbacks
Widgets don't call application code directly. They queue an event, and the host runs the queue after dispatch.

- **Typed events.** An event handler has a parameter type known at compile time: `EventFn<P, W>`, where `W` is the type of the widget that raises it. A slider's handler receives an `f32`, a check box's receives a `bool`, and a dropdown's receives the app's own option type `T`. When an event is queued, the handler and its parameter are bound together, so there is no run-time downcast.
- **The event context.** Each handler receives an `EventContext`, which provides:
  - `gui()`: mutable access to the `Gui`;
  - a typed handle to the widget that raised the event;
  - `app::<A>()`: mutable access to the application's state (see below).
- **Application state.** The host passes one application state value when it runs the queue. Handlers reach it with `ctx.app::<A>()`. **This is the one deliberate run-time type check in the event system.** Checking it at compile time would need a type parameter on `Gui`, on every widget and on every handle, which would make the whole API cumbersome. A mismatch can only come from the host passing the wrong type, and the first handler that runs reports it with a message naming both types.
- Handlers may queue more events. The queue runs until it is empty.

- **Raising events.** A widget queues its own events from `Widget::input` with `InputContext::queue`, without naming itself: the source is the widget handling input. A handler can raise further events from the same widget the same way, or name any widget as the source with `queue_from`. Events that no widget raises (`EventFn<P>`, with no widget type) have no source.

### Commands and action bars
Silica has no menu bar (DESIGN.md, principle 12). Actions are commands, offered where their objects are.

- **Commands.** A command is an action defined once: its name (the label, and the accessible name), an optional icon role, an optional shortcut, whether it is enabled, and its handler. Controls are built from a command (a button, an item in a split button's list or a context menu), and take all of that from it, so changing whether a command is enabled changes every control that offers it, and its shortcut is shown wherever it is. A command's shortcut works in its window while the command is enabled, whether or not a control shows it, which replaces buttons' own shortcuts.
- **The selection action bar** holds the commands that act on a view's selection, such as a list view's. It sits along the top of the view, its commands enabled only while something is selected, (as a text editor's formatting tools sit above the text, and the app action bar above the app), and comes before the view in the tab order, which follows the tree.
- **The app action bar** holds a few app-wide commands, in the title bar between the title and the window controls. Its buttons show the command's icon alone where it has one, since the title bar has little room, with the command's name as their accessible name. Its size is limited by its API, so it can't become a toolbar of everything. Where silica draws no title bar (server-side decorations, or `silica-winit`), the backend shows it as a bar along the top of the window. Apps put nothing else in the title bar.
- **Toolbars** are action bars the app places itself, above the content their commands act on (a document's formatting tools), where neither of the others fits. Like the selection action bar, their buttons show each command's icon and name.
- **Split buttons** run their main command when clicked, and list the variations of it from an arrow beside it. They look like a segmented control of two segments, the arrow a dropdown's, and the menu's items show each command's icon, name and shortcut.
- **Context menus** are popups of commands at the pointer (`PopupAnchor::Pointer`), opened with the secondary button, or at the focused item with the Menu key or Shift+F10. Like every menu, they are one level deep. In `silica-wayland` they can extend past the window (`xdg_popup`); in `silica-winit` they stay inside it.

Action bars have no background or border: they are a row of buttons, spaced like related controls.

> **Current state:** commands exist (`Command::builder`, `CommandId`), each window's `Gui` keeping its own, and buttons are built from them (`Button::command_builder`). An `ActionBar` is a toolbar (`ActionBar::builder().command(…)`); a list view has a selection action bar from `set_selection_actions` on its handle (a setter, so the commands' handlers can capture the handle), and enables and disables its commands with the selection, so they are that list's alone; the app action bar is `Gui::set_app_actions`, whose array of at most `ActionBar::MAX_APP_ACTIONS` (4) commands is checked at compile time. Backends show it through a `WindowFrame` (`silica-gui`), which also holds the `TitleBar` with client-side decorations; along the top of the window it is aligned to the end, with the window padding around it. A `SplitButton` (`SplitButton::builder(command).variation(…)`) is a `button.segment` command button joined to a crate-private arrow, which opens a crate-private `PopupMenu` of the variations (shared with dropdowns) below it; the arrow stays enabled whatever its commands are, and its menu shows the disabled ones disabled. Menu items show shortcuts in `ColorRole::FOREGROUND_DIM`, which falls back to the foreground and is drawn in the foreground on a highlight (`DrawContext::set_highlighted`: a hovered menu item, a selected list row), so it only needs to be readable on the theme's backgrounds; labels and text spans with a color role fade inside disabled controls like the foreground. Any node can have a context menu of commands (`Gui::set_context_menu`), opened by Gui itself: by a secondary press on what the node contains, at the pointer, after the widgets' own events for the press, or below the focused widget's `Widget::reveal_rect` with the Menu key or Shift+F10, or by AccessKit's show context menu action. A list view's selection actions are its context menu, and the secondary button selects an unselected row first. Action bars hold only command buttons. Two commands in a window can't share a shortcut: building the second panics. Custom widgets offer a command by making their node one of its controls (`CommandId::add_control`) and running it with `InputContext::run_command`.

### Rendering
- Rendering is split into two steps, following the usual wgpu pattern:
  - **prepare**, outside the render pass: lay out if needed, shape text, upload buffers and glyphs, and record the frame as a list of commands (runs of quads that share a texture, and scissor changes), uploading all its quads in one buffer;
  - **render**, inside a render pass that the host provides: replay the commands as draw calls.
- `Gui` borrows the host's wgpu device and queue. It owns only its own resources: pipelines, the glyph atlas and theme textures (widgets don't own any).
- The tree is drawn in order (root, then popups). Each node draws its surface, then its widget, then its children. A popup on a surface of its own has a frame of its own, rendered into that surface's target (`Gui::render_popup`). `prepare` records every surface's frame at once, so that drawing one doesn't evict glyphs another frame uses, and each frame holds its target's size, so one `GuiResources` draws every surface of its format.
- Quads are batched into one instanced pipeline, with a new draw call each time the texture changes. A quad is a texture multiplied by a color (or a solid color), or a template from the theme's atlas whose four channels are painted in four colors. Text is laid out with parley, and its glyphs are drawn as quads from a glyph atlas that silica fills itself, rasterizing outlines, color glyphs (COLR) and bitmap glyphs (CBDT, sbix) with skrifa and zeno.
- Scroll areas clip and offset their subtree. Clip regions nest: each one is intersected with its parent's and with the render target.
- The target format may be sRGB or not: on a target that isn't, the quad shader encodes sRGB, for text as for everything else.

### Theming
A theme is data: a configuration file, a texture atlas of templates and fonts, loaded from any `AssetSource` by `silica-theme`. `silica-theme` has no GPU types, so a `Gui` can be built in tests without a device; `silica-gui` uploads the atlas and draws the roles. The theme defines **roles** of five kinds:

| Kind | Examples | Value |
|---|---|---|
| Color | `background`, `foreground`, `accent`, `separator` | an `Rgba` |
| Surface | `panel`, `popup`, `field` | a nine-slice template and the colors of its parts; its border is the node's border in layout |
| Visual | `button`, `button.delete`, `button.tab`, `track`, `focus`, `checkmark` | a nine-slice or image template and the colors of its parts, for each state |
| Metric | `control.height`, `field.padding` | a number, or side offsets, in logical units |
| Font | `font.body`, `font.title` | a size and line height in logical units, and a weight |

**Templates.** Theme images hold the shape of each part (highlight, fill, border, shadow), not its colors. Each look lists the colors of its parts, and silica paints them when drawing (DESIGN.md, Theme images). So the same template serves every color, and a visual is recolored without new images. Silica never derives colors itself.

**Metrics.** Widgets hold metric roles and resolve them when they measure, draw or handle input (a label's font size, a slider handle's minimum length), or name them in a node's `MetricStyle`, which `Gui` resolves, in logical pixels, before every layout. A metric style's minimum sizes are a floor under the style's own, so an app can make a widget larger than the theme's minimum but never smaller; its gap, margin and padding are the node's only spacing. Apps space their own layouts with metric roles too: the spacing roles name what a space separates, so the theme decides how large it is.

**Roles in code are typed constants**, such as `ColorRole::ACCENT` or `VisualRole::BUTTON_DELETE`. Each kind has its own type, so a color role can't be passed where a visual is expected.

**States.** A visual role defines its look for normal, hover, press, disabled and focused, with toggled as a modifier (a checked check box, a selected segment, the active tab). A missing state is derived from the normal look by rules the theme sets, following DESIGN.md, States (hover lightens the fill, pressed is inset, disabled is flat).

**Fallback along the role name.** A role whose name extends a built-in role falls back to it. For example, an app can use `button.publish`, which looks like `button` until a theme or extension defines it.

**Variants.** Every theme declares its variant (`light` or `dark`, with high contrast possible later). A theme can come as a light and dark pair (`Themes`), so that an app can follow the system's preference: `silica_app::run` takes either one theme or a pair, and with a pair it starts with the system's preference and switches when it changes.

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
  button.publish: button.send
```

**Validation.** The app declares the roles it uses as a role set in code, and passes the role set when the theme loads. Loading fails, naming each missing role, if the base theme and its extensions don't define (or fall back to a definition of) every role in the set. A role can therefore never be missing while the UI is running.

**Where themes come from.**

- **Built-in.** `silica-theme` embeds a light and a dark theme with `include_bytes!`. They need no files and are always available.
- **Bundled with the app.** An app can ship its own theme, loaded from any asset source, including bytes embedded with `include_bytes!`. Embedded hosts such as games do this (or use a built-in theme) to stay self-contained.
- **From the system** (Linux). Themes installed on the system or by the user, in standard data directories, so users can install custom themes. The user chooses a theme in a setting shared by all silica apps, and desktop preferences (light or dark, accent color, contrast) apply on top. Apps don't need to bundle a theme. This is only available with the `system` cargo feature of `silica-theme`.

**Switching at runtime.** `Gui::set_theme` replaces the theme while the app runs, for example when the user picks another theme or the desktop switches between light and dark. The new theme is validated against the app's role set first, and if that fails, the old theme stays and the error is returned. After switching, all text is reshaped and the whole tree is laid out again. To make this possible, widgets hold roles and resolve them when measuring and drawing; they never keep values resolved from the theme. The one thing widgets do keep is the theme's font system, for shaping their text, and `Widget::theme_changed` tells them to take the new one.

**Fonts.** A theme lists font files that it bundles, system font families, or both. A theme that bundles its fonts never touches system fonts, so a bundled or built-in theme works the same everywhere. System fonts, including fallback to them for characters the theme's fonts don't cover, are loaded only with the `system` feature and only when the host enables them. Loading a theme that names a system font without them fails, naming the font. System fonts are never required: some antivirus software flags games that load them on Windows.

The host enables system fonts by creating a `SystemFonts` and loading its themes with it (`Theme::load_with`, `Themes::built_in_with`). `SystemFonts` asks the platform's font service (fontconfig, DirectWrite or Core Text, through the `fontique` crate) rather than reading every installed font, and loads only what is needed: the faces of the families a theme names, at the weights its font roles use, and, for characters no loaded font has, the system's fallback font for their script and the user's locale. Fallback happens while text is shaped: parley asks fontique for a fallback font for each run of characters that the text's families lack, and fontique reads a font's file only when a run needs it.

> **Current state:** color, font, metric, surface and visual roles, with fallback along the name and derived states; the theme file format is documented in the docs of `silica_theme::Theme` ([source](silica-theme/src/format.md)). Focus is drawn by the `focus` visuals over the focused widget, rather than as a state of each visual. Extensions are `silica_theme::Extension`, applied with `Theme::extend`; surfaces and visuals in an extension can only name other roles, since an extension can't add to the atlas. Role sets are `RoleSet` constants, checked by `Themes::with_roles` before the app starts and by `Gui::set_theme` and `Gui::set_roles`. Not yet: system themes, and the desktop's configured UI font (Phase 8). Built-in roles are checked when a theme loads. An app that doesn't declare a role set still draws nothing, with a warning, for a role the theme lacks.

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

**Popup surfaces** are optional. A host that never gives popups a surface of its own needs to do nothing about them. A host that does says so (`HostCapabilities::popup_surfaces`) and, after input, events and `prepare`, takes the `PopupEvent`s `Gui` queued (`HostRequest::Popup`): for each opened popup, it creates a surface placed by the `PopupPlacement` and calls `Gui::place_popup` when it knows where it went (or `Gui::refuse_popup`); it moves the surface when the popup moves, destroys it when the popup closes, and calls `Gui::dismiss_popup` when its windowing system dismisses it. It renders each popup surface like the root, with the same resources, and routes the surface's pointer input to it. `Gui` never calls the host: the host asks, as it asks `Gui::text_input`.

**Self-contained.** An embedded app takes nothing from the system. It uses a built-in theme or one it embeds, with bundled fonts, and builds `silica-theme` without the `system` feature, so silica can't read system theme directories, settings or fonts.

**One thread.** `Gui` isn't `Send`: event handlers and the theme are shared with `Rc`, and widgets aren't required to be `Send`. A host keeps the GUI on one thread, usually the one that owns the window; an engine whose scheduler runs systems on several threads keeps it as a resource bound to the main thread (Bevy's non-`Send` resources, for example). Other threads reach the app by messages (`MessageSender`, Phase 7).

The contract is documented in the `silica_gui` crate docs (Embedding). Both desktop backends are hosts that follow it, and so is the `embed` example in `silica-winit`, with its own winit loop, device and wgpu scene under a GUI overlay, so the contract is tested without the game.

> **Current state:** the `system` feature covers only system fonts; system themes and desktop preferences come in Phase 8.

### Desktop backends
Desktop apps are written against `silica-app` and run on one of two backends, which they pick when they start.

- **`silica-wayland`** is for apps that should feel native on Linux. It speaks Wayland directly, so it can do what winit can't: context menus and dropdown lists that extend past the window (`xdg_popup`), the clipboard and primary selection through `wl_data_device` with the seat's serial, dragging out of the app, parenting a window to another app's (`xdg-foreign`, which a portal backend's dialog needs), and modal dialogs the compositor knows about (`xdg-dialog-v1`). It also makes layer-shell and session-lock surfaces, for panels, launchers and lock screens; those are an extension of this backend, not part of the shared API.
- **`silica-winit`** is for simple cross-platform apps, with one window on every platform winit supports and no platform-specific code of its own. Popups and dialogs stay inside its window: a cross-platform app accepts that its menus can't extend past it.

**The shared API.** An app implements `App` and passes it to its backend's `run_app`. Its callbacks get an `AppContext`, through which they open and close windows (`WindowOptions`: a title and sizes, nothing platform-specific), reach each window's `Gui`, and exit; the app exits when its last window closes. It receives messages from other threads (D-Bus, a file watcher, a tokio runtime) in `App::message`, through a `MessageSender` each backend implements (a calloop channel, winit's `EventLoopProxy`). Keys no widget used reach `App::unhandled_key`. Event handlers run with the app as their state, but can't reach the `AppContext`: a handler that needs to open a window sends the app a message. What only one backend offers is an extension, reached through `AppContext::extension` (`silica-wayland`'s layer surfaces, `context.wayland()`). What a backend can't do degrades rather than fails: a popup stays inside the window, and a dialog is a modal popup instead of a window. An app can ask what the backend supports (`Capabilities`: more than one window, popups on surfaces of their own). So an app can move between backends without being rewritten. Apps without messages or windows of their own use the backend's simpler `run`, which opens one window and gives handlers state of the app's own. Every app gets a logger (warnings and errors on stderr, filtered by `RUST_LOG`) unless the program installs its own first, so silica's warnings, such as a layout overflowing, are seen.

**Decorations.** `silica-wayland` uses server-side decorations whenever the compositor offers them (`xdg-decoration`). Otherwise it draws its own: a title bar that is part of the window's tree, drawn from the theme (a `titlebar` surface, `button.titlebar`, and the `window-*` icons), so it follows the theme and assistive technology sees it. Dragging it moves the window, double-clicking it maximizes, and the edges resize it; shadows lie outside the window geometry and go away when it is maximized or tiled. `silica-winit` keeps winit's decorations.

> **Current state:** the title bar is `silica-gui`'s `TitleBar`, which turns clicks and drags into `WindowRequest`s that the backend takes (`HostRequest::Window`), so `silica-gui` knows nothing of Wayland. The frame is a square-cornered `window` surface with no shadow, and apps put nothing in the title bar but the app action bar (`Gui::set_app_actions`). The resize border is outside the window geometry only when the surface can be transparent; otherwise it is a grab zone inside the frame's edge.

---

## Custom widgets

Custom widgets follow the same rules as the built-in ones:

- **Appearance:** draw with theme roles only. App-specific roles come from the app's theme extension. Literal colors only for content.
- **Size:** follow the `measure` contract. Take sizes from theme metrics rather than constants.
- **Invalidation:** request layout when the measured size may change, and redraw when the appearance changes.
- **Mutation:** expose changes as methods on `WidgetId<YourWidget>` that take `&mut Gui`, so invalidation and stale handles are handled consistently. Outside `silica-gui`, Rust doesn't allow inherent methods on `WidgetId`, so put them in a trait implemented for `WidgetId<YourWidget>`.
- **Events:** expose callbacks as typed `EventFn<P, YourWidget>`, queued from input rather than called.
- **Disabled state:** nothing to do: `Gui` keeps it and applies it (see [Nodes and the tree](#nodes-and-the-tree)).
- **Keyboard and accessibility:** declare focusability, handle the keyboard equivalents of every pointer action, and report the role and state. A widget without text of its own takes a name in its builder and puts it on its node with `NodeBuilder::name`; implement `Named` for it, so forms can label it.
- **Builders:** create the builder with a `builder` function on the widget's type, and keep the widget's own constructor private. Make every required input a parameter of `builder` or `build` (for example, the click handler, or the accessible label of an icon-only button), so it can't be forgotten. Wrap a `NodeBuilder` and implement `Builder` (and `ContainerBuilder` if the widget has children) rather than writing the placement and tree methods again. Set the widget's own style and metric style on the `NodeBuilder` in `builder`: apps can only place the node, not change its insides.

The step-by-step guide is the `custom_widget` example ([source](silica-winit/examples/custom_widget.rs)), which builds a toggle switch: composing built-in widgets first, then the widget's state, `measure` from metrics, drawing with its own visual roles that fall back to built-in ones, input through `ButtonState`, accessibility, the methods on its `WidgetId`, and its builder. Read it from top to bottom; it runs with `cargo run -p silica-winit --example custom_widget`.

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
| An index out of range panics, on handles as in builders; a value with no match is ignored. | Unlike a stale handle, which a deferred callback can't avoid, the number of options or items is the app's own, so a wrong index is a bug, as with a slice. A value is searched for, which is the forgiving way to select when the options change. |
| Detached nodes stay allocated until `delete`. | Lets apps swap content (tabs, pages) without rebuilding it. |
| Builders are created by their widget's type (`Button::builder()`), and are the only way to create a widget: there are no `create` shortcuts, and `Gui` has no public method that creates a node. | One way to create each widget, which is easy to find from the widget's docs. A shortcut saved a few characters over a builder one-liner, took its arguments in another order (`gui` first), and had to be rewritten as a builder as soon as anything else was set. Built-in widgets can't be embedded inside other widgets, so every widget is a node that the tree lays out, routes input to and describes to assistive technology. |
| Events queued when the focus changes run with the next events the host executes. | Focus changes outside input too (from handlers and app code), where there is no executor to queue on. Keeping the events in `Gui` keeps handlers deferred, as everywhere else, and a focus change during input or a handler still runs its events in the same `execute`. |
| Builders share their style and tree methods through traits (`Builder`, `ContainerBuilder`), not a macro. | A trait is ordinary Rust that custom widgets in other crates implement with one method, and its methods are documented once. A separate trait for children keeps `child` off builders whose node can't hold any, such as a label's. |
| Tab order is tree order; there are no manual tab indices. | Keeps keyboard order consistent with the visual layout. |
| Shortcuts without a modifier are suppressed while a text input has focus. | Typing must never trigger commands. |
| There is no menu bar. Actions are offered where their objects are: on the items, in a selection action bar, and app-wide in a short app action bar in the title bar; variations of an action share a split button; context menus repeat what is offered elsewhere, and no menu has submenus. | Menu bars cost nothing to add to, so they collect actions that were never given a place, in deep menus users rarely explore. Each alternative tried elsewhere (the Ribbon, long toolbars of unfamiliar icons) was worse than the menu bar, so silica keeps the menu bar's strengths (text labels, shown shortcuts) in places tied to what the actions act on, and limits the one place that isn't (the app action bar) to a few commands, few enough that users learn their icons. What patterns emerge without a menu bar is part of the experiment. |
| Actions are commands, defined once, from which buttons, split buttons and menu items are built. | A command's name, shortcut and enabled state are then the same wherever it is offered, and a shortcut works whether or not a control is visible. It is also what a command palette and keyboard mnemonics would list (Future work). |
| Buttons activate on release. | Platform convention; dragging off cancels. |
| A drag source and a drop target each name the command that does the same without a pointer, and work only while it is enabled. | A drag can't be the only way to do something (DESIGN.md, principle 7), and naming the command makes the alternative a required parameter rather than a guideline. Tying the drag to the command's enabled state also keeps them in step: a drop that the command couldn't do now isn't accepted either. |
| A drop target accepts one kind of data, with a typed handler, and a drag carries several kinds. | Each target's handler gets what it needs without a downcast or a check of what was dropped, and the source decides what it offers to each kind of place (its items for a list, their names for text). |
| The semantic color type moves from `silica-layout` to `silica-theme`; container appearance becomes surface roles. | Layout shouldn't know about appearance, and containers should be semantic too. |
| Layout runs in integer physical pixels. Logical values from styles and themes are rounded to whole pixels once, before layout. | Integer layout has no floating-point error, and keeps every edge on a pixel, so borders and text are sharp at any scale. Laying out in logical units would put edges between pixels at fractional scales (1 unit is 1.5 pixels at 150%), so it would need floating-point layout plus pixel snapping. The cost is that sizes don't scale exactly proportionally. |
| Theme data lives in its own crate, `silica-theme`, with no GPU types. `silica-gui` only draws. | A `Gui` can be built in tests without a device. Roles, the file format, validation and their documentation have a home, and the GPU split is enforced by the crate boundary instead of by discipline. |
| `silica-asset` is a general loader for apps that bundle assets. Code written only for the game engine moves to the game's repository. | The game no longer lives here. Everything silica exports should be something silica uses, documents and supports. |
| Themes can be switched at runtime, so widgets never keep values resolved from the theme. | Following the system's light or dark preference, and letting users change theme without restarting apps. Designing for it now costs little; retrofitting it would touch every widget. |
| On Linux, apps can use the system theme, including themes users install, instead of bundling one. | Silica aims to be usable as a Linux desktop toolkit, where apps should look consistent and follow the user's choice. |
| In the crates an embedded host uses (`silica-gui` and below), access to the system (theme directories, settings, fonts) is behind a cargo feature and is never required. Built-in and embedded themes need nothing from the system. The desktop backends may read from the system: `silica-wayland` integrates fully with the Linux desktop (the settings portal's light or dark preference, for example), and `silica-winit` uses whatever winit offers. | Embedded apps such as games must be self-contained, and loading system fonts has caused games built with silica to be flagged by antivirus software on Windows. A cargo feature makes this a compile-time guarantee. An app that picks a desktop backend has chosen to be a desktop app, so hiding the desktop from it would only make it feel less native. |
| Desktop apps are written against one app API (`silica-app`) with two backends: `silica-wayland`, a native Wayland backend, and `silica-winit`, a simple cross-platform one. Neither has a trait for apps that take over the render loop: hosts that own the loop embed `silica-gui` directly. | winit can't make a native Wayland app: it has no `xdg_popup` and a Wayland client can't place its own windows, so menus can't extend past the window; it can't start drags or import another app's window (`xdg-foreign`); and arboard's Wayland clipboard uses data-control, a privileged protocol some compositors lack. A Wayland backend also gives panels and lock screens their layer-shell and session-lock surfaces. Keeping winit for simple cross-platform apps, with no platform-specific code, avoids reimplementing every platform; one API means apps aren't tied to a backend, and the game engine still embeds `silica-gui` with its own windowing. Replaces the earlier decision that the desktop host is a single winit app layer. |
| Colors are linear. Desktop apps render to an sRGB surface, so the GPU encodes colors and blends linearly. On a host's target that isn't sRGB, silica encodes colors itself, and blending happens in gamma space. | Linear blending is correct, and an sRGB surface gets it for free. A host's target is the host's choice; matching it keeps the GUI's colors right and its blending consistent with the host's own drawing. Float (HDR) targets are taken to be linear. Text is drawn by the same quad shader, so it follows the same rule. |
| `Gui` is single-threaded (not `Send`), at least for now. | A UI runs on one thread on every desktop platform, and `Rc` handlers, an `Rc` theme and widgets without a `Send` bound keep the API simple, including for custom widgets. Threads talk to the app by messages instead. The cost falls on engines with multithreaded schedulers, which keep the GUI on the main thread. |
| Rendering borrows the host's device and is split into prepare and render. | Hosts (games especially) own the device and the frame. This is the usual wgpu integration pattern. |
| The web isn't a supported target, but the core crates stay wasm-compatible. | The core crates already build for `wasm32-unknown-unknown`, and CI checks that they keep doing so. Keeping them that way should cost only that check and a memory asset source. Supporting the web would also need a web host (canvas, async startup) and fetch-based asset loading, which are out of scope for now. |
| Theme images are templates, painted when drawn in the colors each look lists. | Visuals can be recolored without new images, and every visual from one template has the same shape. |
| Visuals list literal colors; they aren't derived from color roles at run time. A theme author who adds a visual role defines any matching color role separately. | A visual has several looks with several part colors each, more than one color role can describe. Deriving them would put the palette math (Oklch offsets, the `color` crate) in silica; the atlas tool does it ahead of time instead. |
| Theme images are pre-baked into atlases. An atlas tool rasterizes SVG sources, but themes don't have to use it. | Rasterizing ahead of time keeps a vector renderer out of the drawing path. The tool makes the stepped style easy to follow, but a theme made another way is still valid. |
| A theme has one atlas, with a scale (atlas pixels per logical pixel). The built-in themes' atlas is made at 2. | Halving an image with linear filtering averages pairs of texels, so at 100% a 2× atlas looks the same as one made for 100%, and at 150% and 200% it is sharper than magnified 100% art. One atlas keeps themes simple. |
| `Style` has no border. Borders come from surfaces, whose layout border is their nine-slice's, and from separator widgets. | In the visual design language, a border shows depth and meaning, so it shouldn't be set freely in UI code. |
| Panels are raised, with square corners and the window's background color. | A tab view's active tab joins its panel. The corners and the color keep panels from looking like controls, which are raised too. |
| No drop shadows. | Shadows are left to the compositor, to show which window is on top. Drawing them would also mean drawing outside a node's layout box. |
| A control meets 3:1 contrast through its border or its background, not necessarily both. | WCAG 1.4.11 asks that a control be distinguishable. Requiring both would rule out subtle depth cues that the design relies on. |
| Toggled on is never shown by staying pressed, and there are no toggle buttons. | A control that looks pressed looks like it is being pressed. A toggle button does what a check box does, and silica has one widget for each job; a few related on/off settings shown together are a segmented control with multiple selection. |
| A choice of a few options is a segmented control (joined buttons), not radio buttons. | All the options are visible in one compact control, which reuses the buttons' look and keyboard behavior (one Tab stop, the arrow keys select). A choice from many options is a dropdown. |
| A tab view can switch pages itself; the inactive pages are hidden, not detached. | Hidden pages keep their space, so the panel doesn't change size when the tab changes, and they stay in the tree, so they keep their state and are deleted with the tab view. Apps that compute the content use a tab view that calls a handler instead. |
| The default button is a property of the window (`Gui::set_default_button`), drawn as `button.default`, not a role; a push button's role is a `ButtonRole`, a `button.*` visual role that isn't another kind of button's. Replaces the earlier decision that the default button is a role. | As a role, any number of buttons could be default, a delete button could be, and any visual role (a track) could be a button's look. A property allows one default and can refuse a destructive one (a role named after `button.delete`), and the role type keeps buttons to button looks. Being the default isn't what a button does, which its role says, but where Enter goes. |
| Roles belong to commands (`CommandBuilder::role`, a `CommandRole`), not buttons: plain push buttons are always gray, and only the buttons built from a command with a role take its color. The confirm role is gone: the default button, green in the built-in themes, is the affirmative action. Replaces the button role above. | A dialog's confirm button is its default button, so the two were one thing drawn two ways. Tying color to commands keeps it for what a button does, the same wherever the command appears (a toolbar, a split button), and leaves no way to color a button for decoration. Menu items don't take the color: a menu of colored rows would be noise, and the menu already names each action. |
| `Button<K>` is generic over its kind (`Button` for push buttons, `Button<CheckBox>`), rather than one `Button` for every kind or a separate type per kind. | With one type, every handle had every kind's methods: `set_toggled` made a push button a toggle button, which the design rules out. A type parameter keeps the kinds' shared code and theme roles in one widget, as `SegmentedControl<M>` and `ListView<T, M>` do for their modes, while each kind's handle and handler context has only its own methods. |
| `TextField<K>` is generic over its kind (`TextField` for plain text, `TextField<Password>`), and a password field gives the app its text as a `Zeroizing<String>`. | A password field clears its own copies of its text, but the strings it gives the app are the app's. With its own type, every copy that leaves silica is cleared when the app drops it, without the app having to remember, and plain fields keep a `String`. |
| Corners are square by default, and rounded only on button-like widgets. | Rounded corners are one of the three cues that mark something as a button, so nothing else may use them. |
| The built-in themes use Inter. | It was designed for screen interfaces and is clear at small sizes, and it is open source (OFL), so it can be bundled. |
| Themes are data (`silica_theme::Theme`); there is no `Theme` trait. `silica-gui` draws roles generically. | A trait with a method per widget had to change for every new widget. With roles, a new widget (silica's or an app's) needs only roles, and every theme draws it. |
| Every button-like widget's visual role is named `button.something`. | Roles fall back along their names, so a theme that defines only `button` draws tabs, check boxes and handles as buttons, which follows "anything that interacts like a button looks like a button". |
| A widget sets the foreground color for its children, and a button sets its look's, faded when disabled. | Labels are separate nodes from the button they are on, so the button can't draw them. Passing the foreground down lets a disabled button dim its label, and lets a theme give a button's label its own color. |
| A node's border is a field of `silica_layout::Node`, not of `Style`, and `Gui` sets it from the node's surface. | Layout needs the border, but it comes from the theme, which `silica-layout` doesn't know about. Keeping it out of `Style` means UI code can't set a border directly. |
| Nine-slices sample their stretched parts half a texel inside the middle of the image. | Otherwise linear filtering blends the corners' edge into the middle, and the blend is stretched with it: a frame whose insets end at its border smears across a large panel. |
| System fonts are found through the platform's font service with `fontique`, and only the fonts that are needed are loaded, rather than every installed font (fontdb's `load_system_fonts`). Fallback is by script and locale; symbols and emoji, which have no script, search the generic families. | Reading every font file slows startup on systems with many fonts, loads hundreds of faces that the shaper then searches, and is what antivirus software flagged. fontdb's own lookup only scans directories and parses fontconfig's files itself, without fontconfig's matching rules. `font-kit` looks fonts up lazily too, but has fallback only on Windows and needs FreeType. fontique's fallback is the platform's own on all three platforms; on macOS it reads every font when `SystemFonts` is created, since Core Text hides some. |
| Text is laid out and edited with parley, and silica rasterizes glyphs itself (skrifa for outlines, hinting, color and bitmap glyphs; zeno for coverage; etagere to pack the atlas) and draws them as quads, replacing glyphon and cosmic-text. | parley uses fontique, which silica already used for system fonts, so fallback needs no glue, and it has ICU4X line breaking and bidi, rich text spans and an editor with IME composition. Drawing glyphs as quads removes glyphon's separate text renderers, so text is batched and clipped with everything else and follows the same color rules. swash was not used because it pins an older skrifa, which would duplicate read-fonts; glifo, Linebender's rasterizer, needs vello_cpu and is experimental. COLRv1 gradients are drawn in the average of their stops for now. |
| Style lengths are in the theme's grid units, with no way to write pixels. Apps space layouts with spacing roles named by what each space separates. | Inconsistent spacing is the most common way apps break good practice, and a number in pixels can be anything. Grid units keep every length a layout writes on the theme's grid, and spacing roles let the theme decide the common spaces, so apps space alike. Lengths that need finer steps (a field's padding around its 1-pixel border) come from theme metrics, and sizes from input (a splitter's position) from a fixed size, both in logical pixels on the node rather than in the style. |
| A metric style's minimum sizes are a floor under the style's (`silica_layout::Node::min_size`); its gap, margin and padding are the node's only spacing (`Style` has none). | Principle 9: the theme sets how small an interactive widget may be, so it is easy to hit, but apps still size widgets to their layout, such as a wide slider. Spacing inside a widget belongs to the theme. |
| Builders only place a node in its parent (`Builder::grow`, `align_self`, minimum and maximum sizes, `visibility`), and containers are built by their layout (`Gui::column`, `row`, `grid`, `stack`, a `LayoutBuilder` whose `gap` and `padding` take metric roles). The whole `Style` is only on `NodeBuilder`, for widgets' own nodes. | When builders set no style of their own, replacing the style was harmless, but once they did (a button's alignment, a list's direction), `style` and `modify_style` let an app undo a widget's insides by accident. Placement is all an app needs to say about a widget, and a container's spacing reads better as what it separates than as a `MetricStyle` beside a style closure. |
| A host declares what it offers once (`HostCapabilities`, with `Gui::set_host_capabilities`), and takes everything the GUI asks of it from one queue (`Gui::take_host_requests`, a `HostRequest` per request); only the calls that answer requests are separate. | Six `take_*` calls and four switches had grown one per feature, and each host had to know when to drain each. One queue keeps the order things were asked in (a popup closed before a dialog opened), and a new kind of request is a new variant that hosts' `match`es must handle, rather than a new call they can forget. |
| What a list view's commands act on is given after it is built, with setters on its handle (`set_selection_actions`, `set_drag`, `set_drop_target`), not builder methods. | The commands' handlers act on the list, so they need its handle, which exists only once it is built. Reserving the handle before building, or building inside a closure, would keep it all in the builder, but both read less directly than building the list, then its commands, then giving it them. |
| `Gui` keeps each node's accessible name (`Gui::name`), set by the builders that take one, rather than each widget keeping its own. A `Form` labels each control with its name; controls implement `Named` to be form rows. | The name is written once and the label can't disagree with it: a form reads it, and a row for a control without a name doesn't compile. With names on the nodes, every widget gets them the same way, including custom ones, and a name can't be removed by a setter, only replaced. Labels from the names, rather than names from the labels (AccessKit's `labelled_by` alone), keep a control named when it is used outside a form. |
| Hosts give popups surfaces through a queue of `PopupEvent`s they take from `Gui`, answered with `place_popup` or `refuse_popup`, rather than through a host trait that `Gui` calls. | `Gui` never calls the host (Embedding), so a popup opened in an event handler can't reenter host code that is running the handler. Placement is asynchronous anyway: a Wayland popup is placed only when the compositor configures it, so `Gui` must wait for the answer. Hosts that never turn popup surfaces on get no events and change nothing. |
| `Gui` keeps whether each node is enabled, inherited by its descendants, and applies it to input, focus, drawing and accessibility, rather than each widget keeping a disabled state. | Every widget can then be disabled, custom ones included, with no code of its own that could forget a case (a shortcut, an accessibility action, the focus). Inheriting it lets an app disable a group of controls as one, as GTK's sensitivity does. Widgets draw interaction states only, and `draw_visual` swaps in the disabled one. |
