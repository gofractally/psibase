#!/bin/bash
# Gives an account fuel (what its transactions cost) from the chain's treasury: refuel.sh <account> [PSI, default 100000]
# The maker uses roughly 1 PSI a transaction (some tens of thousands of PSI a day); it was given 2,000,000 at the start.
#   scripts/fuel.sh maker      says what is left (in ten-thousandths of a PSI)
. "$(dirname "$0")/env.sh"
WHO=${1:?usage: refuel.sh <account> [PSI]}; N=$(( ${2:-100000} * 10000 ))
echo "[{\"sender\":\"prod\",\"service\":\"tokens2\",\"method\":\"transfer\",\"data\":{\"token_id\":1,\"from\":{\"trustee\":\"prod\",\"beneficiary\":\"prod\",\"kind\":0,\"tag\":\"\"},\"to\":{\"trustee\":\"vserver\",\"beneficiary\":\"$WHO\",\"kind\":2,\"tag\":\"\"},\"amount\":{\"value\":$N},\"memo\":\"fuel from the treasury\",\"data\":\"\",\"requireAck\":false}}]" \
  | P push --console=false - > /dev/null && echo "$WHO has ${2:-100000} PSI more fuel"
