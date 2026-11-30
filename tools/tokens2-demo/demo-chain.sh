#!/bin/bash
# A fresh local chain with the tokens2 wallet on it, to try by hand.
#
#   demo-chain.sh [port] [chain-dir]        (default 8593, /tmp/tokens2-chain-d)
#
# Boots a development chain (tools/page-load/boot-chain.sh), installs the
# event socket, the wallet and the home page, gives it the sign-up provider
# of the chain named by PROVIDER_FROM (a port; default 8573) if one is
# running, and makes one token with a symbol, PSI, held by the account
# `psibank`, which the command line acts as. `give.sh <account>` sends an
# account some of it.
#
# It wipes <chain-dir> and whatever listens on <port>, and nothing else.
#   BUILD  the build directory (default ~/psibase-tokens2-build)
set -uo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
BUILD=${BUILD:-$HOME/psibase-tokens2-build}
PORT=${1:-8593}
CHAIN=${2:-/tmp/tokens2-chain-d}
PROVIDER_FROM=${PROVIDER_FROM:-8573}
[ "$PORT" = "$PROVIDER_FROM" ] && { echo "$PORT is the chain the provider is copied from" >&2; exit 1; }
export PATH=$BUILD:$BUILD/rust/release:$PATH

[ -f "$CHAIN/psinode.pid" ] && kill "$(cat "$CHAIN/psinode.pid")" 2>/dev/null
lsof -ti "tcp:$PORT" | xargs kill 2>/dev/null
sleep 2
rm -rf "$CHAIN"
bash "$HERE/../page-load/boot-chain.sh" "$BUILD" "$PORT" "$CHAIN" 2>&1 | tail -4
cd "$BUILD"
P() { ./rust/release/psibase "$@" -a http://psibase.localhost/ --proxy "unix:$CHAIN/socket"; }
P install --package-source share/psibase/packages --local -y XEvents 2>&1 | tail -1
P install --package-source share/psibase/packages -y Tokens2 Www 2>&1 | tail -1

# The sign-up provider of the other chain (a stand-in for GitHub, or the
# real one), so that signing up here is what it is there.
CA=$HOME/.psibase-dev-ca/ca.pem
other="https://x-signup.psibase.localhost:$PROVIDER_FROM"
if curl -sS -m 5 --cacert "$CA" --resolve "x-signup.psibase.localhost:$PROVIDER_FROM:127.0.0.1" "$other/config" -o "$CHAIN/signup-config.json" 2>/dev/null; then
    curl -sS --cacert "$CA" --resolve "x-signup.psibase.localhost:$PORT:127.0.0.1" -X PUT "https://x-signup.psibase.localhost:$PORT/config" \
        -H "Content-Type: application/json" --data-binary "@$CHAIN/signup-config.json" -o /dev/null -w "sign-up provider copied from $PROVIDER_FROM: %{http_code}\n"
    rm -f "$CHAIN/signup-config.json"
else
    echo "no chain on $PROVIDER_FROM: the development provider (no identity check) stays"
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
TOKEN=$(echo '[{"sender":"psibank","service":"tokens2","method":"create","data":{"precision":2,"max_issued":100000000000}}]' | P push --trace json - | returned psibank create)
NFT=$(echo '[{"sender":"symbol","service":"symbol","method":"admin_create","data":{"symbol":"psi","recipient":"psibank"}},{"sender":"psibank","service":"symbol","method":"getSymbol","data":{"symbol":"psi"}}]' | P push --trace json - | returned psibank getSymbol ownerNft)
[ -n "$TOKEN" ] && [ -n "$NFT" ] || { echo "the token or its symbol could not be made" >&2; exit 1; }
# psibank accepts the symbol's NFT, offers it to the symbol service, which
# holds it while the symbol is on the token, and mints a million.
P push - > /dev/null <<JSON || { echo "the symbol could not be put on the token" >&2; exit 1; }
[{"sender":"psibank","service":"nft","method":"debit","data":{"nftId":$NFT,"memo":""}},
 {"sender":"psibank","service":"nft","method":"credit","data":{"nft_id":$NFT,"debitor":"symbol","memo":"symbol for a token"}},
 {"sender":"psibank","service":"symbol","method":"assign","data":{"token_id":$TOKEN,"symbol":"psi"}},
 {"sender":"psibank","service":"tokens2","method":"mint","data":{"token_id":$TOKEN,"amount":100000000,"memo":""}}]
JSON
echo "$TOKEN" > "$CHAIN/psi-token"
echo "token #$TOKEN is PSI; psibank holds 1,000,000.00"
echo "open:  https://www.psibase.localhost:$PORT"
echo "then:  $HERE/give.sh <your account>     (sends it 100.00 PSI)"
