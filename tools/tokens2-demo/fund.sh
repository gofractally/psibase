#!/bin/bash
# Makes an account the command line acts as, funded as a page sign-up is,
# on the demo chain (see demo-chain.sh): 100.0000 PSI in its balance,
# accepted, and 10.0000 PSI of fuel. Billing is on from the boot, so an
# account without fuel cannot send a transaction.
#
#   fund.sh <account>
#
# Once per account: the welcome is paid each time it is asked for, so
# this does nothing for an account it funded before.
#   CHAIN  the chain's directory (default /tmp/tokens2-chain-d)
#   BUILD  the build directory (default ~/psibase-tokens2-build)
set -euo pipefail
WHO=${1:?usage: fund.sh <account>}
CHAIN=${CHAIN:-/tmp/tokens2-chain-d}
BUILD=${BUILD:-$HOME/psibase-tokens2-build}
P() { "$BUILD/rust/release/psibase" "$@" -a "http://${PSIBASE_HOST:-psibase.localhost}/" --proxy "unix:$CHAIN/socket"; }
P create -i "$WHO" 2>&1 | tail -1
# Making an account that exists says nothing: a file in the chain's
# directory records which this has funded.
[ ! -f "$CHAIN/funded-$WHO" ] || { echo "$WHO was funded already (give.sh sends more PSI, fuel.sh more fuel)"; exit 0; }
P push - > /dev/null <<JSON
[{"sender":"prod","service":"genesis","method":"welcome","data":{"account":"$WHO"}}]
JSON
touch "$CHAIN/funded-$WHO"
echo "$WHO has 100.0000 PSI and fuel"
