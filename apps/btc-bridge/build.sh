#!/bin/sh
# Builds the Bitcoin bridge and puts together the folder to deploy.
#
#   ./build.sh          build the service and the query service; the result is btc-bridge.app/
#   ./build.sh test     run every test (no node needed)
#
# It needs, on PATH: cargo (with the target wasm32-wasip1), node 22, unzip,
# and psibase's own tools `cargo-psibase` and `psitest`. Two settings, both
# optional inside the psibase repository:
#
#   PSIBASE_SRC     a psibase checkout that CMake has configured
#   PSIBASE_BUILD   its build tree (cargo-psibase and psitest are in there)
#   WASI_SDK_PREFIX a wasi-sdk (default: the one the build tree was configured with)
set -eu
cd "$(dirname "$0")"
PSIBASE_BUILD=${PSIBASE_BUILD:-$(cd ../.. && pwd)-build}
PATH="$PSIBASE_BUILD/rust/release:$PSIBASE_BUILD:$PATH"
export PATH
if [ -z "${WASI_SDK_PREFIX:-}" ] && [ -f "$PSIBASE_BUILD/CMakeCache.txt" ]; then
    WASI_SDK_PREFIX=$(sed -n 's/^WASI_SDK_PREFIX:[A-Z]*=//p' "$PSIBASE_BUILD/CMakeCache.txt")
fi

need() { command -v "$1" > /dev/null 2>&1 || { echo "build.sh: '$1' was not found on PATH. $2" >&2; exit 1; }; }
need node "Install Node.js 22."
need cargo "Install Rust: https://rustup.rs"
need cargo-psibase "Set PSIBASE_BUILD to a psibase build tree."
node tools/configure.mjs
# The service links secp256k1 (C): the wasm build needs a C compiler for
# wasm32-wasip1, which is the wasi-sdk's.
if [ -n "${WASI_SDK_PREFIX:-}" ]; then
    CC_wasm32_wasip1=${CC_wasm32_wasip1:-$WASI_SDK_PREFIX/bin/clang}
    AR_wasm32_wasip1=${AR_wasm32_wasip1:-$WASI_SDK_PREFIX/bin/llvm-ar}
    export CC_wasm32_wasip1 AR_wasm32_wasip1
fi

case "${1:-}" in
test)
    need psitest "Set PSIBASE_BUILD to a psibase build tree."
    # The service and the query service on a simulated chain, with the
    # relay's and the signing app's packages beside them and Bitcoin
    # (regtest) made in the tests (service/src/tests.rs). The rules that
    # need no chain are tested with the relay (../btc-relay: btcbridge-core).
    cargo psibase test -p btcbridge
    exit 0
    ;;
esac

cargo psibase package -p btcbridge-pkg
package=target/wasm32-wasip1/release/packages/BtcBridge.psi
[ -f "$package" ] || { echo "build.sh: $package was not made" >&2; exit 1; }

rm -rf btc-bridge.app.new
mkdir -p btc-bridge.app.new
node tools/app-folder.mjs "$package" btc-bridge.app.new
rm -rf btc-bridge.app
mv btc-bridge.app.new btc-bridge.app

echo
echo "Built for the account 'btcbridge':"
(cd btc-bridge.app && find . -type f | sort | sed 's|^\./|  btc-bridge.app/|')
