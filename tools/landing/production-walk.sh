#!/bin/sh
# The production walk, parts 1 and 2, from a directory of its own beside a node_modules that has playwright-core.
#   production-walk.sh <run-dir> <build-dir> <https-port> <chain-dir>     (PSIBASE_HOST, PSIBASE_CA: see production-walk.mjs)
# <run-dir> must exist and hold node_modules (nothing is installed or fetched here).
#
# WHAT HAS AND HAS NOT BEEN SHOWN (2026-12-13):
# - THIS SCRIPT HAS NEVER BEEN RUN. Part 1 (packages/local/XAdmin/ui/e2e/production-walk.mjs) is not in this tree:
#   until it is, the copy below fails and nothing starts.
# - Part 2 (A) a person and (B) the terminal have been run ONLY ON A TEST CHAIN (a node started with
#   --insecure-test-mode, the walk told so by PRODUCTION_WALK_TEST_CHAIN=1, through production-walk-part2.mjs and a
#   hand-off file written by hand): 18 steps, and ten planted faults that each fail a step.
# - NO PRODUCTION MODE: no run with a node unlocked by an admin's passkey. Sign-up by a real provider (GitHub) is
#   shown by nothing; the development provider stands for it.
# - Part 2 (C), the host's key on a real vault (rotation, the relay's secret), IS NOT WRITTEN: its steps are in the
#   notes of production-walk.mjs. Pushes that need the producer's account have no implementation
#   (production-walk-producer.mjs fails with that reason).
set -eu
run=$1; build=$2; port=$3; chain=$4
tree=$(cd "$(dirname "$0")/../.." && pwd)
test -d "$run/node_modules/playwright-core" || { echo "$run/node_modules/playwright-core is not there" >&2; exit 2; }
cp "$tree/packages/local/XAdmin/ui/e2e/production-walk.mjs" "$run/production-walk-node.mjs"
cp "$tree/packages/user/Home/ui/e2e/lib.mjs" "$tree/packages/user/Home/ui/e2e/production-walk-person.mjs" "$tree/packages/user/Home/ui/e2e/production-walk-terminal.mjs" "$tree/tools/landing/production-walk.mjs" "$run/"
cd "$run" && exec node production-walk.mjs "$build" "$port" "$chain"
