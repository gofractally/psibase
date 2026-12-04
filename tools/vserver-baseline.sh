#!/bin/bash
# Builds the VirtualServer service as it was at a pinned commit, for the
# differential test (packages/system/VirtualServer/service/src/tests/differential.rs,
# gofractally/psibase#2402): that test runs the same transactions on the
# service as it is and on this build, and compares everything they leave.
#
#   tools/vserver-baseline.sh <build-dir>
#
# <build-dir> is a build of this tree (it holds rust/release/cargo-psibase).
# Prints the path of the wasm and its sha256. Then:
#
#   VSERVER_BASELINE_WASM=<that path> <build-dir>/rust/release/cargo-psibase test \
#       --manifest-path packages/system/VirtualServer/service/Cargo.toml \
#       --target-dir packages/system/target --psitest=<build-dir>/psitest differential
#
# The baseline is replaced DELIBERATELY: when a change is meant to alter what
# billing does (a price, a field, an event), the differential test fails, as
# it should. Then set COMMIT below to the commit just before the next change
# that is meant to alter nothing, run this, and write the new commit and
# sha256 in the header of differential.rs, in the same commit.
#
# The same commit gives the same bytes when it is built at the same path with
# the same compiler. So the build is made in a fixed directory under /tmp,
# from the pinned commit and the PSIO commit it pins and nothing of the
# caller's tree (where a crate lies decides the names the compiler gives its
# symbols, which no flag changes). The sha256 in the test was made with
# rustc 1.100.0; with another compiler, review the difference before
# changing the value.
set -euo pipefail
COMMIT=950038802
BUILD=${1:?usage: vserver-baseline.sh <build-dir>}
BUILD=$(cd "$BUILD" && pwd)
[ -x "$BUILD/rust/release/cargo-psibase" ] || { echo "no cargo-psibase in $BUILD/rust/release" >&2; exit 1; }
ROOT=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
WORK=/tmp/vserver-baseline-$COMMIT
OUT="$WORK/vserver-$COMMIT.wasm"

if [ ! -d "$WORK/tree" ]; then
    mkdir -p "$WORK"
    git -C "$ROOT" worktree add --detach "$WORK/tree" "$COMMIT" > /dev/null
fi
[ "$(git -C "$WORK/tree" rev-parse --short=9 HEAD)" = "$COMMIT" ] || { echo "$WORK/tree is not at $COMMIT" >&2; exit 1; }
# The service needs PSIO, which the build fetches at a pinned commit: the
# same commit is taken from this tree's fetched copy (a git checkout).
PSIO=$(git -C "$WORK/tree" show "$COMMIT:cmake/PsibaseDependencies.cmake" |
    awk '/FetchContent_Declare\(psio/ {found = 1} found && /GIT_TAG/ {print $2; exit}')
[ -n "$PSIO" ] || { echo "no PSIO pin found at $COMMIT" >&2; exit 1; }
if [ ! -f "$WORK/tree/external/psio/.pinned-$PSIO" ]; then
    git -C "$ROOT/external/psio" cat-file -e "$PSIO^{commit}" 2>/dev/null ||
        { echo "PSIO $PSIO is not in $ROOT/external/psio: configure a build of this tree first, or fetch it there" >&2; exit 1; }
    mkdir -p "$WORK/tree/external/psio"
    git -C "$ROOT/external/psio" archive "$PSIO" | tar -x -C "$WORK/tree/external/psio"
    touch "$WORK/tree/external/psio/.pinned-$PSIO"
fi

# Paths out of the strings of the build.
CARGO_HOME_DIR=${CARGO_HOME:-$HOME/.cargo}
SYSROOT=$(rustc --print sysroot)
# (The work directory covers the worktree and the build's own output.)
export RUSTFLAGS="--remap-path-prefix=$WORK=/vserver-baseline --remap-path-prefix=$CARGO_HOME_DIR=/cargo --remap-path-prefix=$SYSROOT=/rust"
"$BUILD/rust/release/cargo-psibase" build \
    --manifest-path "$WORK/tree/packages/system/VirtualServer/service/Cargo.toml" \
    --target-dir "$WORK/target" > "$WORK/build.log" 2>&1 || { echo "the build failed; see $WORK/build.log" >&2; exit 1; }
cp "$WORK/target/wasm32-wasip1/release/virtual-server.wasm" "$OUT"

echo "rustc:  $(rustc --version)"
echo "sha256: $(shasum -a 256 "$OUT" | cut -d' ' -f1)"
echo "wasm:   $OUT"
echo "(when done: git worktree remove --force $WORK/tree, then remove $WORK)"
