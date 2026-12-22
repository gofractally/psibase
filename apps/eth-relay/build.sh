#!/bin/sh
# Builds the Ethereum relay and puts together the folder to deploy.
#
#   ./build.sh          build the relay, its query service, its validator and
#                       its client plugin; the result is eth-relay.app/
#   ./build.sh test     run every test (no node needed)
#   ./build.sh relayer  build the relayer (offchain/relayer) and the test
#                       beacon (core's example dev_beacon): native programs,
#                       not part of the folder
#   ./build.sh fixture  write core/fixtures/relay-fixture.json again from the
#                       bridge's test chain (../ethereum/build.sh fixtures
#                       makes that chain's file first, then runs this)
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
# The validator links blst (C): the wasm build needs a C compiler for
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
    # The proofs themselves (SSZ, BLS, tries), natively: the test
    # fixture, tampered copies of it, saved mainnet evidence and saved
    # Sepolia evidence of both sides of its Gloas fork; that the test
    # fixture is what its generator writes now; and the rules across a
    # Gloas fork on evidence made for each (core/tests/gloas.rs).
    cargo test -p ethrelay-core --features bls
    # The relayer: a witness made of what Sepolia's nodes answered, and no
    # header taken from an execution node unless it hashes to the proven
    # hash; and the psibase node's address: https only, no redirect
    # followed, and the certificate authority PSIBASE_CA names, against a
    # server of the tests' own. (Release, as `./build.sh relayer` builds
    # it: one build of what it links.)
    cargo test --release --manifest-path offchain/relayer/Cargo.toml
    # The client plugin: plain Rust tests, run on this computer. They play
    # the node, and hold the published schema to what the plugin answers.
    cargo test -p ethrelay-client-plugin
    # The relay, its query service and its validator: on a simulated
    # chain (service/src/tests.rs).
    cargo psibase test -p ethrelay
    exit 0
    ;;
fixture)
    cargo run -p ethrelay-core --features bls --example make_fixture
    exit 0
    ;;
relayer)
    cargo build --release --manifest-path offchain/relayer/Cargo.toml
    cargo build --release -p ethrelay-core --features bls --example dev_beacon
    echo "Built: offchain/relayer/target/release/eth-relayer, target/release/examples/dev_beacon"
    exit 0
    ;;
esac

# THE CLIENT PLUGIN. (It links the service's crate, for the events the
# service says, and so the psibase crate, which needs the WASI target.)
cargo build --release --target wasm32-wasip1 -p ethrelay-client-plugin

# THE SERVICE, THE QUERY SERVICE AND THE VALIDATOR, as the package the
# tests install.
cargo psibase package -p ethrelay-pkg
package=target/wasm32-wasip1/release/packages/EthRelay.psi
[ -f "$package" ] || { echo "build.sh: $package was not made" >&2; exit 1; }

rm -rf eth-relay.app.new
mkdir -p eth-relay.app.new
node tools/app-folder.mjs "$package" eth-relay.app.new
rm -rf eth-relay.app
mv eth-relay.app.new eth-relay.app

echo
echo "Built for the account 'ethrelay':"
(cd eth-relay.app && find . -type f | sort | sed 's|^\./|  eth-relay.app/|')
