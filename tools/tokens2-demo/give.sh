#!/bin/bash
# Sends an account some PSI on the demo chain (see demo-chain.sh), from the
# treasury the boot gave the first producer.
#
#   give.sh <account> [amount in ten-thousandths, default 1000000 = 100.0000]
#
# It lands at once only if the account has accepted PSI AND chose to take
# payments of it in automatically. Otherwise it WAITS, held by `prod` for
# them, and shows in their wallet as "prod sent you ...":
#   - somebody who has just signed up has NOT accepted PSI (the sign-up
#     accepts nothing for an account: gofractally/psibase#2404). They open
#     PSI in their wallet, read its issuer's terms, and press "Accept token
#     and claim" on the payment (their welcome payment from genesis waits
#     there the same way);
#   - somebody who has accepted PSI presses Accept on the payment.
# Nothing here accepts for them. `prod` can take back what still waits
# (Cancel, in a wallet signed in as prod).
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
echo "sent to $TO: it is in their balance if they take PSI in automatically; otherwise it waits in their wallet until they accept it"
