#!/bin/bash
# A chain on which the network's front page, the dock, shows the network's
# apps (gofractally/psibase#2438): one Rust node (psinoder), DevDefault,
# and billing as the boot leaves it: a chain of this tree names no billing
# service, so an account needs no fuel. An account is made with the psibase
# tool over the node's socket (`psibase create`).
#
#   demo-chain.sh <build-dir> <port> <chain-dir>
#
# Environment: PSIBASE_HOST (the network's name, e.g. apps.lvh.me),
# PSIBASE_CA (the developer CA that signs it).
#
# The boot is tools/page-load/boot-chain.sh, with its refusals: a chain
# directory that exists and is not empty, a node running for this host or
# directory, a port that is bound. It stops no process and removes nothing.
# The node keeps running: its PID is in <chain-dir>/psinode.pid.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
TREE=$(cd "$HERE/../.." && pwd)
BUILD=${1:?usage: demo-chain.sh <build-dir> <port> <chain-dir>}
PORT=${2:?usage: demo-chain.sh <build-dir> <port> <chain-dir>}
DIR=${3:?usage: demo-chain.sh <build-dir> <port> <chain-dir>}
export PSIBASE_HOST=${PSIBASE_HOST:?PSIBASE_HOST} PSIBASE_CA=${PSIBASE_CA:?PSIBASE_CA}
bash "$TREE/tools/page-load/boot-chain.sh" "$BUILD" "$PORT" "$DIR"
P() { "$BUILD/rust/release/psibase" "$@" -a "http://$PSIBASE_HOST/" --proxy "unix:$DIR/socket"; }
SRC="--package-source $BUILD/share/psibase/packages"
# The node's history index and event socket (a node has them in its
# default set already; installing them again changes nothing).
P install $SRC --local -y XIndex XEvents > "$DIR/install-local.log" 2>&1 || { echo "installing XIndex, XEvents failed; see $DIR/install-local.log" >&2; exit 1; }
# Who bills, and in which token, is the boot's to say: it prints the line
# and writes <chain-dir>/psi-token only where a billing service named one.
echo "home:  https://home.$PSIBASE_HOST:$PORT/"
for app in ipfs profiles; do echo "       https://$app.$PSIBASE_HOST:$PORT/"; done
echo "stop:  kill \$(cat $DIR/psinode.pid)"
