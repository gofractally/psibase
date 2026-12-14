#!/bin/bash
W=$HOME/claude-linux-drift
exec 9> "$W/.check-head.lock"; flock -n 9 || exit 2
. "$W/env.sh"; R=$L/c5bf3dd5c
cd "$B" && nice ctest -j1 --timeout 1800 -V -R "^rust-node-live-produce$" > "$R/ctest-rerun.log" 2>&1
echo "rerun exit $?" > "$R/rerun.done"
cp "$B/rust-node-live/produce/produce/pushes.json" "$R/live-produce-pushes.json" 2>/dev/null
