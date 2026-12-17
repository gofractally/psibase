#!/bin/bash
# Gives an account fuel on a chain of two-chains.sh, from the treasury the
# boot gave the producer (as tools/tokens-demo/fuel.sh). Billing is on
# there: an account pays for the transactions whose first action it sends.
#
#   fuel.sh <build-dir> <chain-dir> <host> <account> [amount in ten-thousandths of psi, default 1000000000]
set -euo pipefail
BUILD=${1:?usage: fuel.sh <build-dir> <chain-dir> <host> <account> [amount]}
DIR=${2:?usage: fuel.sh <build-dir> <chain-dir> <host> <account> [amount]}
HOST=${3:?usage: fuel.sh <build-dir> <chain-dir> <host> <account> [amount]}
TO=${4:?usage: fuel.sh <build-dir> <chain-dir> <host> <account> [amount]}
TOKEN=$(cat "$DIR/psi-token")
(cd "$BUILD" && ./rust/release/psibase push -a "http://$HOST/" --proxy "unix:$DIR/socket" - > /dev/null) <<JSON
[{"sender":"prod","service":"tokens","method":"transfer","data":{"token_id":$TOKEN,
  "from":{"trustee":"prod","beneficiary":"prod","kind":0,"tag":"0"},
  "to":{"trustee":"vserver","beneficiary":"$TO","kind":31,"tag":"0"},
  "amount":{"value":${5:-1000000000}},"memo":"fuel from the treasury","data":"","flags":0,"terms":0}}]
JSON
echo "$TO has fuel on $HOST"
