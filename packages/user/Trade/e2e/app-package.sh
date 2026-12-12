#!/bin/bash
# Builds Trade.psi WITHOUT a full ninja: the page (yarn), the client plugin
# (cargo), then the package (cargo-psibase), each as the build's own rules
# do (Trade_js, ClientPlugins, cargo_psibase_package in the top CMakeLists).
#
#   app-package.sh <tools-dir>
#
# <tools-dir> holds a built ./cargo-psibase of this tree's line. Needs Node
# 22 (`yarn install` done once at the tree's top), the Rust toolchain with
# wasm32-wasip1, and external/psio at the pin of
# cmake/PsibaseDependencies.cmake. Leaves:
#   build/rs-target/wasm32-wasip1/release/packages/Trade.psi
#   build/rs-target/wasm32-wasip1/release/{trade,r-trade,trade-index}.wasm
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
TREE=$(cd "$HERE/../../../.." && pwd)
TOOLS=$(cd "${1:?usage: app-package.sh <tools-dir>}" && pwd)
export PATH=/opt/homebrew/opt/node@22/bin:$PATH
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-2}
[ -d "$TREE/external/psio" ] || { echo "no external/psio: clone https://github.com/gofractally/psio.git there at the pin of cmake/PsibaseDependencies.cmake" >&2; exit 1; }
(cd "$TREE/packages/user/Trade/ui" && yarn build)
(cd "$TREE/packages/user" && CARGO_TARGET_DIR="$TREE/build/user-target" cargo build -r --target wasm32-wasip1 -p trade-client-plugin)
mkdir -p "$TREE/packages/user/Trade/client-plugin/dist/client"
cp "$TREE/build/user-target/wasm32-wasip1/release/trade_client_plugin.wasm" "$TREE/packages/user/Trade/client-plugin/dist/client/client-plugin.wasm"
(cd "$TREE" && PATH="$TOOLS:$PATH" "$TOOLS/cargo-psibase" package --manifest-path packages/user/Trade/Cargo.toml --target-dir build/rs-target)
ls -l "$TREE/build/rs-target/wasm32-wasip1/release/packages/Trade.psi"
