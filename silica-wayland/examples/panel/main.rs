//! A desktop shell program on `silica-wayland`: a panel along the top of each output, and a notification bubble, on
//! layer surfaces.
//!
//! - The panel stretches across the output, and is as tall as its GUI, which is the space it reserves
//!   ([`ExclusiveZone::OwnSize`](silica_wayland::ExclusiveZone::OwnSize)). Its dropdown list opens below it, past the
//!   panel, on a surface of its own.
//! - "Notify" opens a bubble in the top right corner, sized to fit its text, which closes when clicked or after five
//!   seconds, on a timer of the backend's.
//! - The clock is updated every second by a timer.
//! - It runs with `run_shell`, so it is told about outputs and doesn't exit when it has no surface.
//!
//! Run it with `cargo run -p silica-wayland --example panel` under a compositor with `wlr-layer-shell`, such as sway.

// Wayland exists only on Linux and the BSDs.
#[cfg(any(
    target_os = "linux",
    target_os = "freebsd",
    target_os = "dragonfly",
    target_os = "netbsd",
    target_os = "openbsd"
))]
mod demo;

fn main() {
    #[cfg(any(
        target_os = "linux",
        target_os = "freebsd",
        target_os = "dragonfly",
        target_os = "netbsd",
        target_os = "openbsd"
    ))]
    demo::main();
}
