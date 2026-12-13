#!/bin/sh
# Rebuilds ../MockTransact.wasm. Needs the wasm32-wasip1 target.
set -e
cd "$(dirname "$0")"
cargo build --release --target wasm32-wasip1
cp target/wasm32-wasip1/release/mock_transact.wasm ../MockTransact.wasm
