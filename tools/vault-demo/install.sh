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
#   - builds host:vault and host:accounts and uploads them to `host` as
#     /vault.wasm and /accounts.wasm;
#   - builds and uploads Supervisor's files (its side of the vault, and the
#     sign-in page, which uses the account's passkey through the vault);
#   - creates `vault`, uploads its site, sets its content policy and makes
#     it public (its frame and its passkey page are fetched with no
#     session);
#   - creates `vaultdemo` and `vaultdemo2` with the demo page;
#   - creates `btcwallet` with the wallet, if its front end is there.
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
        --target-dir "$TARGET" -p host-vault -p host-accounts 2>&1 | grep -E "^error|Finished" || true)
    for ui in Supervisor Vault BtcWallet; do
        [ -f "$SRC/packages/user/$ui/ui/index.html" ] || continue
        (cd "$SRC/packages/user/$ui/ui" && yarn build 2>&1 | grep -E "error|built in" | sed "s|^|$ui: |")
    done
fi

P upload -S host -t application/wasm "$TARGET/wasm32-wasip1/release/host_vault.wasm" /vault.wasm > /dev/null
echo "host: /vault.wasm uploaded"
# host:accounts adopts an account whose key the vault holds (no private key
# is passed to it): the sign-in page needs this build of it.
P upload -S host -t application/wasm "$TARGET/wasm32-wasip1/release/host_accounts.wasm" /accounts.wasm > /dev/null
echo "host: /accounts.wasm uploaded"
P upload -r -S supervisor "$SRC/packages/user/Supervisor/ui/dist" / 2>&1 | grep -c "<===" | sed 's|^|supervisor: files uploaded: |'

site vault "$SRC/packages/user/Vault/ui/dist"
# A file's own policy is dropped when the file is uploaded again, so the
# policies are set after the files.
P push "$SRC/packages/user/Vault/postinstall.json" > /dev/null

for demo in vaultdemo vaultdemo2; do
    site "$demo" "$SRC/packages/user/Vault/demo"
    sed "s/\"vaultdemo\"/\"$demo\"/" "$SRC/packages/user/Vault/demo-postinstall.json" | P push - > /dev/null
done

if [ -d "$SRC/packages/user/BtcWallet/ui/dist" ]; then
    site btcwallet "$SRC/packages/user/BtcWallet/ui/dist"
    P push "$SRC/packages/user/BtcWallet/postinstall.json" > /dev/null
fi

# The node's port, from what it is listening on.
PORT=$(lsof -nP -a -p "$(cat "$CHAIN/psinode.pid" 2>/dev/null)" -iTCP -sTCP:LISTEN 2>/dev/null | awk 'NR>1 {sub(/.*:/, "", $9); print $9; exit}' || true)
echo "demo:   https://vaultdemo.$HOST:${PORT:-<port>}/"
[ -d "$SRC/packages/user/BtcWallet/ui/dist" ] && echo "wallet: https://btcwallet.$HOST:${PORT:-<port>}/"
exit 0
