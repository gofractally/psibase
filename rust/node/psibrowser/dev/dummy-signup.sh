#!/bin/bash
# Makes the node of a running psibrowser a dummy account creator, for a
# development chain: sign-up is open there with x-signup's development
# provider (no identity check), and the accounts are created and paid for by
# a sponsor account whose key that node holds.
#
#   dummy-signup.sh <browser-url> <producer-url> <build-dir> [sponsor]
#
#   <browser-url>   where the psibrowser serves, e.g. http://psibase.localhost:8096
#                   (it prints "serving ..." when headless; with a window:
#                   lsof -nP -a -p <pid> -iTCP -sTCP:LISTEN)
#   <producer-url>  a node of the chain that takes transactions, e.g.
#                   http://psibase.localhost:8095
#   <build-dir>     a build or installation with rust/release/psibase or
#                   bin/psibase (the CLI that creates the sponsor's account)
#   [sponsor]       the sponsor's account name (default: signupdev). Each
#                   browser database has a key of its own, so a second
#                   browser on the same chain needs another name.
#
# Only for a chain whose producer account ("prod") signs without a key, as a
# chain booted with `psibase boot -p prod` does: the script creates an
# account and names it to the genesis service as a sponsor. What it changes
# in the browser's node is kept in that node's database.
set -euo pipefail
BROWSER=${1:?usage: dummy-signup.sh <browser-url> <producer-url> <build-dir> [sponsor]}
PRODUCER=${2:?usage: dummy-signup.sh <browser-url> <producer-url> <build-dir> [sponsor]}
BUILD=${3:?usage: dummy-signup.sh <browser-url> <producer-url> <build-dir> [sponsor]}
SPONSOR=${4:-signupdev}
CLI=$BUILD/rust/release/psibase
[ -x "$CLI" ] || CLI=$BUILD/bin/psibase
[ -x "$CLI" ] || { echo "no psibase CLI in $BUILD" >&2; exit 1; }
# http://psibase.localhost:8096 -> http://x-signup.psibase.localhost:8096
SIGNUP=$(echo "${BROWSER%/}" | sed -E 's|^(https?://)|\1x-signup.|')
WORK=$(mktemp -d /tmp/psibrowser-signup.XXXXXX)

curl -sS -f -X PUT "$SIGNUP/config" -H "Content-Type: application/json" \
    -d "{\"open\":true,\"sponsor\":\"$SPONSOR\",\"dev_provider\":true,\"providers\":[]}" -o /dev/null
curl -sS -f "$SIGNUP/sponsor" | python3 -c "import json,sys;open('$WORK/sponsor.pem','w').write(json.load(sys.stdin)['key'])"
if ! "$CLI" create -a "$PRODUCER" -k "$WORK/sponsor.pem" "$SPONSOR" > "$WORK/create.log" 2>&1; then
    echo "creating the account $SPONSOR failed (does it exist already, with another browser's key? name another): see $WORK/create.log" >&2
    exit 1
fi
echo "[{\"sender\":\"prod\",\"service\":\"genesis\",\"method\":\"set_sponsor\",\"data\":{\"account\":\"$SPONSOR\",\"enabled\":true}}]" \
    | "$CLI" push -a "$PRODUCER" - > "$WORK/sponsor.log" 2>&1 || { echo "naming $SPONSOR as a sponsor failed: see $WORK/sponsor.log" >&2; exit 1; }
# The browser's node sees the account once it has the block.
for _ in $(seq 1 30); do
    STATUS=$(curl -sS "$SIGNUP/status")
    case "$STATUS" in *'"open":true'*) echo "sign-up is open at $BROWSER: $STATUS"; exit 0;; esac
    sleep 1
done
echo "sign-up did not open: $STATUS (logs in $WORK)" >&2
exit 1
