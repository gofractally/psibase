#!/bin/bash
# Puts a small store on the demo chain (see demo-chain.sh), to try the two
# ways an app is paid through the wallet: at the wallet's invoice page, and
# without asking each time, under a standing permission.
#
#   store.sh [account, default storeapp]
#
# Makes the account, funds it as a sign-up is (fuel, and it accepts PSI as
# it arrives, so that what a visitor pays is the store's at once), and
# serves storeapp/ as its site.
# Run it again to put a changed page up.
#   CHAIN  the chain's directory (default /tmp/tokens2-chain-d)
#   BUILD  the build directory (default ~/psibase-tokens2-build)
set -uo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
STORE=${1:-storeapp}
CHAIN=${CHAIN:-/tmp/tokens2-chain-d}
BUILD=${BUILD:-$HOME/psibase-tokens2-build}
TOKEN=$(cat "$CHAIN/psi-token") || { echo "no PSI on the chain in $CHAIN: run demo-chain.sh first" >&2; exit 1; }
P() { "$BUILD/rust/release/psibase" "$@" -a "http://${PSIBASE_HOST:-psibase.localhost}/" --proxy "unix:$CHAIN/socket"; }

# Billing is on: the store's own account needs fuel to put its page up.
# The welcome also has it accept PSI, so what a visitor pays is the
# store's at once. Once: a welcome is paid each time it is asked for, and
# making an account that exists says nothing, so a file in the chain's
# directory records that this one was funded.
P create -i "$STORE" 2>&1 | tail -1
if [ ! -f "$CHAIN/funded-$STORE" ]; then
    P push - > /dev/null <<JSON || { echo "$STORE could not be funded: was demo-chain.sh run on this chain?" >&2; exit 1; }
[{"sender":"prod","service":"genesis","method":"welcome","data":{"account":"$STORE"}}]
JSON
    touch "$CHAIN/funded-$STORE"
fi
if ! out=$(P upload -r -S "$STORE" "$HERE/storeapp" / 2>&1); then
    echo "$out" | tail -12 >&2
    echo "the store's page could not be put up (does $STORE have fuel? fuel.sh $STORE)" >&2
    exit 1
fi
echo "$out" | tail -1
PORT=$(lsof -nP -a -p "$(cat "$CHAIN/psinode.pid")" -iTCP -sTCP:LISTEN 2>/dev/null | awk 'NR>1 {sub(/.*:/, "", $9); print $9; exit}')
echo "the store: https://$STORE.${PSIBASE_HOST:-psibase.localhost}${PORT:+:$PORT}"
