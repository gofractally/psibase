#!/bin/bash
# runner.sh <n> [command...]: runs one test as a child and watches its psinode-rs nodes (cmdline has /tmp/rsci-).
# On the hang signature it becomes gdb (exec), so that gdb is an ancestor of the node (ptrace_scope=1).
set -u
W=$HOME/claude-linux-drift; HW=$W/hangwatch
. "$W/env.sh"; R=$L/${HANGR:-c5bf3dd5c}
n=$1; shift
PAT="\[chain\]|\[consensus\]|\[block\]|\[debug\]: block [0-9]+:"
if [ $# -gt 0 ]; then ( "$@" ) & else
( cd "$B" && nice ctest -j1 --timeout 1800 -V -R "^rust-node-live-produce$" > "$R/loop-run-$n.log" 2>&1; echo "ctest exit $?" > "$R/loop-run-$n.exit" ) &
fi
CT=$!; echo $CT > "$R/loop-run-$n.ctpid"
declare -A last since moved
while [ -d /proc/$CT ]; do
  sleep 2; now=$(date +%s)
  while read -r pid dir; do
    [ -n "$pid" ] || continue
    f=$dir/psinode-rs.log; [ -f "$f" ] || f=$dir/log; [ -f "$f" ] || continue
    l=$(tac "$f" | grep -m1 -E "$PAT")
    if [ "${last[$pid]-}" != "$l" ]; then
      [ -n "${last[$pid]+x}" ] && moved[$pid]=$now
      last[$pid]=$l; since[$pid]=$now; continue
    fi
    age=$(( now - ${since[$pid]} )); why=""
    case "$l" in *"Setting subtree made irreversible"*) [ $age -ge 10 ] && why="A: last chain line is Setting subtree..., unchanged ${age}s";; esac
    if [ -z "$why" ] && [ $age -ge 20 ] && [ -n "${moved[$pid]-}" ]; then
      for q in "${!moved[@]}"; do
        [ "$q" != "$pid" ] && [ -d /proc/$q ] && [ $(( now - ${moved[$q]} )) -le 6 ] && why="B: block lines stopped ${age}s while pid $q keeps logging"
      done
    fi
    [ -n "$why" ] || continue
    H=$R/hang-$n; mkdir -p "$H/logs"
    { echo "run $n pid $pid dir $dir"; echo "signature $why"; echo "last line: $l"; date -u +%FT%TZ; ps -eo pid,ppid,etime,args | grep "[r]sci-" | cut -c1-300; } > "$H/info.txt"
    for d in "$(dirname "$dir")"/*/; do [ -f "$d/psinode-rs.log" ] && cp "$d/psinode-rs.log" "$H/logs/node-$(basename "$d").log"; done
    [ -f "$dir/log" ] && cp "$dir/log" "$H/logs/"
    cat > "$H/gdb.cmd" <<G
set pagination off
set confirm off
set debuginfod enabled off
set print thread-events off
shell $HW/snap.sh $pid $H 1
attach $pid
info threads
thread apply all bt
detach
shell sleep 5
shell $HW/snap.sh $pid $H 2
attach $pid
info threads
thread apply all bt
detach
G
    exec gdb -batch -nx -x "$H/gdb.cmd" > "$H/gdb.txt" 2>&1
  done < <(ps -eo pid,args | awk "/[p]sinode-rs/ && /\/tmp\/rsci-/ {print \$1, \$3}")
done
wait $CT
