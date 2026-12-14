#!/bin/bash
# Run by tools/check-app after the chain is up and before the deploy.
#
# THE WALK'S CHAIN IS A DEVELOPMENT CHAIN WHOSE BRIDGE IS ON REGTEST, and
# the wallet reads Regtest from a server on this machine
# (http://127.0.0.1:3002, which tests/browser.mjs plays). The packaged
# content policy does not allow that address: no deployment should, except
# one whose bridge is on regtest. So for this chain only it is added to
# `connect-src` in the BUILT FOLDER's two copies of the policy
# (psibase.json and site/_csp, which a deploy requires to agree). The
# folder as built is kept beside the logs, and tests/walk.sh puts it back
# once the deploy is done.
set -euo pipefail
: "${APP_DIR:?}" "${LOGS:?}"
FOLDER=$APP_DIR/bitcoin.app
KEEP=$(dirname "$LOGS")/policy-as-built
mkdir -p "$KEEP"
cp "$FOLDER/psibase.json" "$KEEP/psibase.json"
cp "$FOLDER/site/_csp" "$KEEP/_csp"
if grep -q "127.0.0.1" "$KEEP/_csp"; then echo "chain-setup: the packaged content policy names a loopback address" >&2; exit 1; fi
for file in "$FOLDER/psibase.json" "$FOLDER/site/_csp"; do
    sed -i.bak "s|connect-src 'self' https://mempool.space https://blockstream.info;|connect-src 'self' https://mempool.space https://blockstream.info http://127.0.0.1:3002;|" "$file" && rm -f "$file.bak"
    grep -q "http://127.0.0.1:3002;" "$file" || { echo "chain-setup: $file has no connect-src to add the Regtest server to" >&2; exit 1; }
done
echo "chain-setup: the Regtest server (http://127.0.0.1:3002) is in the content policy of THIS chain's deploy only"
