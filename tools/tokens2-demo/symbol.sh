#!/bin/bash
# Gives an account a symbol on the demo chain (see demo-chain.sh), as the
# symbol service, which otherwise sells them. The account then puts it on
# a token it owns, in the wallet: Create & manage, Symbol.
#
#   symbol.sh <account> <symbol>      a symbol is 3 to 7 letters
#
#   CHAIN  the chain's directory (default /tmp/tokens2-chain-d)
#   BUILD  the build directory (default ~/psibase-tokens2-build)
set -euo pipefail
TO=${1:?usage: symbol.sh <account> <symbol>}
SYMBOL=$(echo "${2:?usage: symbol.sh <account> <symbol>}" | tr '[:upper:]' '[:lower:]')
[[ "$SYMBOL" =~ ^[a-z]{3,7}$ ]] || { echo "a symbol is 3 to 7 letters" >&2; exit 1; }
CHAIN=${CHAIN:-/tmp/tokens2-chain-d}
BUILD=${BUILD:-$HOME/psibase-tokens2-build}
"$BUILD/rust/release/psibase" push -a http://psibase.localhost/ --proxy "unix:$CHAIN/socket" - <<JSON
[{"sender":"symbol","service":"symbol","method":"admin_create","data":{"symbol":"$SYMBOL","recipient":"$TO"}}]
JSON
echo "$TO holds the symbol $SYMBOL: Create & manage in the wallet lists it under Symbol"
