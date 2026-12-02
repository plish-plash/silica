# Driving the examples headlessly

These tools run silica's examples in a headless sway compositor, so that pointer, keyboard and HiDPI behavior can be
checked with real input and screenshots, without touching the desktop session. They are for Linux and need `sway`,
`grim` (screenshots) and `wtype` (keyboard input).

The headless output has no input devices, so `swaymsg seat … cursor` does nothing. `vpointer` provides a pointer
instead, through the wlroots virtual pointer protocol. It is its own small Cargo workspace (it only builds on Linux),
and its dependencies are the versions already in silica's `Cargo.lock`, so it builds offline.

## Use

From the workspace root:

```sh
cargo build -p silica-window --examples
tools/headless/start.sh
. "$XDG_RUNTIME_DIR/silica-headless/env"    # sets WAYLAND_DISPLAY, SWAYSOCK and POINTER

target/debug/examples/gallery &
sleep 2
echo "move 300 70" > "$POINTER"             # logical pixels from the top left of the 800 × 600 output
echo "press" > "$POINTER"
echo "release" > "$POINTER"
echo "scroll 3" > "$POINTER"                # three wheel notches down
wtype -M ctrl s -m ctrl                     # Ctrl+S
grim gallery.png                            # the whole output, in physical pixels

swaymsg output HEADLESS-1 scale 1.5         # change the scale while the example runs
echo "extent 533 400" > "$POINTER"          # the output's new logical size, for `move`

tools/headless/stop.sh
```

Give each command a moment (0.2 s is enough) before the next one or a screenshot, so the example has drawn the frame.

- The examples load their theme by a path relative to the current directory, so run them from the workspace root.
- Stop examples with `pkill -x gallery`, not `pkill -f`, which also matches the shell that runs it.
- `start.sh` keeps an idle `wtype` running. A `wtype` keyboard only exists while `wtype` runs, and without a second one
  the window would get keyboard focus with the key already held, which winit doesn't report as a press.
- Sway's own log is in `$XDG_RUNTIME_DIR/silica-headless/sway.log`. Errors about Xwayland and swaybg are harmless.
- The scripts keep their state in `$XDG_RUNTIME_DIR/silica-headless`, because the paths of Wayland sockets must be
  short. `start.sh` refuses to start a second compositor while one is running.
