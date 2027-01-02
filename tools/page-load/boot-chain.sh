#!/bin/bash
# Boot a throwaway chain for the page-load baseline (gofractally/psibase#2315).
#
#   boot-chain.sh <build-dir> [port] [chain-dir]
#
# Starts the node (psinoder of <build-dir>, or the one PSINODE_BIN names)
# as a TEST NODE (--insecure-test-mode) on https://$PSIBASE_HOST:<port> (default host
# psibase.localhost; port
# 8553) in <chain-dir> (default: a new directory under TMPDIR, or /tmp), boots DevDefault,
# installs the sign-up service with its development provider (no identity
# check, so no stand-in OAuth server is needed), creates the account the
# service invites new accounts as and funds it from the treasury
# (tools/signup/open-signup.sh), and turns the identity
# gate on, so a signed-out visit to an app is redirected
# to the sign-in page as it is on a deployment.
#
# REFUSES, before writing anything, a <chain-dir> that exists and is not empty,
# a host or directory a running psinode has, and a port that is bound: see
# "NOTHING IN USE IS TOUCHED" below.
#
# Prints the chain directory and the node's PID; the node keeps running.
# Stop it with:  kill <pid>     (the PID is also in <chain-dir>/psinode.pid)
#
# BOOT_PACKAGES names what the chain is booted with (default DevDefault), e.g.
# BOOT_PACKAGES=ProdDefault. BOOT_KEY is a private key file (`psibase key
# generate`, or PEM): the producer account `prod` is put on that key
# (`psibase boot -k`) and what this script sends as `prod` is signed with it.
# A set without AuthAny (ProdDefault, PrivDefault) needs it: without a key
# the boot puts `prod` on auth-any.
#
# BOOT_SIGNUP says whether this script opens sign-up itself. `open` (the
# default): as said above. `closed`: tools/signup/open-signup.sh is not run, so
# the sign-up service stays as the set installed it, with no configuration, no
# account made for it and nothing paid to it. That is for a chain whose own
# set-up opens sign-up in its own way. Any other value is refused before
# anything is written.
#
# A chain with BOOT_KEY ALWAYS HAS A BLOCK-SIGNING KEY TOO, and there is no
# way to ask for one without: a key of its own is made for the run in
# <chain-dir>/block.key (readable by its owner only; it goes when the chain
# directory is removed), the node is started holding it (`--key`), and the
# chain is booted with it as the producer's block-signing key (`psibase boot
# --block-key`). It is never BOOT_KEY: that one is the ACCOUNT `prod`'s, and
# a block key signs blocks and nothing else. What is sent as an account whose
# authority is the producers' (`root`, and the services' accounts that `root`
# owns: `psibase create` sends as `root`) is signed with BOOT_KEY: the
# producers' authority is proven by the producers' accounts, and `prod` is the
# one producer (gofractally/psibase#2536). The block key's path is printed
# (`block key:`) for the e2e scripts, which find <chain-dir>/block.key by
# themselves and use it only to see its signature refused.
# Without BOOT_KEY nothing signs: `prod` is on auth-any, and so what is the
# producers' is taken from anybody. That form is for tests.
#
# Extra psinode options go in PSINODE_ARGS, e.g. PSINODE_ARGS="--http-timeout 120"
# (the mobile profile needs it: see README.md).
#
# TLS: uses the developer CA in ~/.psibase-dev-ca (a certificate for
# psibase.localhost and *.psibase.localhost that the system trusts). Passkeys
# need a secure context, hence https.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd -P)
BUILD=${1:?usage: boot-chain.sh <build-dir> <port> [chain-dir]}
PORT=${2:?usage: boot-chain.sh <build-dir> <port> [chain-dir]  (there is no default port)}
DIR=${3:-$(mktemp -d "${TMPDIR:-/tmp}/pl-chain.XXXXXX")}
# The network's host name. Each test network gets one of its own
# (PSIBASE_HOST=mynet.localhost), so that what a browser keeps for one
# network (passkeys, cookies, storage) is never offered to another; any
# name under .localhost resolves to this machine.
HOST=${PSIBASE_HOST:-psibase.localhost}
# PSIBASE_CA: another developer CA's directory (ca.pem, ca.key). The default one signs names under
# .localhost only; a network under another name (Safari needs one under a real public suffix, such as
# <name>.lvh.me, which resolves to this machine: gofractally/psibase#2376) has a CA of its own.
# NOTHING IN USE IS TOUCHED. Before this script writes anything (it once
# truncated a running node's node.log and replaced its boot.log and
# psinode.pid before the new psinode failed on the database lock): a chain
# directory that exists and is not empty, a psinode running with this
# directory or this host, or a listener on the port each end the run here.
# There is no flag to go on regardless: every booted chain gets a new name,
# and removing an old directory is the caller's own act.
refuse() { echo "boot-chain.sh: $1" >&2; exit 3; }
SIGNUP=${BOOT_SIGNUP:-open}
case "$SIGNUP" in
    open|closed) ;;
    *) refuse "BOOT_SIGNUP is \`open\` (the default) or \`closed\`, not \`$SIGNUP\`" ;;
