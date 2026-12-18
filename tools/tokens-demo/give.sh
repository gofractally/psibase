#!/bin/bash
# Sends an account some psi on the demo chain (see demo-chain.sh), from the
# treasury the boot gave the first producer.
#
#   give.sh <account> [amount in ten-thousandths, default 1000000 = 100.0000]
#
# It lands at once only if the account has accepted psi AND chose to take
# payments of it in automatically. Otherwise it WAITS, held by `prod` for
# them, and shows in their wallet as "prod sent you ...":
#   - somebody who has just signed up has NOT accepted psi (the sign-up
#     accepts nothing for an account: gofractally/psibase#2404). They open
#     psi in their wallet, read its issuer's terms, and press "Accept token
#     and claim" on the payment (their welcome payment from genesis waits
#     there the same way);
#   - somebody who has accepted psi presses Accept on the payment.
# Nothing here accepts for them. `prod` can take back what still waits
# (Cancel, in a wallet signed in as prod).
#   CHAIN  the chain's directory (default /tmp/tokens-chain-d)
#   BUILD  the build directory (default ~/psibase-tokens-build)
set -euo pipefail
TO=${1:?usage: give.sh <account> [amount in ten-thousandths]}
CHAIN=${CHAIN:-/tmp/tokens-chain-d}
BUILD=${BUILD:-$HOME/psibase-tokens-build}
TOKEN=$(cat "$CHAIN/psi-token")
"$BUILD/rust/release/psibase" push -a "http://${PSIBASE_HOST:-psibase.localhost}/" --proxy "unix:$CHAIN/socket" - <<JSON
[{"sender":"prod","service":"tokens","method":"transfer","data":{"token_id":$TOKEN,
  "from":{"trustee":"prod","beneficiary":"prod","kind":0,"tag":"0"},
  "to":{"trustee":"$TO","beneficiary":"$TO","kind":0,"tag":"0"},
  "amount":{"value":${2:-1000000}},"memo":"from the treasury","data":"","flags":0,"terms":0}}]
JSON
echo "sent to $TO: it is in their balance if they take psi in automatically; otherwise it waits in their wallet until they accept it"
