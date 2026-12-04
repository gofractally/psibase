#!/bin/bash
# Boot a throwaway chain for the page-load baseline (gofractally/psibase#2315).
#
#   boot-chain.sh <build-dir> [port] [chain-dir]
#
# Starts psinode from <build-dir> on https://$PSIBASE_HOST:<port> (default host
# psibase.localhost; port
# 8553) in <chain-dir> (default: a new directory under /tmp), boots DevDefault,
# installs the sign-up service with its development provider (no identity
# check, so no stand-in OAuth server is needed), creates the sponsor account,
# names it as the sponsor whose new accounts are funded, and turns the identity
# gate on, so a signed-out visit to an app is redirected
# to the sign-in page as it is on a deployment.
#
# Prints the chain directory and the node's PID; the node keeps running.
# Stop it with:  kill <pid>     (the PID is also in <chain-dir>/psinode.pid)
#
# Extra psinode options go in PSINODE_ARGS, e.g. PSINODE_ARGS="--http-timeout 120"
# (the mobile profile needs it: see README.md).
#
# TLS: uses the developer CA in ~/.psibase-dev-ca (a certificate for
# psibase.localhost and *.psibase.localhost that the system trusts). Passkeys
# need a secure context, hence https.
set -euo pipefail
BUILD=${1:?usage: boot-chain.sh <build-dir> <port> [chain-dir]}
PORT=${2:?usage: boot-chain.sh <build-dir> <port> [chain-dir]  (there is no default port)}
DIR=${3:-$(mktemp -d /tmp/pl-chain.XXXXXX)}
# The network's host name. Each test network gets one of its own
# (PSIBASE_HOST=mynet.localhost), so that what a browser keeps for one
# network (passkeys, cookies, storage) is never offered to another; any
# name under .localhost resolves to this machine.
HOST=${PSIBASE_HOST:-psibase.localhost}
# PSIBASE_CA: another developer CA's directory (ca.pem, ca.key). The default one signs names under
# .localhost only; a network under another name (Safari needs one under a real public suffix, such as
# <name>.lvh.me, which resolves to this machine: gofractally/psibase#2376) has a CA of its own.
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
mkdir -p "$DIR"
cd "$BUILD"
[ -x ./psinode ] && [ -x ./rust/release/psibase ] || { echo "no psinode / psibase in $BUILD" >&2; exit 1; }

# A node with a listener starts only if it has an admin passkey or is given a
# one-time password to enrol one with (gofractally/psibase#2395). A fresh
# chain has no passkey, so it is given one: the caller's, or one made here.
# It is printed at the end with the admin page's address; it is good once.
: "${PSIBASE_ADMIN_ENROLL_PASSWORD:=$(python3 -c "import secrets;print('-'.join(secrets.token_hex(3) for _ in range(4)))")}"
export PSIBASE_ADMIN_ENROLL_PASSWORD
nohup ./psinode "$DIR" --producer prod --host $HOST \
    --listen "https://127.0.0.1:$PORT" --listen "$DIR/socket" \
    --tls-cert "$CERT" --tls-key "$KEY" ${PSINODE_ARGS:-} > "$DIR/node.log" 2>&1 &
PID=$!
echo $PID > "$DIR/psinode.pid"
for _ in $(seq 1 60); do [ -S "$DIR/socket" ] && break; sleep 0.5; done
kill -0 $PID 2>/dev/null || { echo "psinode did not start; see $DIR/node.log" >&2; exit 1; }

P() { ./rust/release/psibase "$@" --proxy "unix:$DIR/socket"; }
API="-a http://$HOST/"
SRC="--package-source share/psibase/packages"
P boot $API -p prod $SRC DevDefault > "$DIR/boot.log" 2>&1 || { echo "boot failed; see $DIR/boot.log" >&2; kill $PID; exit 1; }
sleep 5
P install $API $SRC --local -y XSignup > "$DIR/signup-install.log" 2>&1 || { echo "XSignup install failed" >&2; kill $PID; exit 1; }

# What only the node's admin may ask goes over the node's own socket, which is
# the admin's way in that needs no sign-in: a node started with a one-time
# password for an admin passkey (PSIBASE_ADMIN_ENROLL_PASSWORD) does not take
# a connection to its port from this machine for an admin's. Over the socket
# the request is plain http and the service is named by the Host of the URL.
A() { curl -sS --unix-socket "$DIR/socket" "$@"; }
R="--resolve x-signup.$HOST:$PORT:127.0.0.1"
A -X PUT "http://x-signup.$HOST/config" -H "Content-Type: application/json" \
    -d '{"open":true,"sponsor":"signupsvc","dev_provider":true,"providers":[]}' -o /dev/null -w "signup config: %{http_code}\n"
A "http://x-signup.$HOST/sponsor" | python3 -c "import json,sys;open('$DIR/sponsor.pem','w').write(json.load(sys.stdin)['key'])"
P create $API -k "$DIR/sponsor.pem" signupsvc > "$DIR/sponsor.log" 2>&1 || { echo "sponsor account failed; see $DIR/sponsor.log" >&2; }
# Billing is on from the boot (the Genesis package): the sponsor is named to the
# service that funds new accounts, which gives it fuel and lets it have each
# account it creates funded (100 PSI and a full buffer of fuel) as it creates it.
echo '[{"sender":"prod","service":"genesis","method":"set_sponsor","data":{"account":"signupsvc","enabled":true}}]' \
    | P push $API - >> "$DIR/sponsor.log" 2>&1 || { echo "naming the sponsor failed; see $DIR/sponsor.log" >&2; }
A -X PUT "http://x-http.$HOST/identity_gate" -H "Content-Type: application/json" \
    -d '{"required":true}' -o /dev/null -w "identity gate: %{http_code}\n"
# (Anyone may ask this one: it is asked as a visitor would, through the port.)
echo "signup status: $(curl -sS $R "https://x-signup.$HOST:$PORT/status")"
echo "chain: $DIR"
echo "pid:   $PID"
echo "url:   https://$HOST:$PORT"
echo "admin: https://x-admin.$HOST:$PORT   one-time password: $PSIBASE_ADMIN_ENROLL_PASSWORD"
echo "$PSIBASE_ADMIN_ENROLL_PASSWORD" > "$DIR/admin-enroll-password.txt"
