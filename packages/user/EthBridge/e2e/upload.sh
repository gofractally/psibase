#!/bin/bash
# Puts on a RUNNING test chain what the page test needs and the packages do
# not carry yet: the Supervisor's built pages (with the host-only frame and
# supervisor.wasm), common-lib, the bridge's page and its client plugin, and
# the wallet's client plugin. An app's account needs fuel to store files.
#   upload.sh <psibase tool> <chain dir> <port> <supervisor dist dir> <common-lib.js> <ethbridge client-plugin.wasm | -> <tokens2 client-plugin.wasm> <supervisor postinstall.json>
set -euo pipefail
PSIBASE=$1; CHAIN=$2; PORT=$3; DIST=$4; LIB=$5; PLUGIN=$6; WALLET=$7; POST=$8
HERE=$(cd "$(dirname "$0")" && pwd)
P() { "$PSIBASE" "$@" -a http://psibase.localhost/ --proxy "unix:$CHAIN/socket"; }
for app in supervisor common-api ethbridge tokens2; do
    echo "[{\"sender\":\"prod\",\"service\":\"tokens2\",\"method\":\"transfer\",\"data\":{\"token_id\":1,\"from\":{\"trustee\":\"prod\",\"beneficiary\":\"prod\",\"kind\":0,\"tag\":\"\"},\"to\":{\"trustee\":\"vserver\",\"beneficiary\":\"$app\",\"kind\":2,\"tag\":\"\"},\"amount\":{\"value\":300000000},\"memo\":\"fuel\",\"data\":\"\",\"requireAck\":false}}]" | P push - > /dev/null
done
P upload -r -S supervisor "$DIST" / > /dev/null
P upload -S common-api -t text/javascript "$LIB" /common/common-lib.js > /dev/null
P upload -S tokens2 -t application/wasm "$WALLET" /client-plugin.wasm > /dev/null
# The bridge's own page and client plugin: from the tree, or with "-" for
# the plugin NOTHING of the bridge's is uploaded: the site then serves what
# the EthBridge PACKAGE installed (the page and both modules).
if [ "$PLUGIN" != "-" ]; then
    P upload -S ethbridge -t application/wasm "$PLUGIN" /client-plugin.wasm > /dev/null
    P upload -S ethbridge -t text/html "$HERE/../ui/index.html" /index.html > /dev/null
    P upload -S ethbridge -t text/javascript "$HERE/../ui/app.js" /app.js > /dev/null
    P upload -S ethbridge -t text/css "$HERE/../ui/style.css" /style.css > /dev/null
fi
# The content policy of the host-only frame, from the tree.
python3 -c "
import json,sys
print(json.dumps([x for x in json.load(open('$POST')) if x['data'].get('path')=='/host.html']))" | P push - > /dev/null
# A signed-out visitor is sent to the sign-in page, as on a deployment.
curl -sS --resolve "x-http.psibase.localhost:$PORT:127.0.0.1" -X PUT "https://x-http.psibase.localhost:$PORT/identity_gate" -H "Content-Type: application/json" -d '{"required":true}' -o /dev/null
echo uploaded
