#!/bin/bash
# Sends an account some PSI on the demo chain (see demo-chain.sh).
#
#   give.sh <account> [amount in hundredths, default 10000 = 100.00]
#
# It waits for the account to accept it, unless the account accepts PSI
# automatically.
#   CHAIN  the chain's directory (default /tmp/tokens2-chain-d)
#   BUILD  the build directory (default ~/psibase-tokens2-build)
set -euo pipefail
TO=${1:?usage: give.sh <account> [amount in hundredths]}
CHAIN=${CHAIN:-/tmp/tokens2-chain-d}
BUILD=${BUILD:-$HOME/psibase-tokens2-build}
TOKEN=$(cat "$CHAIN/psi-token")
"$BUILD/rust/release/psibase" push -a http://psibase.localhost/ --proxy "unix:$CHAIN/socket" - <<JSON
[{"sender":"psibank","service":"tokens2","method":"transfer","data":{"token_id":$TOKEN,
  "from":{"trustee":"psibank","beneficiary":"psibank","kind":0,"tag":""},
  "to":{"trustee":"$TO","beneficiary":"$TO","kind":0,"tag":""},
  "amount":{"value":${2:-10000}},"memo":"welcome","data":"","requireAck":false}}]
JSON
