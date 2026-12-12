#!/bin/bash
# The Bitcoin bridge's first-time walk of the MONEY FLOW, from the command
# line, on a chain with the bridge and the two apps it needs (signing,
# btc-relay) deployed as folders (tools/check-app runs it as its fourth
# check; the environment is check-app's, see its header).
#
#   set-up, once:  three providers with their real daemons and their own
#                  secrets; the relay's trusted block; the bridge asks for
#                  its three keys and is set up on a policy made of them.
#   a deposit:     alice gets an address; a payment to it is confirmed and
#                  proven; the bridge holds the tokens for her.
#   a withdrawal:  alice asks; the bridge fixes the Bitcoin transaction;
#                  two providers' daemons sign it; it is confirmed and
#                  proven; the paid tokens are retired.
#
# THE BITCOIN SIDE IS A TEST. There is no Bitcoin node: the network is
# regtest, its blocks are mined by tests/bitcoin.py at this run's clock,
# the deposit is a transaction that script makes, and the "broadcast" of
# the bridge's signed transaction is this script putting it in a block it
# mines. The relay really checks every header, the bridge every proof, and
# the transaction the providers signed is the one that is proven.
#
# NOT WALKED: a page (there is none yet: README.md).
#
# Every step prints "ok" or "FAIL"; the first failure ends the run.
set -uo pipefail
: "${BUILD:?}" "${CHAIN:?}" "${PSIBASE_HOST:?}" "${HTTP_PORT:?}" "${APP_DIR:?}" "${LOGS:?}" "${REPO:?}"
PSIBASE=$BUILD/rust/release/psibase
RELAY_DIR=$REPO/apps/btc-relay
SIGNING_DIR=$REPO/apps/signing
P() { "$PSIBASE" "$@" -a "http://$PSIBASE_HOST/" --proxy "unix:$CHAIN/socket"; }
W=$(dirname "$LOGS")/walk-btc-bridge
mkdir -p "$W" && chmod 700 "$W"
BTC="python3 $APP_DIR/tests/bitcoin.py"
step() { # <what> <command...>
    local what=$1; shift
    if "$@" >> "$LOGS/walk-steps.log" 2>&1; then echo "ok   $what"; else echo "FAIL $what (see $LOGS/walk-steps.log)"; exit 1; fi
}
push() { echo "$1" | P push --trace error -; }
fuel() { bash "$REPO/tools/apps-demo/fuel.sh" "$BUILD" "$CHAIN" "$1"; }
answer() { # <sender> <service> <method> <data json>: the action's answer
    echo "[{\"sender\":\"$1\",\"service\":\"$2\",\"method\":\"$3\",\"data\":$4}]" | P push --trace json - 2>> "$LOGS/walk-steps.log" | python3 -c '
import json, sys
method = sys.argv[1]
def walk(x):
    if isinstance(x, dict):
        a = x.get("action")
        if isinstance(a, dict) and a.get("method") == method and x.get("retval") is not None:
            print(json.dumps(x["retval"])); sys.exit(0)
        for v in x.values(): walk(v)
    elif isinstance(x, list):
        for v in x: walk(v)
walk(json.load(sys.stdin)); sys.exit(1)' "$3"
}
field() { python3 -c 'import json,sys; v=json.load(sys.stdin)
for k in sys.argv[1].split("."): v = v[int(k)] if isinstance(v, list) else v[k]
print(v)' "$1"; }
# The bridge's state: the answer of its action getState. (Its query service
# answers a signed-in user; a node that asks who is asking answers this
# script, which has no session, 401.)
state() { answer publisher btcbridge getState '{}'; }
# Bitcoin, as this script plays it: a block (with `root`, if given) and one on top, both brought to the relay.
confirmed() { # [root]: prints the id of the first of the two blocks
    local first second
    first=$($BTC mine "$W/bitcoin.json" "$@") && second=$($BTC mine "$W/bitcoin.json") || return 1
    push "[{\"sender\":\"publisher\",\"service\":\"btcrelay\",\"method\":\"headers\",\"data\":{\"headers\":[\"$(echo "$first" | field raw)\",\"$(echo "$second" | field raw)\"]}}]" >&2 || return 1
    echo "$first" | field id
}

build_daemon() { (cd "$SIGNING_DIR" && ./build.sh daemon); }
step "the providers' daemon builds" build_daemon
DAEMON=$SIGNING_DIR/offchain/daemon/target/release/signing-daemon

schemas() {
    local pair account file
    for pair in "signhash=$SIGNING_DIR/signing.app" "btcrelay=$RELAY_DIR/btc-relay.app" "btcbridge=$APP_DIR/btc-bridge.app"; do
        account=${pair%%=*}; file=${pair#*=}/server/service.schema.json
        python3 -c 'import json,sys; print(json.dumps([{"sender":sys.argv[1],"service":"packages","method":"setSchema","data":{"schema":json.load(open(sys.argv[2]))}}]))' "$account" "$file" | P push --trace error - || return 1
    done
}
step "signhash, btcrelay and btcbridge each register their schema (packages.setSchema)" schemas
accounts() {
    local name
    for name in sigone sigtwo sigtri; do
        rm -f "$W/$name.key"
        "$PSIBASE" key generate -o "$W/$name.key" && P create -k "$W/$name.key" "$name" && fuel "$name" || return 1
    done
    for name in alice treasury publisher; do P create -i "$name" && fuel "$name" || return 1; done
}
step "three providers (each with its own account key), and alice, treasury and publisher, exist and have fuel" accounts

# THE PROVIDERS: each daemon makes nothing of Bitcoin; it holds a secret
# of its own (made here by the daemon itself) and signs what is asked.
providers() {
    "$DAEMON" generate "$W/secrets" > "$W/deployment.json" || return 1
    DEPLOYMENT=$(field deployment < "$W/deployment.json")
    local i name
    for i in 0 1 2; do
        name=$(echo sigone sigtwo sigtri | cut -d' ' -f$((i + 1)))
        cat > "$W/daemon-$i.json" <<JSON
{"node_url":"http://127.0.0.1:$HTTP_PORT","host":"signhash.$PSIBASE_HOST","chain_url":"http://$PSIBASE_HOST/","cli_proxy":"unix:$CHAIN/socket",
 "cli":"$PSIBASE","provider":"$name","key_path":"$W/secrets/signer-$i.key","auth_key_path":"$W/$name.key",
 "deployment":"$DEPLOYMENT","journal":"$W/journal-$i.json"}
JSON
    done
    # FOR THIS THROW-AWAY DEVELOPMENT CHAIN ONLY: signhash's host answers the
    # daemons, which have no session (apps/signing/README.md).
    push '[{"sender":"signhash","service":"http","method":"setPublic","data":{"isPublic":true}}]' &&
        push "[{\"sender\":\"signhash\",\"service\":\"signhash\",\"method\":\"init\",\"data\":{\"deployment\":\"$DEPLOYMENT\",\"providers\":[\"sigone\",\"sigtwo\",\"sigtri\"]}}]"
}
step "signhash names the three providers; each has a daemon with a secret it made (DEVELOPMENT CHAIN ONLY: signhash's host is public for them)" providers
daemons() { local i; for i in 0 1 2; do "$DAEMON" once "$W/daemon-$i.json" || true; done; }
until_true() { # <tries> <test command...>: one pass of each daemon, then the test
    local tries=$1; shift
    for _ in $(seq 1 "$tries"); do
        daemons
        if "$@"; then return 0; fi
        sleep 2
    done
    return 1
}

# THE RELAY: twelve regtest blocks, the last the trusted one; two confirmations.
relay() {
    $BTC init "$W/bitcoin.json" 12 &&
        push "[{\"sender\":\"btcrelay\",\"service\":\"btcrelay\",\"method\":\"init\",\"data\":{\"network\":\"regtest\",\"checkpoint_height\":11,\"context\":$(python3 -c 'import json,sys; print(json.dumps([b["raw"] for b in json.load(open(sys.argv[1]))]))' "$W/bitcoin.json"),\"required\":2}}]"
}
step "a regtest chain is mined and the relay is given its trusted block (height 11), two confirmations" relay

# THE BRIDGE IS SET UP: its three keys, then a policy made of exactly those.
create_keys() { [ "$(answer btcbridge btcbridge createKeys '{"providers":["sigone","sigtwo","sigtri"]}' | tr -d ' ')" = "[1,2,3]" ]; }
step "the bridge asks each provider for a key of its own (createKeys): keys 1, 2, 3" create_keys
keys_published() { local k; for k in 1 2 3; do R[$k]=$(answer btcbridge signhash getKey "{\"key\":$k}" | field public_root) && [ -n "${R[$k]}" ] || return 1; done; }
step "each provider's daemon publishes its key once the request is final" until_true 20 keys_published
init() {
    $BTC policy "${R[1]}" "${R[2]}" "${R[3]}" > "$W/policy.json" &&
        python3 -c 'import json,sys; print(json.dumps([{"sender":"btcbridge","service":"btcbridge","method":"init","data":{"policy_json":open(sys.argv[1]).read().strip(),"treasury":"treasury"}}]))' "$W/policy.json" | P push --trace error -
}
step "the bridge is set up on a policy that names those three keys for regtest: a 2-of-3 wallet" init
empty() { state > "$W/state-0.json" && [ "$(field reserve < "$W/state-0.json")" = 0 ] && [ "$(answer publisher btcrelay getState '{}' | field network)" = regtest ]; }
step "the bridge's state: nothing held yet, on a relay that follows regtest (getState)" empty

# A DEPOSIT.
address() { answer alice btcbridge newAddress '{}' > "$W/address.json" && [ "$(field owner < "$W/address.json")" = alice ]; }
step "alice asks for a deposit address: it is hers alone, made from the three keys" address
pay_in() {
    $BTC pay "$(field script < "$W/address.json")" 1000000 > "$W/deposit-tx.json" &&
        $BTC proof "$(field txid < "$W/deposit-tx.json")" > "$W/deposit-proof.json" &&
        DEPOSIT_BLOCK=$(confirmed "$(field root < "$W/deposit-proof.json")") && [ -n "$DEPOSIT_BLOCK" ]
}
step "0.01 BTC is paid to it in a block, with one more on top: two confirmations at the relay" pay_in
deposit() { push "[{\"sender\":\"publisher\",\"service\":\"btcbridge\",\"method\":\"deposit\",\"data\":{\"raw\":\"$(field raw < "$W/deposit-tx.json")\",\"block\":\"$DEPOSIT_BLOCK\",\"siblings\":$(python3 -c 'import json,sys; print(json.dumps(json.load(open(sys.argv[1]))["siblings"]))' "$W/deposit-proof.json"),\"position\":1,\"vout\":0}}]"; }
step "publisher proves the payment is in that block; the bridge issues the tokens and holds them for alice" deposit
credited() { state > "$W/state-1.json" && [ "$(field reserve < "$W/state-1.json")" = 1000000 ] && [ "$(field liability < "$W/state-1.json")" = 1000000 ]; }
step "the bridge's reserve and what it has issued are both 1000000 satoshis" credited
again() { ! deposit && grep -q "Bitcoin output already processed" "$LOGS/walk-steps.log"; }
step "the same payment proven again is refused: it is credited once" again

# A WITHDRAWAL, to an address that is nothing of the bridge's.
TO=bcrt1qw508d6qejxtdg4y5r3zarvary0c5xw7kygt080
too_much() { ! push "[{\"sender\":\"alice\",\"service\":\"btcbridge\",\"method\":\"withdraw\",\"data\":{\"address\":\"$TO\",\"amount\":2000000,\"max_fee\":10000}}]"; }
step "alice cannot withdraw more than the bridge holds for her" too_much
withdraw() { REQUEST=$(answer alice btcbridge withdraw "{\"address\":\"$TO\",\"amount\":500000,\"max_fee\":10000}") && [ "$REQUEST" = 1 ] && [ "$(state | field escrow)" = 510100 ]; }
step "alice asks to withdraw 500000 satoshis to $TO, paying at most 10000 in network fees: 510100 is locked" withdraw
make_batch() { BATCH=$(answer publisher btcbridge makeBatch '{}') && [ "$BATCH" = 1 ]; }
step "anyone (publisher) makes the batch: the bridge fixes the Bitcoin transaction" make_batch
ask() { local s; for s in 0 1; do push "[{\"sender\":\"publisher\",\"service\":\"btcbridge\",\"method\":\"requestSigs\",\"data\":{\"batch\":1,\"rev\":0,\"signer\":$s,\"max_requests\":16}}]" || return 1; done; }
step "two providers are asked to sign each input's digest (requestSigs)" ask
gathered() { local s; for s in 0 1; do push "[{\"sender\":\"publisher\",\"service\":\"btcbridge\",\"method\":\"gather\",\"data\":{\"batch\":1,\"rev\":0,\"signer\":$s}}]" || return 1; done; }
step "their daemons sign once the requests are final, and the signatures are gathered and checked against the transaction" until_true 20 gathered
signed() { answer publisher btcbridge findRevision '{"batch":1,"rev":0}' | field raw > "$W/signed.hex" && [ "$(wc -c < "$W/signed.hex")" -gt 200 ]; }
step "with two signatures the transaction is complete: the bridge shows it (findRevision), for anyone to broadcast" signed
pay_out() {
    $BTC proof "$($BTC txid "$(cat "$W/signed.hex")")" > "$W/payout-proof.json" &&
        PAYOUT_BLOCK=$(confirmed "$(field root < "$W/payout-proof.json")") && [ -n "$PAYOUT_BLOCK" ]
}
step "that very transaction is put in a block, with one more on top" pay_out
complete() { push "[{\"sender\":\"publisher\",\"service\":\"btcbridge\",\"method\":\"complete\",\"data\":{\"raw\":\"$(cat "$W/signed.hex")\",\"block\":\"$PAYOUT_BLOCK\",\"siblings\":$(python3 -c 'import json,sys; print(json.dumps(json.load(open(sys.argv[1]))["siblings"]))' "$W/payout-proof.json"),\"position\":1}}]"; }
step "publisher proves it is in that block: the paid bitcoin and the miner's fee are retired" complete
settled() {
    state > "$W/state-3.json" &&
        python3 -c 'import json,sys; c=json.load(open(sys.argv[1])); r,l,e=int(c["reserve"]),int(c["liability"]),int(c["escrow"]); print(r,l,e); sys.exit(0 if r==l and e==0 and 490000 <= r < 500000 else 1)' "$W/state-3.json"
}
step "what the wallet holds and what the bridge has issued are equal (1000000 less 500000 and the miner's fee), and nothing is locked" settled
complete_again() { ! complete; }
step "the same payment proven again is refused: a batch is settled once" complete_again
