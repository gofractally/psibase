#!/bin/bash
# One-off: crates on the existing captures, then the rest of rust-node, then the rest of psinode_test. Usage: twin-seq2.sh <logdir>
set -u
W=$HOME/claude-linux-drift
exec 9> "$W/.check-head.lock"
flock -n 9 || { echo locked >&2; exit 2; }
. "$W/env.sh"
R=$1
step() { local n=$1 j=$2; shift 2; local T=$(date +%s)
  ( cd "$B" && nice ctest -j$j --timeout 1800 --output-on-failure "$@" ) > "$R/ctest-$n.log" 2>&1
  echo "ctest exit $?, $(( $(date +%s) - T ))s" > "$R/step-$n.done"; }
step crates2 1 -R "^rust-node-crates$" -FA .
if ! grep -q "^ctest exit 0" "$R/step-crates2.done"; then
  cp -a "$B/rust-node-fixtures" "$R/corpus-kept-2" > "$R/corpus-copy-2.log" 2>&1; echo "copy exit $?" >> "$R/corpus-copy-2.log"
fi
step c-rest 1 -V -L rust-node -E "^rust-node-crates$"
step b-rest 1 -R "psinode_test" -E "^psinode_test_shutdown$"
touch "$R/seq2.done"
