#!/bin/bash
# build-only run for 07045086ce: no node started, no port opened
set -u
W=$HOME/claude-linux-drift
R=$(dirname "$0")
exec 9> "$W/.check-head.lock"
flock -n 9 || { echo "check-head lock held" > $R/status; exit 2; }
. "$W/env.sh"
T0=$(date +%s)
( configure ) > $R/configure.log 2>&1; echo "configure rc=$? t=$(( $(date +%s)-T0 ))" >> $R/status
[ "$(tail -1 $R/status | cut -d" " -f2)" = "rc=0" ] || { echo DONE >> $R/status; exit 1; }
nice ninja -C "$B" -j$JOBS -k 0 package-index psibase-tester rust > $R/build.log 2>&1; echo "ninja rc=$? t=$(( $(date +%s)-T0 ))" >> $R/status
echo DONE >> $R/status
