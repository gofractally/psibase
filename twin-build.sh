#!/bin/bash
# One-off build of twin-5787a9bf4 with check-head.sh configuration. Usage: twin-build.sh <logdir>
set -u
W=$HOME/claude-linux-drift
exec 9> "$W/.check-head.lock"
flock -n 9 || { echo locked >&2; exit 2; }
. "$W/env.sh"
R=$1; mkdir -p "$R"; rm -f "$R/build.done"
cd "$SRC" || exit 1
git rev-parse HEAD > "$R/commit.txt"
T=$(date +%s)
( configure ) > "$R/configure.log" 2>&1; cfg=$?
echo "configure exit $cfg, $(( $(date +%s) - T ))s" > "$R/build.status"
if [ $cfg = 0 ]; then
  T=$(date +%s)
  nice ninja -C "$B" -j$JOBS -k 0 > "$R/build.log" 2>&1; nb=$?
  echo "ninja exit $nb, $(( $(date +%s) - T ))s" >> "$R/build.status"
fi
touch "$R/build.done"
