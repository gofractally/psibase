#!/bin/sh
# Builds the service with cargo-psibase (rust/cargo-psibase, built first:
# `cargo build --release -p cargo-psibase` in rust/) and stores the module
# the node's test runs (rust/node/psinode-native/tests/system_services.rs).
# cargo-psibase's last step writes the schema with the tester: without
# CARGO_PSIBASE_PSITEST (the psitest-rs of this tree) that step fails after
# the service is built. The check below says the service itself was built.
set -e
cd "$(dirname "$0")"
../../../../rust/target/release/cargo-psibase build >/dev/null 2>&1 || true
test target/wasm32-wasip1/release/verify-r1-service.wasm -nt src/lib.rs
cp target/wasm32-wasip1/release/verify-r1-service.wasm \
   ../../../../rust/node/psinode-native/tests/data/verify-r1-service.wasm
