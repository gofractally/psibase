#!/bin/sh
# The production walk, parts 1 and 2, from a directory of its own beside a node_modules that has playwright-core.
#   production-walk.sh <run-dir> <build-dir> <https-port> <chain-dir> [person:<fault> | terminal:<fault>]
#   (PSIBASE_HOST, PSIBASE_CA, and what a fault is: see production-walk.mjs)
# <run-dir> must exist and hold node_modules (nothing is installed or fetched here).
# The tree's shared library must be built: part 1 reads the chain's head with the library's own reader, and its
# built entry (common-lib's dist/tapos.js) is laid beside part 1's copy as tapos.mjs, as apps.txt is.
#
# WHAT HAS AND HAS NOT BEEN SHOWN (2026-12-14, on a Mac):
# - The whole walk, on a chain made by Create on a node with no test flag: part 1's 17 steps, then part 2's 18 (a
#   person, the terminal), with nothing supplied from outside the tree: part 1's browser and the psibase command
#   trust the CA in PSIBASE_CA, and the tree's build puts psicl and vault.wasm in <build-dir>/rust/release.
# - Each fault of production-walk-person-faults.mjs and production-walk-terminal-faults.mjs, on a chain of its own,
#   failed the run where its line says; that was shown when part 1 had 16 steps and has not been run again since.
# - NOT SHOWN: sign-up by a real provider (GitHub: the development provider stands for it); a real passkey device.
# - Part 2 (C), the host's key on a real vault (rotation, the relay's secret), IS NOT WRITTEN: its steps are in the
#   notes of production-walk.mjs. Pushes that need the producer's account have no implementation
#   (production-walk-producer.mjs fails with that reason).
set -eu
run=$1; build=$2; port=$3; chain=$4; shift 4
tree=$(cd "$(dirname "$0")/../.." && pwd)
test -d "$run/node_modules/playwright-core" || { echo "$run/node_modules/playwright-core is not there" >&2; exit 2; }
tapos="$tree/packages/user/CommonApi/common/packages/common-lib/dist/tapos.js"
test -f "$tapos" || { echo "$tapos is not there: build the shared library (common-lib) first" >&2; exit 2; }
cp "$tree/packages/local/XAdmin/ui/e2e/production-walk.mjs" "$run/production-walk-node.mjs"
cp "$tree/packages/user/Home/ui/e2e/lib.mjs" "$tree/packages/user/Home/ui/e2e/production-walk-person.mjs" "$tree/packages/user/Home/ui/e2e/production-walk-terminal.mjs" "$tree/packages/user/Home/ui/e2e/production-walk-person-faults.mjs" "$tree/packages/user/Home/ui/e2e/production-walk-terminal-faults.mjs" "$tree/tools/landing/production-walk.mjs" "$run/"
# (The dock's names, which part 1 holds the store's listings against.)
cp "$tree/rust/psibase_client_plugin/apps.txt" "$run/apps.txt"
# (The reader of the chain's head, which part 1 looks for beside itself under this name: a module whatever the run
# folder's package says.)
cp "$tapos" "$run/tapos.mjs"
cd "$run" && exec node production-walk.mjs "$build" "$port" "$chain" "$@"
