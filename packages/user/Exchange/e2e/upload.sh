#!/bin/bash
# NOT NEEDED on a chain whose packages are head's and whose Exchange package
# was built by CMake (or by CMake's commands): those carry all of this.
# For a chain booted from OLDER packages it puts, on the RUNNING chain, what
# the page test needs: the Supervisor's built pages (with the host-only frame
# and supervisor.wasm), common-lib, the exchange's client plugin (and its
# terminal view) and the wallet's client plugin; and the exchange's page as
# built in this tree (ui/dist), over the one the installed package has.
# An app's account needs fuel to store files.
#   upload.sh <psibase tool> <chain dir> <port> <supervisor dist dir> <common-lib.js> <dir with the exchange's client/client-plugin.wasm and cli/cli.wasm> <tokens client/client-plugin.wasm> <supervisor postinstall.json>
# Every argument is required: this writes to the chain it is pointed at.
set -euo pipefail
[ $# -eq 8 ] || { echo "usage: upload.sh <psibase> <chain dir> <port> <supervisor dist> <common-lib.js> <exchange modules dir> <tokens client/client-plugin.wasm> <supervisor postinstall.json>" >&2; exit 2; }
PSIBASE=$1; CHAIN=$2; PORT=$3; DIST=$4; LIB=$5; MODULES=$6; WALLET=$7; POST=$8
HERE=$(cd "$(dirname "$0")" && pwd)
[ -f "$HERE/../ui/dist/index.html" ] || { echo "build the page first: cd ../ui && node build.mjs" >&2; exit 2; }
P() { "$PSIBASE" "$@" -a http://psibase.localhost/ --proxy "unix:$CHAIN/socket"; }
for app in supervisor common-api exchange tokens; do
    echo "[{\"sender\":\"prod\",\"service\":\"tokens\",\"method\":\"transfer\",\"data\":{\"token_id\":1,\"from\":{\"trustee\":\"prod\",\"beneficiary\":\"prod\",\"kind\":0,\"tag\":\"0\"},\"to\":{\"trustee\":\"vserver\",\"beneficiary\":\"$app\",\"kind\":31,\"tag\":\"0\"},\"amount\":{\"value\":300000000},\"memo\":\"fuel\",\"data\":\"\",\"flags\":0,\"terms\":0}}]" | P push - > /dev/null
done
P upload -r -S supervisor "$DIST" / > /dev/null
P upload -S common-api -t text/javascript "$LIB" /common/common-lib.js > /dev/null
P upload -S exchange -t application/wasm "$MODULES/client/client-plugin.wasm" /client/client-plugin.wasm > /dev/null
P upload -S exchange -t application/wasm "$MODULES/cli/cli.wasm" /cli/cli.wasm > /dev/null
P upload -S tokens -t application/wasm "$WALLET" /client/client-plugin.wasm > /dev/null
P upload -r -S exchange "$HERE/../ui/dist" / > /dev/null
# The content policy of the host-only frame, from the tree.
python3 -c "
import json,sys
print(json.dumps([x for x in json.load(open('$POST')) if x['data'].get('path')=='/host.html']))" | P push - > /dev/null
# A signed-out visitor is sent to the sign-in page, as on a deployment.
curl -sS --resolve "x-http.psibase.localhost:$PORT:127.0.0.1" -X PUT "https://x-http.psibase.localhost:$PORT/identity_gate" -H "Content-Type: application/json" -d '{"required":true}' -o /dev/null
echo uploaded
