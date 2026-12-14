#!/bin/bash
W=$HOME/claude-linux-drift
exec 9> "$W/.check-head.lock"; flock -n 9 || exit 2
. "$W/env.sh"; R=$L/ec4d13a7f
cd "$B" && nice ctest -j1 --timeout 1800 --output-on-failure -R "^rust-node-live-(produce|run-pool)$" > "$R/ctest-rerun-live.log" 2>&1
echo "rerun exit $?" > "$R/rerun.done"
