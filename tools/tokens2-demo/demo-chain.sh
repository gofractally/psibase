#!/bin/bash
# A fresh local chain with the tokens2 wallet on it, to try by hand.
#
#   demo-chain.sh [port] [chain-dir]        (default 8593, /tmp/tokens2-chain-d)
#
# Boots a development chain (tools/page-load/boot-chain.sh), installs the
# node's history indexer (first, so that what the packages after it emit is
# indexed), the event socket, the wallet and the home page, points sign-up at the local
# stand-in for GitHub if it is running, and makes one token with a symbol,
# PSI, held by the account `psibank`, which the command line acts as.
# `give.sh <account>` sends an account some of it.
#
# It wipes <chain-dir> and whatever listens on <port>, and nothing else.
#   BUILD  the build directory (default ~/psibase-tokens2-build)
#   PSIBASE_HOST  the network's host name (default psibase.localhost); give each
#                 test network its own, e.g. mynet.localhost, so a browser's
#                 passkeys and cookies for one are not offered to another
set -uo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
BUILD=${BUILD:-$HOME/psibase-tokens2-build}
HOST=${PSIBASE_HOST:-psibase.localhost}
export PSIBASE_HOST=$HOST
PORT=${1:-8593}
CHAIN=${2:-/tmp/tokens2-chain-d}
export PATH=$BUILD:$BUILD/rust/release:$PATH

[ -f "$CHAIN/psinode.pid" ] && kill "$(cat "$CHAIN/psinode.pid")" 2>/dev/null
lsof -ti "tcp:$PORT" | xargs kill 2>/dev/null
sleep 2
rm -rf "$CHAIN"
bash "$HERE/../page-load/boot-chain.sh" "$BUILD" "$PORT" "$CHAIN" 2>&1 | tail -4
cd "$BUILD"
P() { ./rust/release/psibase "$@" -a "http://$HOST/" --proxy "unix:$CHAIN/socket"; }
P install --package-source share/psibase/packages --local -y XIndex XEvents 2>&1 | tail -1
P install --package-source share/psibase/packages -y Tokens2 Www 2>&1 | tail -1
# The network's bare name arrives at the landing page: it is sent to
# `homepage`, which is pointed at `www` here (gofractally/psibase#2329).
# The older home app stays where it was, at the host named after the network.
echo '[{"sender":"homepage","service":"http","method":"setRedirect","data":{"destination":"www"}}]' | P push - > /dev/null \
    || echo "the network's bare name could not be pointed at www" >&2

# Sign-up: through the local stand-in for GitHub (demo/local-node/oauth-stub.py,
# which checks nothing but gives each login one account) if it is listening,
# as on the other local chains; otherwise the development provider stays.
STUB=${STUB:-http://127.0.0.1:9911}
if curl -s -m 2 -o /dev/null "$STUB/authorize"; then
    curl -sS --cacert "$HOME/.psibase-dev-ca/ca.pem" --resolve "x-signup.$HOST:$PORT:127.0.0.1" \
        -X PUT "https://x-signup.$HOST:$PORT/config" -H "Content-Type: application/json" -o /dev/null \
        -w "sign-up through the stand-in at $STUB: %{http_code}\n" -d @- <<JSON
{"open":true,"sponsor":"signupsvc","dev_provider":false,"providers":[{"name":"github","label":"GitHub (local stand-in)",
 "client_id":"local-stub","client_secret":"local-stub-secret",
 "authorize_url":"$STUB/authorize","token_url":"$STUB/token","user_url":"$STUB/user",
 "scope":"read:user","id_field":"id","handle_field":"login","token_auth":"post"}]}
JSON
else
    echo "no stand-in at $STUB: the development provider (no identity check) stays"
fi

# What an action returned, from a pushed transaction's trace.
returned() { # <sender> <method> [field]
    python3 -c '
import json, sys
sender, method, field = sys.argv[1], sys.argv[2], (sys.argv[3] if len(sys.argv) > 3 else None)
def walk(x):
    if isinstance(x, dict):
        a = x.get("action")
        if isinstance(a, dict) and a.get("sender") == sender and a.get("method") == method and x.get("retval") is not None:
            print(x["retval"][field] if field else x["retval"]); sys.exit(0)
        for v in x.values(): walk(v)
    elif isinstance(x, list):
        for v in x: walk(v)
walk(json.load(sys.stdin))' "$@"
}
P create -i psibank 2>&1 | tail -1
TOKEN=$(echo '[{"sender":"psibank","service":"tokens2","method":"create","data":{"precision":2,"max_issued":{"value":100000000000}}}]' | P push --trace json - | returned psibank create)
NFT=$(echo '[{"sender":"symbol","service":"symbol","method":"admin_create","data":{"symbol":"psi","recipient":"psibank"}},{"sender":"psibank","service":"symbol","method":"getSymbol","data":{"symbol":"psi"}}]' | P push --trace json - | returned psibank getSymbol ownerNft)
[ -n "$TOKEN" ] && [ -n "$NFT" ] || { echo "the token or its symbol could not be made" >&2; exit 1; }
# psibank accepts the symbol's NFT, offers it to the symbol service, which
# holds it while the symbol is on the token, and mints a million.
P push - > /dev/null <<JSON || { echo "the symbol could not be put on the token" >&2; exit 1; }
[{"sender":"psibank","service":"nft","method":"debit","data":{"nftId":$NFT,"memo":""}},
 {"sender":"psibank","service":"nft","method":"credit","data":{"nft_id":$NFT,"debitor":"symbol","memo":"symbol for a token"}},
 {"sender":"psibank","service":"symbol","method":"assign","data":{"token_id":$TOKEN,"symbol":"psi"}},
 {"sender":"psibank","service":"tokens2","method":"mint","data":{"token_id":$TOKEN,"amount":{"value":100000000},"memo":""}}]
JSON
echo "$TOKEN" > "$CHAIN/psi-token"
echo "token #$TOKEN is PSI; psibank holds 1,000,000.00"
echo "open:  https://$HOST:$PORT"
echo "then:  $HERE/give.sh <your account>     (sends it 100.00 PSI)"
echo "and:   CHAIN=$CHAIN $HERE/store.sh     (a small store that is paid through the wallet)"
