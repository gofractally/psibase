#!/bin/bash
# Puts the vault, its demo page and the Bitcoin wallet on a running
# development chain (gofractally/psibase#2334, #2335), from this source
# tree. For trying them by hand until the packages are part of the build.
#
#   install.sh [chain-dir]            (default /tmp/vault-chain)
#
#   BUILD   a build directory with rust/release/psibase (default ~/psibase-vault-build/node)
#   TARGET  where the plugin is compiled (default ~/psibase-vault-build/plugins)
#   SKIP_BUILD=1  upload what is already built
#
# What it does, each through the account's own actions:
#   - builds host:vault and the sign-in plugins and uploads them where
#     their packages put them: host:vault, host:accounts, host:auth,
#     host:login and login-prompt to `host`; Transact's plugin and
#     query-auth to `transact`; the Accounts plugin to `accounts`;
#   - builds and uploads Supervisor's files (its side of the vault, and the
#     sign-in page, which uses the account's passkey through the vault);
#   - creates `vault`, uploads its site, sets its content policy and makes
#     it public (its frame and its passkey page are fetched with no
#     session);
#   - creates `vaultdemo` and `vaultdemo2` with the demo page.
# It changes nothing else, and it is safe to run again.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
SRC=$(cd "$HERE/../.." && pwd)
CHAIN=${1:-/tmp/vault-chain}
BUILD=${BUILD:-$HOME/psibase-vault-build/node}
HOST=${PSIBASE_HOST:-psibase.localhost}
TARGET=${TARGET:-$HOME/psibase-vault-build/plugins}
export PATH=/opt/homebrew/opt/node@22/bin:$PATH
P() { "$BUILD/rust/release/psibase" "$@" -a "http://$HOST/" --proxy "unix:$CHAIN/socket"; }
site() { # <account> <directory>: the account exists and holds the directory's files
    P create -i "$1" > /dev/null 2>&1 || true
    P upload -r -S "$1" "$2" / 2>&1 | grep -c "<===" | sed "s|^|$1: files uploaded: |"
}

if [ -z "${SKIP_BUILD:-}" ]; then
    (cd "$SRC/packages" && cargo component build -r --target wasm32-wasip1 --manifest-path Cargo.toml \
        --target-dir "$TARGET" -p host-vault -p host-accounts -p host-auth -p host-login \
        -p login-prompt -p transact -p transact-query-auth -p accounts 2>&1 | grep -E "^error|Finished" || true)
    for ui in packages/user/Supervisor/ui packages/user/Vault/ui; do
        [ -f "$SRC/$ui/index.html" ] || continue
        (cd "$SRC/$ui" && yarn build 2>&1 | grep -E "error|built in" | sed "s|^|$ui: |")
    done
fi

plugin() { # <account> <crate file> <path>
    P upload -S "$1" -t application/wasm "$TARGET/wasm32-wasip1/release/$2.wasm" "$3" > /dev/null
    echo "$1: $3 uploaded"
}
plugin host host_vault /vault.wasm
# host:login adopts an account whose key the vault holds (no private key is
# passed to it), keeping its records in host:accounts and its session in
# host:auth; query-auth mints its query token. They call each other's
# current interfaces, so they go up together.
plugin host host_accounts /accounts.wasm
plugin host host_auth /auth.wasm
plugin host host_login /login.wasm
plugin host login_prompt /login-prompt.wasm
plugin transact transact /plugin.wasm
plugin transact transact_query_auth /query-auth.wasm
plugin accounts accounts /plugin.wasm
P upload -r -S supervisor "$SRC/packages/user/Supervisor/ui/dist" / 2>&1 | grep -c "<===" | sed 's|^|supervisor: files uploaded: |'

site vault "$SRC/packages/user/Vault/ui/dist"
# A file's own policy is dropped when the file is uploaded again, so the
# policies are set after the files.
P push "$SRC/packages/user/Vault/postinstall.json" > /dev/null

for demo in vaultdemo vaultdemo2; do
    site "$demo" "$SRC/packages/user/Vault/demo"
    sed "s/\"vaultdemo\"/\"$demo\"/" "$SRC/packages/user/Vault/demo-postinstall.json" | P push - > /dev/null
done

# The node's port, from what it is listening on.
PORT=$(lsof -nP -a -p "$(cat "$CHAIN/psinode.pid" 2>/dev/null)" -iTCP -sTCP:LISTEN 2>/dev/null | awk 'NR>1 {sub(/.*:/, "", $9); print $9; exit}' || true)
echo "demo:   https://vaultdemo.$HOST:${PORT:-<port>}/"
exit 0
