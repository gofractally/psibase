#!/bin/sh
# Builds Teams inside this directory. Nothing outside it is needed for the
# pages: they are plain HTML, CSS and JavaScript, with no bundler.
#
#   ./build.sh preview   the pages on made-up data, for looking at with no
#                        network behind them: preview/ (serve it with
#                        tools/serve.py)
#   ./build.sh preview-check   the same, in preview-check/, to walk first
#   ./build.sh app       the folder to deploy to the app's account: teams.app/
#   ./build.sh test      the client plugin's tests (no node needed)
#
# WHERE THE DATA COMES FROM IS CHOSEN HERE, ONCE, AT BUILD TIME: the page
# loads js/data.js and nothing else, and this script decides which file
# that is (data/mock.js for the preview). The page has no second path.
set -eu
cd "$(dirname "$0")"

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
    for file in index.html style.css icon.svg manifest.webmanifest js/app.js; do put "site/$file" "$out/$file"; done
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
    # The folder to deploy: the pages on the client plugin, the plugin, and
    # what the store reads. Needs cargo with the target wasm32-wasip1.
    cargo build --offline --release --target wasm32-wasip1 -p teams-client-plugin
    pages teams.app/site data/plugin.js
    node tools/app-folder.mjs "${CARGO_TARGET_DIR:-target}/wasm32-wasip1/release/teams_client_plugin.wasm" teams.app
    echo "Built teams.app/:"
    find teams.app -type f | sort | sed 's|^|  |'
    ;;
test)
    cargo test --offline -p teams-client-plugin
    ;;
*)
    echo "usage: ./build.sh preview | preview-check | app | test" >&2
    exit 2
    ;;
esac
