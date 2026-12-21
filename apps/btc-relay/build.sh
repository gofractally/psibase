#!/bin/sh
# Builds the Bitcoin relay and puts together the folder to deploy.
#
#   ./build.sh          build the relay; the result is btc-relay.app/
#   ./build.sh test     run every test (no node needed)
#
# It needs, on PATH: cargo (with the target wasm32-wasip1), node 22, unzip,
# and psibase's own tools `cargo-psibase` and `psitest`. Two settings, both
# optional inside the psibase repository:
#
#   PSIBASE_SRC     a psibase checkout that CMake has configured
#   PSIBASE_BUILD   its build tree (cargo-psibase and psitest are in there)
#   WASI_SDK_PREFIX a wasi-sdk (default: the one the build tree was configured with, or downloaded)
set -eu
cd "$(dirname "$0")"
PSIBASE_BUILD=${PSIBASE_BUILD:-$(cd ../.. && pwd)-build}
PATH="$PSIBASE_BUILD/rust/release:$PSIBASE_BUILD:$PATH"
export PATH
if [ -z "${WASI_SDK_PREFIX:-}" ] && [ -f "$PSIBASE_BUILD/CMakeCache.txt" ]; then
    WASI_SDK_PREFIX=$(sed -n 's/^WASI_SDK_PREFIX:[A-Z]*=//p' "$PSIBASE_BUILD/CMakeCache.txt")
fi
# A build tree that was not given a wasi-sdk downloaded its own, and its
# cache does not name it: that one is used then.
if [ -z "${WASI_SDK_PREFIX:-}" ] && [ -x "$PSIBASE_BUILD/wasi-sdk-prefix/src/wasi-sdk/bin/clang" ]; then
    WASI_SDK_PREFIX=$PSIBASE_BUILD/wasi-sdk-prefix/src/wasi-sdk
fi

# The tester `cargo psibase` runs: `psitest` of the build tree, or, where the
# tree was configured for the Rust tester (PSIBASE_TESTER=rust) and has no
# `psitest`, psitest-rs with the tree's data directory.
if [ -z "${CARGO_PSIBASE_PSITEST:-}" ] && ! command -v psitest > /dev/null 2>&1 && [ -n "${PSIBASE_BUILD:-}" ] && [ -x "$PSIBASE_BUILD/rust/rust-node-target/release/psitest-rs" ]; then
    CARGO_PSIBASE_PSITEST=$PSIBASE_BUILD/rust/rust-node-target/release/psitest-rs
    PSIBASE_DATADIR=${PSIBASE_DATADIR:-$PSIBASE_BUILD/share/psibase}
    export CARGO_PSIBASE_PSITEST PSIBASE_DATADIR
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
    echo "wasi-sdk: $WASI_SDK_PREFIX"
fi

case "${1:-}" in
test)
    [ -n "${CARGO_PSIBASE_PSITEST:-}" ] || need psitest "Set PSIBASE_BUILD to a psibase build tree."
    # The rules that need no chain, natively: proof of work and network
    # separation, mainnet's retarget on historical headers, signet's block
    # signatures on saved blocks, and the bridge's batches and policy.
    cargo test -p btcbridge-core
    # The client plugin: plain Rust tests, run on this computer. They play
    # the node, and hold the published schema to what the plugin answers.
    cargo test -p btcrelay-client-plugin
    # The relay on a simulated chain, with regtest headers mined in the
    # tests (service/src/tests.rs).
    cargo psibase test -p btcrelay
    exit 0
    ;;
esac

# THE CLIENT PLUGIN. (It links the service's crate, for the event the
# service says, and so the psibase crate, which needs the WASI target.)
cargo build --release --target wasm32-wasip1 -p btcrelay-client-plugin

# THE SERVICE AND THE QUERY SERVICE, as the package the tests install.
cargo psibase package -p btcrelay-pkg
package=target/wasm32-wasip1/release/packages/BtcRelay.psi
[ -f "$package" ] || { echo "build.sh: $package was not made" >&2; exit 1; }

rm -rf btc-relay.app.new
mkdir -p btc-relay.app.new
node tools/app-folder.mjs "$package" btc-relay.app.new
rm -rf btc-relay.app
mv btc-relay.app.new btc-relay.app

echo
echo "Built for the account 'btcrelay':"
(cd btc-relay.app && find . -type f | sort | sed 's|^\./|  btc-relay.app/|')
