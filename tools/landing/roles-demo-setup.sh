#!/bin/bash
# roles-demo-setup.sh <psibase> <socket> <host> <keys-dir>
#
# The cast of the roles demo (notes/roles/auth-plugin-contract.md) on a chain that has Roles and MultiAuth
# installed (psibase install … Roles MultiAuth) and was booted without a boot key (a scratch chain):
#
#   alice, bob, carol, dave, erin   people under auth-sig, each with a key of its own. The private keys are
#                                   written to <keys-dir>/<name>.pem (PKCS #8, secp256k1; made here if absent; <name>.pub beside it):
#                                   SCRATCH KEYS, for a walk to sign with and to import at the sign-in page.
#   printer                         who is paid in the story (auth-sig, key in <keys-dir>/printer.pem)
#   franksons, harborcoop           two more members of the union (auth-sig, keys as above)
#   lholdings                       under auth-multi: 2 of larimerllc and carol approve (a shared account among
#                                   the approvers of a shared account). ("larimerholdings" does not fit the
#                                   chain's 64-bit names.)
#   larimerllc                      under auth-multi: 2 of alice, bob, carol approve. (The cast's "larimer-llc"
#                                   is not an account name: it does not fit the chain's 64-bit names.)
#
# Every account ACCEPTS the network token and lets what is sent to it land (tokens::accept, setState): an
# account that has not is paid nothing into its balance (what is sent to it waits), and its first payment
# fails with "insufficient balance". A role account does it in the set-up transaction, while it is still its
# own; afterwards only its members could, by its rule.
#
# Each account gets fuel (it pays for its own transactions; larimerllc for its unsigned sends) and tokens.
# auth-multi tells the registry (`roles`) who may act as larimerllc (refresh).
#   tradeunion                      under union-vote (where that service is installed; else left out): votes
#                                   larimerllc 12, dave 20, erin 16, franksons 6, harborcoop 6 (60 in all; a motion
#                                   passes with more than half); a motion is open for 3 days. (The cast's
#                                   "trade-union" is not an account name either.) 50,000 psi of funds (each walk pays 500).
#
# Run again any time: what exists is left as it is. Nothing is deleted.
set -euo pipefail
USAGE="usage: roles-demo-setup.sh <psibase> <socket> <host> <keys-dir>"
CLI=${1:?$USAGE}; SOCKET=${2:?$USAGE}; HOSTN=${3:?$USAGE}; KEYS=${4:?$USAGE}
[ -S "$SOCKET" ] || { echo "no node socket at $SOCKET" >&2; exit 1; }
mkdir -p "$KEYS"
P() { local sub=$1; shift; "$CLI" "$sub" "$@" -a "http://$HOSTN/" --proxy "unix:$SOCKET"; }
exists() {
    curl -sS -m 10 --unix-socket "$SOCKET" -H "Content-Type: application/json" \
        -d "{\"query\":\"{ getAccount(accountName: \\\"$1\\\") { accountNum authService } }\"}" "http://accounts.$HOSTN/graphql" \
        | python3 -c 'import json,sys; a=json.load(sys.stdin)["data"]["getAccount"]; print(a["authService"] if a else "")'
}
push() { P push - > /dev/null; }

TOKEN=$(echo '[{"sender":"prod","service":"genesis","method":"get_token","data":{}}]' | P push --trace json - 2>/dev/null | python3 -c '
import json, sys
def walk(x):
    if isinstance(x, dict):
        a = x.get("action")
        if isinstance(a, dict) and a.get("method") == "get_token" and x.get("retval") is not None:
            print(x["retval"]); raise SystemExit
        for v in x.values(): walk(v)
    elif isinstance(x, list):
        for v in x: walk(v)
walk(json.load(sys.stdin))')
[ -n "$TOKEN" ] || { echo "the chain has no network token: no fuel and no funds given" >&2; exit 1; }
give() { # account, kind (31 fuel at vserver, 0 the account's own balance), amount, memo
    local trustee=$1; [ "$2" = 31 ] && trustee=vserver
    printf '[{"sender":"prod","service":"tokens","method":"transfer","data":{"token_id":%s,"from":{"trustee":"prod","beneficiary":"prod","kind":0,"tag":"0"},"to":{"trustee":"%s","beneficiary":"%s","kind":%s,"tag":"0"},"amount":{"value":%s},"memo":"%s","data":"","flags":0,"terms":0}}]' \
        "$TOKEN" "$trustee" "$1" "$2" "$3" "$4" | push
}

lands() { # account: 1 when a transfer of the token to its balance would land (2: it would wait)
    printf '[{"sender":"prod","service":"tokens","method":"canReceive","data":{"token_id":%s,"from":{"trustee":"prod","beneficiary":"prod","kind":0,"tag":"0"},"to":{"trustee":"%s","beneficiary":"%s","kind":0,"tag":"0"}}}]' "$TOKEN" "$1" "$1" \
        | P push --trace json - 2>/dev/null | python3 -c '
import json, sys
def walk(x):
    if isinstance(x, dict):
        a = x.get("action")
        if isinstance(a, dict) and a.get("method") == "canReceive" and x.get("retval") is not None:
            print(x["retval"]); raise SystemExit
        for v in x.values(): walk(v)
    elif isinstance(x, list):
        for v in x: walk(v)
walk(json.load(sys.stdin))'
}
opens() { # account: the two actions by which it accepts the token and lets what is sent to it land
    printf '{"sender":"%s","service":"tokens","method":"accept","data":{"token_id":%s}},{"sender":"%s","service":"tokens","method":"setState","data":{"token_id":%s,"state":1}}' "$1" "$TOKEN" "$1" "$TOKEN"
}

PEOPLE="alice bob carol dave erin printer franksons harborcoop"
for a in $PEOPLE; do
    [ -f "$KEYS/$a.pem" ] || "$CLI" key generate --pem -o "$KEYS/$a.pem" > /dev/null
    [ -f "$KEYS/$a.pub" ] || openssl pkey -in "$KEYS/$a.pem" -pubout -out "$KEYS/$a.pub"
    case "$(exists "$a")" in
        "") P create "$a" -k "$KEYS/$a.pub" > /dev/null; echo "$a: made, under $(exists "$a")";;
        # (An account somebody made without a key: it takes this key.)
        auth-any) give "$a" 31 "${DEMO_FUEL:-10000000}" "fuel for the roles demo"; P modify "$a" -k "$KEYS/$a.pub" > /dev/null; echo "$a: given its key, under $(exists "$a")";;
        *) echo "$a: exists, under $(exists "$a")";;
    esac
    if [ "$(lands "$a")" != 1 ]; then
        give "$a" 31 "${DEMO_FUEL:-10000000}" "fuel for the roles demo"
        echo "[$(opens "$a")]" | P push -s "$KEYS/$a.pem" - > /dev/null
    fi
