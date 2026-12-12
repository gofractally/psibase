#!/bin/bash
# Light mode, in a window, against a network that is already running.
#
#   light-peer.sh <http://node address> [<chain id>] [-- more psibrowser options]
#
# e.g.  light-peer.sh http://psibase.localhost:8180
#
# The first run for a network needs its chain id, 64 hex digits, FROM A SOURCE YOU TRUST: it is the one
# thing light mode takes on your word. Without it this script prints the id the node claims and stops;
# run it again with that id once you have compared it. Later runs keep it (in DATA, by default
# ~/.psibrowser-light/<host>) and need no id.
#
# What the network must have: producers with block keys, and the Merkle (with `blockSigned`, on a
# crash-tolerant chain) and Ipfs packages. Apps whose pages are still in the old store (`sites`) are
# refused; add `-- --show-unverified` to see them on the node's word (the title then says UNVERIFIED).
set -euo pipefail
peer=${1:?light-peer.sh <http://node address> [<chain id>]}; shift
chain=""; case "${1:-}" in --|"") ;; *) chain=$1; shift ;; esac
[ "${1:-}" = -- ] && shift
here=$(cd "$(dirname "$0")/.." && pwd)
BROWSER=${PSIBROWSER:-$here/target/release/psibrowser}
hostport=${peer#http://}; hostport=${hostport%%/*}; host=${hostport%%:*}
data=${DATA:-$HOME/.psibrowser-light/$host}
args=(--mode light --peer "$peer" --host "$host" --data "$data")
[ -n "$chain" ] && args+=(--chain "$chain")
exec "$BROWSER" "${args[@]}" "$@"
