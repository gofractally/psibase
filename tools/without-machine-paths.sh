#!/bin/sh
# Runs a command that builds Rust which is published, so that what it builds
# names no folder of this machine:
#
#   tools/without-machine-paths.sh <build folder> <command> [<argument>...]
#   tools/without-machine-paths.sh - <command> [<argument>...]
#
# (`-`: the command builds inside the tree, and there is no build folder.)
#
# A compiler writes the full path of a source file into what it builds (the
# place of a panic). A module that a chain sends to its clients then carries
# the account and the folders of whoever built it
# (gofractally/psibase#3752). Through here three folders are written under
# fixed names:
#
#   cargo's home (CARGO_HOME, or ~/.cargo)   /cargo
#   the tree this script is in               /psibase
#   <build folder>                           /psibase-build
#
# by `--remap-path-prefix` in CARGO_BUILD_RUSTFLAGS, the environment's form
# of cargo's `build.rustflags`. That adds to the `build.rustflags` of a cargo
# configuration file and to what the variable holds already. cargo leaves
# `build.rustflags` out where RUSTFLAGS or CARGO_ENCODED_RUSTFLAGS is set and
# where a `target.<triple>.rustflags` applies, and nothing is renamed then.
# For the two variables, and for a folder with a blank in its name (the
# variable is divided at blanks), this script says so and runs the command as
# it is. tools/check-built-module-paths.py refuses the module in each case
# (the ctest entry built-modules-hold-no-home-path).
#
# `cargo-psibase` gives each service build flags for its target, and cargo
# then leaves `build.rustflags` out: of the builds it starts only the plain
# ones are reached (a package's old plugin), and a service is built with the
# flags it had.
#
# cargo keeps what is built with a renaming under one name, whatever the
# renaming is. Two builds into one target folder that rename differently
# would each build the other's crates again: every build of the tree that
# renames does it through here.
set -eu
if [ $# -lt 2 ]; then
    echo "usage: without-machine-paths.sh <build folder, or -> <command> [<argument>...]" >&2
    exit 2
fi
build=$1
shift

if [ "${RUSTFLAGS+set}" = set ] || [ "${CARGO_ENCODED_RUSTFLAGS+set}" = set ]; then
    echo "without-machine-paths: RUSTFLAGS or CARGO_ENCODED_RUSTFLAGS is set, so cargo leaves build.rustflags out: what is built now names this machine's folders" >&2
    exec "$@"
fi

tab=$(printf '\t')
newline='
'
renamings=""
seen="$newline"
blank=""

# rename <fixed name> <folder>: the folder as it is named here, and as the
# system names it where that differs (a link on the way to it).
rename() {
    [ -n "$2" ] || return 0
    for folder in "${2%/}" "$(cd "$2" 2>/dev/null && pwd -P)"; do
        case "$folder" in
        /*) ;;
        *) continue ;;
        esac
        case "$seen" in
        *"$newline$folder$newline"*) continue ;;
        esac
        case "$folder" in
        *" "* | *"$tab"* | *"$newline"*) blank=$folder ;;
        esac
        seen="$seen$folder$newline"
        renamings="$renamings${#folder}$tab--remap-path-prefix=$folder=$1$newline"
    done
}

rename /cargo "${CARGO_HOME:-${HOME:+$HOME/.cargo}}"
rename /psibase "$(cd "$(dirname "$0")/.." && pwd)"
if [ "$build" != - ]; then
    rename /psibase-build "$build"
fi

if [ -n "$blank" ]; then
    echo "without-machine-paths: the folder '$blank' has a blank in its name, which CARGO_BUILD_RUSTFLAGS cannot hold: what is built now names this machine's folders" >&2
    exec "$@"
fi

# Of the renamings that fit a path the compiler takes the last: the longer
# folder, which is the one inside the other, goes later.
flags=$(printf '%s' "$renamings" | LC_ALL=C sort -t "$tab" -k1,1n -k2,2 | cut -f2- | tr '\n' ' ')
CARGO_BUILD_RUSTFLAGS="${CARGO_BUILD_RUSTFLAGS:+$CARGO_BUILD_RUSTFLAGS }${flags% }"
export CARGO_BUILD_RUSTFLAGS
exec "$@"
