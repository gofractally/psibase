#!/bin/bash
# Puts symbols on sale on the demo chain (see demo-chain.sh), where they
# are not on sale already.
#
#   sell-symbols.sh [price in ten-thousandths of PSI, default 50000 = 5.0000]
#
# The boot does this itself (the Genesis package: symbols of 3 to 7 letters
# at 5.0000 PSI each, sold for PSI), so on a chain it booted every length
# is on sale and this only says so. It is for a chain from before that, or
# one whose lengths were taken off sale: the symbol service then acts as
# its own account, which costs fuel as anybody's transaction does, so it
# is given some from the treasury first.
#
# After it, Issue in the wallet sells a symbol for a token you own: the
# price is taken from your PSI, and moves with demand.
#   CHAIN  the chain's directory (default /tmp/tokens2-chain-d)
#   BUILD  the build directory (default ~/psibase-tokens2-build)
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
PRICE=${1:-50000}
CHAIN=${CHAIN:-/tmp/tokens2-chain-d}
BUILD=${BUILD:-$HOME/psibase-tokens2-build}
TOKEN=$(cat "$CHAIN/psi-token")
P() { "$BUILD/rust/release/psibase" "$@" -a "http://${PSIBASE_HOST:-psibase.localhost}/" --proxy "unix:$CHAIN/socket"; }

echo "symbols are sold for PSI (token #$TOKEN), as the boot set"
for length in 3 4 5 6 7; do
    # Asked as the treasury's account, which has fuel: a length that has a
    # price is on sale, and is left as it is.
    if P push - > /dev/null 2>&1 <<JSON
[{"sender":"prod","service":"symbol","method":"getPrice","data":{"length":$length}}]
JSON
    then echo "symbols of $length letters are on sale already"; continue; fi
    sell() { P push - 2>&1 > /dev/null <<JSON
[{"sender":"symbol","service":"symbol","method":"sellLength","data":{"length":$length,"initial_price":{"value":$PRICE},"target":24,"floor_price":{"value":$PRICE}}}]
JSON
    }
    if said=$(sell); then echo "symbols of $length letters are now on sale"; continue; fi
    # Refused for want of fuel: the service is given some and it is tried
    # once more.
    if echo "$said" | grep -q "insufficient resource balance"; then
        CHAIN=$CHAIN BUILD=$BUILD "$HERE/fuel.sh" symbol 50000 > /dev/null
        if said=$(sell); then echo "symbols of $length letters are now on sale"; continue; fi
    fi
    echo "symbols of $length letters could not be put on sale: $(echo "$said" | tail -1)" >&2
done
