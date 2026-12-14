#!/bin/bash
# drift check of 47addc684: check-head.sh steps without fetch and without pgrep
set -u
W=$HOME/claude-linux-drift
exec 9> "$W/.check-head.lock"
flock -n 9 || { echo locked >&2; exit 2; }
. "$W/env.sh"
R=$L/47addc684
st() { echo "$@" >> "$R/status.txt"; }
cd "$SRC" || exit 1
st "commit $(git rev-parse HEAD) start $(date -u +%FT%TZ)"
T=$(date +%s); ( configure ) > "$R/configure.log" 2>&1; cfg=$?
st "configure exit $cfg, $(( $(date +%s) - T ))s"
[ $cfg = 0 ] || { st END; exit 1; }
T=$(date +%s); nice ninja -C "$B" -j$JOBS -k 0 > "$R/build.log" 2>&1; nb=$?
st "ninja exit $nb, $(( $(date +%s) - T ))s"
group() { local n=$1 j=$2; shift 2; local T=$(date +%s)
  ( cd "$B" && nice ctest -j$j --timeout 1800 --output-on-failure "$@" ) > "$R/ctest-$n.log" 2>&1
  st "ctest $n exit $?, $(( $(date +%s) - T ))s"; }
if [ $nb = 0 ]; then
  group a-in-process 3 -E "psinode_test|rust-node"
  group b-psinode 1 -R "psinode_test"
  group c-rust-node 1 -R "rust-node"
fi
T=$(date +%s.%N); nice ninja -C "$B" -j8 > "$R/nochange.log" 2>&1; rc=$?
st "nochange ninja exit $rc, $(echo "$(date +%s.%N) - $T" | bc)s"
st END