esac
if [ -e "$DIR" ] && { [ ! -d "$DIR" ] || [ -n "$(ls -A "$DIR" 2>/dev/null)" ]; }; then
    refuse "chain directory $DIR exists: choose a new name (every booted chain gets a new one) or remove it yourself"
fi
# (Compared with the directory as it is named and as it resolves: /tmp is /private/tmp on a Mac.)
REAL=$( (cd "$DIR" 2>/dev/null && pwd -P) || echo "$DIR")
RUNNING=$(ps -axo pid=,command= | awk -v dir="$DIR" -v real="$REAL" -v host="$HOST" '
    { exe = $2; sub(/.*\//, "", exe); if (exe != "psinode" && exe != "psinoder") next
      for (i = 3; i <= NF; i++) {
          d = $i; sub(/\/+$/, "", d)
          if (d == dir || d == real) { print "pid " $1 " runs with the directory " $i; next }
          if (($i == "--host" && $(i + 1) == host) || $i == "--host=" host) { print "pid " $1 " runs with --host " host; next }
      } }')
[ -z "$RUNNING" ] || refuse "a node is running for this chain ($(echo "$RUNNING" | head -1)): choose a new name and host, or stop it yourself"
# (lsof exits 1 when nothing listens, which is the usual case: that must not end the script.)
LISTENING=$( (lsof -nP -iTCP:"$PORT" -sTCP:LISTEN 2>/dev/null || true) | awk 'NR > 1 { print $1 " (pid " $2 ")"; exit }')
[ -z "$LISTENING" ] || refuse "port $PORT is in use by $LISTENING: choose another port, or stop it yourself"
CA=${PSIBASE_CA:-$HOME/.psibase-dev-ca}
CERT=${PSIBASE_TLS_CERT:-$CA/$HOST.pem}
KEY=${PSIBASE_TLS_KEY:-$CA/$HOST.key}
if [ ! -f "$CERT" ] || [ ! -f "$KEY" ]; then
    # A certificate for this host and its subdomains, from the developer CA
    # the system already trusts.
    [ -f "$CA/ca.key" ] && [ -f "$CA/ca.pem" ] || { echo "no certificate for $HOST and no developer CA in $CA to make one" >&2; exit 1; }
    CNF=$(mktemp)
    printf '[req]\ndistinguished_name = dn\nprompt = no\n[dn]\nCN = %s\n[v3_leaf]\nbasicConstraints = critical, CA:FALSE\nkeyUsage = critical, digitalSignature\nextendedKeyUsage = serverAuth\nsubjectAltName = DNS:%s, DNS:*.%s\nauthorityKeyIdentifier = keyid\n' "$HOST" "$HOST" "$HOST" > "$CNF"
    openssl ecparam -name prime256v1 -genkey -noout -out "$KEY" 2>/dev/null
    openssl req -new -key "$KEY" -config "$CNF" 2>/dev/null |
        openssl x509 -req -CA "$CA/ca.pem" -CAkey "$CA/ca.key" -CAcreateserial -days 825 \
            -extfile "$CNF" -extensions v3_leaf -out "$CERT" 2>/dev/null
    rm -f "$CNF"
    [ -s "$CERT" ] || { echo "could not make a certificate for $HOST" >&2; exit 1; }
    echo "made a certificate for $HOST and *.$HOST"
fi
cd "$BUILD"
BUILD=$(pwd -P)
# PSINODE_BIN: the node to start (default the build directory's psinoder,
# the Rust node: the node that has a vault). A binary that is not in an
# installation finds the node-local services (share/psibase) through
# PSINODE_RS_PREFIX, which is set to the build directory unless the caller
# set it. Node and packages must be of one commit.
NODE=${PSINODE_BIN:-./rust/rust-node-target/release/psinoder}
[ -x "$NODE" ] && [ -x ./rust/release/psibase ] || { echo "no node at $NODE / no psibase in $BUILD" >&2; exit 1; }
export PSINODE_RS_PREFIX=${PSINODE_RS_PREFIX:-$BUILD}
# A node does nothing until its vault is unlocked (an admin's passkey at
# x-admin; rust/node/psinode/VAULT.md), and on such a node nothing is an
# admin's but a passkey's session. This script boots a chain with nobody at
# a browser and sets it up over the node's socket, so its node is ALWAYS a
# test node: --insecure-test-mode, the vault unlocked with no passkey and
# the socket its admin, which the node takes only on this machine and under
# .localhost or lvh.me. A node for others to reach is not started here: see
# packages/local/XAdmin/ui/e2e/production-walk.mjs for that start.
TEST_MODE=--insecure-test-mode
mkdir -p "$DIR"

# A node with a listener starts only if it has an admin passkey or is given a
# one-time password to enrol one with (gofractally/psibase#2395). A fresh
# chain has no passkey, so it is given one: the caller's, or one made here.
# It is printed at the end with the admin page's address; it is good once.
: "${PSIBASE_ADMIN_ENROLL_PASSWORD:=$(python3 -c "import secrets;print('-'.join(secrets.token_hex(3) for _ in range(4)))")}"
export PSIBASE_ADMIN_ENROLL_PASSWORD
# With BOOT_KEY, the block-signing key: made here, for this chain only, and
# held by the node from its start. (The node takes it as the string, on its
# command line: `--key`. A key of a chain that is thrown away.)
BLOCK_KEY=
NODE_KEY_ARGS=()
if [ -n "${BOOT_KEY:-}" ]; then
    [ -f "$BOOT_KEY" ] || { echo "no key file at $BOOT_KEY" >&2; exit 1; }
    BLOCK_KEY=$DIR/block.key
    ./rust/release/psibase key generate -o "$BLOCK_KEY" > /dev/null 2>&1 || { echo "could not make a block-signing key at $BLOCK_KEY" >&2; exit 1; }
    chmod 600 "$BLOCK_KEY"
    NODE_KEY_ARGS=(--key "$(cat "$BLOCK_KEY")")
fi
nohup "$NODE" "$DIR" --producer prod ${NODE_KEY_ARGS[@]+"${NODE_KEY_ARGS[@]}"} --host $HOST \
    --listen "https://127.0.0.1:$PORT" --listen "$DIR/socket" \
    --tls-cert "$CERT" --tls-key "$KEY" $TEST_MODE ${PSINODE_ARGS:-} > "$DIR/node.log" 2>&1 &
PID=$!
echo $PID > "$DIR/psinode.pid"
for _ in $(seq 1 60); do [ -S "$DIR/socket" ] && break; sleep 0.5; done
kill -0 $PID 2>/dev/null || { echo "$NODE did not start; see $DIR/node.log" >&2; exit 1; }
[ -S "$DIR/socket" ] || { echo "$NODE (pid $PID) made no socket at $DIR/socket in 30 s; see $DIR/node.log" >&2; exit 1; }

P() { ./rust/release/psibase "$@" --proxy "unix:$DIR/socket"; }
API="-a http://$HOST/"
SRC="--package-source share/psibase/packages"
SIGN=()
BOOT_KEY_ARGS=()
if [ -n "${BOOT_KEY:-}" ]; then
    # `prod` signs with BOOT_KEY, and so does `root` (as which `psibase
    # create` sends): it is the producers', and `prod` is the producer.
    SIGN=(--sign "$BOOT_KEY")
    BOOT_KEY_ARGS=(-k "$BOOT_KEY" --block-key "$BLOCK_KEY")
fi
P boot $API -p prod ${BOOT_KEY_ARGS[@]+"${BOOT_KEY_ARGS[@]}"} $SRC ${BOOT_PACKAGES:-DevDefault} > "$DIR/boot.log" 2>&1 || { echo "boot failed; see $DIR/boot.log" >&2; kill $PID; exit 1; }
sleep 5
P install $API $SRC --local -y XSignup > "$DIR/signup-install.log" 2>&1 || { echo "XSignup install failed" >&2; kill $PID; exit 1; }

# The network's token, in <chain-dir>/psi-token: the walks and the demo
# scripts that fund an account from the treasury read it there (chain-tool.mjs
# of the walks of Home's page, tools/apps-demo/fuel.sh and their like).
#
# IT IS ASKED OF THE SERVICE THE CHAIN NAMES AS THE ONE THAT BILLS: `transact`
# says which account that is (getBillingService), and that account says which
# token resources are billed in (get_billing_token). This script names no
# billing service. (It asked an account `genesis` for it, which no set of the
# base installs.)
#
# THERE MAY BE NONE, and then NO psi-token FILE IS WRITTEN (a reader finds no
# file, not an empty one) and the script says why and goes on:
#   - nobody bills on this chain (`transact` names the null account);
#   - the service that bills has named no token (yet);
#   - the chain did not say who bills. That is said as what it is: it is not
#     taken for "nobody bills".
# What a pushed transaction's trace shows the method `$1` answered, as JSON;
# fails where the trace shows no answer of it.
answered() {
    P push $API ${SIGN[@]+"${SIGN[@]}"} --trace json - 2>/dev/null | python3 -c '
import json, sys
def walk(x):
    if isinstance(x, dict):
        a = x.get("action")
        if isinstance(a, dict) and a.get("method") == sys.argv[1] and "retval" in x:
            print(json.dumps(x["retval"])); sys.exit(0)
        for v in x.values(): walk(v)
    elif isinstance(x, list):
        for v in x: walk(v)
try:
    walk(json.load(sys.stdin))
except ValueError:
    pass
sys.exit(1)' "$1"
}
WHO=$(echo '[{"sender":"prod","service":"transact","method":"getBillingService","data":{}}]' | answered getBillingService) || WHO=
case "$WHO" in
    '""') echo "token: nobody bills on this chain (transact names no billing service), so it has no token: no psi-token file is written";;
    '"'*'"')
        BILLING=${WHO#\"}; BILLING=${BILLING%\"}
        case "$BILLING" in
            *[!a-z0-9-]*) echo "token: the chain's answer to who bills is no account's name: no psi-token file is written" >&2;;
            *)
                TOKEN=$(printf '[{"sender":"prod","service":"%s","method":"get_billing_token","data":{}}]' "$BILLING" | answered get_billing_token) || TOKEN=
                case "$TOKEN" in
                    ''|*[!0-9]*) echo "token: the service that bills, $BILLING, has named no token: no psi-token file is written";;
                    *) echo "$TOKEN" > "$DIR/psi-token"; echo "token: #$TOKEN, the token $BILLING bills in (psi-token)";;
                esac;;
        esac;;
    *) echo "token: the chain did not say who bills (transact.getBillingService, sent by prod): no psi-token file is written" >&2;;
