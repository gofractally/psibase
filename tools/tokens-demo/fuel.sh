#!/bin/bash
# Buys an account fuel on the demo chain (see demo-chain.sh), from the
# treasury the boot gave the first producer. Fuel is what an account's
# transactions are paid from; the wallet shows it on psi's screen.
#
#   fuel.sh <account> [amount in ten-thousandths of psi, default 1000000 = 100.0000]
#
# In the wallet an account buys its own, out of its psi. This is for an
# account nobody signs in as (a service the command line acts as).
#
# The token service has no kind for fuel: an account's fuel is what the
# billing service (`vserver`) holds for it under a kind of its own, 31, on
# the terms it offers, which let anyone deposit.
#   CHAIN  the chain's directory (default /tmp/tokens-chain-d)
#   BUILD  the build directory (default ~/psibase-tokens-build)
set -euo pipefail
TO=${1:?usage: fuel.sh <account> [amount in ten-thousandths]}
CHAIN=${CHAIN:-/tmp/tokens-chain-d}
BUILD=${BUILD:-$HOME/psibase-tokens-build}
TOKEN=$(cat "$CHAIN/psi-token")
"$BUILD/rust/release/psibase" push -a "http://${PSIBASE_HOST:-psibase.localhost}/" --proxy "unix:$CHAIN/socket" - > /dev/null <<JSON
[{"sender":"prod","service":"tokens","method":"transfer","data":{"token_id":$TOKEN,
  "from":{"trustee":"prod","beneficiary":"prod","kind":0,"tag":"0"},
  "to":{"trustee":"vserver","beneficiary":"$TO","kind":31,"tag":"0"},
  "amount":{"value":${2:-1000000}},"memo":"fuel from the treasury","data":"","flags":0,"terms":0}}]
JSON
echo "$TO has more fuel"
