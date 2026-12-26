#!/bin/sh
# Builds the Ethereum bridge and puts together the folder to deploy.
#
#   ./build.sh          build the page, the service, the query service, the
#                       client plugin and the terminal view; the result is
#                       ethereum.app/
#   ./build.sh test     run every test (no node needed)
#   ./build.sh fixtures write the Ethereum test evidence again: this app's
#                       core/fixtures/vault-fixture.json (offchain/fixtures
#                       runs the checked-in vault in an EVM) and, from it,
#                       the relay's core/fixtures/relay-fixture.json
#   ./build.sh devnode  build the development Ethereum node, a TEST TOOL
#                       (offchain/devnode): the wallet's tests and walk
#                       run against it. Nothing else builds it, and it is
#                       no part of ethereum.app/. It says where it is.
#
# It needs, on PATH: cargo (with the targets wasm32-wasip1 and wasm32-unknown-unknown), Node.js 22 (with npm,
# and corepack's yarn: the repository's pages are one yarn project, whose
# root is the repository's), unzip, and psibase's own tools `cargo-psibase`
# and `psitest`. Settings, optional inside the psibase repository:
#
#   PSIBASE_SRC     a psibase checkout that CMake has configured
#   PSIBASE_BUILD   its build tree (cargo-psibase and psitest are in there,
#                   and PSIO's JavaScript where the tree has built it)
#   WASI_SDK_PREFIX a wasi-sdk (default: the one the build tree was configured with, or downloaded)
#
# THE PAGE'S QUERIES. What the page shows is the answer of live queries of
# the client plugin (site/src/queries/*.graphql). They are prepared before
# the page is built or tested (tools/page-queries.mjs): each becomes
# site/src/generated/<name>.pql.ts, against the schema the plugin publishes
# (client-plugin/api/schema.bin and schema.graphql, which the plugin's
# tests hold to what it answers; they are written anew with
# PSIO_WRITE_FIXTURES=1 cargo test -p ethereum-client-plugin, and so are
# the answers the page's tests read, site/src/fixtures).
set -eu
cd "$(dirname "$0")"
PSIBASE_BUILD=${PSIBASE_BUILD:-$(cd ../.. && pwd)-build}
PATH="$PSIBASE_BUILD/rust/release:$PSIBASE_BUILD:$PATH"
export PATH PSIBASE_BUILD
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
need npm "It comes with Node.js."
need yarn "Run 'corepack enable' (it comes with Node.js)."
need cargo "Install Rust: https://rustup.rs"
need cargo-psibase "Set PSIBASE_BUILD to a psibase build tree."
case "$(node --version)" in v22.*) ;; *) echo "build.sh: Node.js 22 is needed; this is $(node --version)." >&2; exit 1 ;; esac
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
    # The development node (a TEST TOOL, in that same workspace): its
    # JSON-RPC, the two test coins and the two commands. Its tests build
    # the program, which the client plugin's tests then send to.
    (cd offchain/devnode && cargo test)
    ETH_DEVNODE=$(pwd)/offchain/fixtures/target/debug/eth-devnode
    export ETH_DEVNODE
    # The client plugin: plain Rust tests, run on this computer. They play
    # the node, the wallet's plugin and the relay's plugin, hold the
    # published schema to what the plugin answers, and keep the answers the
    # page's tests read (site/src/fixtures).
    cargo test -p ethereum-client-api -p ethereum-client-plugin
    # The page: its entry played in a window, its amounts against the
    # plugin's own cases, and each screen drawn from those answers. The
    # bytes the page asks with are the bytes the plugin's tests asked with,
    # and what the page reads is what the plugin wrote.
    node tools/page-queries.mjs
    (cd site && yarn test)
    # The terminal view: its prepared queries are opened on the plugin
    # itself, behind the same played host, and its screen is read as text.
    cargo test -p ethereum-cli-view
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
devnode)
    (cd offchain/devnode && cargo build --release)
    echo "$(pwd)/offchain/fixtures/target/release/eth-devnode"
    exit 0
    ;;
esac

# The page. Its queries are prepared, and the page library it shares with
# the other pages is built first (each is skipped when nothing in it
# changed).
node tools/page-queries.mjs
(cd ../../packages/user/CommonApi/common/packages/common-lib && yarn build)
(cd site && yarn build)
[ -f site/dist/index.html ] || { echo "build.sh: site/dist/index.html was not made" >&2; exit 1; }

# The client plugin. (It links the service's crate, for packing its actions
# and for the events the service says, and so the psibase crate, which
# needs the WASI target.)
cargo build --release --target wasm32-wasip1 -p ethereum-client-plugin
# The terminal view: a second view of that plugin. Plain wasm, with no
# crate of the chain's: its queries are prepared against the schema the
# plugin publishes (client-plugin/api/schema.bin).
cargo build --release --target wasm32-unknown-unknown -p ethereum-cli-view

# The service and the query service, as the package the tests install.
cargo psibase package -p ethbridge-pkg
package=target/wasm32-wasip1/release/packages/EthBridge.psi
[ -f "$package" ] || { echo "build.sh: $package was not made" >&2; exit 1; }

rm -rf ethereum.app.new
mkdir -p ethereum.app.new
node tools/app-folder.mjs "$package" ethereum.app.new
rm -rf ethereum.app
mv ethereum.app.new ethereum.app

echo
echo "Built for the account 'eth':"
(cd ethereum.app && find . -type f | sort | sed 's|^\./|  ethereum.app/|')
