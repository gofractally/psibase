#!/bin/sh
# Rebuilds native-conformance.wasm and native-conformance-debug.wasm (the
# same service with writeConsole). Needs the wasm32-unknown-unknown target.
set -e
cd "$(dirname "$0")"
export RUSTFLAGS="-C target-feature=-reference-types,-multivalue -C link-arg=-zstack-size=131072"
cargo build --offline --release --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/native_conformance.wasm native-conformance.wasm
cargo build --offline --release --target wasm32-unknown-unknown --features debug-console
cp target/wasm32-unknown-unknown/release/native_conformance.wasm native-conformance-debug.wasm
ls -l native-conformance.wasm native-conformance-debug.wasm
