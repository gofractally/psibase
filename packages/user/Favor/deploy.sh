#!/usr/bin/env bash
# Build Favor and deploy it. Defaults to the local chain.
#
#   ./packages/user/Favor/deploy.sh
#   API=https://pinkduck.lol KEY_FILE=favor.pem ./packages/user/Favor/deploy.sh
#
# Signing: a local API gets unsigned transactions. Any other API needs
# KEY_FILE=/path/to/key.pem, the private key of the account `favor`.
#
# Routing key: path payments fail until `favor` has one. A deploy sets it
# only when `routingReady` is false, so redeploying does not invalidate open
# quotes. `ROTATE_KEY=1` forces a new one, which does.
set -euo pipefail

API="${API:-http://psibase.localhost:8080}"
API="${API%/}"
scheme="${API%%://*}"
hostport="${API#*://}"
service_url() { echo "${scheme}://$1.${hostport}"; }
SENDER=favor
QUERY="${SENDER}+1"

SCRIPT_DIR=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
REPO_ROOT=$(cd "$SCRIPT_DIR/../../.." && pwd)
PACKAGES="$REPO_ROOT/packages"
USER_WS="$PACKAGES/user"
SCHEMA="$USER_WS/target/wasm32-wasip1/release"
PSI="$SCHEMA/packages/Favor.psi"
WORKDIR=$(mktemp -d)
EXTRACT="$WORKDIR/psi"
trap 'rm -rf "$WORKDIR"' EXIT

umask 077

SIGN_ARGS=()
if [[ -n "${KEY_FILE:-}" ]]; then
    [[ -f "$KEY_FILE" ]] || {
        echo "error: KEY_FILE $KEY_FILE not found" >&2
        exit 1
    }
    SIGN_ARGS=(-s "$KEY_FILE")
elif [[ "$hostport" != localhost* && "$hostport" != *.localhost* ]]; then
    echo "error: set KEY_FILE to the private key (PEM) of ${SENDER} on ${API}" >&2
    exit 1
fi

need() {
    command -v "$1" >/dev/null || {
        echo "error: missing $1" >&2
        exit 1
    }
}
need cargo-psibase
need psibase
need unzip
need curl
need yarn

# An unbooted node answers every request with a redirect to x-admin, which
# makes later steps fail with a confusing 401.
if curl -sS --max-time 20 "${API}/common/tapos/head" | grep -q 'not connected to any psibase network'; then
    echo "error: ${API} has no chain. Boot it from x-admin first." >&2
    exit 1
fi

account_exists() {
    local name=$1
    local json
    json=$(curl -sS --max-time 20 \
        "$(service_url accounts)/graphql" \
        -H 'content-type: application/json' \
        -d "{\"query\":\"{ getAccount(accountName: \\\"${name}\\\") { accountNum } }\"}")
    [[ "$json" == *'"accountNum"'* ]]
}

push_json() {
    local file=$1
    psibase push -a "$API" "${SIGN_ARGS[@]}" "$file"
}

# Whether `favor` has a routing key. Public query, no sign-in.
routing_ready() {
    local json
    json=$(curl -sS --max-time 20 \
        "$(service_url "$SENDER")/graphql" \
        -H 'content-type: application/json' \
        -d '{"query":"{ routingReady }"}')
    [[ "$json" == *'"routingReady":true'* ]]
}

if [[ "${SKIP_BUILD:-0}" != 1 ]]; then
    echo "==> UI"
    (cd "$PACKAGES" && yarn install && yarn workspace @psibase/favor-ui build)

    echo "==> package"
    (cd "$SCRIPT_DIR" && cargo-psibase -p favor-pkg package)
fi

[[ -f "$PSI" ]] || {
    echo "error: missing $PSI (run without SKIP_BUILD=1)" >&2
    exit 1
}

mkdir -p "$EXTRACT"
unzip -o "$PSI" -d "$EXTRACT" >/dev/null

echo "==> create ${QUERY} (if needed)"
if account_exists "$QUERY"; then
    echo "    already exists"
else
    psibase create -a "$API" "${SIGN_ARGS[@]}" -S "$SENDER" -o "$SENDER" "$QUERY"
fi

echo "==> deploy ${SENDER}"
psibase deploy -a "$API" "${SIGN_ARGS[@]}" "$SENDER" \
    "$EXTRACT/service/${SENDER}.wasm" "$SCHEMA/favor.schema.json"

echo "==> deploy ${QUERY}"
psibase deploy -a "$API" "${SIGN_ARGS[@]}" "$QUERY" \
    "$EXTRACT/service/${SENDER}/1.wasm" "$SCHEMA/r-favor.schema.json"

echo "==> registerServer + dyn-ld + enableSpa + init"
ACTIONS="$EXTRACT/actions.json"
cat > "$ACTIONS" <<EOF
[
  {
    "sender": "${SENDER}",
    "service": "http",
    "method": "registerServer",
    "data": { "server": "${QUERY}" }
  },
  {
    "sender": "${SENDER}",
    "service": "dyn-ld",
    "method": "link",
    "data": {
      "group": "Favor",
      "deps": [
        {"name": "favor", "service": "${SENDER}"},
        {"name": "r-favor", "service": "${QUERY}"},
        {"name": "accounts", "service": "accounts"},
        {"name": "config", "service": "config"},
        {"name": "host", "service": "host"},
        {"name": "http", "service": "http"},
        {"name": "invite", "service": "invite"},
        {"name": "permissions", "service": "perms"},
        {"name": "sites", "service": "sites"},
        {"name": "tokens", "service": "tokens"},
        {"name": "r-tokens", "service": "tokens+1"},
        {"name": "transact", "service": "transact"}
      ]
    }
  },
  {
    "sender": "${SENDER}",
    "service": "sites",
    "method": "enableSpa",
    "data": { "enable": true }
  },
  {
    "sender": "${SENDER}",
    "service": "${SENDER}",
    "method": "init",
    "data": {}
  }
]
EOF
push_json "$ACTIONS"

echo "==> routing key"
if [[ "${ROTATE_KEY:-0}" == 1 ]] || ! routing_ready; then
    # 32 random bytes as a JSON list of numbers (`secret` is a Vec<u8>).
    # Written to the temp dir, never printed. The key
    # is still recorded on chain: it is objective state, so any service and
    # anyone reading history can read it. It keeps hops out of the UI and
    # plugin. It does not hide a route from validators.
    SECRET=$(head -c 32 /dev/urandom | od -An -tu1 -v | tr -s ' \n' ' ' | sed 's/^ //; s/ $//; s/ /,/g')
    KEY_ACTIONS="$EXTRACT/rotate-key.json"
    cat > "$KEY_ACTIONS" <<EOF
[
  {
    "sender": "${SENDER}",
    "service": "${SENDER}",
    "method": "rotate_key",
    "data": { "secret": [${SECRET}] }
  }
]
EOF
    push_json "$KEY_ACTIONS"
    rm -f "$KEY_ACTIONS"
    unset SECRET
    echo "    provisioned (open quotes no longer open)"
else
    echo "    already set (ROTATE_KEY=1 to replace it)"
fi

echo "==> upload UI"
psibase upload -a "$API" "${SIGN_ARGS[@]}" -S "$SENDER" -r "$EXTRACT/data/${SENDER}"

echo "done: $(service_url "$SENDER")/"
