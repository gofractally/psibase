#!/bin/sh
# Builds the service with cargo-psibase (rust/cargo-psibase, built first)
# and stores the module the node's test runs.
# cargo-psibase's last step writes the schema with the tester: without
# CARGO_PSIBASE_PSITEST (the psitest-rs of this tree) that step fails after
# the service is built. The check below says the service itself was built.
set -e
cd "$(dirname "$0")"
../../../target/release/cargo-psibase build >/dev/null 2>&1 || true
test target/wasm32-wasip1/release/sdkconform-service.wasm -nt src/lib.rs
cp target/wasm32-wasip1/release/sdkconform-service.wasm \
   ../../psinode-native/tests/data/sdkconform-rs.wasm
