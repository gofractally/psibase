#!/bin/bash
# Builds psicl and the modules it is tried with, from the crates this tree
# has, and puts the modules where `--dev` finds them:
#
#   <out>/tokens/client/client-plugin.wasm   packages/user/Tokens/client-plugin  (wasm32-wasip1)
#   <out>/tokens/cli/cli.wasm        packages/user/Tokens/cli-view       (wasm32-unknown-unknown)
#   <out>/echo/client/client-plugin.wasm      rust/psicl/tests/echo-plugin         (wasm32-unknown-unknown)
#   <out>/shop/client/client-plugin.wasm      the echo plugin once more, as another app: a shop
#   <out>/shop/cli/cli.wasm           rust/psicl/tests/echo-view           (wasm32-unknown-unknown)
#   <out>/background/client/client-plugin.wasm   the echo plugin once more, as an app that sends in the background
#   <out>/background/cli/cli.wasm     rust/psicl/tests/background-view     (wasm32-unknown-unknown): the view that has
#                                     its plugin send of its own accord and ask the person, with no key pressed
#                                     (pty_test.py P11 runs the two as the app `nft`)
#   <out>/future/client/client-plugin.wasm, cli/cli.wasm   the echo plugin once more, and the echo view built as
#                                     for a contract no client knows yet (PSIBASE_CLIENT_CONTRACT=99)
#   <out>/nft|sites|profiles/client/client-plugin.wasm   packages/user/<App>/client-plugin   (wasm32-wasip1)
#   <out>/profiles/cli/cli.wasm       packages/user/Profiles/cli-view      (wasm32-unknown-unknown)
#   <out>/ipfs/client/client-plugin.wasm, cli/cli.wasm   packages/user/Ipfs/client-plugin (wasm32-wasip1), cli-view (wasm32-unknown-unknown)
#   <out>/vserver/client/client-plugin.wasm, cli/cli.wasm   packages/system/VirtualServer/client-plugin, cli-view   (wasm32-unknown-unknown)
#   <out>/supervisor.wasm              rust/psibase_broker                  (wasm32-unknown-unknown)
#   <out>/vault.wasm                   rust/psibase_vault                   (wasm32-unknown-unknown; also beside psicl)
#
# NO MODULE OF `www` IS AMONG THEM: this tree has no www crates (and no
# contacts crates), and only crates the tree has are built. `www` is the
# landing page's app that the scripts under tests/ give with `--dev www=`:
# wallet_test.py and pty_test.py refuse to start without its two modules,
# and landing_many_apps.py is given its view. What this lays out does not
# serve them; the head of each says what else it needs.
#
#   dev-build.sh [out]        (default $TMPDIR/psicl-dev; /tmp where TMPDIR is not set)
#
#   TARGET   where cargo builds (default <tree>/build/psicl-dev-target: a
#            folder of this script's own under `build`, the tree's build
#            folder, which git ignores, so a run with no TARGET builds
#            nowhere outside the tree); psicl is then
#            $TARGET/rust/release/psicl
#
# The tree needs external/psio (the CMake build fetches it; or clone
# gofractally/psio there at the commit cmake/PsibaseDependencies.cmake pins).
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
TARGET=${TARGET:-$ROOT/build/psicl-dev-target}
OUT=${1:-${TMPDIR:-/tmp}/psicl-dev}
[ -d "$ROOT/external/psio/rust/psio" ] || { echo "no external/psio: see the comment in $0" >&2; exit 1; }

(cd "$ROOT/rust" && CARGO_TARGET_DIR="$TARGET/rust" cargo build --release -p psicl)
# The broker as `supervisor.wasm`, for a host that is not Rust.
(cd "$ROOT/rust" && CARGO_TARGET_DIR="$TARGET/rust" \
    cargo build --release -p psibase_broker -p psibase_vault --target wasm32-unknown-unknown)
# The vault's module goes beside psicl: that is where its process finds it.
cp "$TARGET/rust/wasm32-unknown-unknown/release/psibase_vault.wasm" "$TARGET/rust/release/vault.wasm"
(cd "$ROOT/packages/user" && CARGO_TARGET_DIR="$TARGET/user" \
    cargo build --release -p tokens-client-plugin -p nft-client-plugin \
        -p sites-client-plugin -p profiles-client-plugin -p ipfs-client-plugin --target wasm32-wasip1)
(cd "$ROOT/packages/user" && CARGO_TARGET_DIR="$TARGET/user" \
    cargo build --release -p tokens-cli-view -p profiles-cli-view -p ipfs-cli-view --target wasm32-unknown-unknown)
