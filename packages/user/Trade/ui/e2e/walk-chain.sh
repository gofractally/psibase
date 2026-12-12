#!/bin/bash
# A throwaway chain for the Trade page's walk against a REAL build of the
# service (walk.mjs): boots DevDefault with the sign-up service, installs a
# build's Trade package, and puts THIS tree's page and client plugin on
# `trade`'s site (so the walk is of the shared page whatever the package
# brought).
#
#   walk-chain.sh <tools-dir> <port> <chain-dir> <Trade.psi>
#
# <tools-dir> holds ./psinode, ./rust/release/psibase and
# ./share/psibase/packages. Prints the node's PID; stop it with
#   kill $(cat <chain-dir>/psinode.pid)
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
TREE=$(cd "$HERE/../../../../.." && pwd)
TOOLS=${1:?usage: walk-chain.sh <tools-dir> <port> <chain-dir> <Trade.psi>}
PORT=${2:?port}
DIR=${3:?chain dir}
PSI=${4:?Trade.psi}
HOST=${PSIBASE_HOST:-psibase.localhost}
bash "$TREE/tools/page-load/boot-chain.sh" "$TOOLS" "$PORT" "$DIR"
P() { "$TOOLS/rust/release/psibase" "$@" -a "http://$HOST/" --proxy "unix:$DIR/socket"; }
SRC="--package-source $TOOLS/share/psibase/packages"
P install $SRC --local -y XIndex XEvents > "$DIR/install-local.log" 2>&1 || { echo "installing XIndex, XEvents failed; see $DIR/install-local.log" >&2; exit 1; }
mkdir -p "$DIR/trade-package"
cp "$PSI" "$DIR/trade-package/Trade.psi"
P install $SRC -y "$DIR/trade-package/Trade.psi" > "$DIR/install-trade.log" 2>&1 || { echo "installing Trade failed; see $DIR/install-trade.log" >&2; exit 1; }
# `trade` uploads to its own site: it needs fuel for that (the network bills every transaction).
TOKEN=$(echo '[{"sender":"prod","service":"genesis","method":"get_token","data":{}}]' | P push --trace json - 2>/dev/null | python3 -c '
import json, sys
def walk(x):
    if isinstance(x, dict):
        a = x.get("action")
        if isinstance(a, dict) and a.get("method") == "get_token" and x.get("retval") is not None:
            print(x["retval"]); sys.exit(0)
        for v in x.values(): walk(v)
    elif isinstance(x, list):
        for v in x: walk(v)
walk(json.load(sys.stdin))')
P push - > "$DIR/fuel.log" 2>&1 <<JSON || { echo "fuel for trade failed; see $DIR/fuel.log" >&2; exit 1; }
[{"sender":"prod","service":"tokens","method":"transfer","data":{"token_id":$TOKEN,
  "from":{"trustee":"prod","beneficiary":"prod","kind":0,"tag":""},
  "to":{"trustee":"vserver","beneficiary":"trade","kind":31,"tag":""},
  "amount":{"value":500000000},"memo":"fuel","data":"","flags":0,"terms":0}}]
JSON
# The shared page and plugin, over whatever the package put on the site.
P upload -r "$TREE/packages/user/Trade/ui/dist" / -S trade > "$DIR/upload.log" 2>&1 || { echo "uploading the page failed; see $DIR/upload.log" >&2; exit 1; }
P upload "$TREE/packages/user/Trade/client-plugin/dist/client/client-plugin.wasm" /client/client-plugin.wasm -S trade >> "$DIR/upload.log" 2>&1 || { echo "uploading the plugin failed; see $DIR/upload.log" >&2; exit 1; }
echo "trade:  https://trade.$HOST:$PORT/"
echo "stop:   kill \$(cat $DIR/psinode.pid)"
