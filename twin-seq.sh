#!/bin/bash
# One-off test sequence for twin-161d76485. Usage: twin-seq.sh <logdir>
set -u
W=$HOME/claude-linux-drift
exec 9> "$W/.check-head.lock"
flock -n 9 || { echo locked >&2; exit 2; }
. "$W/env.sh"
R=$1
step() { # name, parallelism, ctest args...
  local n=$1 j=$2; shift 2; local T=$(date +%s)
  ( cd "$B" && nice ctest -j$j --timeout 1800 --output-on-failure "$@" ) > "$R/ctest-$n.log" 2>&1
  echo "ctest exit $?, $(( $(date +%s) - T ))s" > "$R/step-$n.done"
}
step a 3 -E "psinode_test|rust-node"
step crates 1 -R "^rust-node-crates$" -FC .
if ! grep -q "^ctest exit 0" "$R/step-crates.done"; then
  cp -a "$B/rust-node-fixtures" "$R/corpus-kept" > "$R/corpus-copy.log" 2>&1; echo "copy exit $?" >> "$R/corpus-copy.log"
fi
step shutdown 1 -R "^psinode_test_shutdown$"
for i in 1 2 3; do step slowest-$i 1 -R "^rust-node-ui-events-test_slowest_is_shed$" -FC .; done
touch "$R/seq.done"
