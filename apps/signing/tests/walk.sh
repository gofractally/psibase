#!/bin/bash
# The signing app's first-time walk, from the command line, on a chain with
# the app deployed (tools/check-app runs it as its fourth check; the
# environment is check-app's, see its header). The app has no page: its
# first-time users are a provider and an app that wants a key. The walk is
# what they do, with the provider's REAL daemon (offchain/daemon):
#
#   the service's account makes its host answer the daemon, registers its
#   schema and names one provider; an app asks for a key; the provider's
#   daemon publishes it; the app asks for a signature of a digest; the
#   daemon signs and publishes it; the signature on the chain is checked
#   against the key on the chain.
#
# Every step prints "ok" or "FAIL"; the first failure ends the run.
set -uo pipefail
: "${BUILD:?}" "${CHAIN:?}" "${PSIBASE_HOST:?}" "${HTTP_PORT:?}" "${APP_DIR:?}" "${LOGS:?}"
PSIBASE=$BUILD/rust/release/psibase
P() { "$PSIBASE" "$@" -a "http://$PSIBASE_HOST/" --proxy "unix:$CHAIN/socket"; }
W=$(dirname "$LOGS")/walk-signing
mkdir -p "$W" && chmod 700 "$W"
step() { # <what> <command...>
    local what=$1; shift
    if "$@" >> "$LOGS/walk-steps.log" 2>&1; then echo "ok   $what"; else echo "FAIL $what (see $LOGS/walk-steps.log)"; exit 1; fi
}
push() { echo "$1" | P push --trace error -; }
# The answer of one action, out of the trace of the transaction that ran it.
answer() { # <sender> <method> <data json>
    echo "[{\"sender\":\"$1\",\"service\":\"signhash\",\"method\":\"$2\",\"data\":$3}]" | P push --trace json - 2>> "$LOGS/walk-steps.log" | python3 -c '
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
walk(json.load(sys.stdin)); sys.exit(1)' "$2"
}

build_daemon() { (cd "$APP_DIR" && ./build.sh daemon); }
step "the provider's daemon builds" build_daemon
DAEMON=$APP_DIR/offchain/daemon/target/release/signing-daemon

# WHAT THE SERVICE'S ACCOUNT DOES ONCE, signed in as itself.
# FOR THIS THROW-AWAY DEVELOPMENT CHAIN ONLY: its host answers with no
# session, because the daemon has none. That shows every provider's pending
# requests to anyone, and is NOT what a deployed app does: whether the host
# is ever public is the owner's decision (README.md, "A daemon that signs
# in", says what the alternative takes).
step "DEVELOPMENT CHAIN ONLY: signhash makes its host answer the daemon, which has no session (http.setPublic)" \
    push '[{"sender":"signhash","service":"http","method":"setPublic","data":{"isPublic":true}}]'
# A deploy registers no schema, and `psibase push` packs an action's JSON
# arguments from the registered one: the account registers its own.
register_schema() {
    python3 -c 'import json,sys; print(json.dumps([{"sender":"signhash","service":"packages","method":"setSchema","data":{"schema":json.load(open(sys.argv[1]))}}]))' \
        "$APP_DIR/signing.app/server/service.schema.json" | P push --trace error -
}
step "signhash registers its schema (packages.setSchema), from the folder's server/service.schema.json" register_schema

# The provider: an account with a key of its own, and a custody secret.
accounts() {
    "$PSIBASE" key generate -o "$W/provider-account.key" &&
        P create -k "$W/provider-account.key" prova && P create -i walkapp &&
        bash "$REPO/tools/apps-demo/fuel.sh" "$BUILD" "$CHAIN" prova && bash "$REPO/tools/apps-demo/fuel.sh" "$BUILD" "$CHAIN" walkapp
}
step "a provider (prova, with its own account key) and an app (walkapp) exist and have fuel" accounts
generate() { "$DAEMON" generate "$W/secrets" > "$W/deployment.json"; }
step "the daemon makes the provider's custody secret, on this machine only" generate
DEPLOYMENT=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["deployment"])' "$W/deployment.json")
# FOR THIS THROW-AWAY DEVELOPMENT CHAIN ONLY: "sign_unproven". The chain has
# one producer, so it is crash-tolerant and gives no proof that a block is
# final; a daemon that signs on proof (its configuration names the chain's
# id: README.md, "Daemon") would sign nothing here.
cat > "$W/daemon.json" <<JSON
{"node_url":"unix:$CHAIN/socket","host":"signhash.$PSIBASE_HOST","chain_url":"http://$PSIBASE_HOST/","cli_proxy":"unix:$CHAIN/socket",
 "cli":"$PSIBASE","provider":"prova","key_path":"$W/secrets/signer-0.key","auth_key_path":"$W/provider-account.key",
 "deployment":"$DEPLOYMENT","journal":"$W/journal.json","sign_unproven":true}
