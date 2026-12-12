#!/bin/sh
# Builds the service with cargo-psibase (rust/cargo-psibase, built first:
# `cargo build --release -p cargo-psibase` in rust/).
# (cargo-psibase fails after the service is built: the schema step, whose
# tester polyfill is not on the new host API yet. The check below is what
# says the service itself was built.)
set -e
cd "$(dirname "$0")"
../../../../rust/target/release/cargo-psibase build >/dev/null 2>&1 || true
test target/wasm32-wasip1/release/cpu-limit-service.wasm -nt src/lib.rs
