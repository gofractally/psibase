#!/bin/sh
# A service is the same module, byte for byte, wherever the source tree is
# (gofractally/psibase#2518).
#
#   reproducible-wasm.sh <source tree> <cargo-psibase> <psitest> <work directory>
#
# Copies the Rust sources of the tree into two directories of different
# length and depth, builds the same services in each from nothing, and
# compares the files:
#   diff-adjust, r-diff-adjust   a service and its query service, from the
#                                workspace packages/user (psibase and psio
#                                are path crates outside it)
#   repro-dup                    rust/test_reproducible: its graph holds one
#                                crate in two versions, which must not get
#                                the same crate id (the build fails if
#                                they do)
# The two builds differ in more than the directory:
#   first     no rustc wrapper configured; the target directory OUTSIDE the
#             sources, as the CMake build has it (in the build directory)
#   second    a rustc wrapper already configured, which must be started
#             for every compiler call and must not change the result; the
#             target directory inside the sources
# Then the first is built again: nothing may be compiled a second time.
#
# KEEP_WORK, if set, keeps the two trees and the logs of a run that passed
# (a run that fails always keeps them).
# PREVIOUS_WRAPPER, if set, is the wrapper configured for the second build
# (sccache), in place of the script this test writes.
#
# The builds run with PSIBASE_RUSTC_WRAPPER_STRICT (a crate that cannot be
# given a path-free value is an error) and offline, and must leave
# packages/user/Cargo.lock as it is (what --locked would check). On a machine
# whose cargo home does not hold the crates yet, the test fails with cargo's
# "attempting to make an HTTP request, but --offline was specified": build
# the packages once first (`cargo fetch --manifest-path
# packages/user/Cargo.toml` is enough).
#
# What it does not cover: the other services, the packages (.psi), a build
# on another machine, host or toolchain, and C++ services. (Another host was
# tried by hand once, 2026-12-12: the x86_64-apple-darwin toolchain of the
# same release gave the same three files as the aarch64-apple-darwin one.)
set -e

