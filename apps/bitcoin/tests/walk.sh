#!/bin/bash
# The Bitcoin app's first-time walk, as tools/check-app runs it (its fourth
# check), on a chain with the app and the two apps it needs (signing,
# btc-relay) deployed as folders.
#
#   set-up, from the command line: three providers with their real daemons
#     and their own secrets; the relay's trusted block; the bridge asks for
#     its three keys and is set up on a policy made of them (regtest).
#   then tests/browser.mjs: a person signs up, adds the app from the store
#     and opens it IN THE DOCK; every part of the page is looked at, and
#     bitcoin is moved in and out, with tests/side.sh playing Bitcoin and
#     the bridge's open actions between looks.
#
# WHAT IS A TEST HERE is said in tests/lib.sh and at the head of
# tests/browser.mjs. Every step prints "ok" or "FAIL"; the first failure
# ends the run.
set -uo pipefail
: "${PORT:?}" "${WALK_MODULES:?}" "${SHOTS:?}"
. "$(dirname "$0")/lib.sh"
mkdir -p "$W" && chmod 700 "$W"
# The folder was deployed with the walk's content policy (chain-setup.sh).
# When the walk ends, however it ends, it is put back as it was built, so
# that what is left behind is the packaged default. (Not before: the store
# lists the folder that is deployed.)
KEEP=$(dirname "$LOGS")/policy-as-built
as_built() {
    [ -f "$KEEP/psibase.json" ] || return 0
    cp "$KEEP/psibase.json" "$APP_DIR/bitcoin.app/psibase.json" && cp "$KEEP/_csp" "$APP_DIR/bitcoin.app/site/_csp"
}
trap as_built EXIT
step() { # <what> <command...>
    local what=$1; shift
    if "$@" >> "$LOGS/walk-steps.log" 2>&1; then echo "ok   $what"; else echo "FAIL $what (see $LOGS/walk-steps.log)"; exit 1; fi
}

build_daemon() { (cd "$SIGNING_DIR" && PSIBASE_SRC=$REPO PSIBASE_BUILD=$BUILD ./build.sh daemon); }
step "the providers' daemon builds" build_daemon

