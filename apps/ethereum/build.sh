#!/bin/sh
# Builds the Ethereum bridge and puts together the folder to deploy.
#
#   ./build.sh          build the service, the query service, the client
#                       plugin and the terminal view; the result is eth-bridge.app/
#   ./build.sh test     run every test (no node needed)
#   ./build.sh fixtures write the Ethereum test evidence again: this app's
#                       core/fixtures/vault-fixture.json (offchain/fixtures
#                       runs the checked-in vault in an EVM) and, from it,
#                       the relay's core/fixtures/relay-fixture.json
#
# It needs, on PATH: cargo (with the targets wasm32-wasip1 and wasm32-unknown-unknown), node 22, unzip,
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
    # The rules that need no chain (amounts, the EIP-712 digest, calldata).
    cargo test -p ethbridge-core
    # The Ethereum test evidence: the checked-in fixture is what the
    # generator writes now, and the vault's code hash is its code's. Native,
    # in a workspace of its own (the EVM is linked into nothing else).
    (cd offchain/fixtures && cargo test)
    # The client plugin against a scripted host, and the terminal view's screen.
    (cd client-plugin && cargo test)
    (cd cli && cargo test)
    # The service and the query service on a simulated chain, with the
    # relay's and the signing app's packages beside them (service/src/tests.rs).
    cargo psibase test -p ethbridge
    exit 0
    ;;
fixtures)
    (cd offchain/fixtures && cargo run)
    ../eth-relay/build.sh fixture
    exit 0
    ;;
esac

# The client plugin and the terminal view: plain wasm, no crate of the chain's.
(cd client-plugin && cargo build --release --target wasm32-unknown-unknown)
(cd cli && cargo build --release --target wasm32-unknown-unknown)

# The service and the query service, as the package the tests install.
cargo psibase package -p ethbridge-pkg
package=target/wasm32-wasip1/release/packages/EthBridge.psi
[ -f "$package" ] || { echo "build.sh: $package was not made" >&2; exit 1; }

rm -rf eth-bridge.app.new
mkdir -p eth-bridge.app.new
node tools/app-folder.mjs "$package" eth-bridge.app.new
rm -rf eth-bridge.app
mv eth-bridge.app.new eth-bridge.app

echo
echo "Built for the account 'ethbridge':"
(cd eth-bridge.app && find . -type f | sort | sed 's|^\./|  eth-bridge.app/|')
