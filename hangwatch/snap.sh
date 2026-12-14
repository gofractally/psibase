#!/bin/bash
# snap.sh <pid> <outdir> <tag>: /proc facts of one process
p=$1; o=$2; t=$3
{ date -u +%FT%T.%NZ; cat /proc/$p/status; } > $o/status-$t.txt 2>&1
for d in /proc/$p/task/*; do
  tid=${d##*/}
  echo "== $tid comm=$(cat $d/comm 2>/dev/null) wchan=$(cat $d/wchan 2>&1)"
  cat $d/stat 2>&1
  grep -E "^(State|voluntary_ctxt_switches|nonvoluntary_ctxt_switches)" $d/status 2>&1
  cat $d/syscall 2>&1
done > $o/tasks-$t.txt