schemas() {
    local pair account file
    for pair in "signhash=$SIGNING_DIR/signing.app" "btcrelay=$RELAY_DIR/btc-relay.app" "btc=$APP_DIR/bitcoin.app"; do
        account=${pair%%=*}; file=${pair#*=}/server/service.schema.json
        python3 -c 'import json,sys; print(json.dumps([{"sender":sys.argv[1],"service":"packages","method":"setSchema","data":{"schema":json.load(open(sys.argv[2]))}}]))' "$account" "$file" | P push --trace error - || return 1
    done
}
step "signhash, btcrelay and btc each register their schema (packages.setSchema)" schemas
accounts() {
    local name
    for name in sigone sigtwo sigtri; do
        rm -f "$W/$name.key"
        "$PSIBASE" key generate -o "$W/$name.key" && P create -k "$W/$name.key" "$name" && fuel "$name" || return 1
    done
    for name in treasury publisher; do P create -i "$name" && fuel "$name" || return 1; done
}
step "three providers (each with its own account key), and treasury and publisher, exist and have fuel" accounts

providers() {
    "$DAEMON" generate "$W/secrets" > "$W/deployment.json" || return 1
    DEPLOYMENT=$(field deployment < "$W/deployment.json")
    local i name
    for i in 0 1 2; do
        name=$(echo sigone sigtwo sigtri | cut -d' ' -f$((i + 1)))
        # FOR THIS THROW-AWAY DEVELOPMENT CHAIN ONLY: "sign_unproven". The chain has
        # one producer, so it is crash-tolerant and gives no proof that a block is
        # final; a daemon that signs on proof (its configuration names the chain's
        # id: apps/signing/README.md, "Daemon") would sign nothing here.
        cat > "$W/daemon-$i.json" <<JSON
{"node_url":"unix:$CHAIN/socket","host":"signhash.$PSIBASE_HOST","chain_url":"http://$PSIBASE_HOST/","cli_proxy":"unix:$CHAIN/socket",
 "cli":"$PSIBASE","provider":"$name","key_path":"$W/secrets/signer-$i.key","auth_key_path":"$W/$name.key",
 "deployment":"$DEPLOYMENT","journal":"$W/journal-$i.json","sign_unproven":true}
JSON
    done
    # FOR THIS THROW-AWAY DEVELOPMENT CHAIN ONLY: signhash's host answers the
    # daemons, which have no session (apps/signing/README.md).
    push '[{"sender":"signhash","service":"http","method":"setPublic","data":{"isPublic":true}}]' &&
        push "[{\"sender\":\"signhash\",\"service\":\"signhash\",\"method\":\"init\",\"data\":{\"deployment\":\"$DEPLOYMENT\",\"providers\":[\"sigone\",\"sigtwo\",\"sigtri\"]}}]"
}
step "signhash names the three providers; each has a daemon with a secret it made (DEVELOPMENT CHAIN ONLY: signhash's host is public for them)" providers

# THE RELAY: twelve regtest blocks, the last the trusted one; two confirmations.
relay() {
    $BTC init "$W/bitcoin.json" 12 &&
        push "[{\"sender\":\"btcrelay\",\"service\":\"btcrelay\",\"method\":\"init\",\"data\":{\"network\":\"regtest\",\"checkpoint_height\":11,\"context\":$(python3 -c 'import json,sys; print(json.dumps([b["raw"] for b in json.load(open(sys.argv[1]))]))' "$W/bitcoin.json"),\"required\":2}}]"
}
step "a regtest chain is mined and the relay is given its trusted block (height 11), two confirmations" relay

create_keys() { [ "$(answer btc btc createKeys '{"providers":["sigone","sigtwo","sigtri"]}' | tr -d ' ')" = "[1,2,3]" ]; }
step "the bridge asks each provider for a key of its own (createKeys): keys 1, 2, 3" create_keys
keys_published() { local k; for k in 1 2 3; do R[$k]=$(answer btc signhash getKey "{\"key\":$k}" | field public_root) && [ -n "${R[$k]}" ] || return 1; done; }
step "each provider's daemon publishes its key once the request is final" until_true 20 keys_published
init() {
    $BTC policy "${R[1]}" "${R[2]}" "${R[3]}" > "$W/policy.json" &&
        python3 -c 'import json,sys; print(json.dumps([{"sender":"btc","service":"btc","method":"init","data":{"policy_json":open(sys.argv[1]).read().strip(),"treasury":"treasury"}}]))' "$W/policy.json" | P push --trace error -
}
step "the bridge is set up on a policy that names those three keys for regtest: a 2-of-3 wallet" init

# THE STORE: the app lists itself from its deployed folder (profile.json,
# appstore/): a person adds it from there, and the dock frames only what
# an account has added.
listed() { P files list "$APP_DIR/bitcoin.app" -S btc; }
step "the app lists itself in the store from its deployed folder (psibase files list)" listed

# THE PAGE, in a browser. The helpers and the walk are copied beside
# playwright-core; the Bitcoin libraries are the page's own.
cp "$REPO/packages/user/Home/ui/e2e/lib.mjs" "$WALK_MODULES/lib.mjs"
cp "$REPO/packages/user/Supervisor/ui/e2e/signin-lib.mjs" "$WALK_MODULES/signin-lib.mjs" 2>/dev/null || true
cp "$APP_DIR/tests/browser.mjs" "$WALK_MODULES/bitcoin-browser.mjs"
cd "$APP_DIR/site"
SIDE="$APP_DIR/tests/side.sh" APP_MODULES=$APP_DIR/site BITCOIN_STATE="$W/bitcoin.json" \
    yarn node "$WALK_MODULES/bitcoin-browser.mjs" "$PORT"
