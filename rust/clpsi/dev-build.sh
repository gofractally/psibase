#!/bin/bash
# Builds clpsi and the modules it is tried with, and puts the modules where
# `--dev` finds them:
#
#   <out>/tokens/client-plugin.wasm   packages/user/Tokens/client-plugin  (wasm32-wasip1)
#   <out>/tokens/cli.view.wasm        packages/user/Tokens/cli-view       (wasm32-unknown-unknown)
#   <out>/echo/client-plugin.wasm      rust/clpsi/tests/echo-plugin         (wasm32-unknown-unknown)
#   <out>/shop/client-plugin.wasm      the echo plugin once more, as another app: a shop
#   <out>/shop/cli.view.wasm           rust/clpsi/tests/echo-view           (wasm32-unknown-unknown)
#   <out>/symbol|nft|sites|profiles|contacts/client-plugin.wasm   packages/user/<App>/client-plugin   (wasm32-wasip1)
#   <out>/symbol|profiles|contacts/cli.view.wasm   packages/user/<App>/cli-view      (wasm32-unknown-unknown)
#   <out>/www/client-plugin.wasm, cli.view.wasm   packages/user/Www/client-plugin, cli-view   (wasm32-unknown-unknown)
#   <out>/ipfs/client-plugin.wasm, cli.view.wasm   packages/user/Ipfs/client-plugin (wasm32-wasip1), cli-view (wasm32-unknown-unknown)
#   <out>/supervisor.wasm              rust/psibase_broker                  (wasm32-unknown-unknown)
#   <out>/vault.wasm                   rust/psibase_vault                   (wasm32-unknown-unknown; also beside clpsi)
#
#   dev-build.sh [out]        (default /tmp/clpsi-dev)
#
#   TARGET   where cargo builds (default ~/psibase-clpsi-target); clpsi is
#            then $TARGET/rust/release/clpsi
#
# The tree needs external/psio (the CMake build fetches it; or clone
# gofractally/psio there at the commit cmake/PsibaseDependencies.cmake pins).
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
TARGET=${TARGET:-$HOME/psibase-clpsi-target}
OUT=${1:-/tmp/clpsi-dev}
[ -d "$ROOT/external/psio/rust/psio" ] || { echo "no external/psio: see the comment in $0" >&2; exit 1; }

(cd "$ROOT/rust" && CARGO_TARGET_DIR="$TARGET/rust" cargo build --release -p clpsi)
# The broker as `supervisor.wasm`, for a host that is not Rust.
(cd "$ROOT/rust" && CARGO_TARGET_DIR="$TARGET/rust" \
    cargo build --release -p psibase_broker -p psibase_vault --target wasm32-unknown-unknown)
# The vault's module goes beside clpsi: that is where its process finds it.
cp "$TARGET/rust/wasm32-unknown-unknown/release/psibase_vault.wasm" "$TARGET/rust/release/vault.wasm"
(cd "$ROOT/packages/user" && CARGO_TARGET_DIR="$TARGET/user" \
    cargo build --release -p tokens-client-plugin -p symbol-client-plugin -p nft-client-plugin \
        -p sites-client-plugin -p profiles-client-plugin -p contacts-client-plugin -p ipfs-client-plugin --target wasm32-wasip1)
# The landing page: no chain crate in it, so no WASI.
(cd "$ROOT/packages/user" && CARGO_TARGET_DIR="$TARGET/user" \
    cargo build --release -p www-client-plugin --target wasm32-unknown-unknown)
(cd "$ROOT/packages/user" && CARGO_TARGET_DIR="$TARGET/user" \
    cargo build --release -p tokens-cli-view -p symbol-cli-view -p profiles-cli-view -p www-cli-view -p contacts-cli-view -p ipfs-cli-view --target wasm32-unknown-unknown)
(cd "$HERE/tests/echo-plugin" && CARGO_TARGET_DIR="$TARGET/echo" \
    cargo build --release --target wasm32-unknown-unknown)
# The resource service's client plugin (a workspace of its own): fuel.
(cd "$ROOT/packages/system/VirtualServer/client-plugin" && CARGO_TARGET_DIR="$TARGET/vserver" \
    cargo build --release --target wasm32-unknown-unknown)
(cd "$HERE/tests/echo-view" && CARGO_TARGET_DIR="$TARGET/echo" \
    cargo build --release --target wasm32-unknown-unknown)

