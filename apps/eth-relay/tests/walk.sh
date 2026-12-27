#!/bin/bash
# The Ethereum relay's first-time walk, from the command line, on a chain
# with the app deployed (tools/check-app runs it as its fourth check; the
# environment is check-app's, see its header). The app has no page: its
# first-time users are whoever sets the relay up and whoever brings proofs.
#
# THE ETHEREUM SIDE IS A TEST: there is no Ethereum node here. The evidence
# is made by core's example `dev_beacon`: a beacon chain whose committee is
# one known key 512 times and whose clock is this run's, around blocks of
# the bridge's test chain (the checked-in vault run in an EVM,
# apps/ethereum/offchain/fixtures) saved in core/fixtures/relay-fixture.json. The BLS
# signatures and the proofs are real and are really checked, by the
# deployed validator, on the chain.
#
# THE TEST BEACON CHAIN CROSSES A GLOAS FORK DURING THE WALK: its schedule
# is the fixture's second test network's (`gloas`: a Gloas fork at slot
# 9024), and its clock is set so that the checkpoint is of the last slot
# before the fork and the update is of a slot after it. So the deployed
# validator checks one proof in each form: the payload header before
# Gloas, and after it the header of the block the beacon block builds on.
# BETWEEN THE TWO the relay's own account names one more fork, far ahead
# (setForks): the proof made under the schedule as it was is then refused,
# and the one made under the schedule the relay keeps is taken.
# (The bridge's walk, apps/ethereum/tests/walk.sh, sets its relay up on the
# first test network, which has no Gloas fork.)
#
# Every step prints "ok" or "FAIL"; the first failure ends the run.
set -uo pipefail
: "${BUILD:?}" "${CHAIN:?}" "${PSIBASE_HOST:?}" "${PORT:?}" "${PSIBASE_CA:?}" "${APP_DIR:?}" "${LOGS:?}" "${REPO:?}"
PSIBASE=$BUILD/rust/release/psibase
P() { "$PSIBASE" "$@" -a "http://$PSIBASE_HOST/" --proxy "unix:$CHAIN/socket"; }
W=$(dirname "$LOGS")/walk-eth-relay
mkdir -p "$W" && chmod 700 "$W"
step() { # <what> <command...>
    local what=$1; shift
    if "$@" >> "$LOGS/walk-steps.log" 2>&1; then echo "ok   $what"; else echo "FAIL $what (see $LOGS/walk-steps.log)"; exit 1; fi
}
push() { echo "$1" | P push --trace error -; }
# The relay's state: the answer of its action getState (sent by the relay's
# own account, which has no key on this test chain).
state() {
    echo '[{"sender":"ethrelay","service":"ethrelay","method":"getState","data":{}}]' | P push --trace json - 2>> "$LOGS/walk-steps.log" | python3 -c '
import json, sys
def walk(x):
    if isinstance(x, dict):
        a = x.get("action")
        if isinstance(a, dict) and a.get("method") == "getState" and x.get("retval") is not None:
            print(json.dumps(x["retval"])); sys.exit(0)
        for v in x.values(): walk(v)
    elif isinstance(x, list):
        for v in x: walk(v)
walk(json.load(sys.stdin)); sys.exit(1)'
}

# ---------------------------------------------------------------------------
# WHAT A REAL NETWORK'S PRODUCERS MUST DO. A claim can name a service only
# if its code row has the flag isVerify (2), and only `setcode` itself may
# set it. The deploy has put the validator's code on ethrelay+255; here the
# TEST CHAIN'S OWN AUTHORITY marks it a validator. On a network this is a
# decision of the producers: it adds work to every node's checking of every
# transaction that names it. Nothing in this app can do it for itself.
# ---------------------------------------------------------------------------
refused_before() { ! push '[{"sender":"ethrelay","service":"setcode","method":"setFlags","data":{"service":"ethrelay+255","flags":2}}]'; }
step "the app's own account cannot make its validator usable (setcode.setFlags is refused)" refused_before
# (On this test chain system accounts need no key, and the treasury gives
# `setcode` the fuel its own transaction costs.)
producers_step() {
    bash "$REPO/tools/apps-demo/fuel.sh" "$BUILD" "$CHAIN" setcode &&
        push '[{"sender":"setcode","service":"setcode","method":"setFlags","data":{"service":"ethrelay+255","flags":2}}]'
}
step "PRODUCERS' STEP: the test chain's authority sets isVerify on ethrelay+255" producers_step

