# silica

Silica is a small retained-mode GUI library in Rust for native desktop apps, built on wgpu, winit and parley. It can also be embedded in a game engine. It deliberately covers less than toolkits like Qt or GTK: its goal is to **enforce good UI practice at the cost of generality**. Layout is box-based with no absolute positioning, appearance comes from the theme rather than from individual widgets, and widgets follow desktop conventions so applications built with it behave consistently.

- [DESIGN.md](DESIGN.md): the principles and the visual design language.
- [ARCHITECTURE.md](ARCHITECTURE.md): how the parts work, and the decision log.
- [ROADMAP.md](ROADMAP.md): the phased plan.

## Running the examples

Run the examples with:

```sh
cargo run -p silica-winit --example gallery   # widget showcase
cargo run -p silica-winit --example text      # scroll area with long text
cargo run -p silica-winit --example list      # list views, as rows and as a grid
cargo run -p silica-winit --example icons     # the built-in icons on buttons, and a picture
cargo run -p silica-winit --example settings  # a small preferences window
cargo run -p silica-winit --example embed     # a host with its own loop and scene, embedding the GUI
cargo run -p silica-winit --example custom_widget   # how to write a widget of your own, step by step
cargo run -p silica-winit --example messages  # an app with messages from another thread
```

On Linux, the native Wayland backend has examples of its own:

```sh
cargo run -p silica-wayland --example windows # several windows, a dropdown list past the window, a context menu, a modal dialog
cargo run -p silica-wayland --example panel   # a layer-shell panel on each output, with a notification bubble
```

The API documentation is generated with `cargo doc --workspace --no-deps --open`. The theme file format is described in the docs of `silica_theme::Theme` ([source](silica-theme/src/format.md)).

## Development

Formatting uses unstable rustfmt options, so it needs nightly:

```sh
cargo +nightly fmt
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```
