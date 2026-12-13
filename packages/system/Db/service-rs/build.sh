#!/bin/sh
# Builds the service with cargo-psibase (rust/cargo-psibase, built first:
# `cargo build --release -p cargo-psibase` in rust/) and stores the module
# the node's test of it runs
# (rust/node/psinode-native/tests/system_services.rs).
set -e
cd "$(dirname "$0")"
root=../../../..
# cargo-psibase's last step writes the schema with the tester: without
# CARGO_PSIBASE_PSITEST (the psitest-rs of this tree) that step fails after
# the service is built. The check below says the service itself was built.
"$root/rust/target/release/cargo-psibase" build >/dev/null 2>&1 || true
test target/wasm32-wasip1/release/db-service.wasm -nt src/lib.rs
cp target/wasm32-wasip1/release/db-service.wasm \
   "$root/rust/node/psinode-native/tests/data/db-service.wasm"
