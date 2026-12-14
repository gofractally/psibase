#!/bin/bash
set -u
W=$HOME/claude-linux-drift; HW=$W/hangwatch
exec 9> "$W/.check-head.lock"; flock -n 9 || exit 2
. "$W/env.sh"; R=$L/${HANGR:-c5bf3dd5c}
T0=$(date +%s)
for n in 1 2 3 4 5 6 7 8; do
  [ $(( $(date +%s) - T0 )) -ge 6000 ] && { echo "time limit before run $n" >> "$R/loop-status.txt"; break; }
  $HW/runner.sh $n 9>&- ; 
  CT=$(cat "$R/loop-run-$n.ctpid"); while [ -d /proc/$CT ]; do sleep 3; done
  res=$(cat "$R/loop-run-$n.exit" 2>/dev/null); line=$(grep -E "Test +#.*live-produce" "$R/loop-run-$n.log" | tail -1)
  echo "run $n: $res | $line | hang: $([ -d $R/hang-$n ] && echo caught || echo no)" >> "$R/loop-status.txt"
  if [ "$res" != "ctest exit 0" ]; then mkdir -p "$R/loop-fail-$n"; cp -r "$B/rust-node-live/produce" "$R/loop-fail-$n/" 2>/dev/null; fi
  [ -d "$R/hang-$n" ] && break
done
echo END >> "$R/loop-status.txt"