(cd "$HERE/tests/echo-plugin" && CARGO_TARGET_DIR="$TARGET/echo" \
    cargo build --release --target wasm32-unknown-unknown)
# The resource service's client plugin (a workspace of its own): fuel.
(cd "$ROOT/packages/system/VirtualServer/client-plugin" && CARGO_TARGET_DIR="$TARGET/vserver" \
    cargo build --release --target wasm32-unknown-unknown)
(cd "$HERE/tests/echo-view" && CARGO_TARGET_DIR="$TARGET/echo" \
    cargo build --release --target wasm32-unknown-unknown)
# The view of the echo plugin as an app that sends in the background.
(cd "$HERE/tests/background-view" && CARGO_TARGET_DIR="$TARGET/echo" \
    cargo build --release --target wasm32-unknown-unknown)

# The echo view once more, saying it was built for a contract no client
# knows yet: for the test that psicl refuses it in words.
(cd "$HERE/tests/echo-view" && PSIBASE_CLIENT_CONTRACT=99 CARGO_TARGET_DIR="$TARGET/echo-future" \
    cargo build --release --target wasm32-unknown-unknown)
mkdir -p "$OUT/future"
# A module is put at its place in the app's site: client/client-plugin.wasm, cli/cli.wasm.
put() { mkdir -p "$(dirname "$2")"; cp "$1" "$2"; }
put "$TARGET/echo/wasm32-unknown-unknown/release/echo_plugin.wasm" "$OUT/future/client/client-plugin.wasm"
put "$TARGET/echo-future/wasm32-unknown-unknown/release/echo_view.wasm" "$OUT/future/cli/cli.wasm"
mkdir -p "$OUT/tokens" "$OUT/echo" "$OUT/shop" "$OUT/nft" "$OUT/sites" "$OUT/profiles"
for app in nft sites profiles; do
    put "$TARGET/user/wasm32-wasip1/release/${app}_client_plugin.wasm" "$OUT/$app/client/client-plugin.wasm"
done
put "$TARGET/user/wasm32-wasip1/release/tokens_client_plugin.wasm" "$OUT/tokens/client/client-plugin.wasm"
put "$TARGET/user/wasm32-unknown-unknown/release/tokens_cli_view.wasm" "$OUT/tokens/cli/cli.wasm"
mkdir -p "$OUT/ipfs"
put "$TARGET/user/wasm32-wasip1/release/ipfs_client_plugin.wasm" "$OUT/ipfs/client/client-plugin.wasm"
put "$TARGET/user/wasm32-unknown-unknown/release/ipfs_cli_view.wasm" "$OUT/ipfs/cli/cli.wasm"
put "$TARGET/user/wasm32-unknown-unknown/release/profiles_cli_view.wasm" "$OUT/profiles/cli/cli.wasm"
put "$TARGET/echo/wasm32-unknown-unknown/release/echo_plugin.wasm" "$OUT/echo/client/client-plugin.wasm"
(cd "$ROOT/packages/system/VirtualServer/cli-view" && CARGO_TARGET_DIR="$TARGET/vserver" \
    cargo build --release --target wasm32-unknown-unknown)
mkdir -p "$OUT/vserver"
put "$TARGET/vserver/wasm32-unknown-unknown/release/vserver_cli_view.wasm" "$OUT/vserver/cli/cli.wasm"
put "$TARGET/vserver/wasm32-unknown-unknown/release/vserver_client_plugin.wasm" "$OUT/vserver/client/client-plugin.wasm"
put "$TARGET/echo/wasm32-unknown-unknown/release/echo_plugin.wasm" "$OUT/shop/client/client-plugin.wasm"
put "$TARGET/echo/wasm32-unknown-unknown/release/echo_view.wasm" "$OUT/shop/cli/cli.wasm"
put "$TARGET/echo/wasm32-unknown-unknown/release/echo_plugin.wasm" "$OUT/background/client/client-plugin.wasm"
put "$TARGET/echo/wasm32-unknown-unknown/release/background_view.wasm" "$OUT/background/cli/cli.wasm"
cp "$TARGET/rust/wasm32-unknown-unknown/release/psibase_broker.wasm" "$OUT/supervisor.wasm"
cp "$TARGET/rust/wasm32-unknown-unknown/release/psibase_vault.wasm" "$OUT/vault.wasm"
ls -l "$OUT"/*/*/*.wasm "$OUT"/*.wasm
echo "psicl: $TARGET/rust/release/psicl"
