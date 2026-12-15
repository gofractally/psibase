#!/bin/sh
# Builds Teams inside this directory. Nothing outside it is needed for the
# pages: they are plain HTML, CSS and JavaScript, with no bundler.
#
#   ./build.sh preview   the pages on made-up data, for looking at with no
#                        network behind them: preview/ (serve it with
#                        tools/serve.py)
#   ./build.sh preview-check   the same, in preview-check/, to walk first
#   ./build.sh app       the folder to deploy to the app's account: teams.app/
#   ./build.sh test      the client plugin's and the terminal view's tests (no node needed)
#
# TO PUT IT ON A NETWORK (no service, no package, nobody's permission): make
# an account whose key you hold, named as "account" in psibase.json says (ten
# characters at most), give it fuel, then with the network's `psibase`:
#
#   psibase files upload ./teams.app -S <account> -s <its key>   the folder, into the account's files
#   psibase files deploy ./teams.app -S <account> -s <its key>   its site/ becomes the account's site
#   psibase files list   ./teams.app -S <account> -s <its key>   listed in the App Store, by the account itself
# (`list` is needed the first time only where the CLI is of head 2d2e36ff17 or
# later: there `files deploy` sends the store's listing in the same
# transaction when the app is listed, so a listed app stays listed across a
# deploy and a roll-back; a release with no profile.json leaves the store, and
# the tool says so. packages/user/AppStore/STORE.md. An older CLI, as on the
# demo chains (14dfb04090), needs all three every time.)
#
# After that anybody finds it in the App Store, adds it, and opens it from
# their dock. A new release: the folder under a new name, then upload and
# deploy (and `list` again only with a CLI older than the note above names).
#
# WHERE THE DATA COMES FROM IS CHOSEN HERE, ONCE, AT BUILD TIME: the page
# loads js/data.js and nothing else, and this script decides which file
# that is (data/mock.js for the preview). The page has no second path.
set -eu
cd "$(dirname "$0")"

# Rust builds go through sccache where there is one (the shared cache of
# this machine's builds); without it they build as cargo builds. The build
# folder is cargo's own (./target): one named by CARGO_TARGET_DIR was
# measured to hit the cache never, so that variable is not honoured here.
# (No `sccache --start-server` here: the first compile starts a server when
# none is listening, and starting one beside a listening one takes its
# socket away from every other build on the machine.)
rust_cache() {
    unset CARGO_TARGET_DIR
    if command -v sccache > /dev/null 2>&1; then
        export RUSTC_WRAPPER=sccache CARGO_INCREMENTAL=0 SCCACHE_SERVER_UDS="${SCCACHE_SERVER_UDS:-/tmp/sccache-$(id -un).sock}"
    fi
}

# Puts the pages and one data layer into the directory named. EACH FILE IS
# PUT IN PLACE WHOLE (written beside its place, then moved over it), so a
# folder that is being served is never seen half-built, and nothing is
# deleted.
put() {
    mkdir -p "$(dirname "$2")"
    cp "$1" "$2.part"
    mv -f "$2.part" "$2"
}
pages() {
    out=$1
    layer=$2
    case "$out" in preview | preview-check | teams.app/site) ;; *) echo "build.sh: not a directory this script makes: $out" >&2; exit 1 ;; esac
    for file in index.html style.css icon.svg apple-touch-icon.png icon-192.png icon-512.png manifest.webmanifest js/typed.js js/app.js; do put "site/$file" "$out/$file"; done
    put "$layer" "$out/js/data.js"
}
# The preview: the pages on made-up data, and what a network serves at
# /common/preferences.js, stood in for.
preview() {
    pages "$1" data/mock.js
    put preview-parts/preferences.js "$1/common/preferences.js"
    put preview-parts/preview.css "$1/common/preview.css"
}

case "${1:-}" in
preview)
    preview preview
    echo "Built preview/ (made-up data). Serve it:"
    echo "  python3 tools/serve.py --dir preview --cert <cert.pem> --key <key.pem> --port 8861"
    ;;
preview-check)
    # The same build in a folder nobody is looking at: walk this one
    # (tests/preview.mjs) before `./build.sh preview` puts it where it is served.
    preview preview-check
    echo "Built preview-check/"
    ;;
app)
    # The folder to deploy: the pages on the client plugin, the plugin, the
    # terminal view, and what the store reads. Needs cargo with the targets
    # wasm32-wasip1 and wasm32-unknown-unknown.
    rust_cache
    cargo build --offline --release --target wasm32-wasip1 -p teams-client-plugin
    cargo build --offline --release --target wasm32-unknown-unknown -p teams-cli
    pages teams.app/site data/plugin.js
    # The app's live notes, as the dock reads them: /message-schema of the site.
    cargo run --offline --quiet -p teams-client-api --example message-schema > teams.app/site/message-schema.part
    mv -f teams.app/site/message-schema.part teams.app/site/message-schema
    node tools/app-folder.mjs target/wasm32-wasip1/release/teams_client_plugin.wasm target/wasm32-unknown-unknown/release/teams_cli.wasm teams.app
    echo "Built teams.app/:"
    find teams.app -type f | sort | sed 's|^|  |'
    ;;
test)
    rust_cache
    cargo test --offline -p teams-client-api -p teams-client-plugin -p teams-cli
    # What typing into a field with a form makes of it (site/js/typed.js).
    node --test tests/typed.test.cjs
    ;;
*)
    echo "usage: ./build.sh preview | preview-check | app | test" >&2
    exit 2
    ;;
esac
