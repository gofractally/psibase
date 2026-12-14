#!/bin/sh
# The production walk, parts 1 and 2, from a directory of its own beside a node_modules that has playwright-core.
#   production-walk.sh <run-dir> <build-dir> <https-port> <chain-dir> [person:<fault> | terminal:<fault>]
#   (PSIBASE_HOST, PSIBASE_CA, and what a fault is: see production-walk.mjs)
# <run-dir> must exist and hold node_modules (nothing is installed or fetched here).
#
# WHAT HAS AND HAS NOT BEEN SHOWN (2026-12-14, on a Mac):
# - The whole walk, on a chain made by Create on a node with no test flag: part 1's 16 steps, then part 2's 18 (a
#   person, the terminal). Each fault of production-walk-person-faults.mjs and production-walk-terminal-faults.mjs,
#   on a chain of its own, fails the run where its line says.
# - Three things had to be supplied from outside the tree for that, and are not this script's doing:
#   CHROME (part 1's browser is given no way to trust a CA that is in no keychain: a wrapper told it the node's
#   certificate); <build-dir>/rust/release/psibase reaching the node (on a Mac that command trusts only a
#   keychain's CAs); and <build-dir>/rust/release/clpsi with vault.wasm beside it (rust/clpsi/dev-build.sh makes
#   them; the tree's build does not put them there, and without them the hand-off names no terminal client).
# - NOT SHOWN: sign-up by a real provider (GitHub: the development provider stands for it); a real passkey device.
# - Part 2 (C), the host's key on a real vault (rotation, the relay's secret), IS NOT WRITTEN: its steps are in the
#   notes of production-walk.mjs. Pushes that need the producer's account have no implementation
#   (production-walk-producer.mjs fails with that reason).
set -eu
run=$1; build=$2; port=$3; chain=$4; shift 4
tree=$(cd "$(dirname "$0")/../.." && pwd)
test -d "$run/node_modules/playwright-core" || { echo "$run/node_modules/playwright-core is not there" >&2; exit 2; }
cp "$tree/packages/local/XAdmin/ui/e2e/production-walk.mjs" "$run/production-walk-node.mjs"
cp "$tree/packages/user/Home/ui/e2e/lib.mjs" "$tree/packages/user/Home/ui/e2e/production-walk-person.mjs" "$tree/packages/user/Home/ui/e2e/production-walk-terminal.mjs" "$tree/packages/user/Home/ui/e2e/production-walk-person-faults.mjs" "$tree/packages/user/Home/ui/e2e/production-walk-terminal-faults.mjs" "$tree/tools/landing/production-walk.mjs" "$run/"
# (The dock's names, which part 1 holds the store's listings against.)
cp "$tree/rust/psibase_client_plugin/apps.txt" "$run/apps.txt"
cd "$run" && exec node production-walk.mjs "$build" "$port" "$chain" "$@"
