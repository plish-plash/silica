#!/bin/sh
# Starts a headless sway and a virtual pointer, for driving silica's examples without touching the desktop session.
# Then `. "$XDG_RUNTIME_DIR/silica-headless/env"` to point Wayland clients, swaymsg and the pointer at it. See README.md.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
runtime=${XDG_RUNTIME_DIR:?XDG_RUNTIME_DIR must be set}
# The state lives in the runtime directory: socket paths must be short.
state=$runtime/silica-headless
if [ -e "$state/sway.pid" ] && kill -0 "$(cat "$state/sway.pid")" 2>/dev/null; then
    echo "already running; stop it with $here/stop.sh" >&2
    exit 1
fi
rm -rf "$state"
mkdir -p "$state"

cargo build --quiet --offline --manifest-path "$here/vpointer/Cargo.toml"

before=$(ls "$runtime")
env -u WAYLAND_DISPLAY -u DISPLAY -u SWAYSOCK \
    WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman \
    sway -c "$here/sway.conf" >"$state/sway.log" 2>&1 &
sway_pid=$!
echo "$sway_pid" >"$state/sway.pid"

# Sway takes the first free socket name, such as wayland-2.
display=
for _ in $(seq 50); do
    for name in $(ls "$runtime" | grep -x 'wayland-[0-9]*'); do
        echo "$before" | grep -qx "$name" || display=$name
    done
    [ -n "$display" ] && [ -S "$runtime/sway-ipc.$(id -u).$sway_pid.sock" ] && break
    sleep 0.1
done
if [ -z "$display" ]; then
    echo "sway didn't start; see $state/sway.log" >&2
    exit 1
fi

# Every process left running redirects stdout and stderr, so that this script's output ends when it exits, and
# `start.sh | tail` or `$(start.sh)` doesn't wait for the compositor to stop.

# The pointer reads commands from a FIFO, which a sleeping writer keeps open.
mkfifo "$state/pointer"
WAYLAND_DISPLAY=$display "$here/vpointer/target/debug/vpointer" <"$state/pointer" >"$state/vpointer.log" 2>&1 &
echo $! >"$state/vpointer.pid"
sleep infinity >"$state/pointer" 2>/dev/null &
echo $! >"$state/fifo.pid"

# A wtype keyboard exists only while wtype runs, so a single `wtype` gives the window keyboard focus with the key
# already held, which winit doesn't report as a press. An idle wtype keeps a keyboard, and so the focus, in place.
WAYLAND_DISPLAY=$display wtype -s 2000000000 >/dev/null 2>&1 &
echo $! >"$state/keyboard.pid"

cat >"$state/env" <<ENV
export WAYLAND_DISPLAY=$display
export SWAYSOCK=$runtime/sway-ipc.$(id -u).$sway_pid.sock
export POINTER=$state/pointer
unset DISPLAY
ENV
echo "headless sway on $display; run: . \"$state/env\""
