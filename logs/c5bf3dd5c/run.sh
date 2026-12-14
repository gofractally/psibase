#!/bin/bash
set -u
W=$HOME/claude-linux-drift
exec 9> "$W/.check-head.lock"; flock -n 9 || exit 2
. "$W/env.sh"; R=$L/c5bf3dd5c
st() { echo "$@" >> "$R/status.txt"; }
st "commit $(git -C $SRC rev-parse HEAD)"
T=$(date +%s); nice ninja -C "$B" -j8 > "$R/build.log" 2>&1; st "ninja exit $?, $(( $(date +%s) - T ))s"
T=$(date +%s); ( cd "$B" && nice ctest -j1 --timeout 1800 -V -R "^(rust-node-live-produce|rust-node-live-run-pool|rs-test-Tokens)$" ) > "$R/ctest.log" 2>&1; st "ctest exit $?, $(( $(date +%s) - T ))s"
cp "$B/rust-node-live/produce/produce/pushes.json" "$R/live-produce-pushes.json" 2>/dev/null
cp "$B/rust-node-live/run-pool/run-pool/pushes.json" "$R/live-run-pool-pushes.json" 2>/dev/null
T=$(date +%s.%N); nice ninja -C "$B" -j8 > "$R/nochange.log" 2>&1; st "nochange ninja exit $?, $(echo "$(date +%s.%N) - $T" | bc)s"
st END
