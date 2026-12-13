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
# A node that listens on a TCP address starts only with an admin passkey or
# with a one-time password to enrol one in PSIBASE_ADMIN_ENROLL_PASSWORD
# (x-admin, gofractally/psibase#2395; packages older than the rule ignore
# the variable). Set it to choose the password (16 characters or more);
# otherwise one is made here and printed once at the end.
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

# The one-time password for the admin page. The node takes it from its
# environment, which it inherits from the boot script.
MADE=
if [ -z "${PSIBASE_ADMIN_ENROLL_PASSWORD:-}" ]; then
    PSIBASE_ADMIN_ENROLL_PASSWORD=$(LC_ALL=C tr -dc 'A-Za-z0-9' < /dev/urandom | head -c 24 || true)
    MADE=1
fi
[ ${#PSIBASE_ADMIN_ENROLL_PASSWORD} -ge 16 ] || { echo "PSIBASE_ADMIN_ENROLL_PASSWORD must have 16 characters or more" >&2; exit 1; }
export PSIBASE_ADMIN_ENROLL_PASSWORD

# boot-chain.sh gives --insecure-test-mode (the vault unlocked with no
# passkey; rust/node/psinode/VAULT.md) to a node named psinode-rs. Here the
# Rust node is behind the name psinode, so it is given here, under the same
# PSINODE_TEST_MODE=0 that starts the node without it.
[ "${PSINODE_TEST_MODE:-1}" = 0 ] || export PSINODE_ARGS="--insecure-test-mode ${PSINODE_ARGS:-}"

# (Not exec: the password is printed after it. A boot script that sets up
# sign-up with admin requests over the TCP port fails on packages that have
# the rule; one that uses the node's socket for them works with both.)
STATUS=0
bash "$ROOT/tools/page-load/boot-chain.sh" "$PREFIX" "$PORT" "$DIR" || STATUS=$?
echo "admin: https://x-admin.${PSIBASE_HOST:-psibase.localhost}:$PORT"
if [ -n "$MADE" ]; then
    echo "one-time password for the admin page: $PSIBASE_ADMIN_ENROLL_PASSWORD"
else
    echo "one-time password for the admin page: the one given in PSIBASE_ADMIN_ENROLL_PASSWORD"
fi
if [ $STATUS -ne 0 ]; then
    echo "tools/page-load/boot-chain.sh ended with status $STATUS; if a node was started, its PID is in $DIR/psinode.pid" >&2
fi
exit $STATUS
