#!/bin/bash
# The Ethereum bridge's first-time walk of the MONEY FLOW, from the command
# line, on a chain with the bridge and the two apps it needs (signing,
# eth-relay) deployed as folders (tools/check-app runs it as its fourth
# check; the environment is check-app's, see its header).
#
#   set-up, once:  the relay's validator is marked by the chain's authority;
#                  three providers with their real daemons; the relay's
#                  checkpoint; the bridge asks for its three keys and is
#                  bound to the vault by proof.
#   a deposit:     Ethereum's finality moves on, the deposit's receipt is
#                  proven, and the bridge holds the tokens for alice.
#   a withdrawal:  alice asks, a batch is made, two providers' daemons sign,
#                  the signatures are gathered, the vault's execution of the
#                  batch is proven, and the tokens are retired.
#
# THE ETHEREUM SIDE IS A TEST. There is no Ethereum node: the vault, the
# deposit and the executed batch are transactions of the bridge's test chain
# (offchain/fixtures runs the checked-in vault in an EVM), saved with their
# proofs in ../eth-relay/core/fixtures/relay-fixture.json
# (the vault's three signers are the keys of the seeds 01.., 02.., 03..,
# which is why the providers' daemons are given those seeds here). The
# beacon chain is the relay's TEST one (one known key, 512 times) at this
# run's clock. Every proof and signature is really checked on the chain.
#
# NOT WALKED: the page in a browser, and the terminal view. tests/page.mjs
# is the source branch's browser test and is not run yet (README.md).
#
# Every step prints "ok" or "FAIL"; the first failure ends the run.
set -uo pipefail
: "${BUILD:?}" "${CHAIN:?}" "${PSIBASE_HOST:?}" "${HTTP_PORT:?}" "${APP_DIR:?}" "${LOGS:?}" "${REPO:?}"
PSIBASE=$BUILD/rust/release/psibase
RELAY_DIR=$REPO/apps/eth-relay
SIGNING_DIR=$REPO/apps/signing
FIXTURE=$RELAY_DIR/core/fixtures/relay-fixture.json
P() { "$PSIBASE" "$@" -a "http://$PSIBASE_HOST/" --proxy "unix:$CHAIN/socket"; }
W=$(dirname "$LOGS")/walk-eth-bridge
mkdir -p "$W" && chmod 700 "$W"
step() { # <what> <command...>
    local what=$1; shift
    if "$@" >> "$LOGS/walk-steps.log" 2>&1; then echo "ok   $what"; else echo "FAIL $what (see $LOGS/walk-steps.log)"; exit 1; fi
}
push() { echo "$1" | P push --trace error -; }
fuel() { bash "$REPO/tools/apps-demo/fuel.sh" "$BUILD" "$CHAIN" "$1"; }
# The answer of one action, out of the trace of the transaction that ran it.
answer() { # <sender> <service> <method> <data json>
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
fixture() { python3 -c 'import json,sys; v=json.load(open(sys.argv[1]))
for k in sys.argv[2].split("."): v = v[int(k)] if isinstance(v, list) else v[k]
print(v if isinstance(v, str) else json.dumps(v))' "$FIXTURE" "$1"; }

# ---------------------------------------------------------------------------
# WHAT A REAL NETWORK'S PRODUCERS MUST DO: mark the relay's validator
# (apps/eth-relay/README.md). Here, the test chain's own authority.
# ---------------------------------------------------------------------------
producers_step() { fuel setcode && push '[{"sender":"setcode","service":"setcode","method":"setFlags","data":{"service":"ethrelay+255","flags":2}}]'; }
step "PRODUCERS' STEP: the test chain's authority sets isVerify on ethrelay+255" producers_step

build_tools() { (cd "$SIGNING_DIR" && ./build.sh daemon) && (cd "$RELAY_DIR" && ./build.sh relayer); }
step "the providers' daemon, the relayer and the test beacon build" build_tools
DAEMON=$SIGNING_DIR/offchain/daemon/target/release/signing-daemon
RELAYER=$RELAY_DIR/offchain/relayer/target/release/eth-relayer
BEACON=$RELAY_DIR/target/release/examples/dev_beacon
export ETH_RELAYER_SCHEMAS="ethrelay=$RELAY_DIR/eth-relay.app/server/service.schema.json,ethbridge=$APP_DIR/eth-bridge.app/server/service.schema.json"
NODE_URL="http://$PSIBASE_HOST:$HTTP_PORT/"

# A deploy registers no schema, and the command line packs an action's JSON
# arguments from the registered one: each account registers its own.
schemas() {
    local pair account file
    for pair in "signhash=$SIGNING_DIR/signing.app" "ethrelay=$RELAY_DIR/eth-relay.app" "ethbridge=$APP_DIR/eth-bridge.app"; do
        account=${pair%%=*}; file=${pair#*=}/server/service.schema.json
        python3 -c 'import json,sys; print(json.dumps([{"sender":sys.argv[1],"service":"packages","method":"setSchema","data":{"schema":json.load(open(sys.argv[2]))}}]))' "$account" "$file" | P push --trace error - || return 1
    done
}
step "signhash, ethrelay and ethbridge each register their schema (packages.setSchema)" schemas

accounts() {
    local name
    for name in sigone sigtwo sigtri relayer1; do
        rm -f "$W/$name.key"
        "$PSIBASE" key generate -o "$W/$name.key" && P create -k "$W/$name.key" "$name" && fuel "$name" || return 1
    done
    (umask 077 && "$PSIBASE" key show --private --pem "$W/relayer1.key" > "$W/relayer1.pem") || return 1
    for name in alice treasury publisher; do P create -i "$name" && fuel "$name" || return 1; done
}
step "three providers and a relayer (each with its own account key), and alice, treasury and publisher, exist and have fuel" accounts

# THE PROVIDERS. Each daemon has its own secret and its own journal. The
# secrets are the fixture's (the development vault was made for the keys
# they give): a real provider makes its own with `signing-daemon generate`.
DEPLOYMENT=$(printf '11%.0s' $(seq 1 32))
providers() {
    local i name
    for i in 1 2 3; do
        name=$(echo sigone sigtwo sigtri | cut -d' ' -f$i)
        (umask 077 && python3 -c 'import json,sys; print(json.dumps({"deployment": sys.argv[1], "seed": ("%02x" % int(sys.argv[2])) * 32}))' "$DEPLOYMENT" "$i" > "$W/secret-$i.key")
        cat > "$W/daemon-$i.json" <<JSON
{"node_url":"unix:$CHAIN/socket","host":"signhash.$PSIBASE_HOST","chain_url":"http://$PSIBASE_HOST/","cli_proxy":"unix:$CHAIN/socket",
 "cli":"$PSIBASE","provider":"$name","key_path":"$W/secret-$i.key","auth_key_path":"$W/$name.key",
 "deployment":"$DEPLOYMENT","journal":"$W/journal-$i.json"}
JSON
    done
    # FOR THIS THROW-AWAY DEVELOPMENT CHAIN ONLY: signhash's host answers the
    # daemons, which have no session (apps/signing/README.md).
    push '[{"sender":"signhash","service":"http","method":"setPublic","data":{"isPublic":true}}]' &&
        push "[{\"sender\":\"signhash\",\"service\":\"signhash\",\"method\":\"init\",\"data\":{\"deployment\":\"$DEPLOYMENT\",\"providers\":[\"sigone\",\"sigtwo\",\"sigtri\"]}}]"
}
step "signhash names the three providers; each has a daemon with its own secret (DEVELOPMENT CHAIN ONLY: signhash's host is public for them)" providers
daemons() { local i; for i in 1 2 3; do "$DAEMON" once "$W/daemon-$i.json" || true; done; }
until_true() { # <tries> <test command...>: one pass of each daemon, then the test
    local tries=$1; shift
    for _ in $(seq 1 "$tries"); do
        daemons
        if "$@"; then return 0; fi
        sleep 2
    done
    return 1
}

# THE RELAY. The test beacon chain: slot 9000 is now.
python3 - "$FIXTURE" "$W" <<'PY'
import json, sys, time
f = json.load(open(sys.argv[1])); w = sys.argv[2]
json.dump({"genesis_root": "01" * 32, "genesis_time": int(time.time()) // 12 * 12 - 9000 * 12, "forks": f["network"]["forks"]}, open(w + "/network.json", "w"))
PY
# beacon <evm block name> <bootstrap: true|false> <out>: the test committee's proof that the block is final now.
beacon() {
    python3 - "$W" "$FIXTURE" "$1" "$2" <<'PY' | "$BEACON" > "$3"
import json, sys, time
w, fixture, block, bootstrap = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4] == "true"
network = json.load(open(w + "/network.json")); evm = json.load(open(fixture))["evm"]
slot = (int(time.time()) - network["genesis_time"]) // 12 - 3
print(json.dumps({"network": network, "block": evm[block]["block"], "slot": slot, "bootstrap": bootstrap}))
PY
}
# bundle <out> <actions json> <witness file or fixture proof name>...: what the relayer submits.
bundle() {
    python3 - "$FIXTURE" "$@" <<'PY'
import json, os, sys
fixture, out, actions = json.load(open(sys.argv[1])), sys.argv[2], json.loads(sys.argv[3])
witnesses = [json.load(open(w))["witness"] if os.path.exists(w) else fixture["proofs"][w]["witness"] for w in sys.argv[4:]]
json.dump({"actions": actions, "witnesses": witnesses}, open(out, "w"))
PY
}
submit() { "$RELAYER" submit "$NODE_URL" "$1" "$W/relayer1.pem"; }
fact_of() { python3 -c 'import json,sys; print(json.dumps(json.dumps(json.load(open(sys.argv[1]))["fact"])))' "$1"; }       # a made proof's fact, as a JSON string
fact_in() { python3 -c 'import json,sys; print(json.dumps(json.dumps(json.load(open(sys.argv[1]))["proofs"][sys.argv[2]]["fact"])))' "$FIXTURE" "$1"; }  # a fixture proof's
relay_checkpoint() {
    beacon config true "$W/bootstrap.json" || return 1
    local network checkpoint
    network=$(python3 -c 'import json,sys; print(json.dumps(json.dumps(json.load(open(sys.argv[1])))))' "$W/network.json")
    checkpoint=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["fact"]["fact"]["beacon"])' "$W/bootstrap.json")
    bundle "$W/b-init-relay.json" "[{\"sender\":\"ethrelay\",\"service\":\"ethrelay\",\"method\":\"init\",\"data\":{\"network_json\":$network,\"checkpoint\":\"$checkpoint\",\"fact_json\":$(fact_of "$W/bootstrap.json"),\"history_limit\":32,\"trust_slots\":57344,\"live_slots\":256}}]" "$W/bootstrap.json" &&
        submit "$W/b-init-relay.json"
}
step "the relay is given its checkpoint, at the block the vault was configured in, with its proof" relay_checkpoint
# relay_update <evm block name>: a beacon slot later, the test committee signs that block as final.
relay_update() {
    sleep 13
    beacon "$1" false "$W/update-$1.json" &&
        bundle "$W/b-update-$1.json" "[{\"sender\":\"publisher\",\"service\":\"ethrelay\",\"method\":\"update\",\"data\":{\"fact_json\":$(fact_of "$W/update-$1.json")}}]" "$W/update-$1.json" &&
        submit "$W/b-update-$1.json"
}

# THE BRIDGE IS SET UP: its three keys, then bound to the vault by proof.
request_keys() { KEYS=$(answer ethbridge ethbridge requestKeys '{"providers":["sigone","sigtwo","sigtri"]}') && [ "$(echo "$KEYS" | tr -d ' ')" = "[1,2,3]" ]; }
step "the bridge asks each provider for a key of its own (requestKeys): keys 1, 2, 3" request_keys
keys_published() { local k; for k in 1 2 3; do [ -n "$(answer ethbridge signhash getKey "{\"key\":$k}" | field public_root)" ] || return 1; done; }
step "each provider's daemon publishes its key once the request is final" until_true 20 keys_published
bridge_init() {
    bundle "$W/b-init-bridge.json" "[{\"sender\":\"ethbridge\",\"service\":\"ethbridge\",\"method\":\"init\",\"data\":{\"chain_id\":1337,\"deployment\":\"$(fixture evm.deployment)\",\"vault\":\"$(fixture evm.vault)\",\"block\":\"$(fixture evm.config.block.hash)\",\"account_fact\":$(fact_in account),\"configured_fact\":$(fact_in config),\"treasury\":\"treasury\",\"batch_size\":1,\"withdrawal_fee\":1000}}]" account config &&
        submit "$W/b-init-bridge.json"
}
step "the bridge is bound to the vault: the vault's code hash and its Configured event, with the three derived signers, are proven in a finalized block" bridge_init
bound() { answer ethbridge ethbridge getState '{}' > "$W/state-0.json" && [ "$(field vault < "$W/state-0.json")" = "$(fixture evm.vault)" ] && [ "$(field reserve < "$W/state-0.json")" = 0 ]; }
step "the bridge's state names the vault and holds nothing yet (getState)" bound

# A DEPOSIT: 0.01 ETH was sent to the vault for alice on the development EVM.
step "Ethereum's finality moves on to the block of alice's deposit (a BLS sync-committee signature, checked on the chain)" relay_update deposit
deposit() {
    bundle "$W/b-deposit.json" "[{\"sender\":\"publisher\",\"service\":\"ethbridge\",\"method\":\"deposit\",\"data\":{\"block\":\"$(fixture evm.deposit.block.hash)\",\"fact_json\":$(fact_in deposit)}}]" deposit && submit "$W/b-deposit.json"
}
step "publisher proves the deposit's receipt; the bridge issues the tokens and holds them for alice" deposit
credited() { answer ethbridge ethbridge getState '{}' > "$W/state-1.json" && [ "$(field reserve < "$W/state-1.json")" = 1000000 ] && [ "$(field liability < "$W/state-1.json")" = 1000000 ]; }
step "the bridge's reserve and what it has issued are both 1000000 units (0.01 ETH)" credited
deposit_again() { ! submit "$W/b-deposit.json" && grep -q "ETH deposit already credited" "$LOGS/walk-steps.log"; }
step "the same deposit proven again is refused: it is credited once" deposit_again

# A WITHDRAWAL: alice asks for 0.008 ETH to an Ethereum address.
TO=$(fixture evm.payments.0.address)
too_much() { ! push "[{\"sender\":\"alice\",\"service\":\"ethbridge\",\"method\":\"withdraw\",\"data\":{\"address\":\"$TO\",\"amount\":999000}}]"; }
step "alice cannot withdraw more than the bridge holds for her after the fee" too_much
withdraw() { REQUEST=$(answer alice ethbridge withdraw "{\"address\":\"$TO\",\"amount\":800000}") && [ -n "$REQUEST" ]; }
step "alice asks to withdraw 800000 units to 0x$TO; the amount and the fee are locked out of what is held for her" withdraw
make_batch() { BATCH=$(answer publisher ethbridge makeBatch '{}') && [ "$BATCH" = 0 ]; }
step "anyone (publisher) makes the batch: the bridge fixes the payments and asks the providers to sign their digest" make_batch
gathered() { push '[{"sender":"publisher","service":"ethbridge","method":"gather","data":{"batch":0,"signer":0}}]' && push '[{"sender":"publisher","service":"ethbridge","method":"gather","data":{"batch":0,"signer":1}}]'; }
step "two providers' daemons sign the digest once it is final, and the two signatures are gathered and checked against the vault's signers" until_true 20 gathered
step "Ethereum's finality moves on to the block in which the vault executed the batch" relay_update completed
complete() {
    bundle "$W/b-complete.json" "[{\"sender\":\"publisher\",\"service\":\"ethbridge\",\"method\":\"complete\",\"data\":{\"batch\":0,\"block\":\"$(fixture evm.completed.block.hash)\",\"fact_json\":$(fact_in completed)}}]" completed && submit "$W/b-complete.json"
}
step "publisher proves the vault's BatchExecuted event: the paid tokens are retired" complete
settled() {
    answer ethbridge ethbridge getState '{}' > "$W/state-2.json" &&
        python3 -c 'import json,sys; s=json.load(open(sys.argv[1])); sys.exit(0 if (int(s["reserve"]), int(s["liability"]), int(s["escrow"])) == (200000, 200000, 0) else 1)' "$W/state-2.json"
}
step "what the vault holds and what the bridge has issued are both 200000 units, and nothing is locked" settled
complete_again() { ! submit "$W/b-complete.json" && grep -q "ETH batch already completed" "$LOGS/walk-steps.log"; }
step "the same execution proven again is refused: a batch is settled once" complete_again
