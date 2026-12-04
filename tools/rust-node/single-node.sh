#!/bin/bash
# One Rust node as the only producer of a throwaway chain, set up for the
# apps exactly as tools/page-load/boot-chain.sh sets up a C++ node
# (gofractally/psibase#2389).
#
#   tools/rust-node/single-node.sh <cpp-build-dir> <port> [chain-dir]
#
# <cpp-build-dir> is a CMake build directory of this checkout: the services
# are still built by the C++ toolchain, so the packages, the default config
# and the `psibase` command come from there. The node itself is psinode-rs,
# built here by cargo (release) unless PSINODE_RS names a binary.
#
# Environment: whatever tools/page-load/boot-chain.sh of this checkout takes
# (PSINODE_ARGS; PSIBASE_HOST and PSIBASE_CA where that script has them: it
# prints the address the node listens on).
#
# Prints the chain directory and the node's PID; the node keeps running.
# Stop it with:  kill $(cat <chain-dir>/psinode.pid)
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
BUILD=${1:?usage: single-node.sh <cpp-build-dir> <port> [chain-dir]}
PORT=${2:?usage: single-node.sh <cpp-build-dir> <port> [chain-dir]  (there is no default port)}
DIR=${3:-$(mktemp -d /tmp/rs-chain.XXXXXX)}
BUILD=$(cd "$BUILD" && pwd)
for need in share/psibase/packages share/psibase/config.in rust/release/psibase; do
    [ -e "$BUILD/$need" ] || { echo "$BUILD has no $need: it is not a build directory of the C++ tree" >&2; exit 1; }
done

RS=${PSINODE_RS:-}
if [ -z "$RS" ]; then
    echo "building psinode-rs (release)"
    cargo build --release --locked --manifest-path "$ROOT/rust/node/Cargo.toml" -p psinode >&2
    RS=$ROOT/rust/node/target/release/psinode-rs
fi
[ -x "$RS" ] || { echo "no psinode-rs at $RS" >&2; exit 1; }

# What boot-chain.sh expects of a build directory, with the Rust node under
# the name it starts. Links only: nothing of the build is copied or changed.
mkdir -p "$DIR"
PREFIX=$DIR/prefix
mkdir -p "$PREFIX/rust/release"
ln -sfn "$BUILD/share" "$PREFIX/share"
ln -sfn "$BUILD/rust/release/psibase" "$PREFIX/rust/release/psibase"
printf '#!/bin/bash\nexport PSINODE_RS_PREFIX=%q\nexec %q "$@"\n' "$PREFIX" "$RS" > "$PREFIX/psinode"
chmod +x "$PREFIX/psinode"

exec bash "$ROOT/tools/page-load/boot-chain.sh" "$PREFIX" "$PORT" "$DIR"
