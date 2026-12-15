#!/bin/sh
# compile-psio-js.sh <build-dir>: compiles the tree's JavaScript PSIO library (external/psio/js) into
# <build-dir>/schema-docs/psio-js, for plugin-schema.mjs and query-schema.mjs. It uses the TypeScript
# compiler the admin page's workspace already has (yarn, Node 22 first on PATH); nothing is written into
# the source tree. Exit 1 when that compiler cannot be run.
set -eu
build=$(cd "$1" && pwd)
tree=$(cd "$(dirname "$0")/../.." && pwd)
out="$build/schema-docs/psio-js"
mkdir -p "$out"
# (The library's own tsconfig asks for declaration maps, which this build of plain .js does not make: tsc
# says so and still writes every file. What decides is that the entry file is there.)
(cd "$tree/packages/local/XAdmin/ui" && yarn tsc -p "$tree/external/psio/js/tsconfig.json" --outDir "$out" --declaration false --sourceMap false) > "$out/tsc.log" 2>&1 || true
printf '{"type":"module"}\n' > "$out/package.json"
test -f "$out/index.js" || { echo "the JavaScript PSIO library was not compiled: see $out/tsc.log" >&2; exit 1; }
echo "$out"
