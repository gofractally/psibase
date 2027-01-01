#!/bin/bash
# Makes the node of a running psibrowser a dummy inviter, for a development
# chain: sign-up is open there with x-signup's development provider (no
# identity check), and each visitor is given an invite made and paid for by
# an inviting account whose key that node holds (gofractally/psibase#2532;
# tools/signup/open-signup.sh).
#
#   dummy-signup.sh <browser-data-dir> <producer-url> <build-dir> [inviter]
#
#   <browser-data-dir>  the psibrowser's --data directory (its node's admin
#                       socket is <dir>/socket: what only the node's operator
#                       may ask goes there, with no sign-in)
#   <producer-url>      a node of the chain that takes transactions, e.g.
#                       http://psibase.localhost:8085
#   <build-dir>         a build or installation with rust/release/psibase or
#                       bin/psibase and share/psibase/packages
#   [inviter]           the inviting account's name (default: signupdev). Each
#                       browser database has a key of its own, so a second
#                       browser on the same chain needs another name.
#
# Only for a chain whose producer account ("prod") signs without a key, as a
# chain booted with `psibase boot -p prod` does. It waits until the browser's
# node has caught up with the chain (up to ten minutes).
set -euo pipefail
USAGE="usage: dummy-signup.sh <browser-data-dir> <producer-url> <build-dir> [inviter]"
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
# The inviting account: made with the key the browser's node holds, and
# funded from the treasury by the producer where the chain bills. (The
# browser's node sees the account
# once it has the block: on a node that is still syncing that is when it has
# caught up; open-signup.sh waits a minute for it.)
# (The development provider is asked for in so many words. No billing
# service is named: the script asks the chain who bills, and where nobody
# does it pays nothing. `prod` holds the treasury.)
bash "$(dirname "$0")/../../../../tools/signup/open-signup.sh" --from prod --inviter "$SPONSOR" --dev-provider \
    "$SOCKET" "$HOST" "$CLI" -a "$PRODUCER" \
    > "$WORK/open.log" 2>&1 || { echo "opening sign-up on the browser's node failed: see $WORK/open.log" >&2; exit 1; }
tail -1 "$WORK/open.log"
