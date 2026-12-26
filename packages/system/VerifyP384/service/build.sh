#!/bin/sh
# Builds the service with cargo-psibase (rust/cargo-psibase, built first:
# `cargo build --release -p cargo-psibase` in rust/) and stores the module
# the node's test measures (rust/node/psinode-native/tests/
# claim_gas_checkers.rs: what a check by verify-384 uses, which is what a
# signer is told such a check needs).
# The service is a member of the workspace packages/system, so the module
# is in that workspace's target folder, under the package's name; it is
# stored under the account's name, verify-384, as the other verify
# services are.
# cargo-psibase's last step writes the schema with the tester: without
# CARGO_PSIBASE_PSITEST (the psitest-rs of this tree) that step fails after
# the service is built. The check below says the service itself was built.
set -e
cd "$(dirname "$0")"
# (removed first: a module left by an earlier build is not taken for this one's)
rm -f ../../target/wasm32-wasip1/release/verify-p384.wasm
../../../../rust/target/release/cargo-psibase build >/dev/null 2>&1 || true
test -f ../../target/wasm32-wasip1/release/verify-p384.wasm
cp ../../target/wasm32-wasip1/release/verify-p384.wasm \
   ../../../../rust/node/psinode-native/tests/data/verify-384-service.wasm
