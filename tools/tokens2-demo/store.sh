#!/bin/bash
# Puts a small store on the demo chain (see demo-chain.sh), to try the two
# ways an app is paid through the wallet: at the wallet's invoice page, and
# without asking each time, under a standing permission.
#
#   store.sh [account, default storeapp]
#
# Makes the account, serves storeapp/ as its site, and has it accept PSI
# as it arrives, so that what a visitor pays is the store's at once.
# Run it again to put a changed page up.
#   CHAIN  the chain's directory (default /tmp/tokens2-chain-d)
#   BUILD  the build directory (default ~/psibase-tokens2-build)
set -uo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
STORE=${1:-storeapp}
CHAIN=${CHAIN:-/tmp/tokens2-chain-d}
BUILD=${BUILD:-$HOME/psibase-tokens2-build}
TOKEN=$(cat "$CHAIN/psi-token") || { echo "no PSI on the chain in $CHAIN: run demo-chain.sh first" >&2; exit 1; }
P() { "$BUILD/rust/release/psibase" "$@" -a http://psibase.localhost/ --proxy "unix:$CHAIN/socket"; }

# The account may be there from an earlier run.
P create -i "$STORE" 2>&1 | tail -1
P upload -r -S "$STORE" "$HERE/storeapp" / 2>&1 | tail -1
# 1 is "accept": what is sent to the store lands in its balance.
P push - > /dev/null <<JSON || { echo "$STORE could not be made to accept PSI" >&2; exit 1; }
[{"sender":"$STORE","service":"tokens2","method":"setState","data":{"token_id":$TOKEN,"state":1}}]
JSON
PORT=$(lsof -nP -a -p "$(cat "$CHAIN/psinode.pid")" -iTCP -sTCP:LISTEN 2>/dev/null | awk 'NR>1 {sub(/.*:/, "", $9); print $9; exit}')
echo "the store: https://$STORE.psibase.localhost${PORT:+:$PORT}"
