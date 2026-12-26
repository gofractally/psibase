#!/bin/sh
# Rebuilds ../MockTransact.wasm and ../MockTransactMarked.wasm (the same
# with the feature `marked`). Needs the wasm32-wasip1 target.
# `build.sh marked` rebuilds the second only.
set -e
cd "$(dirname "$0")"
# A panic's place is kept in the module as a path: written from the top of
# the repository, not as the folder of whoever built it.
top="$(cd ../../../../../.. && pwd)"
RUSTFLAGS="--remap-path-prefix=$top=. --remap-path-prefix=$HOME=~"
export RUSTFLAGS
if [ "$1" != marked ]; then
    cargo build --release --target wasm32-wasip1
    cp target/wasm32-wasip1/release/mock_transact.wasm ../MockTransact.wasm
fi
cargo build --release --target wasm32-wasip1 --features marked
cp target/wasm32-wasip1/release/mock_transact.wasm ../MockTransactMarked.wasm
