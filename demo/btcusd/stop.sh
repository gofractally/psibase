#!/bin/bash
# Stops the maker and the taker, then the node. Nothing is deleted: start.sh carries on from the same chain.
#   stop.sh           everything        stop.sh node    the node only
. "$(dirname "$0")/env.sh"
[ "${1:-}" = node ] || $D/maker-stop.sh
if running $CHAIN/psinode.pid; then
    pid=$(cat $CHAIN/psinode.pid); kill $pid
    for _ in $(seq 1 40); do kill -0 $pid 2>/dev/null || break; sleep 0.5; done
    kill -0 $pid 2>/dev/null && echo "node: pid $pid is still stopping" || echo "node: stopped"
else echo "node: not running"; fi
