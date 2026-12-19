#!/bin/bash
# Ex/site.sh   builds what the package Ex carries as its site, into the folders the package takes it from
# (service/Cargo.toml, `data`):
#
#   client-plugin/dist/client/client-plugin.wasm   the client plugin   (ex-client-plugin, wasm32-wasip1)
#   client-plugin/dist/cli/cli.wasm                the terminal view   (ex-cli-view, wasm32-unknown-unknown)
#   ui/dist                                        the page            (yarn build: Node 22, no network)
#
# The cmake build does the same with its own targets (ClientPlugins, Ex_js). This is for a tree that has only
# the tools of build/env.sh: tests/run.sh calls it before it packs, since a folder that is not there stops the
# packaging. A file is written only when it differs, so a second run leaves the package as it is.
# The whole output goes to build/runs/ex-site.log; this prints the errors and what was built.
TREE=$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd) || exit 2
source "$TREE/build/env.sh" || exit 2
mkdir -p "$TREE/build/runs" || exit 2
LOG=$TREE/build/runs/ex-site.log
EX=$EX_TREE/packages/user/Ex
: > $LOG

put() { # put <built file> <where the package takes it from>
    mkdir -p "$(dirname "$2")" || return 1
    cmp -s "$1" "$2" || cp "$1" "$2"
}
failed() {
    sed $'s/\x1b\\[[0-9;]*m//g' $LOG | grep -E -A12 '^error' | cut -c1-400 | tail -60
    echo "site: $1 failed (the whole output: $LOG)"
    exit 1
}

cd $EX_TREE/packages/user || exit 2
NO_COLOR=1 CARGO_TERM_COLOR=never cargo build -r --offline --target wasm32-wasip1 --target-dir $EX_TARGET -p ex-client-plugin >> $LOG 2>&1 || failed "the client plugin"
put $EX_TARGET/wasm32-wasip1/release/ex_client_plugin.wasm $EX/client-plugin/dist/client/client-plugin.wasm || failed "the client plugin's copy"
NO_COLOR=1 CARGO_TERM_COLOR=never cargo build -r --offline --target wasm32-unknown-unknown --target-dir $EX_TARGET -p ex-cli-view >> $LOG 2>&1 || failed "the terminal view"
put $EX_TARGET/wasm32-unknown-unknown/release/ex_cli_view.wasm $EX/client-plugin/dist/cli/cli.wasm || failed "the terminal view's copy"

# The page. `yarn build` decides by content whether a build is needed, but counts the shared library's own
# `dist` among its outputs, which only the cmake build makes: in a tree without it every run would build the
# page again and so pack the package again. So here the page is built when a file it is made from is newer
# than the page (its own sources and settings, the shared library's sources, the prepared queries' tool, and
# the plugin's schema the queries are prepared against).
cd $EX/ui || exit 2
if [ ! -f dist/index.html ] || [ -n "$(find src index.html package.json tsconfig.json tsconfig.app.json vite.config.mts pql-prepared.vite.ts ../client-plugin/api/schema.bin ../../../vite.shared.ts ../../CommonApi/common/packages/common-lib/src -type f -newer dist/index.html -print -quit)" ]; then
    PATH=/opt/homebrew/opt/node@22/bin:$PATH YARN_ENABLE_NETWORK=0 NO_COLOR=1 yarn build >> $LOG 2>&1 || failed "the page"
    [ -f dist/index.html ] || failed "the page (no dist/index.html)"
    touch dist/index.html
fi

echo "site: $(wc -c < $EX/client-plugin/dist/client/client-plugin.wasm | tr -d ' ') bytes of plugin, $(wc -c < $EX/client-plugin/dist/cli/cli.wasm | tr -d ' ') of terminal view, $(find dist -type f | wc -l | tr -d ' ') files of page"