JSON

step "signhash names its provider (init)" \
    push "[{\"sender\":\"signhash\",\"service\":\"signhash\",\"method\":\"init\",\"data\":{\"deployment\":\"$DEPLOYMENT\",\"providers\":[\"prova\"]}}]"

# AN APP ASKS FOR A KEY; THE DAEMON PUBLISHES IT.
new_key() { KEY=$(answer walkapp newKey '{"provider":"prova"}') && [ "$KEY" = 1 ]; }
step "walkapp asks prova for a key (newKey): key 1" new_key
# The daemon acts only on what is final, so it is run until it has acted.
until_true() { # <tries> <test command...>: one daemon cycle, then the test
    local tries=$1; shift
    for _ in $(seq 1 "$tries"); do
        "$DAEMON" once "$W/daemon.json" || true
        if "$@"; then return 0; fi
        sleep 2
    done
    return 1
}
key_published() { ROOT=$(answer walkapp getKey '{"key":1}' | python3 -c 'import json,sys; print(json.load(sys.stdin)["public_root"])') && [ -n "$ROOT" ]; }
step "the daemon sees the request when it is final and publishes the key's public half" until_true 20 key_published

# THE APP ASKS FOR A SIGNATURE; THE DAEMON SIGNS.
DIGEST=$(printf 'the signing walk' | shasum -a 256 | cut -d' ' -f1)
request() { REQUEST=$(answer walkapp requestHash "{\"key\":1,\"path\":[0,9],\"hash\":\"$DIGEST\"}") && [ "$REQUEST" = 1 ]; }
step "walkapp asks for a signature of a digest under child 0/9 of its key (requestHash): request 1" request
refused() { ! push "[{\"sender\":\"prova\",\"service\":\"signhash\",\"method\":\"requestHash\",\"data\":{\"key\":1,\"path\":[],\"hash\":\"$DIGEST\"}}]"; }
step "the provider itself cannot ask for a signature with the app's key" refused
signed() { answer walkapp getRequest '{"request":1}' > "$W/request.json" && python3 -c 'import json,sys; r=json.load(open(sys.argv[1])); sys.exit(0 if r["complete"] and len(r["signature"]) == 128 else 1)' "$W/request.json"; }
step "the daemon signs exactly that digest and publishes the signature" until_true 20 signed
nothing_waits() {
    curl -s --unix-socket "$CHAIN/socket" -H "Host: signhash.$PSIBASE_HOST" "http://localhost/snapshot?provider=prova" |
        python3 -c 'import json,sys; s=json.load(sys.stdin); sys.exit(0 if not s["keys"] and not s["requests"] else 1)'
}
step "nothing is left waiting for the provider (GET /snapshot)" nothing_waits
# The signature is checked here too, outside the chain, with openssl:
# secp256k1 ECDSA over the digest, against the public key the chain holds.
verify_outside() {
    python3 - "$W/request.json" "$DIGEST" "$W" <<'PY'
import json, subprocess, sys
r = json.load(open(sys.argv[1])); digest = bytes.fromhex(sys.argv[2]); w = sys.argv[3]
assert r["hash"] == sys.argv[2]
pub = bytes.fromhex(r["public_key"]); sig = bytes.fromhex(r["signature"])
def der_int(b):
    b = b.lstrip(b"\0") or b"\0"
    if b[0] & 0x80: b = b"\0" + b
    return b"\x02" + bytes([len(b)]) + b
body = der_int(sig[:32]) + der_int(sig[32:])
open(w + "/sig.der", "wb").write(b"\x30" + bytes([len(body)]) + body)
open(w + "/digest.bin", "wb").write(digest)
# SubjectPublicKeyInfo for a compressed secp256k1 point.
spki = bytes.fromhex("3036301006072a8648ce3d020106052b8104000a032200") + pub
open(w + "/pub.der", "wb").write(spki)
out = subprocess.run(["openssl", "pkeyutl", "-verify", "-pubin", "-inkey", w + "/pub.der", "-keyform", "DER", "-in", w + "/digest.bin", "-sigfile", w + "/sig.der"], capture_output=True, text=True)
print(out.stdout, out.stderr)
sys.exit(0 if "Signature Verified Successfully" in out.stdout else 1)
PY
}
step "the signature on the chain verifies against the key on the chain, checked outside it with openssl" verify_outside