build_tools() { (cd "$APP_DIR" && ./build.sh relayer); }
step "the relayer and the test beacon build" build_tools
RELAYER=$APP_DIR/offchain/relayer/target/release/eth-relayer
BEACON=$APP_DIR/target/release/examples/dev_beacon
export ETH_RELAYER_SCHEMAS="ethrelay=$APP_DIR/eth-relay.app/server/ethrelay.schema.json"
# The relayer speaks https to the node and to nothing else, and trusts the
# certificate authority PSIBASE_CA names (this run's own), not what a
# machine's store happens to hold.
NODE_URL="https://$PSIBASE_HOST:$PORT/"

register_schema() {
    python3 -c 'import json,sys; print(json.dumps([{"sender":"ethrelay","service":"packages","method":"setSchema","data":{"schema":json.load(open(sys.argv[1]))}}]))' \
        "$APP_DIR/eth-relay.app/server/ethrelay.schema.json" | P push --trace error -
}
step "ethrelay registers its schema (packages.setSchema), so that the command line can read its state" register_schema
accounts() {
    rm -f "$W/relayer1.key" "$W/relayer1.pem"
    "$PSIBASE" key generate -o "$W/relayer1.key" &&
        (umask 077 && "$PSIBASE" key show --private --pem "$W/relayer1.key" > "$W/relayer1.pem") &&
        P create -k "$W/relayer1.key" relayer1 && bash "$REPO/tools/apps-demo/fuel.sh" "$BUILD" "$CHAIN" relayer1
}
step "a relayer's account (relayer1, with its own key) exists and has fuel" accounts

