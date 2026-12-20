#!/bin/sh
# Teams' own small loop, inside this directory. The pages (site/) are plain
# HTML, CSS and JavaScript with no bundler, so nothing here is needed to
# PACKAGE the app: the network's build does that (packages/user/Teams is a
# package: `Teams.psi`, `psibase install Teams`; its site is site/, the
# client plugin and the terminal view the build puts in client-plugin/dist,
# site-settings/ and listing/).
#
#   ./build.sh preview   the pages on made-up data (data/mock.js in place of
#                        site/js/data.js), for looking at with no network
#                        behind them: preview/ (serve it with tools/serve.py)
#   ./build.sh preview-check   the same, in preview-check/, to walk first
#                        (tests/preview.mjs)
#   ./build.sh test      the client plugin's and the terminal view's tests,
#                        and the pages' decisions under node (no chain needed)
#
# WHERE THE DATA COMES FROM: the page loads js/data.js and nothing else. In
# the package that is the layer on the client plugin; the preview puts the
# made-up one in its place. The page has no second path.
set -eu
cd "$(dirname "$0")"

# Rust builds go through sccache where there is one (the shared cache of
# this machine's builds); without it they build as cargo builds. The build
# folder is the workspace's own (../target): one named by CARGO_TARGET_DIR was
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
    case "$out" in preview | preview-check) ;; *) echo "build.sh: not a directory this script makes: $out" >&2; exit 1 ;; esac
    for file in index.html style.css icon.svg apple-touch-icon.png icon-192.png icon-512.png manifest.webmanifest js/typed.js js/ways.js js/rows.js js/app.js; do put "site/$file" "$out/$file"; done
    put "$layer" "$out/js/data.js"
}
# The preview: the pages on made-up data, and what a network serves at
# /common/preferences.js and /common/common-lib.js, stood in for.
preview() {
    pages "$1" data/mock.js
    put preview-parts/preferences.js "$1/common/preferences.js"
    put preview-parts/preview.css "$1/common/preview.css"
    put preview-parts/common-lib.js "$1/common/common-lib.js"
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
test)
    rust_cache
    # (For this computer, not for wasm: the workspace's own default is the chain's target.)
    (cd .. && cargo test --offline --target "$(rustc -vV | sed -n 's/^host: //p')" -p teams-client-api -p teams-client-plugin -p teams-cli-view)
    # What typing into a field with a form makes of it (site/js/typed.js); where the page is, what a refusal
    # says, what the page tells the plugin of the person's reading and where it opens (site/js/ways.js,
    # site/js/data.js); what the pages and the package say of themselves (tests/site.test.cjs); what Home
    # shows of the app's badge, from what the plugin was played to say (tests/badge.test.mjs: the pages'
    # library is TypeScript, which node reads from 22.18 on); and what the page draws of a message whose time is
    # no date, of a row that cannot be drawn and of a conversation that is not there (tests/rows.test.cjs: the
    # page as it is, in a small stand-in for the browser's document).
    node --test tests/typed.test.cjs tests/ways.test.cjs tests/site.test.cjs tests/badge.test.mjs tests/rows.test.cjs
    ;;
*)
    echo "usage: ./build.sh preview | preview-check | test" >&2
    exit 2
    ;;
esac