esac

# What only the node's admin may ask goes over the node's own socket, which on
# a test node (and on no other) is an admin's by itself: no connection to a
# port is, from this machine or any other. Over the socket the request is
# plain http and the service is named by the Host of the URL.
A() { curl -sS --unix-socket "$DIR/socket" "$@"; }
R="--resolve x-signup.$HOST:$PORT:127.0.0.1"
# EVERY NEW ACCOUNT ENTERS BY AN INVITE (gofractally/psibase#2532): the sign-up
# service makes one for each visitor, as the account `signupsvc`, whose key this
# node holds. WHERE THE CHAIN BILLS IN A TOKEN the invite carries what the
# service is set to give: a full buffer of fuel, and 100 of the token that
# wait, held by the invite service, until the new account accepts the token
# and takes them. The account pays for that out of its own balance, which the
# treasury (`prod`) fills here. WHERE NOBODY BILLS an invite carries nothing
# and the account needs nothing: it is made, and sign-up opens.
# (No billing service is named: the script that opens sign-up asks the chain
# who bills. A set that names a billing service which has named no token yet
# does not open sign-up: signup-open.log says so in the script's words.
# THE DEVELOPMENT PROVIDER IS ASKED FOR HERE, in so many words: the script
# that opens sign-up switches it on for no other reason.)
if [ "$SIGNUP" = open ]; then
    bash "$HERE/../signup/open-signup.sh" --from prod --dev-provider \
        "$DIR/socket" "$HOST" "$PWD/rust/release/psibase" -a "http://$HOST/" --proxy "unix:$DIR/socket" ${SIGN[@]+"${SIGN[@]}"} \
        > "$DIR/signup-open.log" 2>&1 || { echo "opening sign-up failed; see $DIR/signup-open.log" >&2; }
else
    echo "sign-up: left closed (BOOT_SIGNUP=closed): tools/signup/open-signup.sh was not run"
fi
A -X PUT "http://x-http.$HOST/identity_gate" -H "Content-Type: application/json" \
    -d '{"required":true}' -o /dev/null -w "identity gate: %{http_code}\n"
# (Anyone may ask this one: it is asked as a visitor would, through the port.)
echo "signup status: $(curl -sS $R "https://x-signup.$HOST:$PORT/status")"
echo "chain: $DIR"
[ -z "$BLOCK_KEY" ] || echo "block key: $BLOCK_KEY"
echo "pid:   $PID"
echo "node:  $NODE"
echo "url:   https://$HOST:$PORT"
echo "admin: https://x-admin.$HOST:$PORT   one-time password: $PSIBASE_ADMIN_ENROLL_PASSWORD"
echo "$PSIBASE_ADMIN_ENROLL_PASSWORD" > "$DIR/admin-enroll-password.txt"
