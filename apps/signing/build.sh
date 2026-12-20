#!/bin/sh
# Builds the signing app and puts together the folder to deploy.
#
#   ./build.sh          build the two services; the result is signing.app/
#   ./build.sh test     run every test (no node needed)
#   ./build.sh daemon   build the provider's daemon (offchain/daemon), a
#                       native program; it is not part of the folder
#
# It needs, on PATH: cargo (with the target wasm32-wasip1), node 22, unzip,
# and psibase's own tools `cargo-psibase` and `psitest`. Two settings, both
# optional inside the psibase repository:
#
#   PSIBASE_SRC     a psibase checkout that CMake has configured
#   PSIBASE_BUILD   its build tree (cargo-psibase and psitest are in there)
set -eu
cd "$(dirname "$0")"
PSIBASE_BUILD=${PSIBASE_BUILD:-$(cd ../.. && pwd)-build}
PATH="$PSIBASE_BUILD/rust/release:$PSIBASE_BUILD:$PATH"
export PATH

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

case "${1:-}" in
test)
    [ -n "${CARGO_PSIBASE_PSITEST:-}" ] || need psitest "Set PSIBASE_BUILD to a psibase build tree."
    # The code shared with the daemon: plain Rust tests, on this computer.
    cargo test -p signing-core
    # The provider's daemon: what it signs and what it refuses, given a
    # snapshot (no node, no network).
    cargo test --manifest-path offchain/daemon/Cargo.toml
    # The service and the query service: on a simulated chain
    # (service/src/tests.rs).
    cargo psibase test -p signing
    exit 0
    ;;
daemon)
    cargo build --release --manifest-path offchain/daemon/Cargo.toml
    echo "Built: offchain/daemon/target/release/signing-daemon"
    exit 0
    ;;
esac

cargo psibase package
package=target/wasm32-wasip1/release/packages/Signing.psi
[ -f "$package" ] || { echo "build.sh: $package was not made" >&2; exit 1; }

rm -rf signing.app.new
mkdir -p signing.app.new
node tools/app-folder.mjs "$package" signing.app.new
rm -rf signing.app
mv signing.app.new signing.app

echo
echo "Built for the account 'signhash':"
(cd signing.app && find . -type f | sort | sed 's|^\./|  signing.app/|')
