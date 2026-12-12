#!/bin/bash
# Light mode, in a window, against a network that is already running.
#
#   light-peer.sh <http://node address> [<chain id>] [-- more psibrowser options]
#
# e.g.  light-peer.sh http://psibase.localhost:8180
#
# The window opens at the network's Home app. Nothing is written to the node; closing the window ends it.
#
# THE CHAIN ID is the one thing light mode takes on your word: 64 hex digits, from a source you trust. It is
# needed on the first run for a network and kept after (in DATA, by default ~/.psibrowser-light/<host>).
#   - a node on THIS machine (a *.localhost name or a loopback number): with no id given, the node is asked
#     for it, the id is printed and used. It is your own node's word: that is the source.
#   - any other node: with no id given this script prints the id the node claims and stops; run it again
#     with that id once you have compared it.
#
# WHAT IS SHOWN. An app whose pages the network publishes in its files is checked on this machine, file by
# file, before the window gets it (title: "light: files verified"). An app whose pages are still in the old
# store (`sites`) cannot be checked: the window shows this program's own page saying so, with a button that
# shows such pages on the node's word until the program is quit (the title then says UNVERIFIED and names
# them). `-- --show-unverified` starts that way.
#
# SIGNING IN needs a name for the network that is not a *.localhost one: the window's web view (WebKit)
# keeps every *.localhost host a site of its own, so the sign-in pages cannot hand each other what they
# must, and a sign-up stops at the vault ("started in another browser"). Where the node also answers to
# such a name (psinode --host <name>, given beside its local one), say so:
#   NAME=<that name> light-peer.sh http://psibase.localhost:8180
# and the window shows the network as https://<app>.<name>/ (the name is never looked up: it means this
# program). Without NAME everything that needs no sign-in works, and this script says what does not.
#
# What the network must have: producers with block keys, and the Merkle (with `blockSigned`, on a
# crash-tolerant chain) and Ipfs packages.
#
# PSIBROWSER: the program (default: target/release/psibrowser of this directory, else target/debug).
set -euo pipefail
peer=${1:?light-peer.sh <http://node address> [<chain id>] [-- more psibrowser options]}; shift
chain=""; case "${1:-}" in --|"") ;; *) chain=$1; shift ;; esac
[ "${1:-}" = -- ] && shift
here=$(cd "$(dirname "$0")/.." && pwd)
BROWSER=${PSIBROWSER:-}
if [ -z "$BROWSER" ]; then
    for built in "$here/target/release/psibrowser" "$here/target/debug/psibrowser"; do
        [ -x "$built" ] && { BROWSER=$built; break; }
    done
fi
[ -n "$BROWSER" ] && [ -x "$BROWSER" ] || { echo "no psibrowser: build it (cd $here && cargo build --release) or name one with PSIBROWSER=<path>" >&2; exit 3; }
case "$peer" in http://*) ;; *) echo "light mode asks a provider over plain HTTP: http://<host>:<port>" >&2; exit 2 ;; esac
hostport=${peer#http://}; hostport=${hostport%%/*}; host=${hostport%%:*}
port=80; case "$hostport" in *:*) port=${hostport##*:} ;; esac
# The network's name: the one the node was named by; a node named by a number answers to NETWORK.
local_node=no; address=$host; name=$host
case "$host" in
    localhost|*.localhost) local_node=yes; address=127.0.0.1 ;;
    127.*) local_node=yes; name=${NETWORK:-psibase.localhost} ;;
    *[!0-9.]*) ;;
    *) name=${NETWORK:?"the node is named by a number: give the name of the network with NETWORK=<name>"} ;;
esac
data=${DATA:-$HOME/.psibrowser-light/$name}
# ask <host of the network> <path> [curl options]: the node, asked under that host.
ask() { curl -sS -m 10 -H "Host: $1:$port" "http://$address:$port$2" "${@:3}"; }

if [ -z "$chain" ] && [ ! -f "$data/light/anchor.json" ]; then
    claimed=$(ask "merkle.$name" /graphql -H 'Content-Type: application/graphql' -d 'query { identity { chain } }' 2>/dev/null |
        python3 -c "import json,sys;print(json.load(sys.stdin)['data']['identity']['chain'])" 2>/dev/null || true)
    case "$claimed" in
        [0-9a-f][0-9a-f][0-9a-f][0-9a-f]*) ;;
        *) echo "the node at $peer did not say which network it is (is it running, with the Merkle package?)" >&2; exit 1 ;;
    esac
    if [ "$local_node" = yes ]; then
        echo "chain id $claimed: taken from the node on this machine ($peer), and kept in $data"
        chain=$claimed
    else
        echo "the node at $peer says its network is $claimed" >&2
        echo "that is its word. Compare it with a source you trust, then: $0 $peer $claimed" >&2
        exit 1
    fi
fi

args=(--mode light --peer "$peer" --host "$name" --data "$data")
[ -n "$chain" ] && args+=(--chain "$chain")
if [ -n "${NAME:-}" ]; then
    answers=$(ask "home.$NAME" /common/rootdomain -H 'X-Forwarded-Proto: https' 2>/dev/null || true)
    [ "$answers" = "\"$NAME\"" ] || { echo "the node at $peer does not answer to $NAME (it answers to $name; it needs to be started with --host $NAME as well)" >&2; exit 1; }
    args+=(--name "$NAME")
    echo "the window shows the network as https://home.$NAME/ (signing in works under this name)"
else
    case "$name" in
        localhost|*.localhost) echo "the window shows the network as https://home.$name:<a port>/. Under a *.localhost name SIGNING IN DOES NOT COMPLETE in this window (see the top of $0): give NAME=<a name the node also answers to> for that." ;;
    esac
fi
exec "$BROWSER" "${args[@]}" "$@"