done

if [ -z "$(exists larimerllc)" ]; then
    P create -i larimerllc > /dev/null
fi
if [ "$(exists larimerllc)" != auth-multi ]; then
    give larimerllc 31 "${DEMO_FUEL:-10000000}" "fuel for the roles demo"
    m() { printf '{"account":"%s","key":null,"level":3,"label":""}' "$1"; }
    cat <<JSON | push
[$(opens larimerllc),
 {"sender":"larimerllc","service":"auth-multi","method":"setRecord","data":{"account":"larimerllc",
  "members":[$(m alice),$(m bob),$(m carol)],"needed":2,"control":2,"public":false,"lifetime":604800}},
 {"sender":"larimerllc","service":"accounts","method":"setAuthServ","data":{"authService":"auth-multi"}}]
JSON
fi
echo "larimerllc: under $(exists larimerllc)"

# lholdings: a shared account one of whose two approvers is itself a shared account (the same service on
# both rungs): 2 of larimerllc and carol.
if [ -z "$(exists lholdings)" ]; then
    P create -i lholdings > /dev/null
fi
if [ "$(exists lholdings)" != auth-multi ]; then
    give lholdings 31 "${DEMO_FUEL:-10000000}" "fuel for the roles demo"
    m() { printf '{"account":"%s","key":null,"level":3,"label":""}' "$1"; }
    cat <<JSON | push
[$(opens lholdings),
 {"sender":"lholdings","service":"auth-multi","method":"setRecord","data":{"account":"lholdings",
  "members":[$(m larimerllc),$(m carol)],"needed":2,"control":2,"public":false,"lifetime":604800}},
 {"sender":"lholdings","service":"accounts","method":"setAuthServ","data":{"authService":"auth-multi"}}]
JSON
fi
echo "lholdings: under $(exists lholdings)"

UNION=""
if [ -n "$(exists union-vote)" ]; then
    UNION=tradeunion
    [ -n "$(exists tradeunion)" ] || P create -i tradeunion > /dev/null
    if [ "$(exists tradeunion)" != union-vote ]; then
        give tradeunion 31 "${DEMO_FUEL:-10000000}" "fuel for the roles demo"
        v() { printf '{"account":"%s","votes":%s}' "$1" "$2"; }
        cat <<JSON | push
[$(opens tradeunion),
 {"sender":"tradeunion","service":"union-vote","method":"setUnion","data":{"account":"tradeunion",
  "members":[$(v larimerllc 12),$(v dave 20),$(v erin 16),$(v franksons 6),$(v harborcoop 6)],"period":${DEMO_PERIOD:-259200}}},
 {"sender":"tradeunion","service":"accounts","method":"setAuthServ","data":{"authService":"union-vote"}}]
JSON
        printf '[{"sender":"dave","service":"union-vote","method":"refresh","data":{"account":"tradeunion"}}]' | P push -s "$KEYS/dave.pem" - > /dev/null
        give tradeunion 0 "${DEMO_UNION_FUNDS:-500000000}" "funds for the roles demo"
    fi
    echo "tradeunion: under $(exists tradeunion)"
else
    echo "tradeunion: left out (the service union-vote is not installed)"
fi

for a in $PEOPLE larimerllc lholdings $UNION; do
    give "$a" 31 "${DEMO_FUEL:-10000000}" "fuel for the roles demo"
    give "$a" 0 "${DEMO_FUNDS:-10000000}" "funds for the roles demo"
done
echo "fuel and funds given (token $TOKEN)"

# The registry is told who may act as larimerllc (anybody may send it; alice signs).
printf '[{"sender":"alice","service":"auth-multi","method":"refresh","data":{"account":"larimerllc"}}]' | P push -s "$KEYS/alice.pem" - > /dev/null
printf '[{"sender":"alice","service":"auth-multi","method":"refresh","data":{"account":"lholdings"}}]' | P push -s "$KEYS/alice.pem" - > /dev/null
echo "the registry is told who may act as larimerllc and as lholdings"
for a in larimerllc lholdings $UNION; do
    [ "$(lands "$a")" = 1 ] || echo "NOTE: $a has not accepted the token: what is sent to it waits. Its members must send tokens::accept and setState by its own rule." >&2
done
