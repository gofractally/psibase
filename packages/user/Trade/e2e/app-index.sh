#!/bin/bash
# A package index that holds this tree's Trade package beside an existing
# build's packages, so that `psibase install Trade` finds it.
#
#   app-index.sh <packages-dir of an existing build> <Trade.psi> <new index dir>
#
# The new directory gets a copy of every package of the build, Trade.psi,
# and an index.json written by the tree's own make_package_index.sh.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
TREE=$(cd "$HERE/../../../.." && pwd)
FROM=${1:?usage: app-index.sh <packages-dir> <Trade.psi> <new index dir>}
PSI=${2:?Trade.psi}
OUT=${3:?new index dir}
[ ! -e "$OUT" ] || { echo "app-index.sh: $OUT exists: choose a new name or remove it yourself" >&2; exit 3; }
mkdir -p "$OUT"
NAMES=$(python3 -c 'import json,sys; print(" ".join(p["name"] for p in json.load(open(sys.argv[1])) if p["name"] != "Trade"))' "$FROM/index.json")
for name in $NAMES; do cp "$FROM/$name.psi" "$OUT/$name.psi"; done
cp "$PSI" "$OUT/Trade.psi"
bash "$TREE/make_package_index.sh" cmake "$OUT" $NAMES Trade > "$OUT/index.json"
python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); t=[p for p in d if p["name"]=="Trade"][0]; print(len(d), "packages; Trade", t["version"], "accounts", t["accounts"], "depends", [x["name"] for x in t["depends"]])' "$OUT/index.json"
