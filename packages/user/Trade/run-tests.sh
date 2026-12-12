#!/bin/sh
# Runs Trade's chain tests the way the ctest target rs-test-Trade does,
# with tools given in the environment:
#   CARGO_PSIBASE  the cargo-psibase binary     (default: cargo-psibase on PATH)
#   PSITEST        the tester binary            (default: psitest on PATH)
#   PSIBASE_DATADIR  a directory with packages/ (Tokens.psi and the system packages)
#   TARGET_DIR     cargo's target directory     (default: build/target at the tree's top)
# usage: run-tests.sh [test name filter]     e.g. run-tests.sh bench_   for the measurements
set -e
here=$(cd "$(dirname "$0")" && pwd)
top=$(cd "$here/../../.." && pwd)
exec "${CARGO_PSIBASE:-cargo-psibase}" test --manifest-path "$here/service/Cargo.toml" --target-dir "${TARGET_DIR:-$top/build/target}" --psitest="${PSITEST:-psitest}" "$@"
