#!/bin/bash
# What open-signup.sh sends the sign-up service as its configuration:
#
#   - THE BUILT-IN STAND-IN ("Development sign-in (no identity check)") IS
#     SENT AS OFF, and as on only for the argument --dev-provider. No
#     variable switches it on, and no default does.
#   - one provider's entry, of the arguments that name it, and no secret;
#   - nothing is sent where the paying account is not named, or where a
#     named provider lacks what the service needs to offer it. (The billing
#     service may be left out: the chain is asked who bills, after the
#     configuration is sent.)
#
#   bash tools/signup/open-signup-config.test.sh
#
# No node is needed: `curl` is a stand-in that notes the request it is given
# and then fails, which ends the script at its first request (the
# configuration). What it made is removed file by file when it ends.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd -P)
ROOT=$(mktemp -d "${TMPDIR:-/tmp}/open-signup-config-test.XXXXXX")
mkdir "$ROOT/bin" "$ROOT/tmp"
cat > "$ROOT/bin/curl" <<STUB
#!/bin/bash
printf '%s\n' "\$@" > "$ROOT/asked"
while [ \$# -gt 1 ]; do
    if [ "\$1" = "-d" ]; then printf '%s' "\$2" > "$ROOT/body"; fi
    shift
done
exit 7
STUB
chmod +x "$ROOT/bin/curl"

tidy() {
    rm -f -- "$ROOT/bin/curl" "$ROOT/asked" "$ROOT/body" "$ROOT/out"
    rmdir -- "$ROOT/bin" "$ROOT/tmp" "$ROOT"
}
fail() { echo "FAIL $1" >&2; [ ! -f "$ROOT/out" ] || sed 's/^/     | /' "$ROOT/out" >&2; tidy; exit 1; }

# Runs the script with these arguments before the node's socket, the
# network's name and the psibase command. It never succeeds: there is no node.
run() {
    rm -f -- "$ROOT/asked" "$ROOT/body" "$ROOT/out"
    if PATH="$ROOT/bin:$PATH" TMPDIR="$ROOT/tmp" bash "$HERE/open-signup.sh" "$@" "$ROOT/no-socket" test.localhost /usr/bin/false > "$ROOT/out" 2>&1; then
        fail "the script succeeded with no node: $*"
    fi
}
# What the configuration that was sent says of `$1` (a Python expression
# over `c`, the configuration), as JSON; or, in words, that there is none
sent() {
    if [ ! -f "$ROOT/body" ]; then echo "(no configuration was sent)"; return 0; fi
    python3 -I -c 'import json, sys; c = json.load(open(sys.argv[1])); print(json.dumps(eval(sys.argv[2]), sort_keys=True))' "$ROOT/body" "$1" 2> /dev/null \
        || echo "(what was sent is not a configuration, or has no such member: $(cat "$ROOT/body"))"
}
same() { [ "$1" = "$2" ] || fail "$3: $1 (expected $2)"; }
# The one request that was made is the configuration's.
put_config() {
    [ -f "$ROOT/asked" ] || fail "no request was made"
    grep -q -x -e '-X' "$ROOT/asked" && grep -q -x 'PUT' "$ROOT/asked" && grep -q -x 'http://x-signup.test.localhost/config' "$ROOT/asked" \
        || fail "the request was not PUT x-signup/config: $(tr '\n' ' ' < "$ROOT/asked")"
}
nothing_sent() { [ ! -f "$ROOT/asked" ] || fail "$1, and a request was made all the same: $(tr '\n' ' ' < "$ROOT/asked")"; grep -q -- "$2" "$ROOT/out" || fail "$1, and the refusal does not say \"$2\""; }

# 1. THE STAND-IN IS OFF unless it is asked for: said as false, not left out.
run --billing vserver --from prod
same "$(sent 'c["dev_provider"]')" false "with no argument for it, dev_provider was sent as"
put_config
same "$(sent '[c["open"], c["inviter"], "providers" in c]')" '[true, "signupsvc", false]' "open, the inviting account and whether providers were sent"

# 2. ... and on for the argument, in so many words.
run --billing vserver --from prod --dev-provider
same "$(sent 'c["dev_provider"]')" true "with --dev-provider, dev_provider was sent as"
put_config

# 3. No variable switches it on: the one that could is refused, and nothing is sent.
rm -f -- "$ROOT/asked" "$ROOT/body" "$ROOT/out"
if SIGNUP_CONFIG='"dev_provider":true' PATH="$ROOT/bin:$PATH" TMPDIR="$ROOT/tmp" bash "$HERE/open-signup.sh" --billing vserver --from prod "$ROOT/no-socket" test.localhost /usr/bin/false > "$ROOT/out" 2>&1; then
    fail "the script succeeded with SIGNUP_CONFIG set"
fi
nothing_sent "SIGNUP_CONFIG was set" "SIGNUP_CONFIG is no longer read"

# 4. A provider's entry: what was named, as it was named, and the stand-in off.
run --billing vserver --from prod --inviter host-inviter --gift 2.5 --max-per-day 7 \
    --provider-name github --provider-client-id the-client \
    --provider-authorize-url https://provider.test.localhost:9443/authorize \
    --provider-token-url https://provider.test.localhost:9443/token \
    --provider-user-url https://provider.test.localhost:9443/user \
    --provider-id-field id --provider-handle-field login --provider-token-auth post
same "$(sent 'c["providers"]')" '[{"authorize_url": "https://provider.test.localhost:9443/authorize", "client_id": "the-client", "handle_field": "login", "id_field": "id", "name": "github", "token_auth": "post", "token_url": "https://provider.test.localhost:9443/token", "user_url": "https://provider.test.localhost:9443/user"}]' "the provider's entry"
same "$(sent '[c["dev_provider"], c["inviter"], c["gift"], c["max_per_day"], "fuel" in c, "max_total" in c]')" '[false, "host-inviter", "2.5", 7, false, false]' "beside a provider: the stand-in, the inviter, the gift, the limit, and what was left out"
# (Text with a quote and a space is one member, not a broken configuration.)
run --billing vserver --from prod --provider-name github --provider-client-id the-client --provider-label 'Git "Hub" (stand-in)' --provider-scope 'read:user user:email'
same "$(sent '[c["providers"][0]["label"], c["providers"][0]["scope"]]')" '["Git \"Hub\" (stand-in)", "read:user user:email"]' "a label and a scope with spaces and quotes"

# 5. A provider's secret is no argument: it is in the node's vault.
run --billing vserver --from prod --provider-name github --provider-client-id the-client --provider-client-secret hunter2
nothing_sent "a client secret was given as an argument" "--provider-client-secret is no argument"

# 6. A provider the service would not offer is not sent: a name with nothing
#    built in needs every setting.
run --billing vserver --from prod --provider-name standin --provider-client-id the-client \
    --provider-authorize-url https://p/authorize --provider-token-url https://p/token --provider-user-url https://p/user \
    --provider-id-field id --provider-handle-field login
nothing_sent "a provider of another name had no scope" "--provider-scope is needed"
run --billing vserver --from prod --provider-name standin --provider-client-id the-client \
    --provider-authorize-url https://p/authorize --provider-token-url https://p/token --provider-user-url https://p/user \
    --provider-id-field id --provider-handle-field login --provider-scope openid
same "$(sent 'c["providers"][0]["name"]')" '"standin"' "a provider of another name with every setting"

# 7. The paying account has no default. The billing service may be left
#    out (the chain is asked who bills, later): the configuration is sent.
run --billing vserver
nothing_sent "no paying account was named" "--from is needed"
run --from prod
put_config
same "$(sent '[c["open"], c["dev_provider"]]')" '[true, false]' "with --billing left out, open and dev_provider were sent as"
# ... and what is given for it is still an account's name.
run --billing 'Not An Account' --from prod
nothing_sent "--billing was no account name" "is not an account name"

tidy
echo "ok   open-signup.sh sends the stand-in as off unless --dev-provider asks for it, and one provider's entry as named"
