#!/bin/bash
# A chain to open the web terminal on (gofractally/psibase#2439): one Rust
# node (psinode-rs) with the development set of apps, which has the
# terminal page (`cli`) and every app that has a terminal view; sign-up by
# the development provider; billing on as the boot leaves it (a new account
# is given fuel, and 100 PSI that wait for it).
#
#   demo-chain.sh <build-dir> <port> <chain-dir>
#
# Environment: PSIBASE_HOST (the network's name, e.g. cliweb.lvh.me),
# PSIBASE_CA (the developer CA that signs it).
#
# The boot is tools/page-load/boot-chain.sh, with its refusals: a chain
# directory that exists and is not empty, a node running for this host or
# directory, a port that is bound. It stops no process and removes nothing.
# The node keeps running: its PID is in <chain-dir>/psinode.pid.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
TREE=$(cd "$HERE/../../../.." && pwd)
BUILD=${1:?usage: demo-chain.sh <build-dir> <port> <chain-dir>}
PORT=${2:?usage: demo-chain.sh <build-dir> <port> <chain-dir>}
DIR=${3:?usage: demo-chain.sh <build-dir> <port> <chain-dir>}
export PSIBASE_HOST=${PSIBASE_HOST:?PSIBASE_HOST} PSIBASE_CA=${PSIBASE_CA:?PSIBASE_CA}
export PSINODE_BIN=${PSINODE_BIN:-$BUILD/rust-node-target/release/psinode-rs}
bash "$TREE/tools/page-load/boot-chain.sh" "$BUILD" "$PORT" "$DIR"
P() { "$BUILD/rust/release/psibase" "$@" -a "http://$PSIBASE_HOST/" --proxy "unix:$DIR/socket"; }
SRC="--package-source $BUILD/share/psibase/packages"
# The node's history index and event socket (what the plugins' subscriptions are served from).
P install $SRC --local -y XIndex XEvents > "$DIR/install-local.log" 2>&1 || { echo "installing XIndex, XEvents failed; see $DIR/install-local.log" >&2; exit 1; }
echo "terminal: https://cli.$PSIBASE_HOST:$PORT/"
echo "stop:     kill \$(cat $DIR/psinode.pid)"