# The echo view once more, saying it was built for a contract no client
# knows yet: for the test that clpsi refuses it in words.
(cd "$HERE/tests/echo-view" && PSIBASE_CLIENT_CONTRACT=99 CARGO_TARGET_DIR="$TARGET/echo-future" \
    cargo build --release --target wasm32-unknown-unknown)
mkdir -p "$OUT/future"
cp "$TARGET/echo/wasm32-unknown-unknown/release/echo_plugin.wasm" "$OUT/future/client-plugin.wasm"
cp "$TARGET/echo-future/wasm32-unknown-unknown/release/echo_view.wasm" "$OUT/future/cli.view.wasm"
mkdir -p "$OUT/tokens" "$OUT/echo" "$OUT/shop" "$OUT/www" "$OUT/symbol" "$OUT/nft" "$OUT/sites" "$OUT/profiles" "$OUT/contacts"
for app in symbol nft sites profiles contacts; do
    cp "$TARGET/user/wasm32-wasip1/release/${app}_client_plugin.wasm" "$OUT/$app/client-plugin.wasm"
done
cp "$TARGET/user/wasm32-wasip1/release/tokens_client_plugin.wasm" "$OUT/tokens/client-plugin.wasm"
cp "$TARGET/user/wasm32-unknown-unknown/release/tokens_cli_view.wasm" "$OUT/tokens/cli.view.wasm"
mkdir -p "$OUT/ipfs"
cp "$TARGET/user/wasm32-wasip1/release/ipfs_client_plugin.wasm" "$OUT/ipfs/client-plugin.wasm"
cp "$TARGET/user/wasm32-unknown-unknown/release/ipfs_cli_view.wasm" "$OUT/ipfs/cli.view.wasm"
cp "$TARGET/user/wasm32-unknown-unknown/release/symbol_cli_view.wasm" "$OUT/symbol/cli.view.wasm"
cp "$TARGET/user/wasm32-unknown-unknown/release/profiles_cli_view.wasm" "$OUT/profiles/cli.view.wasm"
cp "$TARGET/user/wasm32-unknown-unknown/release/contacts_cli_view.wasm" "$OUT/contacts/cli.view.wasm"
cp "$TARGET/user/wasm32-unknown-unknown/release/www_client_plugin.wasm" "$OUT/www/client-plugin.wasm"
cp "$TARGET/user/wasm32-unknown-unknown/release/www_cli_view.wasm" "$OUT/www/cli.view.wasm"
cp "$TARGET/echo/wasm32-unknown-unknown/release/echo_plugin.wasm" "$OUT/echo/client-plugin.wasm"
(cd "$ROOT/packages/system/VirtualServer/cli-view" && CARGO_TARGET_DIR="$TARGET/vserver" \
    cargo build --release --target wasm32-unknown-unknown)
mkdir -p "$OUT/vserver"
# The exchange's client plugin and terminal view (each a workspace of its own).
(cd "$ROOT/packages/user/Exchange/client-plugin" && CARGO_TARGET_DIR="$TARGET/exchange" \
    cargo build --release --target wasm32-unknown-unknown)
(cd "$ROOT/packages/user/Exchange/cli-view" && CARGO_TARGET_DIR="$TARGET/exchange" \
    cargo build --release --target wasm32-unknown-unknown)
mkdir -p "$OUT/exchange"
cp "$TARGET/exchange/wasm32-unknown-unknown/release/exchange_client_plugin.wasm" "$OUT/exchange/client-plugin.wasm"
cp "$TARGET/exchange/wasm32-unknown-unknown/release/exchange_cli_view.wasm" "$OUT/exchange/cli.view.wasm"
cp "$TARGET/vserver/wasm32-unknown-unknown/release/vserver_cli_view.wasm" "$OUT/vserver/cli.view.wasm"
cp "$TARGET/vserver/wasm32-unknown-unknown/release/vserver_client_plugin.wasm" "$OUT/vserver/client-plugin.wasm"
cp "$TARGET/echo/wasm32-unknown-unknown/release/echo_plugin.wasm" "$OUT/shop/client-plugin.wasm"
cp "$TARGET/echo/wasm32-unknown-unknown/release/echo_view.wasm" "$OUT/shop/cli.view.wasm"
cp "$TARGET/rust/wasm32-unknown-unknown/release/psibase_broker.wasm" "$OUT/supervisor.wasm"
cp "$TARGET/rust/wasm32-unknown-unknown/release/psibase_vault.wasm" "$OUT/vault.wasm"
ls -l "$OUT"/*/*.wasm "$OUT"/*.wasm
echo "clpsi: $TARGET/rust/release/clpsi"
