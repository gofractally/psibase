#!/bin/bash
# Makes symbols buyable in the wallet on the demo chain (see demo-chain.sh).
#
#   sell-symbols.sh [price in hundredths of PSI, default 500 = 5.00]
#
# Two things, both by the symbol service's own account:
#
# 1. It is told to sell symbols in PSI (`setSaleToken`), which also opens it
#    to payment in that token. The token service has no say in this: each
#    service that sells something is told what it takes by whoever
#    configures it (gofractally/psibase#2330). It cannot be changed while
#    any length is on sale, since their prices are amounts of that token.
# 2. It puts symbols of 3 to 7 letters on sale at the given price each (the
#    price moves with demand from there).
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
[{"sender":"symbol","service":"symbol","method":"setSaleToken","data":{"token_id":$TOKEN}}]
JSON
then echo "the symbol service sells in PSI (token #$TOKEN)"
else echo "the symbol service already sells in another token, with lengths on sale: left as it is" >&2; exit 1
fi
for length in 3 4 5 6 7; do
    if P push - > /dev/null 2>&1 <<JSON
[{"sender":"symbol","service":"symbol","method":"sellLength","data":{"length":$length,"initial_price":{"value":$PRICE},"target":24,"floor_price":{"value":$PRICE}}}]
JSON
    then echo "symbols of $length letters are on sale"
    else echo "symbols of $length letters were on sale already"
    fi
done
