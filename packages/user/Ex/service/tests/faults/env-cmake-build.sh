# build/env.sh for a tree whose cmake build directory is <tree>/build: copy this file there as env.sh.
# tests/run.sh and site.sh source <tree>/build/env.sh for the tools; these are the places a cmake build puts
# them (the targets `cargo-psibase` and `psibase-tester`, and the packages under share/psibase).
EXB=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
export EX_TREE=$(dirname "$EXB")
export EX_CARGO_PSIBASE=$EXB/rust/release/cargo-psibase
export EX_PSITEST=$EXB/rust/rust-node-target/release/psitest-rs
export EX_TARGET=$EXB/packages/user/target
export PSIBASE_DATADIR=$EXB/share/psibase
export CARGO_INCREMENTAL=0
