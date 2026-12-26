#!/bin/bash
# Ex/site.sh   builds what the package Ex carries as its site, into the folders the package takes it from
# (service/Cargo.toml, `data`):
#
#   client-plugin/dist/client/client-plugin.wasm   the client plugin   (ex-client-plugin, wasm32-wasip1)
#   client-plugin/dist/cli/cli.wasm                the terminal view   (ex-cli-view, wasm32-unknown-unknown)
#   ui/dist                                        the page            (yarn build: Node 22, 24 or newer; no network)
#
# The cmake build does the same with its own targets (ClientPlugins, Ex_js). This is for a tree that has only
# the tools of build/env.sh: tests/run.sh calls it before it packs, since a folder that is not there stops the
# packaging. A file is written only when it differs, so a second run leaves the package as it is.
#
# WHERE THINGS ARE. The tree is found from where this script lies (three folders up), whatever folder it is run
# from. `build/env.sh` of that tree, where there is one, is read first: a machine's own settings for the builds
# of this package. What it does not say:
#   EX_TARGET     where cargo builds to. Not set: build/packages/user/target of the tree.
#   EX_NODE_BIN   the folder of the Node the page is built with: the version the tree's .nvmrc names, or 24 and
#                 any newer one. Not set: the `node` that is found first. No folder is guessed.
# A tool that is not found, or a Node that is neither (older than the tree's, or 23), is said by name, and nothing
# is built.
# The whole output goes to build/runs/ex-site.log of the tree; this prints the errors and what was built.
EX=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd) || exit 2
TREE=$(cd "$EX/../../.." && pwd) || exit 2
[ -f "$TREE/build/env.sh" ] && source "$TREE/build/env.sh"
EX_TARGET=${EX_TARGET:-$TREE/build/packages/user/target}
LOG=$TREE/build/runs/ex-site.log
mkdir -p "$(dirname "$LOG")" || exit 2
: > "$LOG"

missing() {
    echo "site: nothing built: $1"
    exit 2
}
command -v cargo > /dev/null || missing "cargo is not found"
[ -z "$EX_NODE_BIN" ] || [ -x "$EX_NODE_BIN/node" ] || missing "EX_NODE_BIN names $EX_NODE_BIN, and no node is in it"
[ -z "$EX_NODE_BIN" ] || PATH=$EX_NODE_BIN:$PATH
command -v node > /dev/null || missing "node is not found (EX_NODE_BIN names its folder)"
command -v yarn > /dev/null || missing "yarn is not found"
NODE_WANTED=$(tr -dc '0-9.' < "$TREE/.nvmrc" | cut -d. -f1)
NODE_FOUND=$(node --version | tr -d v | cut -d. -f1)
# (The tree's own version, and 24 and every newer one: the page is to build with the latest Node as well.)
[ "$NODE_FOUND" = "$NODE_WANTED" ] || [ "$NODE_FOUND" -ge 24 ] 2> /dev/null || missing "the page is built with Node $NODE_WANTED, or with 24 and newer, and the node found is $(node --version) at $(command -v node): EX_NODE_BIN names the folder of the right one"

put() { # put <built file> <where the package takes it from>
    mkdir -p "$(dirname "$2")" || return 1
    cmp -s "$1" "$2" || cp "$1" "$2"
}
failed() {
    sed $'s/\x1b\\[[0-9;]*m//g' "$LOG" | grep -E -A12 '^error' | cut -c1-400 | tail -60
    echo "site: $1 failed (the whole output: $LOG)"
    exit 1
}

cd "$TREE/packages/user" || exit 2
NO_COLOR=1 CARGO_TERM_COLOR=never cargo build -r --offline --target wasm32-wasip1 --target-dir "$EX_TARGET" -p ex-client-plugin >> "$LOG" 2>&1 || failed "the client plugin"
put "$EX_TARGET/wasm32-wasip1/release/ex_client_plugin.wasm" "$EX/client-plugin/dist/client/client-plugin.wasm" || failed "the client plugin's copy"
NO_COLOR=1 CARGO_TERM_COLOR=never cargo build -r --offline --target wasm32-unknown-unknown --target-dir "$EX_TARGET" -p ex-cli-view >> "$LOG" 2>&1 || failed "the terminal view"
put "$EX_TARGET/wasm32-unknown-unknown/release/ex_cli_view.wasm" "$EX/client-plugin/dist/cli/cli.wasm" || failed "the terminal view's copy"

# The page. `yarn build` decides by content whether a build is needed, but counts the shared library's own
# `dist` among its outputs, which only the cmake build makes: in a tree without it every run would build the
# page again and so pack the package again. So here the page is built when a file it is made from is newer
# than the page (its own sources and settings, the shared library's sources, the prepared queries' tool, and
# the plugin's schema the queries are prepared against).
cd "$EX/ui" || exit 2
if [ ! -f dist/index.html ] || [ -n "$(find src index.html package.json tsconfig.json tsconfig.app.json vite.config.mts pql-prepared.vite.ts ../client-plugin/api/schema.bin ../../../vite.shared.ts ../../CommonApi/common/packages/common-lib/src -type f -newer dist/index.html -print -quit)" ]; then
    YARN_ENABLE_NETWORK=0 NO_COLOR=1 yarn build >> "$LOG" 2>&1 || failed "the page"
    [ -f dist/index.html ] || failed "the page (no dist/index.html)"
    touch dist/index.html
fi

echo "site: $(wc -c < "$EX/client-plugin/dist/client/client-plugin.wasm" | tr -d ' ') bytes of plugin, $(wc -c < "$EX/client-plugin/dist/cli/cli.wasm" | tr -d ' ') of terminal view, $(find dist -type f | wc -l | tr -d ' ') files of page"
