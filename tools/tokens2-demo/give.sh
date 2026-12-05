#!/bin/bash
# Sends an account some PSI on the demo chain (see demo-chain.sh), from the
# treasury the boot gave the first producer.
#
#   give.sh <account> [amount in ten-thousandths, default 1000000 = 100.0000]
#
# It lands at once if the account accepts PSI (whoever signed up does: the
# boot's welcome set that), and otherwise (an account with no balance of
# it included) waits for them to accept it.
#   CHAIN  the chain's directory (default /tmp/tokens2-chain-d)
#   BUILD  the build directory (default ~/psibase-tokens2-build)
set -euo pipefail
TO=${1:?usage: give.sh <account> [amount in ten-thousandths]}
CHAIN=${CHAIN:-/tmp/tokens2-chain-d}
BUILD=${BUILD:-$HOME/psibase-tokens2-build}
TOKEN=$(cat "$CHAIN/psi-token")
"$BUILD/rust/release/psibase" push -a "http://${PSIBASE_HOST:-psibase.localhost}/" --proxy "unix:$CHAIN/socket" - <<JSON
[{"sender":"prod","service":"tokens2","method":"transfer","data":{"token_id":$TOKEN,
  "from":{"trustee":"prod","beneficiary":"prod","kind":0,"tag":""},
  "to":{"trustee":"$TO","beneficiary":"$TO","kind":0,"tag":""},
  "amount":{"value":${2:-1000000}},"memo":"from the treasury","data":"","flags":0,"terms":0}}]
JSON
