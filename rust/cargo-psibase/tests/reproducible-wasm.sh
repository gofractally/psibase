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
# In the second directory the build runs with a rustc wrapper already
# configured: it must be started for every compiler call, and must not
# change the result. Then the first directory is built again: nothing may
# be compiled a second time.
#
# What it does not cover: the other services, the packages (.psi), a build
# on another machine or with another toolchain, and C++ services.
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

# A crate that cannot be given a path-free value stops the build here; in an
# ordinary build it is a warning (rustc_wrapper.rs).
export PSIBASE_RUSTC_WRAPPER_STRICT=1

mkdir -p "$work"
work=$(cd "$work" && pwd)
first=$work/a
second=$work/a-second-tree/with-a-longer-name/and/deeper
rm -rf "$work/a" "$work/a-second-tree" "$work/previous-wrapper" "$work/previous-wrapper.log"

# A wrapper as a developer may have one (sccache): starts what it is given.
cat > "$work/previous-wrapper" <<EOF
#!/bin/sh
echo "\$1" >> "$work/previous-wrapper.log"
exec "\$@"
EOF
chmod +x "$work/previous-wrapper"

# The sources: what is under version control is not asked of git (the tree
# may be an archive, and external/psio is a repository of its own), so the
# directories that builds write are left out by name.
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
}

# build <tree> <log>: the three services, both workspaces in one target
# directory inside the tree (they have the same lock file and profile, so
# the second one finds the crates they share already built).
build()
{
    "$cargo_psibase" --psitest "$psitest" \
        --manifest-path "$1/packages/user/Cargo.toml" --target-dir "$1/target" \
        -p diff-adjust -p r-diff-adjust build > "$2" 2>&1 &&
    "$cargo_psibase" --psitest "$psitest" \
        --manifest-path "$1/rust/test_reproducible/service/Cargo.toml" --target-dir "$1/target" \
        -p repro-dup build >> "$2" 2>&1 ||
        { cat "$2"; echo "FAILED: the build in $1" >&2; exit 1; }
}

copy "$first"
copy "$second"

# No wrapper for the first tree, whatever this environment has.
(unset CARGO_BUILD_RUSTC_WRAPPER; RUSTC_WRAPPER= build "$first" "$work/first.log")
(RUSTC_WRAPPER="$work/previous-wrapper" build "$second" "$work/second.log")

status=0

if [ ! -s "$work/previous-wrapper.log" ]; then
    echo "FAILED: the wrapper that was configured before was not started" >&2
    status=1
else
    echo "the configured wrapper was started $(wc -l < "$work/previous-wrapper.log" | tr -d ' ') times"
fi

for file in \
    target/wasm32-wasip1/release/diff-adjust.wasm \
    target/wasm32-wasip1/release/r-diff-adjust.wasm \
    target/wasm32-wasip1/release/repro-dup.wasm
do
    a=$first/$file
    b=$second/$file
    if [ ! -f "$a" ] || [ ! -f "$b" ]; then
        echo "FAILED: $file was not built" >&2
        status=1
    elif cmp -s "$a" "$b"; then
        echo "equal      $(basename "$file")  $(wc -c < "$a" | tr -d ' ') bytes  sha256 $(sum "$a")"
    else
        echo "DIFFERENT  $(basename "$file")  $(wc -c < "$a" | tr -d ' ') bytes $(sum "$a")  /  $(wc -c < "$b" | tr -d ' ') bytes $(sum "$b")" >&2
        status=1
    fi
done

# The same tree again: cargo must find everything up to date.
(unset CARGO_BUILD_RUSTC_WRAPPER; RUSTC_WRAPPER= build "$first" "$work/again.log")
if grep -q "Compiling\|Creating" "$work/again.log"; then
    grep "Compiling\|Creating" "$work/again.log" >&2
    echo "FAILED: a second build in one directory compiled again" >&2
    status=1
else
    echo "a second build in one directory compiled nothing"
fi

[ $status -eq 0 ] && rm -rf "$work/a" "$work/a-second-tree"
exit $status
