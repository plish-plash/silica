#!/bin/sh
# Stops what start.sh started.
runtime=${XDG_RUNTIME_DIR:?XDG_RUNTIME_DIR must be set}
state=$runtime/silica-headless
for name in keyboard vpointer fifo sway; do
    [ -e "$state/$name.pid" ] && kill "$(cat "$state/$name.pid")" 2>/dev/null
done
rm -rf "$state"
