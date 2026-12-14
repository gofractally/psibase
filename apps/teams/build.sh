#!/bin/sh
# Builds Teams inside this directory. Nothing outside it is needed for the
# pages: they are plain HTML, CSS and JavaScript, with no bundler.
#
#   ./build.sh preview   the pages on made-up data, for looking at with no
#                        network behind them: preview/ (serve it with
#                        tools/serve.py)
#
# WHERE THE DATA COMES FROM IS CHOSEN HERE, ONCE, AT BUILD TIME: the page
# loads js/data.js and nothing else, and this script decides which file
# that is (data/mock.js for the preview). The page has no second path.
set -eu
cd "$(dirname "$0")"

# Puts the pages and one data layer into the directory named (made new).
pages() {
    out=$1
    layer=$2
    case "$out" in preview | teams.app/site) ;; *) echo "build.sh: not a directory this script makes: $out" >&2; exit 1 ;; esac
    mkdir -p "$out/js"
    cp site/index.html site/style.css site/icon.svg site/manifest.webmanifest "$out/"
    cp site/js/app.js "$out/js/app.js"
    cp "$layer" "$out/js/data.js"
}

case "${1:-}" in
preview)
    pages preview data/mock.js
    # What a network serves at /common/preferences.js, stood in for.
    mkdir -p preview/common
    cp preview-parts/preferences.js preview-parts/preview.css preview/common/
    echo "Built preview/ (made-up data). Serve it:"
    echo "  python3 tools/serve.py --dir preview --cert <cert.pem> --key <key.pem> --port 8861"
    ;;
*)
    echo "usage: ./build.sh preview" >&2
    exit 2
    ;;
esac
