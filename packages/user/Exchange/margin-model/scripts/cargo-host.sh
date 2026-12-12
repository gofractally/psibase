#!/bin/sh
# cargo for this crate on the host. packages/.cargo/config.toml makes
# wasm32-wasip1 the default target for everything under packages/, so the
# host triple has to be named, as rust/CMakeLists.txt does for
# Exchange-host-tests. Usage: scripts/cargo-host.sh test
#                             scripts/cargo-host.sh run --release --bin record
set -e
cd "$(dirname "$0")/.."
host=$(rustc -vV | sed -n 's/^host: //p')
cmd=$1
shift
CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-2} exec cargo "$cmd" --target "$host" "$@"
