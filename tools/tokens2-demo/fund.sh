#!/bin/bash
# Makes an account the command line acts as (nobody signs for it), with
# what it needs on the demo chain (see demo-chain.sh): 100.0000 PSI of
# fuel, and 100.0000 PSI in its own balance. Billing is on from the boot,
# so an account without fuel cannot send a transaction.
#
#   fund.sh <account>
#
# NOTHING LANDS IN AN ACCOUNT'S BALANCE WITHOUT ITS OWN ACT, and holding a
# token means having accepted its issuer's terms (gofractally/psibase#2404).
# Somebody who signs up in a browser is sent 100.0000 PSI that WAIT, held
# by genesis, until they accept PSI in their wallet and claim them. This
# account has no wallet and no person: the command line is its only hand.
# So the account itself, pushed here as its sender, accepts PSI and lets
# payments of it land; then the treasury pays it. (No welcome is asked for
# it: a welcome waits, and is claimed by its tag, which a wallet reads.)
#
# Once per account: it does nothing for an account it funded before.
#   CHAIN  the chain's directory (default /tmp/tokens2-chain-d)
#   BUILD  the build directory (default ~/psibase-tokens2-build)
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
WHO=${1:?usage: fund.sh <account>}
CHAIN=${CHAIN:-/tmp/tokens2-chain-d}
BUILD=${BUILD:-$HOME/psibase-tokens2-build}
TOKEN=$(cat "$CHAIN/psi-token")
P() { "$BUILD/rust/release/psibase" "$@" -a "http://${PSIBASE_HOST:-psibase.localhost}/" --proxy "unix:$CHAIN/socket"; }
P create -i "$WHO" 2>&1 | tail -1
# Making an account that exists says nothing: a file in the chain's
# directory records which this has funded.
[ ! -f "$CHAIN/funded-$WHO" ] || { echo "$WHO was funded already (give.sh sends more PSI, fuel.sh more fuel)"; exit 0; }
CHAIN=$CHAIN BUILD=$BUILD "$HERE/fuel.sh" "$WHO" > /dev/null
P push - > /dev/null <<JSON
[{"sender":"$WHO","service":"tokens2","method":"accept","data":{"token_id":$TOKEN}},
 {"sender":"$WHO","service":"tokens2","method":"setState","data":{"token_id":$TOKEN,"state":1}}]
JSON
CHAIN=$CHAIN BUILD=$BUILD "$HERE/give.sh" "$WHO" > /dev/null
touch "$CHAIN/funded-$WHO"
echo "$WHO has accepted PSI (its own act, by the command line), and has 100.0000 PSI and fuel"
