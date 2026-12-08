#!/bin/bash
# A MESSAGE EACH WAY BETWEEN THE TWO CHAINS OF two-chains.sh
# (gofractally/psibase#2448), through the carrier program.
#
#   run.sh <build-dir> <work-dir>
#
# relay is given the HASH of a body, never the body. The service
# `rly-echo` on each chain sends a message to `rly-echo` on the other and
# keeps the body, which it answers to anyone (`relayBody`). Each chain is
# registered on the other with the proof that its producers descend from
# its chain id (the carrier's --register: THE DECISION TO TRUST THAT
# CHAIN'S PRODUCERS, made here by the account `carrier` for a
# demonstration), and `rly-echo` declares that channel as the one it
# listens on. The carrier then has each message received: it posts
# `rly-echo.receive(channel, checkpoint, events, record, body)` with the
# proof beside the transaction, and rly-echo checks the body against the
# record's hash. What is printed is what the carrier says and what the two
# chains' public queries say.
#
# Shown as well: a second carry that finds nothing to do; a receive with a
# wrong body, refused by the receiving service, and the true one accepted
# after it; and a void of a message that has not expired, refused by
# relay. (A message lives a day at least: its expiry, the void and the
# notice are shown on tester chains, `cargo-psibase test -p rly-echo`.)
set -euo pipefail
BUILD=$(cd "${1:?usage: run.sh <build-dir> <work-dir>}" && pwd -P)
WORK=${2:?usage: run.sh <build-dir> <work-dir>}
CA=${PSIBASE_CA:-$HOME/.psibase-dev-ca-lvh}
CARRY=${CARRY:-$BUILD/carrier-target/aarch64-apple-darwin/release/carry}
PSIBASE=$BUILD/rust/release/psibase
HOST_A=${HOST_A:-rlya.lvh.me}; HOST_B=${HOST_B:-rlyb.lvh.me}
A=https://$HOST_A:${PORT_A:-8827}/
B=https://$HOST_B:${PORT_B:-8829}/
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
hex() { printf '%s' "$1" | xxd -p | tr -d '\n'; }
send() { # chain-dir host to-chain text: rly-echo sends, and keeps the body
    push "$1" "$2" "[{\"sender\":\"carrier\",\"service\":\"rly-echo\",\"method\":\"send\",\"data\":{\"toChain\":\"$3\",\"toService\":\"rly-echo\",\"body\":\"$(hex "$4")\",\"days\":1}}]"
}
channel_of() { # root chain-id: the channel that root holds for the chain
    query "$1" relay "chains { channel chain }" | python3 -c "
import json,sys
rows=[c for c in json.load(sys.stdin)['data']['chains'] if c['chain']=='$2']
print(rows[0]['channel'] if rows else '')"
}
carry() { "$CARRY" "$@" --as carrier --once || true; }

ID_A=$(query $A relay chainId | field chainId)
ID_B=$(query $B relay chainId | field chainId)
echo "chain A: $ID_A"
echo "chain B: $ID_B"
[ "$ID_A" != "$ID_B" ] || { echo "the two chains have one id" >&2; exit 1; }
echo "times on B: $(query $B relay 'times { now voidWindow maxDays clockMargin }')"

echo "== each chain is registered on the other, and rly-echo declares its channel"
ON_B=$(channel_of $B "$ID_A"); ON_A=$(channel_of $A "$ID_B")
[ -n "$ON_B" ] || { "$CARRY" $A $B --as carrier --register chaina --once || true; ON_B=$(channel_of $B "$ID_A"); }
[ -n "$ON_A" ] || { "$CARRY" $B $A --as carrier --register chainb --once || true; ON_A=$(channel_of $A "$ID_B"); }
push b $HOST_B "[{\"sender\":\"carrier\",\"service\":\"rly-echo\",\"method\":\"listen\",\"data\":{\"fromChain\":\"$ID_A\",\"channel\":\"$ON_B\"}}]"
push a $HOST_A "[{\"sender\":\"carrier\",\"service\":\"rly-echo\",\"method\":\"listen\",\"data\":{\"fromChain\":\"$ID_B\",\"channel\":\"$ON_A\"}}]"
echo "rly-echo on B listens to A on: $(query $B relay "listening(service: \"rly-echo\", chain: \"$ID_A\")" | field listening)"
echo "rly-echo on A listens to B on: $(query $A relay "listening(service: \"rly-echo\", chain: \"$ID_B\")" | field listening)"

echo "== sending"
SEQ_AB=$(query $A relay "sent(toChain: \"$ID_B\")" | field sent)
SEQ_BA=$(query $B relay "sent(toChain: \"$ID_A\")" | field sent)
send a $HOST_A "$ID_B" "hello from chain A, message $SEQ_AB"
send b $HOST_B "$ID_A" "hello from chain B, message $SEQ_BA"
echo "the body rly-echo on A keeps for message $SEQ_AB: $(query $A rly-echo "relayBody(toChain: \"$ID_B\", seq: \"$SEQ_AB\")" | field relayBody | xxd -r -p)"

processed() { # root channel seq
    query "$1" relay "processed(channel: \"$2\", seq: \"$3\") { processed voided }" | python3 -c "import json,sys;print(json.load(sys.stdin)['data']['processed']['processed'])"
}
echo "== carrying A -> B, first with a WRONG BODY (rly-echo refuses it), then as it is"
for _ in $(seq 1 40); do
    OUT=$("$CARRY" $A $B --as carrier --once --from-seq "$SEQ_AB" --demonstrate wrong-body 2>&1 || true)
    echo "$OUT" | grep -q "not received" && { echo "$OUT"; break; }
    sleep 3
done
echo "message $SEQ_AB on B after the wrong body: processed $(processed $B "$ON_B" "$SEQ_AB")"
carry $A $B --from-seq "$SEQ_AB"
echo "message $SEQ_AB on B: processed $(processed $B "$ON_B" "$SEQ_AB")"
echo "== carrying A -> B again: nothing to do"
carry $A $B --from-seq "$SEQ_AB"
echo "== carrying B -> A"
for _ in $(seq 1 40); do
    carry $B $A --from-seq "$SEQ_BA"
    [ "$(processed $A "$ON_A" "$SEQ_BA")" = "True" ] && break
    sleep 3
done
echo "message $SEQ_BA on A: processed $(processed $A "$ON_A" "$SEQ_BA")"

echo "== a void before expiry is refused by relay"
send a $HOST_A "$ID_B" "this one is not received"
NEXT=$((SEQ_AB + 1))
for _ in $(seq 1 40); do
    OUT=$("$CARRY" $A $B --as carrier --once --from-seq "$NEXT" --demonstrate void-early 2>&1 || true)
    echo "$OUT" | grep -q "not voided" && { echo "$OUT"; break; }
    sleep 3
done

echo "== what the chains hold"
echo "B: $(query $B relay "processed(channel: \"$ON_B\", seq: \"$SEQ_AB\") { processed voided expires } voided(chain: \"$ID_A\") { seq } chains { channel chain name consensus changes endorsed anyOneProducer descentProven }")"
echo "A: $(query $A relay "processed(channel: \"$ON_A\", seq: \"$SEQ_BA\") { processed voided expires } voided(chain: \"$ID_B\") { seq }")"
