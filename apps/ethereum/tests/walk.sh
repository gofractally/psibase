#!/bin/bash
# The Ethereum bridge's first-time walk, as tools/check-app runs it (its
# fourth check), on a chain with the bridge and the two apps it needs
# (signing, eth-relay) deployed as folders; the environment is check-app's
# (see its header).
#
#   set-up, from the command line: the relay's validator is marked by the
#     chain's authority; three providers with their real daemons; the
#     relay's checkpoint; the bridge asks for its three keys and is bound
#     to the vault by proof; the app lists itself in the store.
#   then tests/browser.mjs: a person signs up as `alicesmith` (the account
#     the test evidence's deposit is for) at the network's landing page,
#     adds the app from the store and opens it IN HOME'S FRAME. The money
#     flow is walked there: the page is looked at, with nothing pressed and
#     no reload, as tests/side.sh plays everybody else one step at a time
#     (Ethereum's finality moving on, the deposit's proof, the batch, the
#     providers' daemons, the execution's proof), and what alicesmith does
#     (a move out, its cancel) she does on the page.
#   then, in the same browser, tests/terminal.mjs: the app's terminal view
#     (`clpsi open eth`, a scratch home under /tmp) beside the open page,
#     as the same account.
#
# THE ETHEREUM SIDE IS A TEST: tests/lib.sh says what is played. There is no
# Ethereum node; every proof and signature is really checked on the chain.
#
# WHAT THE CHAIN HOLDS is checked from the command line at the same points
# as before the page was there (side.sh: credited, deposit-again, too-much,
# settled, complete-again). WHAT A CLIENT READS of the query service, and
# how the account's own rows are asked now that the account is a person's,
# is said in browser.mjs's header.
#
#   WALK_BROWSER=webkit   Playwright's WebKit (not Safari). It has no passkey
#                         device a walk can give it: the person signs up with
#                         the account's secret key (Home's e2e
#                         secret-key-steps.mjs), and the terminal's part is
#                         not walked.
#   VIEW=390x844          the window's size (default 1280x800)
#
# NOT WALKED: the wallet's question when more is asked for than the bridge
# holds for the account (the plugin asks the wallet for what is missing);
# an Ethereum wallet sending the deposit's call or the batch's (the page
# shows each call, and the walk holds what it shows); the plugin's `prove`,
# `make_batch`, `gather` and `claim_call`, which the page does not have.
#
# Every step prints "ok" or "FAIL"; the first failure ends the run.
set -uo pipefail
: "${PORT:?}" "${WALK_MODULES:?}" "${SHOTS:?}"
. "$(dirname "$0")/lib.sh"
mkdir -p "$W" && chmod 700 "$W"
step() { # <what> <command...>
    local what=$1; shift
    if "$@" >> "$LOGS/walk-steps.log" 2>&1; then echo "ok   $what"; else echo "FAIL $what (see $LOGS/walk-steps.log)"; exit 1; fi
}

# ---------------------------------------------------------------------------
# WHAT A REAL NETWORK'S PRODUCERS MUST DO: mark the relay's validator
# (apps/eth-relay/README.md). Here, the test chain's own authority.
# ---------------------------------------------------------------------------
producers_step() { fuel setcode && push '[{"sender":"setcode","service":"setcode","method":"setFlags","data":{"service":"ethrelay+255","flags":2}}]'; }
step "PRODUCERS' STEP: the test chain's authority sets isVerify on ethrelay+255" producers_step

build_tools() { (cd "$SIGNING_DIR" && ./build.sh daemon) && (cd "$RELAY_DIR" && ./build.sh relayer); }
step "the providers' daemon, the relayer and the test beacon build" build_tools

