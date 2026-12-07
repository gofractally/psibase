#!/bin/bash
# A chain to open the Files page on in a browser (gofractally/psibase#2430):
# one Rust node (psinode-rs), the development set of apps a signed-in
# browser session needs (sign-in, the supervisor, accounts, profiles, the
# wallet), sign-up by the development provider, billing ON as the boot
# leaves it (a new account is given fuel at sign-up), and Ipfs.
#
#   demo-chain.sh <build-dir> <port> <chain-dir>
#
# Environment: PSIBASE_HOST (the network's name, e.g. files.lvh.me),
# PSIBASE_CA (the developer CA that signs it). DEMO=1 also makes the account
# `demo` with a small example site in its `site` folder (preload-demo.py).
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
# The node's history index and event socket first, so that what the
# packages after them emit is indexed (as tools/tokens2-demo/demo-chain.sh).
P install $SRC --local -y XIndex XEvents > "$DIR/install-local.log" 2>&1 || { echo "installing XIndex, XEvents failed; see $DIR/install-local.log" >&2; exit 1; }
P install $SRC -y Tokens2 Www Ipfs > "$DIR/install.log" 2>&1 || { echo "installing Tokens2, Www, Ipfs failed; see $DIR/install.log" >&2; exit 1; }
# The network's token (made by the boot; billing in it is on), for the
# scripts that give an account fuel from the treasury `prod` holds.
echo '[{"sender":"prod","service":"genesis","method":"get_token","data":{}}]' | P push --trace json - 2>/dev/null | python3 -c '
import json, sys
def walk(x):
    if isinstance(x, dict):
        a = x.get("action")
        if isinstance(a, dict) and a.get("method") == "get_token" and x.get("retval") is not None:
            print(x["retval"]); sys.exit(0)
        for v in x.values(): walk(v)
    elif isinstance(x, list):
        for v in x: walk(v)
walk(json.load(sys.stdin))' > "$DIR/psi-token" || true
echo "token: #$(cat "$DIR/psi-token") is the network's token; billing is on; sign-up gives a new account fuel"
if [ "${DEMO:-}" = 1 ]; then
    python3 "$HERE/preload-demo.py" "$BUILD" "$DIR"
fi
echo "files: https://ipfs.$PSIBASE_HOST:$PORT/"
echo "stop:  kill \$(cat $DIR/psinode.pid)"
