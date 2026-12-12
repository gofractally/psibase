#!/bin/bash
# A chain to open the Mining page on in a browser (gofractally/psibase#2506):
# one Rust node (psinode-rs), the development set of apps a signed-in
# browser session needs, sign-up by the development provider, and Mining
# started AS A FAUCET: an easy target (a browser finds a proof in seconds),
# short windows, and a pot paid from the service's own balance of the
# network's token.
#
#   demo-chain.sh <build-dir> <port> <chain-dir>
#
# Environment: PSIBASE_HOST (the network's name), PSIBASE_CA (the developer
# CA that signs it). Optional: WINDOW (blocks in a window, default 10),
# FRESH (the freshness limit in blocks, default 8), PROOF_BLOCKS (blocks a
# proof is wanted in, default 5), TARGET and EASIEST (64 hex digits;
# default one hash in 2^18), POT (default 1000000 of the token's smallest
# units), FUND (what the service is given to pay from, default 100000000).
#
# The boot is tools/page-load/boot-chain.sh, with its refusals. It stops no
# process and removes nothing. The node keeps running: its PID is in
# <chain-dir>/psinode.pid.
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
P install $SRC --local -y XIndex XEvents > "$DIR/install-local.log" 2>&1 || { echo "installing XIndex, XEvents failed; see $DIR/install-local.log" >&2; exit 1; }
P install $SRC -y Tokens Www Mining > "$DIR/install.log" 2>&1 || { echo "installing Tokens, Www, Mining failed; see $DIR/install.log" >&2; exit 1; }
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
walk(json.load(sys.stdin))' > "$DIR/psi-token"
TOKEN=$(cat "$DIR/psi-token")
EASY=${TARGET:-00003fffffffffffffffffffffffffffffffffffffffffffffffffffffffffff}
# The first action is prod's, which pays for the transaction: the service's
# account has no fuel. `mining` takes the token and lets deposits land, is
# given what it pays from, and starts.
P push - > "$DIR/mining-start.log" 2>&1 <<JSON || { echo "starting mining failed; see $DIR/mining-start.log" >&2; exit 1; }
[{"sender":"prod","service":"genesis","method":"get_token","data":{}},
 {"sender":"mining","service":"tokens","method":"accept","data":{"token_id":$TOKEN}},
 {"sender":"mining","service":"tokens","method":"setState","data":{"token_id":$TOKEN,"state":1}},
 {"sender":"prod","service":"tokens","method":"transfer","data":{"token_id":$TOKEN,
   "from":{"trustee":"prod","beneficiary":"prod","kind":0,"tag":""},
   "to":{"trustee":"mining","beneficiary":"mining","kind":0,"tag":""},
   "amount":{"value":${FUND:-100000000}},"memo":"mining pot","data":"","flags":0,"terms":0}},
 {"sender":"mining","service":"mining","method":"start","data":{"windowBlocks":${WINDOW:-10},"freshness":${FRESH:-8},"proofBlocks":${PROOF_BLOCKS:-5},
   "target":"$EASY","easiest":"${EASIEST:-$EASY}","chainNumber":${CHAIN_NUMBER:-20506},"keep":${KEEP:-16}}},
 {"sender":"mining","service":"mining","method":"setPot","data":{"token":$TOKEN,"pot":${POT:-1000000}}}]
JSON
echo "token:  #$TOKEN is the network's token; a window pays ${POT:-1000000} of its smallest units"
echo "mining: https://mining.$PSIBASE_HOST:$PORT/"
echo "stop:   kill \$(cat $DIR/psinode.pid)"
