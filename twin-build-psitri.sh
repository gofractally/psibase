#!/bin/bash
# As twin-build.sh, with the override cmake names for a locally modified external/psitri.
set -u
W=$HOME/claude-linux-drift
exec 9> "$W/.check-head.lock"
flock -n 9 || { echo locked >&2; exit 2; }
. "$W/env.sh"
R=$1; mkdir -p "$R"; rm -f "$R/build.done"
( cmake -S $SRC -B $B -DFETCHCONTENT_SOURCE_DIR_PSITRI=$SRC/external/psitri ) > "$R/configure.log" 2>&1; cfg=$?
echo "configure exit $cfg" > "$R/build.status"
if [ $cfg = 0 ]; then T=$(date +%s); nice ninja -C "$B" -j$JOBS -k 0 > "$R/build.log" 2>&1; echo "ninja exit $?, $(( $(date +%s) - T ))s" >> "$R/build.status"; fi
touch "$R/build.done"
