#!/bin/bash
# What the KeyNotes walks (packages/user/KeyNotes/e2e: key-roots.mjs,
# key-roots-terminal.mjs, app-keys*.mjs) need of a chain that
# tools/page-load/boot-chain.sh made, and that the boot does not do:
#
#   1. fuel for the accounts `notes-x`, `notes-y` and `appstore` (each pays
#      for what it sends below);
#   2. the two apps LISTED in the store (the dock opens only what the store
#      lists: without it the walks stop at "notes-x is not one of the apps
#      here"): each app's listing folder (KeyNotes/e2e/listings/<app>)
#      uploaded to its own /listing and listed;
#   3. the two apps PRE-ADDED (without it the dock sends a new account to the
#      store's page for the app, and the walks stop at "opens notes-x in the
#      dock").
#
#   keynotes-setup.sh <build-dir> <chain-dir>
#
# <build-dir>  where rust/release/psibase is (the one the chain was booted
#              from).
# <chain-dir>  the chain's directory: its node's own socket is
#              <chain-dir>/socket, and everything here goes over it (the
#              socket is a test node's administrator; nothing is signed, as
#              in the boot).
#
# Environment:
#   PSIBASE_HOST   the chain's host name [psibase.localhost]
#   PRE_ADDED      THE WHOLE pre-added list to set, account names separated
#                  by spaces [notes-x notes-y]. `appstore.setPreAdded`
#                  REPLACES the list, and on a chain that asks who reads the
#                  list cannot be read here to be added to: a chain booted by
#                  boot-chain.sh has none, so the default is the two apps.
#                  A chain that has a list: give all of it, with the two.
#
# The KeyNotes package itself (and KeyRoots, in DevDefault) must be installed
# already: this script installs nothing. It can be run again. It removes
# nothing. Exit status 1 with the tool's own last words if a step fails.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd -P)
TREE=$(cd "$HERE/../.." && pwd -P)
usage="usage: keynotes-setup.sh <build-dir> <chain-dir>"
[ $# -eq 2 ] || { echo "$usage" >&2; exit 2; }
PSIBASE="$(cd "$1" && pwd -P)/rust/release/psibase"
[ -x "$PSIBASE" ] || { echo "no rust/release/psibase in $1" >&2; exit 2; }
SOCKET="$(cd "$2" && pwd -P)/socket"
[ -S "$SOCKET" ] || { echo "no node socket at $SOCKET: is the chain running?" >&2; exit 2; }
HOST=${PSIBASE_HOST:-psibase.localhost}
API=(-a "http://$HOST/" --proxy "unix:$SOCKET")
LISTINGS="$TREE/packages/user/KeyNotes/e2e/listings"
APPS="notes-x notes-y"
for app in $APPS; do
    [ -d "$LISTINGS/$app" ] || { echo "no listing folder $LISTINGS/$app" >&2; exit 2; }
done

push() {  # push <what it is, for the message>: one transaction, read from standard input
    local out
    if ! out=$("$PSIBASE" push "${API[@]}" - 2>&1); then
        echo "$1: not done: $(echo "$out" | tail -4 | tr '\n' ' ')" >&2
        exit 1
    fi
}

# 1. Fuel: 100 psi each, from the producer's balance, as the boot funds the sign-up's account.
for account in $APPS appstore; do
    echo "[{\"sender\":\"prod\",\"service\":\"tokens\",\"method\":\"transfer\",\"data\":{\"token_id\":1,\"from\":{\"trustee\":\"prod\",\"beneficiary\":\"prod\",\"kind\":0,\"tag\":\"0\"},\"to\":{\"trustee\":\"vserver\",\"beneficiary\":\"$account\",\"kind\":31,\"tag\":\"0\"},\"amount\":{\"value\":1000000},\"memo\":\"\",\"data\":\"\",\"flags\":0,\"terms\":0}}]" |
        push "fuel for $account"
    echo "$account: given fuel"
done

# 2. Listed.
for app in $APPS; do
    if ! out=$("$PSIBASE" files upload "$LISTINGS/$app" -S "$app" --to /listing "${API[@]}" 2>&1) ||
       ! out=$("$PSIBASE" files list "$LISTINGS/$app" -S "$app" --to /listing "${API[@]}" 2>&1); then
        echo "$app: not listed: $(echo "$out" | tail -4 | tr '\n' ' ')" >&2
        exit 1
    fi
    echo "$app: listed"
done

# 3. Pre-added: the whole list, as given.
LIST=${PRE_ADDED:-$APPS}
JSON=$(python3 -c 'import json, sys; print(json.dumps(sys.argv[1].split()))' "$LIST")
echo "[{\"sender\":\"appstore\",\"service\":\"appstore\",\"method\":\"setPreAdded\",\"data\":{\"apps\":$JSON}}]" |
    push "the pre-added list"
echo "pre-added: $LIST"