# The test beacon chain: its Gloas fork (slot 9024) was two slots ago.
python3 - "$APP_DIR/core/fixtures/relay-fixture.json" "$W" <<'PY'
import json, sys, time
f = json.load(open(sys.argv[1])); w = sys.argv[2]
forks = f["gloas"]["network"]["forks"]
assert forks[-1].get("gloas") is True, forks
fork = forks[-1]["epoch"] * 32
network = {"genesis_root": "01" * 32, "genesis_time": int(time.time()) // 12 * 12 - (fork + 2) * 12, "forks": forks}
json.dump(network, open(w + "/network.json", "w"))
json.dump(f["evm"], open(w + "/evm.json", "w"))
PY
# beacon <evm block name> <bootstrap: true|false> <out>: the test committee's proof that the block is final now.
# The checkpoint is of the last slot before the fork (three slots ago, or
# four); an update is of the slot three slots ago, which is after the fork
# once a slot has passed.
beacon() {
    python3 - "$W" "$1" "$2" <<'PY' | "$BEACON" > "$3"
import json, sys, time
w, block, bootstrap = sys.argv[1], sys.argv[2], sys.argv[3] == "true"
network = json.load(open(w + "/network.json")); evm = json.load(open(w + "/evm.json"))
fork = next(f for f in network["forks"] if f.get("gloas"))["epoch"] * 32
slot = (int(time.time()) - network["genesis_time"]) // 12 - 3
if bootstrap:
    slot = min(slot, fork - 1)
print(json.dumps({"network": network, "block": evm[block]["block"], "slot": slot, "bootstrap": bootstrap}))
PY
}
# form <proof file> <before|after>: the proof's beacon block is on that side
# of the fork, and its execution part has that side's form.
form() {
    python3 - "$W" "$1" "$2" <<'PY'
import json, sys
w, proof, side = sys.argv[1:4]
network = json.load(open(w + "/network.json")); p = json.load(open(proof))
fork = next(f for f in network["forks"] if f.get("gloas"))["epoch"] * 32
fact, witness = p["fact"]["fact"], p["witness"]["witness"]
slot = fact["slot"] if p["fact"]["kind"] == "Bootstrap" else fact["finalized_slot"]
members = sorted(witness["execution"])
print(p["fact"]["kind"], "slot", slot, "fork", fork, "execution proof", members, "branch", len(witness["execution"]["branch"]))
if side == "before":
    assert slot < fork and members == ["branch", "fields"] and len(witness["execution"]["branch"]) == 4
else:
    assert slot >= fork and members == ["branch", "header"] and len(witness["execution"]["branch"]) == 11
    assert fact["attested_slot"] > fork and len(witness["finality_branch"]) == 9
PY
}
# bundle <proof file> <sender> <init|update> <with witness: true|false> <out>
bundle() {
    python3 - "$W" "$@" <<'PY'
import json, sys
w, proof, sender, method, with_witness, out = sys.argv[1:7]
p = json.load(open(proof)); network = json.load(open(w + "/network.json"))
if method == "init":
    data = {"network_json": json.dumps(network), "checkpoint": p["fact"]["fact"]["beacon"], "fact_json": json.dumps(p["fact"]),
            "history_limit": 32, "trust_slots": 57344, "live_slots": 256}
else:
    data = {"fact_json": json.dumps(p["fact"])}
json.dump({"actions": [{"sender": sender, "service": "ethrelay", "method": method, "data": data}],
           "witnesses": [p["witness"]] if with_witness == "true" else []}, open(out, "w"))
PY
}
submit() { "$RELAYER" submit "$NODE_URL" "$1" "${@:2}"; }

# SETTING THE RELAY UP: its own account states a checkpoint, with the proof.
# (The account ethrelay was made without a key on this test chain, so its
# transaction needs no signature: the relayer is given relayer1's key only
# to have one, and the action's sender is ethrelay.)
make_bootstrap() { beacon config true "$W/bootstrap.json" && bundle "$W/bootstrap.json" ethrelay init false "$W/init-bare.json" && bundle "$W/bootstrap.json" ethrelay init true "$W/init.json"; }
step "the test beacon chain proves a checkpoint (SSZ branches from the block to the committee)" make_bootstrap
step "the checkpoint is of a slot BEFORE the test chain's Gloas fork: its execution proof is the payload header" form "$W/bootstrap.json" before
# NOTHING OVER PLAIN HTTP: given an http address the relayer says so and
# stops (its own tests hold that it does so before a connection is made).
plain_refused() {
    "$RELAYER" submit "http://$PSIBASE_HOST/" "$W/init.json" "$W/relayer1.pem" 2> "$W/plain.err"
    local status=$?
    cat "$W/plain.err" >&2
    [ $status -ne 0 ] && grep -q "nothing is sent over plain HTTP" "$W/plain.err" && [ "$(state 2>/dev/null)" = "" ]
}
step "given a plain http address, the relayer refuses in words and the relay holds nothing" plain_refused
# (Refused BY THE CHAIN, in its words: a relayer that could not reach the
# node fails too, and that is not this step.)
bare_refused() {
    submit "$W/init-bare.json" "$W/relayer1.pem" 2> "$W/bare.err"
    local status=$?
    cat "$W/bare.err" >&2
    [ $status -ne 0 ] && grep -q "Missing verified Ethereum evidence claim" "$W/bare.err" && [ "$(state 2>/dev/null)" = "" ]
}
step "stated WITHOUT its proof, the checkpoint is refused and the relay holds nothing" bare_refused
step "stated WITH its proof, the checkpoint is checked by the deployed validator and the relay starts" submit "$W/init.json" "$W/relayer1.pem"
started() {
    state > "$W/state-1.json" && python3 -c 'import json,sys; s=json.load(open(sys.argv[1])); p=json.load(open(sys.argv[2])); sys.exit(0 if s["checkpoint"] == p["fact"]["fact"]["beacon"] and not s["paused"] else 1)' "$W/state-1.json" "$W/bootstrap.json"
}
step "the relay's state names that checkpoint and is not paused (getState)" started

# TELLING THE RELAY OF A FORK. Ethereum announces a fork; the relay's own
# account names it while it is still ahead (setForks). Here the test
# network's schedule gains a fork a hundred epochs after its Gloas fork,
# which does not begin during this walk. The relay keeps the schedule with
# it, under a new hash, and nothing else of its state changes.
# The caller says how many forks it holds to have begun, and the relay
# counts its own by the chain's clock (here this computer's): both forks of
# the test network have. The same action with one more is written too.
fork_actions() {
    python3 - "$W" <<'PY'
import json, sys, time
w = sys.argv[1]
network = json.load(open(w + "/network.json"))
epoch = network["forks"][-1]["epoch"] + 100
slot = (int(time.time()) - network["genesis_time"]) // 12
begun = sum(1 for fork in network["forks"] if fork["epoch"] <= slot // 32)
assert begun == len(network["forks"]) == 2, (begun, slot, network["forks"])
# The action takes a typed fork (a version of four bytes, a layout by its
# name); the relay writes it into its schedule as the network's file has one.
def action(begun):
    return [{"sender": "ethrelay", "service": "ethrelay", "method": "setForks",
             "data": {"begun": begun, "forks": [{"epoch": epoch, "version": "08000000", "layout": "gloas"}]}}]
json.dump(action(begun), open(w + "/set-forks.json", "w"))
json.dump(action(begun + 1), open(w + "/set-forks-miscounted.json", "w"))
network["forks"].append({"epoch": epoch, "version": "08000000", "electra": True, "gloas": True})
json.dump(network, open(w + "/network-named.json", "w"))
PY
}
miscounted() {
    fork_actions || return 1
    push "$(cat "$W/set-forks-miscounted.json")" > "$W/miscounted.err" 2>&1
    local status=$?
    cat "$W/miscounted.err" >&2
    [ $status -ne 0 ] && grep -q "Forks that have begun: 2, not 3" "$W/miscounted.err" && [ "$(state)" = "$(cat "$W/state-1.json")" ]
}
step "a caller that holds one fork more to have begun than the relay counts is refused in the relay's words, and the relay is as it was" miscounted
name_fork() {
    push "$(cat "$W/set-forks.json")" && state > "$W/state-named.json" &&
    python3 - "$W" <<'PY'
import json, sys
w = sys.argv[1]
before, now = json.load(open(w + "/state-1.json")), json.load(open(w + "/state-named.json"))
assert json.loads(now["network"]) == json.load(open(w + "/network-named.json")), now["network"]
assert now["network_hash"] != before["network_hash"], now["network_hash"]
for member in before:
    assert member in ("network", "network_hash") or now[member] == before[member], member
PY
}
step "the relay's own account names a fork still ahead (setForks): the relay keeps the schedule with it, under a new hash (getState)" name_fork

# BRINGING A PROOF: anyone, here relayer1, moves finality forward with the
# committee's signature (512 BLS keys aggregated, one pairing check). The
# relayer still has the schedule as it was: its proof is a true one, of a
# schedule the relay no longer keeps.
next_slot() { sleep 13; beacon deposit false "$W/update.json" && bundle "$W/update.json" relayer1 update true "$W/update-bundle.json"; }
step "a beacon slot later, the test committee signs a newer finalized block, under the schedule AS IT WAS" next_slot
old_refused() {
    submit "$W/update-bundle.json" "$W/relayer1.pem" 2> "$W/old.err"
    local status=$?
    cat "$W/old.err" >&2
    [ $status -ne 0 ] && grep -q "Ethereum update network mismatch" "$W/old.err" && [ "$(state)" = "$(cat "$W/state-named.json")" ]
}
step "that proof is refused in the relay's words (network mismatch), and the relay is as it was" old_refused
again() { cp "$W/network-named.json" "$W/network.json" && beacon deposit false "$W/update.json" && bundle "$W/update.json" relayer1 update true "$W/update-bundle.json"; }
step "given the schedule the relay keeps, the proof is made again" again
step "that block is AFTER the Gloas fork: its proof is in Gloas's form (the header of the block it builds on, its hash 11 levels under the body; the finalized root 9 levels under the state)" form "$W/update.json" after
step "relayer1 submits the finality update; the validator checks the BLS signature and the Gloas proof on the chain" submit "$W/update-bundle.json" "$W/relayer1.pem"
advanced() {
    state > "$W/state-2.json" && python3 -c 'import json,sys; a=json.load(open(sys.argv[1])); b=json.load(open(sys.argv[2])); sys.exit(0 if int(b["finalized_slot"]) > int(a["finalized_slot"]) and b["finalized_root"] != a["finalized_root"] else 1)' "$W/state-1.json" "$W/state-2.json"
}
step "the relay's finalized slot has advanced (getState)" advanced
# Evidence may be sent again by anyone: it is the relay's state, not the
# proof, that decides what changes. The same finality stated twice changes
# nothing (stated with ANOTHER root for the same slot, it would freeze the
# relay: service/src/lib.rs, update).
replayed() {
    submit "$W/update-bundle.json" "$W/relayer1.pem" && state > "$W/state-3.json" &&
        python3 -c 'import json,sys; a=json.load(open(sys.argv[1])); b=json.load(open(sys.argv[2])); sys.exit(0 if (a["finalized_slot"], a["finalized_root"], a["paused"]) == (b["finalized_slot"], b["finalized_root"], False) else 1)' "$W/state-2.json" "$W/state-3.json"
}
step "the same proof sent again changes nothing: finality is where it was and the relay is not paused" replayed

# WHAT A CLIENT READS OF IT: the deployed query service (ethrelay+1), asked
# at the relay's own host what the relay's client plugin asks, in the
# plugin's own words (client-plugin/src/queries.rs). It answers the
# finality getState says and the two headers the relay took, the newest
# taken first. The node answers only someone it knows, so relayer1 signs in
# first. (That the relay SAYS each change as it happens is held by the
# tests on a simulated chain; nothing here listens.)
QUERY=$(sed -n 's/^pub const RELAY_QUERY: &str = "\(.*\)";$/\1/p' "$APP_DIR/client-plugin/src/queries.rs")
sign_in() {
    P login relayer1 -s "$W/relayer1.key" > "$W/login.out" || return 1
    local token
    token=$(sed -n 's/^[Bb]earer  *//p' "$W/login.out" | head -n 1)
    [ -n "$token" ] && (umask 077 && printf 'Authorization: Bearer %s\n' "$token" > "$W/auth")
}
step "relayer1 signs in (psibase login): the node answers a query only to someone it knows" sign_in
read_relay() {
    [ -n "$QUERY" ] &&
        curl -sS --max-time 30 --unix-socket "$CHAIN/socket" -H @"$W/auth" -H 'Content-Type: application/graphql' \
            --data-binary "$QUERY" "http://ethrelay.$PSIBASE_HOST/graphql" > "$W/read.json" &&
        python3 - "$W/read.json" "$W/state-3.json" "$W/bootstrap.json" "$W/update.json" <<'PY'
import json, sys
read, state, bootstrap, update = (json.load(open(p)) for p in sys.argv[1:5])
print(json.dumps(read))
assert not read.get("errors"), read
relay, headers = read["data"]["relay"], read["data"]["headers"]
block = lambda proof: proof["fact"]["fact"]["execution"]
assert (int(relay["slot"]), relay["root"], relay["paused"], relay["reason"]) == (int(state["finalized_slot"]), state["finalized_root"], False, ""), relay
assert (int(relay["period"]), relay["kept"], relay["capacity"]) == (int(state["period"]), 2, 32), relay
assert int(relay["time"]) + 12 * 257 == int(relay["staleAt"]) < int(relay["expiresAt"]), relay
assert [(int(h["number"]), h["hash"]) for h in headers] == [(block(p)["block_number"], block(p)["block_hash"]) for p in (update, bootstrap)], headers
PY
}
step "the relay's query service (ethrelay+1) answers what its client plugin asks: the finality getState says, and the two headers taken, the newest first" read_relay
