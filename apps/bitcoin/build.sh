#!/bin/sh
# Builds the Bitcoin app and puts together the folder to deploy.
#
#   ./build.sh          the page, the client plugin, the service and the
#                       query service; the result is bitcoin.app/
#   ./build.sh test     run every test that needs no node
#
# It needs, on PATH: Node.js 22 (with npm, and corepack's yarn: the
# repository's pages are one yarn project, whose root is the repository's),
# cargo (with the target wasm32-wasip1), unzip, and psibase's own tools
# `cargo-psibase` and `psitest`. Settings, optional inside the psibase
# repository:
#
#   PSIBASE_SRC     a psibase checkout that CMake has configured
#   PSIBASE_BUILD   its build tree (cargo-psibase and psitest are in there,
#                   and PSIO's JavaScript where the tree has built it)
#   WASI_SDK_PREFIX a wasi-sdk (default: the one the build tree was configured with, or downloaded)
#
# THE PAGE'S QUERIES. What the page shows of the bridge is the answer of
# live queries of the client plugin (site/src/queries/*.graphql). They are
# prepared before the page is built or tested (tools/page-queries.mjs): each
# becomes site/src/generated/<name>.pql.ts, against the schema the plugin
# publishes (client-plugin/api/schema.bin and schema.graphql, which the
# plugin's tests hold to what it answers; they are written anew with
# PSIO_WRITE_FIXTURES=1 cargo test -p bitcoin-client-plugin).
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
# tree was configured for the Rust tester (PSIBASE_TESTER=rust), psitest-rs
# with the tree's data directory.
if [ -z "${CARGO_PSIBASE_PSITEST:-}" ] && ! command -v psitest > /dev/null 2>&1 && [ -x "$PSIBASE_BUILD/rust/rust-node-target/release/psitest-rs" ]; then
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
# (22 to 24: what the repository's own build takes, web-apps.cmake)
case "$(node --version)" in v22.*|v23.*|v24.*) ;; *) echo "build.sh: Node.js 22 to 24 is needed; this is $(node --version)." >&2; exit 1 ;; esac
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
    # The client plugin: plain Rust tests, run on this computer. They play
    # the node and the wallet's plugin, hold the published schema to what
    # the plugin answers, and keep the answers the page's tests read
    # (site/src/fixtures).
    cargo test -p bitcoin-client-plugin
    # The page's Bitcoin code (addresses, coins, fees, transactions), and
    # its queries against those answers: the bytes the page asks with are
    # the bytes the plugin's tests asked with, and what the page reads is
    # what the plugin wrote.
    node tools/page-queries.mjs
    (cd site && yarn test)
    # The service and the query service on a simulated chain, with the
    # relay's and the signing app's packages beside them and Bitcoin
    # (regtest) made in the tests (service/src/tests.rs). The rules that
    # need no chain are tested with the relay (../btc-relay: btcbridge-core).
    cargo psibase test -p btcbridge
    exit 0
    ;;
esac

# 1. THE PAGE. Its queries are prepared, and the page library it shares
#    with the other pages is built first (each is skipped when nothing in
#    it changed).
node tools/page-queries.mjs
(cd ../../packages/user/CommonApi/common/packages/common-lib && yarn build)
(cd site && yarn build)
[ -f site/dist/index.html ] || { echo "build.sh: site/dist/index.html was not made" >&2; exit 1; }

# 2. THE CLIENT PLUGIN. (It links the service's crate, for packing its
#    actions, and so the psibase crate, which needs the WASI target.)
cargo build --release --target wasm32-wasip1 -p bitcoin-client-plugin

# 3. THE SERVICE AND THE QUERY SERVICE, as the package the tests install.
cargo psibase package -p btcbridge-pkg
package=target/wasm32-wasip1/release/packages/BtcBridge.psi
[ -f "$package" ] || { echo "build.sh: $package was not made" >&2; exit 1; }

# 4. THE FOLDER TO DEPLOY.
rm -rf bitcoin.app.new
mkdir -p bitcoin.app.new
node tools/app-folder.mjs "$package" bitcoin.app.new
rm -rf bitcoin.app
mv bitcoin.app.new bitcoin.app

echo
echo "Built for the account 'btc':"
(cd bitcoin.app && find . -type f | sort | sed 's|^\./|  bitcoin.app/|')
