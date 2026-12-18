#!/bin/bash
# A chain to open the Mining page on in a browser (gofractally/psibase#2506):
# one Rust node (psinode-rs), the development set of apps, sign-up by the
# development provider. MINING IS A FAUCET THERE BY ITS OWN PACKAGE: the
# development set has the Mining package, whose scripts start it at the
# boot with an easy target (a browser finds a proof in seconds), windows of
# 30 blocks and a pot of 300 of the network's token (service/Cargo.toml,
# `startFaucet`). The rules are set once and are not this script's to
# choose. What the package does not do is FILL the pot, which is paid from
# the service's own balance: this script does, from the producer's.
#
#   demo-chain.sh <build-dir> <port> <chain-dir>
#
# Environment: PSIBASE_HOST (the network's name), PSIBASE_CA (the developer
# CA that signs it). Optional: FUND (what the service is given to pay from,
# default 100000000 of the token's smallest units), POT (what a window
# pays from now on, in the same units; default: the package's, 3000000).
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
bash "$TREE/tools/page-load/boot-chain.sh" "$BUILD" "$PORT" "$DIR"
P() { "$BUILD/rust/release/psibase" "$@" -a "http://$PSIBASE_HOST/" --proxy "unix:$DIR/socket"; }
SRC="--package-source $BUILD/share/psibase/packages"
P install $SRC --local -y XIndex XEvents > "$DIR/install-local.log" 2>&1 || { echo "installing XIndex, XEvents failed; see $DIR/install-local.log" >&2; exit 1; }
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
# The first action is prod's, which pays for the transaction: the service's
# account has no fuel. The service accepted the token when its package
# started it, so the payment lands in its balance.
POT_ACTION=""
[ -n "${POT:-}" ] && POT_ACTION=",{\"sender\":\"mining\",\"service\":\"mining\",\"method\":\"setPot\",\"data\":{\"token\":$TOKEN,\"pot\":$POT}}"
P push - > "$DIR/mining-start.log" 2>&1 <<JSON || { echo "paying the miner's pot failed; see $DIR/mining-start.log" >&2; exit 1; }
[{"sender":"prod","service":"tokens","method":"transfer","data":{"token_id":$TOKEN,
   "from":{"trustee":"prod","beneficiary":"prod","kind":0,"tag":"0"},
   "to":{"trustee":"mining","beneficiary":"mining","kind":0,"tag":"0"},
   "amount":{"value":${FUND:-100000000}},"memo":"mining pot","data":"","flags":0,"terms":0}}$POT_ACTION]
JSON
echo "token:  #$TOKEN is the network's token; a window pays ${POT:-3000000} of its smallest units"
echo "mining: https://mining.$PSIBASE_HOST:$PORT/"
echo "stop:   kill \$(cat $DIR/psinode.pid)"
