#!/bin/bash
# Makes the node of a running psibrowser a dummy account creator, for a
# development chain: sign-up is open there with x-signup's development
# provider (no identity check), and the accounts are created and paid for by
# a sponsor account whose key that node holds.
#
#   dummy-signup.sh <browser-data-dir> <producer-url> <build-dir> [sponsor]
#
#   <browser-data-dir>  the psibrowser's --data directory (its node's admin
#                       socket is <dir>/socket: what only the node's operator
#                       may ask goes there, with no sign-in)
#   <producer-url>      a node of the chain that takes transactions, e.g.
#                       http://psibase.localhost:8085
#   <build-dir>         a build or installation with rust/release/psibase or
#                       bin/psibase and share/psibase/packages
#   [sponsor]           the sponsor's account name (default: signupdev). Each
#                       browser database has a key of its own, so a second
#                       browser on the same chain needs another name.
#
# Only for a chain whose producer account ("prod") signs without a key, as a
# chain booted with `psibase boot -p prod` does. It waits until the browser's
# node has caught up with the chain (up to ten minutes).
set -euo pipefail
USAGE="usage: dummy-signup.sh <browser-data-dir> <producer-url> <build-dir> [sponsor]"
DATA=${1:?$USAGE}
PRODUCER=${2:?$USAGE}
BUILD=${3:?$USAGE}
SPONSOR=${4:-signupdev}
SOCKET=$DATA/socket
CLI=$BUILD/rust/release/psibase
[ -x "$CLI" ] || CLI=$BUILD/bin/psibase
[ -x "$CLI" ] || { echo "no psibase CLI in $BUILD" >&2; exit 1; }
[ -S "$SOCKET" ] || { echo "$SOCKET is not a socket: is the psibrowser running on $DATA?" >&2; exit 1; }
HOST=psibase.localhost
WORK=$(mktemp -d /tmp/psibrowser-signup.XXXXXX)
A() { curl -sS --unix-socket "$SOCKET" "$@"; }

# The sign-up service is a node-local package that is not in the default set.
if [ "$(A -o /dev/null -w '%{http_code}' "http://x-signup.$HOST/status")" != 200 ]; then
    "$CLI" install -a "http://$HOST/" --proxy "unix:$SOCKET" --package-source "$BUILD/share/psibase/packages" --local -y XSignup \
        > "$WORK/install.log" 2>&1 || { echo "installing XSignup on the browser's node failed: see $WORK/install.log" >&2; exit 1; }
fi
A -f -X PUT "http://x-signup.$HOST/config" -H "Content-Type: application/json" \
    -d "{\"open\":true,\"sponsor\":\"$SPONSOR\",\"dev_provider\":true,\"providers\":[]}" -o /dev/null
A -f "http://x-signup.$HOST/sponsor" | python3 -c "import json,sys;open('$WORK/sponsor.pem','w').write(json.load(sys.stdin)['key'])"
if ! "$CLI" create -a "$PRODUCER" -k "$WORK/sponsor.pem" "$SPONSOR" > "$WORK/create.log" 2>&1; then
    echo "creating the account $SPONSOR failed (does it exist already, with another browser's key? name another): see $WORK/create.log" >&2
    exit 1
fi
echo "[{\"sender\":\"prod\",\"service\":\"genesis\",\"method\":\"set_sponsor\",\"data\":{\"account\":\"$SPONSOR\",\"enabled\":true}}]" \
    | "$CLI" push -a "$PRODUCER" - > "$WORK/sponsor.log" 2>&1 || { echo "naming $SPONSOR as a sponsor failed: see $WORK/sponsor.log" >&2; exit 1; }
# The browser's node sees the account once it has the block: on a node that
# is still syncing that is when it has caught up.
for _ in $(seq 1 600); do
    STATUS=$(A "http://x-signup.$HOST/status" || true)
    case "$STATUS" in *'"open":true'*) echo "sign-up is open on the browser's node: $STATUS"; exit 0;; esac
    sleep 1
done
echo "sign-up did not open: $STATUS (logs in $WORK)" >&2
exit 1
