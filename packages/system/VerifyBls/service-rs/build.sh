#!/bin/sh
# Builds the service with cargo-psibase (rust/cargo-psibase, built first:
# `cargo build --release -p cargo-psibase` in rust/) and stores the module
# the node's test runs (rust/node/psinode-native/tests/system_services.rs).
#
# blst is C: its crate compiles it for wasm32-wasip1 with the C compiler of
# a wasi-sdk. WASI_SDK_PREFIX names it (the one the C++ services are built
# with: WASI_SDK_PREFIX in the build directory's CMakeCache.txt).
#
# cargo-psibase's last step writes the schema with the tester: without
# CARGO_PSIBASE_PSITEST (the psitest-rs of this tree) that step fails after
# the service is built. The check below says the service itself was built.
set -e
cd "$(dirname "$0")"
: "${WASI_SDK_PREFIX:?set WASI_SDK_PREFIX to a wasi-sdk}"
export CC_wasm32_wasip1="$WASI_SDK_PREFIX/bin/clang"
export AR_wasm32_wasip1="$WASI_SDK_PREFIX/bin/llvm-ar"
export CFLAGS_wasm32_wasip1="--sysroot=$WASI_SDK_PREFIX/share/wasi-sysroot"
# (removed first: a module left by an earlier build is not taken for this one's)
rm -f target/wasm32-wasip1/release/verify-bls-service.wasm
../../../../rust/target/release/cargo-psibase build >/dev/null 2>&1 || true
test -f target/wasm32-wasip1/release/verify-bls-service.wasm
cp target/wasm32-wasip1/release/verify-bls-service.wasm \
   ../../../../rust/node/psinode-native/tests/data/verify-bls-service.wasm
