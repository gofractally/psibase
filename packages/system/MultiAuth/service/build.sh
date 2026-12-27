#!/bin/sh
# Builds the service with cargo-psibase (rust/cargo-psibase, built first:
# `cargo build --release -p cargo-psibase` in rust/) and stores the module
# the node's test runs (rust/node/psinode-native/tests/system_services.rs).
# The service is a member of the workspace packages/system, so the module
# is in that workspace's target folder, under the package's name.
# cargo-psibase's last step writes the schema with the tester: without
# CARGO_PSIBASE_PSITEST (the psitest-rs of this tree) that step fails after
# the service is built. The check below says the service itself was built.
set -e
cd "$(dirname "$0")"
# (removed first: a module left by an earlier build is not taken for this one's)
rm -f ../../target/wasm32-wasip1/release/auth-multi.wasm
../../../../rust/target/release/cargo-psibase build >/dev/null 2>&1 || true
test -f ../../target/wasm32-wasip1/release/auth-multi.wasm
cp ../../target/wasm32-wasip1/release/auth-multi.wasm \
   ../../../../rust/node/psinode-native/tests/data/auth-multi-service.wasm
