#!/bin/sh
# The production walk, parts 1 and 2, from a directory of its own beside a node_modules that has playwright-core.
#   production-walk.sh <run-dir> <build-dir> <https-port> <chain-dir>     (PSIBASE_HOST, PSIBASE_CA: see production-walk.mjs)
# <run-dir> must exist and hold node_modules (nothing is installed or fetched here).
set -eu
run=$1; build=$2; port=$3; chain=$4
tree=$(cd "$(dirname "$0")/../.." && pwd)
test -d "$run/node_modules/playwright-core" || { echo "$run/node_modules/playwright-core is not there" >&2; exit 2; }
cp "$tree/packages/local/XAdmin/ui/e2e/production-walk.mjs" "$run/production-walk-node.mjs"
cp "$tree/packages/user/Home/ui/e2e/lib.mjs" "$tree/packages/user/Home/ui/e2e/production-walk-person.mjs" "$tree/packages/user/Home/ui/e2e/production-walk-terminal.mjs" "$tree/tools/landing/production-walk.mjs" "$run/"
cd "$run" && exec node production-walk.mjs "$build" "$port" "$chain"
