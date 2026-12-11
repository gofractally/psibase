#!/bin/sh
# bank.sh <work dir> <command> [options]: bank_bench.py with the paths of
# this checkout. From anywhere. What may be set in the environment:
#   BANK_PREFIX  a CMake build directory: share/psibase/packages and
#                rust/release/psibase            (default: <repo>/build)
#   BANK_BIN     the directory of psinode-rs and its tools
#                                (default: <repo>/rust/node/target/release)
#   BANK_TOOL    psibase-bank (default: <repo>/rust/target/release/psibase-bank)
#   BANK_CACHE   compiled services, kept between runs
#                                (default: ${TMPDIR:-/tmp}/psibase-bank-cache)
# See the head of bank_bench.py for the commands of a whole run.
set -e
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../../.." && pwd)
[ $# -ge 2 ] || { echo "usage: bank.sh <work dir> <command> [options]" >&2; exit 2; }
work=$1; shift
exec python3 "$here/bank_bench.py" \
    --build "${BANK_PREFIX:-$repo/build}" \
    --bin "${BANK_BIN:-$repo/rust/node/target/release}" \
    --bank "${BANK_TOOL:-$repo/rust/target/release/psibase-bank}" \
    --cache "${BANK_CACHE:-${TMPDIR:-/tmp}/psibase-bank-cache}" \
    --work "$work" "$@"
