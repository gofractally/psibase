#!/bin/bash
# THE SAME VIEW FILES IN BOTH HOSTS (gofractally/psibase#2439): runs each
# app's terminal view in `clpsi`, from the app's own site on a running
# chain (no --dev), and says the SHA-256 of the file clpsi ran. The browser
# test (../ui/e2e/terminal.mjs) holds the web terminal to the same site
# file; this is clpsi's side of it, on the same chain.
#
#   both-hosts.sh <build-dir> <port> <chain-dir> <clpsi>
#
# Environment: PSIBASE_HOST, PSIBASE_CA (as for demo-chain.sh); WORK, where
# clpsi's home for this run goes (default /tmp/cli-web/both-hosts).
#
# It makes one account (its key in a clpsi vault of this run's own, under
# the passphrase "demo"), has it funded as a sign-up is, and opens each
# view headless. Every check prints "ok" or "FAIL"; the exit code says.
set -euo pipefail
BUILD=${1:?usage: both-hosts.sh <build-dir> <port> <chain-dir> <clpsi>}
PORT=${2:?port}
DIR=${3:?chain-dir}
CLPSI=${4:?clpsi}
HOST=${PSIBASE_HOST:?PSIBASE_HOST}
CA=${PSIBASE_CA:?PSIBASE_CA}
WORK=${WORK:-/tmp/cli-web/both-hosts}
NAME=${NAME:-bh$(python3 -c "import random,string;print(''.join(random.choice(string.ascii_lowercase) for _ in range(6)))")}
export CLPSI_HOME="$WORK/home-$NAME" CLPSI_PASSPHRASE=demo CLPSI_PASSPHRASE_STORE=file CLPSI_PRIVATE=1
mkdir -p "$WORK"
NODE=(-a "https://$HOST:$PORT" --cacert "$CA/ca.pem")
P() { "$BUILD/rust/release/psibase" "$@" -a "http://$HOST/" --proxy "unix:$DIR/socket"; }

"$CLPSI" "${NODE[@]}" key generate "$NAME" > "$WORK/$NAME.pub"
P create -k "$WORK/$NAME.pub" "$NAME" > "$WORK/$NAME.create.log" 2>&1
# (Fuel for it from the treasury, and 100 PSI a producer releases from what genesis holds, which wait for it.)
echo "[{\"sender\":\"prod\",\"service\":\"tokens\",\"method\":\"transfer\",\"data\":{\"token_id\":1,\"from\":{\"trustee\":\"prod\",\"beneficiary\":\"prod\",\"kind\":0,\"tag\":\"\"},\"to\":{\"trustee\":\"vserver\",\"beneficiary\":\"$NAME\",\"kind\":31,\"tag\":\"\"},\"amount\":{\"value\":1000000},\"memo\":\"fuel\",\"data\":\"\",\"flags\":0,\"terms\":0}},{\"sender\":\"prod\",\"service\":\"genesis\",\"method\":\"release\",\"data\":{\"to\":\"$NAME\",\"amount\":{\"value\":1000000}}}]" | P push - > "$WORK/$NAME.welcome.log" 2>&1
"$CLPSI" "${NODE[@]}" login "$NAME" > /dev/null
echo "account: $NAME (clpsi home $CLPSI_HOME)"

failed=0
# app, its package, what its screen must show (clpsi's --keys: `_` is a space)
while read -r app package marker; do
    # The file as the app's package put it on the app's site (a site's files are given to who is signed in).
    # (Under `site/` for an app whose site is kept in Files, `data/` for one in `sites`.)
    psi="$BUILD/share/psibase/packages/$package.psi"
    name="data/$app/cli/cli.wasm"
    names=$(unzip -Z1 "$psi")
    if grep -qx "site/$app/cli/cli.wasm" <<< "$names"; then name="site/$app/cli/cli.wasm"; fi
    # A site kept in Files carries a file that compresses as `<name>.br` (its Brotli stream) and serves it so;
    # the file clpsi runs, and keeps by its hash, is what that decodes to.
    if grep -qx "site/$app/cli/cli.wasm.br" <<< "$names"; then
        site=$(unzip -p "$psi" "site/$app/cli/cli.wasm.br" | node -e 'const c=[];process.stdin.on("data",d=>c.push(d)).on("end",()=>process.stdout.write(require("zlib").brotliDecompressSync(Buffer.concat(c))))' | shasum -a 256 | cut -d' ' -f1)
    else
        site=$(unzip -p "$psi" "$name" | shasum -a 256 | cut -d' ' -f1)
    fi
    out="$WORK/$NAME.$app.screen"
    if "$CLPSI" "${NODE[@]}" open "$app" --headless --size 110x30 --keys "until:$marker dump" > "$out" 2> "$out.err" && grep -q "$(echo "$marker" | tr _ ' ')" "$out"; then
        # clpsi keeps what it ran by the hash of the file (`cache/<sha256>.cwasm`).
        if [ -e "$CLPSI_HOME/cache/$site.cwasm" ]; then
            echo "ok   $app: its view ran in clpsi and shows \"$(echo "$marker" | tr _ ' ')\"; the file is the site's, sha256 $site"
        else
            echo "FAIL $app: clpsi did not run the site's file (sha256 $site is not in its cache)"; failed=1
        fi
    else
        echo "FAIL $app: clpsi does not show \"$(echo "$marker" | tr _ ' ')\" (see $out, $out.err)"; failed=1
    fi
done <<'APPS'
tokens Tokens PSI
vserver VirtualServer Your_resources
profiles Profiles Your_profile
ipfs Ipfs upload
www Www Your_apps
APPS
exit $failed
