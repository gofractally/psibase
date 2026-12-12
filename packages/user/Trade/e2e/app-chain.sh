#!/bin/bash
# A throwaway chain for the walk FROM THE HOMEPAGE (app-walk.mjs): boots
# DevDefault (Home, Tokens, Files, the sign-up service), then installs Trade
# BY ITS NAME from a package index, as an operator would:
#
#     psibase install Trade
#
# That one command brings the store (AppStore, a dependency), the three
# services (trade, trade+1, trade+2), the page, the client plugin, the
# site's settings and the listing, and lists the app in the store. Nothing
# is uploaded or sent by hand after it.
#
#   app-chain.sh <tools-dir> <port> <chain-dir> <package index dir>
#
# <tools-dir> holds ./psinode, ./rust/release/psibase; <package index dir>
# is what app-index.sh made. Stop the node with
#   kill $(cat <chain-dir>/psinode.pid)
#
# BEFORE Trade, the node's own index thread: `psibase install --local XIndex
# XEvents`. They are node-local packages (not of the chain), which the
# default node configuration does not carry; without them the index service
# (trade+2) is never run and the trades and history lists stay empty.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
TREE=$(cd "$HERE/../../../.." && pwd)
TOOLS=${1:?usage: app-chain.sh <tools-dir> <port> <chain-dir> <package index dir>}
PORT=${2:?port}
DIR=${3:?chain dir}
INDEX=${4:?package index dir}
HOST=${PSIBASE_HOST:-psibase.localhost}
bash "$TREE/tools/page-load/boot-chain.sh" "$TOOLS" "$PORT" "$DIR"
P() { "$TOOLS/rust/release/psibase" "$@" -a "http://$HOST/" --proxy "unix:$DIR/socket"; }
P install --package-source "$INDEX" --local -y XIndex XEvents > "$DIR/install-local.log" 2>&1 || { echo "installing XIndex, XEvents failed; see $DIR/install-local.log" >&2; exit 1; }
P install --package-source "$INDEX" -y Trade > "$DIR/install-trade.log" 2>&1 || { echo "psibase install Trade failed; see $DIR/install-trade.log" >&2; tail -5 "$DIR/install-trade.log" >&2; exit 1; }
echo "installed: $(tr '\n' ' ' < "$DIR/install-trade.log" | tail -c 300)"
echo "home:   https://home.$HOST:$PORT/"
echo "stop:   kill \$(cat $DIR/psinode.pid)"
