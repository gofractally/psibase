#!/bin/bash
# Gives an account fuel on a chain booted by demo-chain.sh, from the
# treasury the boot gave the first producer (as packages/user/Ipfs/live/fuel.sh).
# Billing is on there: sign-up gives a new account one standard buffer of
# fuel, which pays for small files; a transaction that carries two parts of
# a large file (2 MiB) costs more than that buffer holds.
#
#   fuel.sh <build-dir> <chain-dir> <account> [amount in ten-thousandths of psi, default 1000000000 = 100,000.0000]
#
# Environment: PSIBASE_HOST (the network's name).
set -euo pipefail
BUILD=${1:?usage: fuel.sh <build-dir> <chain-dir> <account> [amount]}
DIR=${2:?usage: fuel.sh <build-dir> <chain-dir> <account> [amount]}
TO=${3:?usage: fuel.sh <build-dir> <chain-dir> <account> [amount]}
TOKEN=$(cat "$DIR/psi-token")
"$BUILD/rust/release/psibase" push -a "http://${PSIBASE_HOST:?PSIBASE_HOST}/" --proxy "unix:$DIR/socket" - > /dev/null <<JSON
[{"sender":"prod","service":"tokens","method":"transfer","data":{"token_id":$TOKEN,
  "from":{"trustee":"prod","beneficiary":"prod","kind":0,"tag":"0"},
  "to":{"trustee":"vserver","beneficiary":"$TO","kind":31,"tag":"0"},
  "amount":{"value":${4:-1000000000}},"memo":"fuel from the treasury","data":"","flags":0,"terms":0}}]
JSON
echo "$TO has more fuel"