if [ $# -ne 4 ]; then
    echo "usage: $0 <source tree> <cargo-psibase> <psitest> <work directory>" >&2
    exit 2
fi
src=$1
cargo_psibase=$2
psitest=$3
work=$4

[ -d "$src/external/psio/rust/psio" ] || { echo "no $src/external/psio/rust/psio" >&2; exit 1; }
[ -x "$cargo_psibase" ] || { echo "no $cargo_psibase" >&2; exit 1; }
[ -x "$psitest" ] || { echo "no $psitest" >&2; exit 1; }

if command -v sha256sum >/dev/null 2>&1; then
    sum() { sha256sum "$1" | cut -c1-64; }
else
    sum() { shasum -a 256 "$1" | cut -c1-64; }
fi

export PSIBASE_RUSTC_WRAPPER_STRICT=1
export CARGO_NET_OFFLINE=true

mkdir -p "$work"
work=$(cd "$work" && pwd)
first=$work/a
first_target=$work/a-target
second=$work/a-second-tree/with-a-longer-name/and/deeper
second_target=$second/target

# Everything this test writes in its work directory.
clean()
{
    rm -rf "$work/a" "$work/a-target" "$work/a-second-tree" \
        "$work/previous-wrapper" "$work/previous-wrapper.log" \
        "$work/first.log" "$work/second.log" "$work/again.log"
}
clean

# A wrapper as a developer may have one: starts what it is given.
if [ -n "$PREVIOUS_WRAPPER" ]; then
    previous=$PREVIOUS_WRAPPER
else
    previous=$work/previous-wrapper
    cat > "$previous" <<EOF
#!/bin/sh
echo "\$1" >> "$work/previous-wrapper.log"
exec "\$@"
EOF
    chmod +x "$previous"
fi

# The sources: what is under version control is not asked of git (the tree
# may be an archive, and external/psio is a repository of its own), so the
# directories that builds write are left out by name.
#
# repro-dup has no lock file in the tree: it gets the one of packages/user,
# which holds every crate it uses but its own three (cargo adds those and
# drops the rest), so the two workspaces resolve to the same versions and
# cannot drift apart.
copy()
{
    mkdir -p "$1/external/psio"
    for dir in packages rust external/psio/rust; do
        mkdir -p "$1/$dir"
        (cd "$src/$dir" && tar -c -f - \
            --exclude node_modules --exclude target --exclude dist \
            --exclude .git --exclude .caches --exclude .svelte-kit .) |
            (cd "$1/$dir" && tar -x -f -)
    done
    cp "$src/packages/user/Cargo.lock" "$1/rust/test_reproducible/service/Cargo.lock"
}

# build <tree> <target directory> <log>: the three services, both
# workspaces in one target directory (they have the same lock file and
# profile, so the second one finds the crates they share already built).
build()
{
    "$cargo_psibase" --psitest "$psitest" \
        --manifest-path "$1/packages/user/Cargo.toml" --target-dir "$2" \
        -p diff-adjust -p r-diff-adjust build > "$3" 2>&1 &&
    "$cargo_psibase" --psitest "$psitest" \
        --manifest-path "$1/rust/test_reproducible/service/Cargo.toml" --target-dir "$2" \
        -p repro-dup build >> "$3" 2>&1 ||
        { cat "$3"; echo "FAILED: the build in $1" >&2; exit 1; }
    cmp -s "$src/packages/user/Cargo.lock" "$1/packages/user/Cargo.lock" ||
        { echo "FAILED: the build changed packages/user/Cargo.lock in $1" >&2; exit 1; }
}

copy "$first"
copy "$second"

# No wrapper for the first tree, whatever this environment has.
(unset CARGO_BUILD_RUSTC_WRAPPER; RUSTC_WRAPPER= build "$first" "$first_target" "$work/first.log")
(RUSTC_WRAPPER="$previous" build "$second" "$second_target" "$work/second.log")

status=0

if grep -q "NOT REPRODUCIBLE" "$work/first.log" "$work/second.log"; then
    grep -h "NOT REPRODUCIBLE" "$work/first.log" "$work/second.log" | sort -u >&2
    echo "FAILED: a crate kept cargo's own metadata" >&2
    status=1
fi

if [ -n "$PREVIOUS_WRAPPER" ]; then
    echo "the configured wrapper was $PREVIOUS_WRAPPER"
elif [ ! -s "$work/previous-wrapper.log" ]; then
    echo "FAILED: the wrapper that was configured before was not started" >&2
    status=1
else
    echo "the configured wrapper was started $(wc -l < "$work/previous-wrapper.log" | tr -d ' ') times"
fi

for file in diff-adjust.wasm r-diff-adjust.wasm repro-dup.wasm
do
    a=$first_target/wasm32-wasip1/release/$file
    b=$second_target/wasm32-wasip1/release/$file
    if [ ! -f "$a" ] || [ ! -f "$b" ]; then
        echo "FAILED: $file was not built" >&2
        status=1
    elif cmp -s "$a" "$b"; then
        echo "equal      $file  $(wc -c < "$a" | tr -d ' ') bytes  sha256 $(sum "$a")"
    else
        echo "DIFFERENT  $file  $(wc -c < "$a" | tr -d ' ') bytes $(sum "$a")  /  $(wc -c < "$b" | tr -d ' ') bytes $(sum "$b")" >&2
        status=1
    fi
done

# The same tree again: cargo must find everything up to date.
(unset CARGO_BUILD_RUSTC_WRAPPER; RUSTC_WRAPPER= build "$first" "$first_target" "$work/again.log")
if grep -q "Compiling\|Creating" "$work/again.log"; then
    grep "Compiling\|Creating" "$work/again.log" >&2
    echo "FAILED: a second build in one directory compiled again" >&2
    status=1
else
    echo "a second build in one directory compiled nothing"
fi

# Nothing is left behind when it passed; everything when it did not.
if [ $status -eq 0 ] && [ -z "$KEEP_WORK" ]; then
    clean
fi
exit $status
