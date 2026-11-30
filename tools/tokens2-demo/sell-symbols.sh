#!/bin/bash
# Makes symbols buyable in the wallet on the demo chain (see demo-chain.sh).
#
#   sell-symbols.sh [price in hundredths of PSI, default 500 = 5.00]
#
# Two things, each through the service's own action as its own account:
#
# 1. The token service names PSI the network's token, the token symbols are
#    priced in. THIS CAN BE DONE ONCE on a chain and not undone: on a real
#    network it is the boot recipe's choice, not a script's.
# 2. The symbol service puts symbols of 3 to 7 letters on sale at the given
#    price each (it moves with demand from there), which also opens it to
#    payment in that token.
#
# After it, Issue in the wallet sells a symbol for a token you own: the
# price is taken from your PSI (give.sh sends you some).
#   CHAIN  the chain's directory (default /tmp/tokens2-chain-d)
#   BUILD  the build directory (default ~/psibase-tokens2-build)
set -euo pipefail
PRICE=${1:-500}
CHAIN=${CHAIN:-/tmp/tokens2-chain-d}
BUILD=${BUILD:-$HOME/psibase-tokens2-build}
TOKEN=$(cat "$CHAIN/psi-token")
P() { "$BUILD/rust/release/psibase" "$@" -a http://psibase.localhost/ --proxy "unix:$CHAIN/socket"; }

if P push - > /dev/null 2>&1 <<JSON
[{"sender":"tokens2","service":"tokens2","method":"setSysToken","data":{"token_id":$TOKEN}}]
JSON
then echo "PSI (token #$TOKEN) is the network's token"
else echo "the network's token was named before: left as it is"
fi
for length in 3 4 5 6 7; do
    if P push - > /dev/null 2>&1 <<JSON
[{"sender":"symbol","service":"symbol","method":"sellLength","data":{"length":$length,"initial_price":{"value":$PRICE},"target":24,"floor_price":{"value":$PRICE}}}]
JSON
    then echo "symbols of $length letters are on sale"
    else echo "symbols of $length letters were on sale already"
    fi
done
# Lengths put on sale before the token was named did not open payment.
P push - > /dev/null <<JSON
[{"sender":"symbol","service":"symbol","method":"openSales","data":{}}]
JSON
echo "the symbol service takes payment in PSI"
