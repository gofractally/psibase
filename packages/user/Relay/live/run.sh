#!/bin/bash
# A MESSAGE EACH WAY BETWEEN THE TWO CHAINS OF two-chains.sh
# (gofractally/psibase#2448), through the carrier.
#
#   run.sh <build-dir> <work-dir>
#
# The service `rly-echo` on chain A sends a message to `rly-echo` on chain
# B, and the other way. Each chain is registered on the other with the
# proof that its producers descend from its chain id (the carrier's
# --register: THE DECISION TO TRUST THAT CHAIN'S PRODUCERS, made here by
# the account `carrier` for a demonstration). The carrier then posts each
# message's checkpoint and delivers it. What is printed is what the two
# chains' public queries say before and after.
set -euo pipefail
BUILD=$(cd "${1:?usage: run.sh <build-dir> <work-dir>}" && pwd -P)
WORK=${2:?usage: run.sh <build-dir> <work-dir>}
CA=${PSIBASE_CA:-$HOME/.psibase-dev-ca-lvh}
CARRY=${CARRY:-$BUILD/carrier-target/aarch64-apple-darwin/release/carry}
PSIBASE=$BUILD/rust/release/psibase
A=https://chaina.lvh.me:8823/
B=https://chainb.lvh.me:8825/
export RELAY_CARRIER_CA=$CA/ca.pem

# A public query of a service on a chain, with no session.
query() { # root service query
    local host=${1#https://}; host=${host%/}
    curl -sS --cacert "$CA/ca.pem" "https://$2.$host/graphql" -H 'Content-Type: application/graphql' -d "query { $3 }"
}
field() { python3 -c "import json,sys;d=json.load(sys.stdin);print(d['data']['$1'] if 'data' in d and d['data'] else d)"; }
push() { # chain-dir host json
    (cd "$BUILD" && echo "$3" | "$PSIBASE" push -a "http://$2/" --proxy "unix:$WORK/$1/socket" -)
}

ID_A=$(query $A relay chainId | field chainId)
ID_B=$(query $B relay chainId | field chainId)
echo "chain A: $ID_A"
echo "chain B: $ID_B"
[ "$ID_A" != "$ID_B" ] || { echo "the two chains have one id" >&2; exit 1; }

hex() { printf '%s' "$1" | xxd -p | tr -d '\n'; }
send() { # chain-dir host to-chain text
    push "$1" "$2" "[{\"sender\":\"carrier\",\"service\":\"rly-echo\",\"method\":\"send\",\"data\":{\"toChain\":\"$3\",\"toService\":\"rly-echo\",\"payload\":\"$(hex "$4")\"}}]"
}

echo "== sending"
send a chaina.lvh.me "$ID_B" "hello from chain A"
send b chainb.lvh.me "$ID_A" "hello from chain B"
echo "A has sent to B: $(query $A relay "sent(toChain: \"$ID_B\")" | field sent)"
echo "B has sent to A: $(query $B relay "sent(toChain: \"$ID_A\")" | field sent)"

echo "== carrying A -> B (registers chain A on chain B if it is not)"
for _ in $(seq 1 40); do
    "$CARRY" $A $B --as carrier --register chaina --once || true
    NEXT=$(query $B relay "chains { chain nextSeq }" | python3 -c "import json,sys;print(next((c['nextSeq'] for c in json.load(sys.stdin)['data']['chains'] if c['chain']=='$ID_A'),'0'))")
    [ "$NEXT" != "0" ] && break
    sleep 3
done
echo "== carrying B -> A"
for _ in $(seq 1 40); do
    "$CARRY" $B $A --as carrier --register chainb --once || true
    NEXT=$(query $A relay "chains { chain nextSeq }" | python3 -c "import json,sys;print(next((c['nextSeq'] for c in json.load(sys.stdin)['data']['chains'] if c['chain']=='$ID_B'),'0'))")
    [ "$NEXT" != "0" ] && break
    sleep 3
done

echo "== what the chains hold"
echo "B's channels: $(query $B relay 'chains { channel chain name consensus changes endorsed anyOneProducer descentProven nextSeq }')"
echo "A's channels: $(query $A relay 'chains { channel chain name consensus changes endorsed anyOneProducer descentProven nextSeq }')"
