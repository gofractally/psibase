#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

# Use the exact branch's dependency-free admission parser.
export CARGO_TARGET_DIR="$PWD/target"
cargo build --locked --release
check_dir="$(mktemp -d)"
trap 'rm -rf "$check_dir"' EXIT
rustc --edition=2021 --crate-name psizam --crate-type rlib -O \
    ../../rust/node/psizam/src/lib.rs -o "$check_dir/libpsizam.rlib"
rustc --edition=2024 -O --extern psizam="$check_dir/libpsizam.rlib" \
    checks/psibase-admission.rs -o "$check_dir/check"
"$check_dir/check" target/release/psibase-wasm-pow-experiment
