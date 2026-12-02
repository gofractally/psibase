#!/bin/bash
# Builds clpsi and the modules it is tried with, and puts the modules where
# `--dev` finds them:
#
#   <out>/tokens2/client-plugin.wasm   packages/user/Tokens2/client-plugin  (wasm32-wasip1)
#   <out>/tokens2/cli.view.wasm        packages/user/Tokens2/cli-view       (wasm32-unknown-unknown)
#   <out>/echo/client-plugin.wasm      rust/clpsi/tests/echo-plugin         (wasm32-unknown-unknown)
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
    cargo build --release -p psibase_broker --target wasm32-unknown-unknown)
(cd "$ROOT/packages/user" && CARGO_TARGET_DIR="$TARGET/user" \
    cargo build --release -p tokens2-client-plugin --target wasm32-wasip1)
(cd "$ROOT/packages/user" && CARGO_TARGET_DIR="$TARGET/user" \
    cargo build --release -p tokens2-cli-view --target wasm32-unknown-unknown)
(cd "$HERE/tests/echo-plugin" && CARGO_TARGET_DIR="$TARGET/echo" \
    cargo build --release --target wasm32-unknown-unknown)

mkdir -p "$OUT/tokens2" "$OUT/echo"
cp "$TARGET/user/wasm32-wasip1/release/tokens2_client_plugin.wasm" "$OUT/tokens2/client-plugin.wasm"
cp "$TARGET/user/wasm32-unknown-unknown/release/tokens2_cli_view.wasm" "$OUT/tokens2/cli.view.wasm"
cp "$TARGET/echo/wasm32-unknown-unknown/release/echo_plugin.wasm" "$OUT/echo/client-plugin.wasm"
cp "$TARGET/rust/wasm32-unknown-unknown/release/psibase_broker.wasm" "$OUT/supervisor.wasm"
ls -l "$OUT"/*/*.wasm "$OUT"/*.wasm
echo "clpsi: $TARGET/rust/release/clpsi"
