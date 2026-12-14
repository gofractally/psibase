#!/bin/bash
# One-off tests of twin-5787a9bf4, the groups of check-head.sh. Usage: twin-test.sh <logdir> <group>...
set -u
W=$HOME/claude-linux-drift
exec 9> "$W/.check-head.lock"
flock -n 9 || { echo locked >&2; exit 2; }
. "$W/env.sh"
R=$1; shift
for g in "$@"; do
  rm -f "$R/test-$g.done"; T=$(date +%s)
  case $g in
    a) j=3; sel="-E psinode_test|rust-node";;
    b) j=1; sel="-R psinode_test";;
    c) j=1; sel="-R rust-node";;
  esac
  ( cd "$B" && nice ctest -j$j --timeout 1800 --output-on-failure $sel ) > "$R/ctest-$g.log" 2>&1
  echo "ctest exit $?, $(( $(date +%s) - T ))s" > "$R/test-$g.done"
done
touch "$R/test.done"
