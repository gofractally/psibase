#!/bin/bash
# A chain on which the store lists the network's own apps that are
# installed as packages (gofractally/psibase#2524): one Rust node, the
# development set (which has the Terminal, Files, Profile and the dock),
# the App Store installed on top, and each folder of ../listings/ whose
# account is on the chain uploaded to that account's files and listed.
#
#   own-apps-chain.sh <build-dir> <port> <chain-dir>
#
# Environment: PSIBASE_HOST (the network's name, of this run's own, e.g.
# storeapps.localhost), PSIBASE_CA (the developer CA that signs it).
#
# The boot is tools/apps-demo/demo-chain.sh (tools/page-load/boot-chain.sh),
# with its refusals. It stops no process and removes nothing; the node
# keeps running, its PID is in <chain-dir>/psinode.pid.
#
# A listing that the store refuses is SAID (one line each, "NOT LISTED")
# and the script goes on, so that the browser walk can show what a person
# then sees (ui/e2e/own-apps.mjs); it ends with 1 if any was refused.
set -uo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
TREE=$(cd "$HERE/../../../.." && pwd)
BUILD=${1:?usage: own-apps-chain.sh <build-dir> <port> <chain-dir>}
PORT=${2:?usage: own-apps-chain.sh <build-dir> <port> <chain-dir>}
DIR=${3:?usage: own-apps-chain.sh <build-dir> <port> <chain-dir>}
export PSIBASE_HOST=${PSIBASE_HOST:?PSIBASE_HOST} PSIBASE_CA=${PSIBASE_CA:?PSIBASE_CA}
bash "$TREE/tools/apps-demo/demo-chain.sh" "$BUILD" "$PORT" "$DIR" || exit 1
P() { "$BUILD/rust/release/psibase" "$@" -a "http://$PSIBASE_HOST/" --proxy "unix:$DIR/socket"; }
P install --package-source "$BUILD/share/psibase/packages" -y AppStore > "$DIR/install-appstore.log" 2>&1 || { echo "installing AppStore failed; see $DIR/install-appstore.log" >&2; exit 1; }
echo "store: https://appstore.$PSIBASE_HOST:$PORT/"
REFUSED=0
# The accounts of the packages this chain has installed: a listing folder is
# for an account some package installs.
P list --installed > "$DIR/installed.log" 2>&1 || { echo "cannot ask what is installed; see $DIR/installed.log" >&2; exit 1; }
ACCOUNTS=$(python3 - "$BUILD/share/psibase/packages" "$DIR/installed.log" <<'PY'
import json, sys, zipfile
installed = {line.split()[0] for line in open(sys.argv[2]) if line.strip()}
for name in sorted(installed):
    try:
        with zipfile.ZipFile(f"{sys.argv[1]}/{name}.psi") as package:
            names = package.namelist()
            # (An account the package has code or pages for: a package of reserved names has neither.)
            print(*[a for a in json.loads(package.read("meta.json"))["accounts"] if any(n.startswith((f"service/{a}.", f"site/{a}/", f"data/{a}/")) for n in names)])
    except (OSError, KeyError):
        pass
PY
)
for folder in "$HERE"/../listings/*/; do
    app=$(basename "$folder")
    log="$DIR/listing-$app.log"
    if ! echo "$ACCOUNTS" | tr ' ' '\n' | grep -qx "$app"; then
        echo "       $app: not on this chain"
        continue
    fi
    bash "$TREE/tools/apps-demo/fuel.sh" "$BUILD" "$DIR" "$app" > "$log" 2>&1
    if P files upload "$folder" -S "$app" --to /listing >> "$log" 2>&1 && P files list "$folder" -S "$app" --to /listing >> "$log" 2>&1; then
        echo "       $(tail -1 "$log")"
    else
        echo "NOT LISTED $app: $(grep -v '^$' "$log" | tail -1 | cut -c1-200)"
        REFUSED=1
    fi
done
exit $REFUSED
