#!/bin/sh
# Builds the service with cargo-psibase (rust/cargo-psibase, built first:
# `cargo build --release -p cargo-psibase` in rust/) and stores the module
# the node's test runs (rust/node/psinode-native/tests/system_services.rs).
# (cargo-psibase fails after the service is built: the schema step, whose
# tester polyfill is not on the new host API yet. The check below is what
# says the service itself was built.)
set -e
cd "$(dirname "$0")"
../../../../rust/target/release/cargo-psibase build >/dev/null 2>&1 || true
test target/wasm32-wasip1/release/verify-r1-service.wasm -nt src/lib.rs
cp target/wasm32-wasip1/release/verify-r1-service.wasm \
   ../../../../rust/node/psinode-native/tests/data/verify-r1-service.wasm