# A deploy registers no schema, and the command line packs an action's JSON
# arguments from the registered one: each account registers its own.
schemas() {
    local pair account file
    for pair in "signhash=$SIGNING_DIR/signing.app" "ethrelay=$RELAY_DIR/eth-relay.app" "eth=$APP_DIR/ethereum.app"; do
        account=${pair%%=*}; file=${pair#*=}/server/service.schema.json
        python3 -c 'import json,sys; print(json.dumps([{"sender":sys.argv[1],"service":"packages","method":"setSchema","data":{"schema":json.load(open(sys.argv[2]))}}]))' "$account" "$file" | P push --trace error - || return 1
    done
}
step "signhash, ethrelay and eth each register their schema (packages.setSchema)" schemas

# (No `alicesmith` here: she is a person, and makes her own account in the browser.)
accounts() {
    local name
    for name in sigone sigtwo sigtri relayer1; do
        rm -f "$W/$name.key"
        "$PSIBASE" key generate -o "$W/$name.key" && P create -k "$W/$name.key" "$name" && fuel "$name" || return 1
    done
    (umask 077 && "$PSIBASE" key show --private --pem "$W/relayer1.key" > "$W/relayer1.pem") || return 1
    for name in treasury publisher; do P create -i "$name" && fuel "$name" || return 1; done
}
step "three providers and a relayer (each with its own account key), and treasury and publisher, exist and have fuel" accounts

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

# THE RELAY. The test beacon chain: slot 9000 is now.
python3 - "$FIXTURE" "$W" <<'PY'
import json, sys, time
f = json.load(open(sys.argv[1])); w = sys.argv[2]
json.dump({"genesis_root": "01" * 32, "genesis_time": int(time.time()) // 12 * 12 - 9000 * 12, "forks": f["network"]["forks"]}, open(w + "/network.json", "w"))
PY
relay_checkpoint() {
    beacon config true "$W/bootstrap.json" || return 1
    local network checkpoint
    network=$(python3 -c 'import json,sys; print(json.dumps(json.dumps(json.load(open(sys.argv[1])))))' "$W/network.json")
    checkpoint=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["fact"]["fact"]["beacon"])' "$W/bootstrap.json")
    bundle "$W/b-init-relay.json" "[{\"sender\":\"ethrelay\",\"service\":\"ethrelay\",\"method\":\"init\",\"data\":{\"network_json\":$network,\"checkpoint\":\"$checkpoint\",\"fact_json\":$(fact_of "$W/bootstrap.json"),\"history_limit\":32,\"trust_slots\":57344,\"live_slots\":256}}]" "$W/bootstrap.json" &&
        submit "$W/b-init-relay.json"
}
step "the relay is given its checkpoint, at the block the vault was configured in, with its proof" relay_checkpoint

# THE BRIDGE IS SET UP: its three keys, then bound to the vault by proof.
request_keys() { KEYS=$(answer eth eth requestKeys '{"providers":["sigone","sigtwo","sigtri"]}') && [ "$(echo "$KEYS" | tr -d ' ')" = "[1,2,3]" ]; }
step "the bridge asks each provider for a key of its own (requestKeys): keys 1, 2, 3" request_keys
keys_published() { local k; for k in 1 2 3; do [ -n "$(answer eth signhash getKey "{\"key\":$k}" | field public_root)" ] || return 1; done; }
step "each provider's daemon publishes its key once the request is final" until_true 20 keys_published
bridge_init() {
    bundle "$W/b-init-bridge.json" "[{\"sender\":\"eth\",\"service\":\"eth\",\"method\":\"init\",\"data\":{\"chain_id\":1337,\"deployment\":\"$(fixture evm.deployment)\",\"vault\":\"$(fixture evm.vault)\",\"block\":\"$(fixture evm.config.block.hash)\",\"account_fact\":$(fact_in account),\"configured_fact\":$(fact_in config),\"treasury\":\"treasury\",\"batch_size\":1,\"withdrawal_fee\":1000}}]" account config &&
        submit "$W/b-init-bridge.json"
}
step "the bridge is bound to the vault: the vault's code hash and its Configured event, with the three derived signers, are proven in a finalized block" bridge_init
bound() { answer eth eth getState '{}' > "$W/state-0.json" && [ "$(field vault < "$W/state-0.json")" = "$(fixture evm.vault)" ] && [ "$(field reserve < "$W/state-0.json")" = 0 ]; }
step "the bridge's state names the vault and holds nothing yet (getState)" bound

# THE STORE: the app lists itself from its deployed folder (profile.json,
# appstore/): a person adds it from there, and Home frames only what an
# account has added.
listed() { P files list "$APP_DIR/ethereum.app" -S eth; }
step "the app lists itself in the store from its deployed folder (psibase files list)" listed

# THE PAGE, in a browser, and the money flow with it; then the terminal view
# beside it. The helpers and the walk are copied beside playwright-core.
terminal_program() { [ -x "$BUILD/rust/release/clpsi" ]; }
step "the terminal's program is in the build tree (rust/release/clpsi)" terminal_program
cp "$REPO/packages/user/Home/ui/e2e/lib.mjs" "$WALK_MODULES/lib.mjs"
cp "$REPO/packages/user/Home/ui/e2e/in-home.mjs" "$WALK_MODULES/in-home.mjs"
cp "$REPO/packages/user/Home/ui/e2e/secret-key-steps.mjs" "$WALK_MODULES/secret-key-steps.mjs"
cp "$REPO/packages/user/Supervisor/ui/e2e/first-contact.mjs" "$WALK_MODULES/first-contact.mjs"
cp "$APP_DIR/tests/terminal.mjs" "$WALK_MODULES/ethereum-terminal.mjs"
cp "$APP_DIR/tests/browser.mjs" "$WALK_MODULES/ethereum-browser.mjs"
SIDE="$APP_DIR/tests/side.sh" WALK_DIR="$W" FIXTURE="$FIXTURE" CLPSI="$BUILD/rust/release/clpsi" node "$WALK_MODULES/ethereum-browser.mjs" "$PORT"
