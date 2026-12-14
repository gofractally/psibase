#!/bin/bash
# One-off: in-process group, pins-agree, psinode_test_shutdown for twin-pin-1157948e1c. Usage: twin-pin-tests.sh <logdir>
set -u
W=$HOME/claude-linux-drift
exec 9> "$W/.check-head.lock"
flock -n 9 || { echo locked >&2; exit 2; }
. "$W/env.sh"
R=$1
step() { local n=$1 j=$2; shift 2; local T=$(date +%s)
  ( cd "$B" && nice ctest -j$j --timeout 1800 --output-on-failure "$@" ) > "$R/ctest-$n.log" 2>&1
  echo "ctest exit $?, $(( $(date +%s) - T ))s" > "$R/step-$n.done"; }
step a 3 -E "psinode_test|rust-node"
step pins 1 -R "pins-agree"
step shutdown 1 -R "^psinode_test_shutdown$"
touch "$R/seq.done"
