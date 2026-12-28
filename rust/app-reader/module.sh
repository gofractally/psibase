#!/bin/sh
# Builds the reader of app.toml as a WebAssembly module with no imports:
#
#     module.sh <folder for what is built>
#
# The module is <folder>/wasm32-unknown-unknown/release/app_reader.wasm.
# The script then holds it to what it is to be, and stops where it is not:
# no import and the five exports (tools/check-wasm-no-imports.py), and no
# name of a folder of the machine it was built on. Last it says the
# module's size and its sha256.
#
# The bytes do not depend on where the crate is or on who builds it: the
# crate's folder, cargo's home and the home folder are written into the
# module under other names. They do depend on the compiler, so a module
# that is to be the same as another is built with the same toolchain
# (RUSTUP_TOOLCHAIN names it). Nothing is fetched: the crates are the ones
# Cargo.lock names, and they are on the machine already.
set -eu
folder_of_the_crate=$(cd "$(dirname "$0")" && pwd -P)
folder_for_what_is_built=${1:?usage: module.sh <folder for what is built>}
home_of_cargo=${CARGO_HOME:-$HOME/.cargo}
between=$(printf '\037')
# (of several renamings that fit one path the compiler takes the last)
CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=/builder${between}--remap-path-prefix=$home_of_cargo=/cargo${between}--remap-path-prefix=$folder_of_the_crate=/app-reader"
export CARGO_ENCODED_RUSTFLAGS
cd "$folder_of_the_crate"
cargo build --release --locked --offline --lib \
    --target wasm32-unknown-unknown --target-dir "$folder_for_what_is_built"

module_that_was_built="$folder_for_what_is_built/wasm32-unknown-unknown/release/app_reader.wasm"
python3 -I "$folder_of_the_crate/../../tools/check-wasm-no-imports.py" \
    --exports memory,cargo,input,output,plan "$module_that_was_built"
if LC_ALL=C grep -a -q -E '/Users/|/home/' "$module_that_was_built"; then
    echo "the module names a folder of the machine it was built on:"
    LC_ALL=C grep -a -o -E '(/Users/|/home/)[ -~]*' "$module_that_was_built" | sort -u
    exit 1
fi
echo "no name of a folder of this machine"
if command -v sha256sum > /dev/null; then
    sha256sum "$module_that_was_built"
else
    shasum -a 256 "$module_that_was_built"
fi
