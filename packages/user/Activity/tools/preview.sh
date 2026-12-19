#!/bin/sh
# The page on made-up rows (data/mock.js in place of site/js/data.js), for looking at with no network behind it.
#   tools/preview.sh <folder>     writes the page into <folder> (made if it is not there); serve that folder
# Each file is put in place whole (written beside its place, then moved over it); nothing is deleted.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
out="${1:?the folder to write the preview into}"
mkdir -p "$out/js"
put() { cp "$1" "$2.tmp" && mv "$2.tmp" "$2"; }
put "$here/site/style.css" "$out/style.css"
put "$here/site/icon.svg" "$out/icon.svg"
put "$here/site/js/ways.js" "$out/js/ways.js"
put "$here/site/js/app.js" "$out/js/app.js"
put "$here/data/mock.js" "$out/js/data.js"
# (The preview has no network: the two files the network serves are left out, and the data layer is a plain script.)
sed -e '/\/common\/preferences.js/d' -e '/modulepreload/d' -e 's|<script type="module" src="js/data.js"></script>|<script src="js/data.js"></script>|' "$here/site/index.html" > "$out/index.html.tmp"
mv "$out/index.html.tmp" "$out/index.html"
echo "preview written to $out"
