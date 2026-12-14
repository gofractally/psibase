#!/bin/bash
# build-cache-pin check helpers. Usage: bc-lib.sh <action> [args]
set -u
W=$HOME/claude-linux-drift
exec 9> "$W/.check-head.lock"
flock -n 9 || { echo locked >&2; exit 2; }
. "$W/env.sh"
R=$L/build-cache; mkdir -p "$R"
lists() { # $1 = before|after
  ( cd "$B" && find share/psibase/packages -name '*.psi' -type f | sort | xargs -d '\n' sha256sum ) > "$R/$1-psi.txt"
  ( cd "$B" && find share/psibase/packages -name '*.psi' -type f -printf '%s %p\n' | sort -k2 ) > "$R/$1-psi-sizes.txt"
  ( cd "$B" && find . -name '*.wasm' -type f | sort | xargs -d '\n' sha256sum ) > "$R/$1-wasm.txt"
  ( cd "$B" && find . -name '*.wasm' -type f -printf '%s %p\n' | sort -k2 ) > "$R/$1-wasm-sizes.txt"
}
nochange() { # $1 = name
  local T=$(date +%s.%N)
  nice ninja -C "$B" -j8 > "$R/$1.log" 2>&1; local rc=$?
  echo "ninja exit $rc, $(echo "$(date +%s.%N) - $T" | bc)s" > "$R/$1.status"
}
act=$1; shift
rm -f "$R/$act.done"
case $act in
  before) lists before; nochange nochange-before;;
  barecmake-before|barecmake-after)
    T=$(date +%s); cmake "$B" > "$R/$act-cmake.log" 2>&1; echo "cmake exit $?, $(( $(date +%s) - T ))s" > "$R/$act-cmake.status"
    nochange $act-ninja;;
  build)
    cd "$SRC" || exit 1
    git rev-parse HEAD > "$R/commit.txt"
    T=$(date +%s)
    ( configure ) > "$R/configure.log" 2>&1; cfg=$?
    echo "configure exit $cfg, $(( $(date +%s) - T ))s" > "$R/build.status"
    if [ $cfg = 0 ]; then
      T=$(date +%s)
      nice ninja -C "$B" -j$JOBS -k 0 > "$R/build.log" 2>&1; nb=$?
      echo "ninja exit $nb, $(( $(date +%s) - T ))s" >> "$R/build.status"
    fi;;
  after) lists after; nochange nochange-after;;
  tests)
    step() { local n=$1 j=$2; shift 2; local T=$(date +%s)
      ( cd "$B" && nice ctest -j$j --timeout 1800 --output-on-failure "$@" ) > "$R/ctest-$n.log" 2>&1
      echo "ctest exit $?, $(( $(date +%s) - T ))s" > "$R/step-$n.done"; }
    step a 3 -E "psinode_test|rust-node"
    step pins 1 -R "pins-agree"
    step shutdown 1 -R "^psinode_test_shutdown$";;
esac
echo done > "$R/$act.done"
