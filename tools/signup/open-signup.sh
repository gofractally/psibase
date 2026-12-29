#!/bin/bash
# Opens sign-up on a node: sets the sign-up service's configuration and
# makes its INVITING ACCOUNT ready (gofractally/psibase#2532).
#
# Every new account enters by an invite. The node's sign-up service
# (x-signup) makes one, as an account the operator controls, for a visitor a
# sign-in provider vouches for; what a new account starts with is what that
# invite carries, paid out of the inviting account's own balance. This does
# what an operator does for that:
#
#   1. PUT x-signup/config: open, the inviting account, and what else is given
#   2. the account, created with the key the node signs as it with
#      (GET x-signup/inviter)
#   and, ON A CHAIN THAT BILLS IN A TOKEN:
#   3. fuel for it, paid by --from into what the billing service holds for it
#   4. its acceptance of the token, which only the node can sign
#      (POST x-signup/inviter/accept)
#   5. tokens for it to give, paid by --from
#
# It names no billing service and no paying account of its own choosing.
# WHO BILLS IS THE CHAIN'S TO SAY: `transact` is asked (getBillingService),
# unless the caller says it with --billing. WHERE THE CHAIN SAYS NOBODY
# BILLS (a default chain of the base system) steps 3 to 5 are left out:
# there is no fuel and no token there, an invite gives nothing, and the
# inviting account needs nothing to make one. An answer that did not come
# or cannot be read is never taken for "nobody bills": the script stops.
#
#:USAGE
#:
#:  open-signup.sh --from <account> [--billing <account>] [options]
#:                 <socket> <host> <psibase> [connection arguments...]
#:
#:  <socket>   the node's own socket: what only its admin may ask goes over it
#:  <host>     the network's name (x-signup is asked at x-signup.<host>)
#:  <psibase>  the psibase command; what follows it is given to each of its
#:             subcommands (-a, --proxy, --sign ...)
#:
#:REQUIRED, with no default:
#:
#:  --from <account>      the account the psibase command sends as (with the
#:                        connection arguments): it asks the chain who bills,
#:                        and on a chain that bills it pays the inviting
#:                        account its fuel and its tokens, out of its own
#:                        balance of the token
#:
#:WHO BILLS:
#:
#:  --billing <account>   the chain's billing service: the account that holds
#:                        every account's fuel, and that says which token
#:                        resources are billed in. LEFT OUT: THE CHAIN IS
#:                        ASKED (transact.getBillingService, sent by --from).
#:                        Given, it is used as given and the chain is not
#:                        asked: for a caller that knows its chain, and for a
#:                        psibase command whose trace does not show the
#:                        answer. Where the chain says nobody bills, nothing
#:                        is paid, no token is asked for, and --token,
#:                        --inviter-fuel and --inviter-balance are not used.
#:
#:THE TOKEN AND THE INVITING ACCOUNT:
#:
#:  --token <number>            the token's number. Left out: the billing
#:                              service is asked (get_billing_token).
#:  --inviter <account>         the inviting account (default signupsvc)
#:  --inviter-fuel <units>      its fuel, in the token's smallest unit
#:                              (default 10000000: 1,000.0000 of a token
#:                              with four places)
#:  --inviter-balance <units>   what it is sent to give (default 1000000000:
#:                              100,000.0000)
#:
#:WHAT AN INVITE GIVES, AND HOW MANY (left out: the service's own default):
#:
#:  --gift <amount>         what a new account is given to spend, as a
#:                          decimal ("100", "2.5"; "0" for none)
#:  --fuel <amount>         what it is given as fuel, as a decimal
#:  --max-per-day <count>   invites in 24 hours
#:  --max-total <count>     invites in all
#:
#:WHO VOUCHES FOR A VISITOR:
#:
#:  --dev-provider   SWITCHES ON THE SERVICE'S BUILT-IN STAND-IN, "Development
#:                   sign-in (no identity check)": anybody who asks is given
#:                   an account. For a chain on the operator's own machine.
#:                   WITHOUT THIS ARGUMENT THE STAND-IN IS SENT AS OFF, and
#:                   nothing else switches it on: no variable, no default.
#:
#:  One provider (OAuth 2, authorization code) may be named:
#:
#:  --provider-name <name>            its name in the configuration, and in
#:                                    the name of its secret (below)
#:  --provider-client-id <id>         the client id the provider issued
#:  --provider-authorize-url <url>    where the visitor is sent to sign in
#:  --provider-token-url <url>        where the node exchanges the code
#:  --provider-user-url <url>         where the node asks who signed in
#:  --provider-id-field <path>        where the answer of user-url has the
#:                                    identity an account is counted by
#:                                    ("id", "data.id")
#:  --provider-handle-field <path>    ... and the name that is shown ("login")
#:  --provider-scope <text>           the scope asked for
#:  --provider-token-auth <how>       how the node shows its client id and
#:                                    secret at token-url: `post` (in the
#:                                    form) or `basic` (in an Authorization
#:                                    header). Default: `post`; `basic` for
#:                                    the name `x`.
#:  --provider-label <text>           what its button says (default: the name)
#:
#:  The names `github` and `x` have the real provider's addresses, fields and
#:  scope built in: for them --provider-client-id is enough, and whatever
#:  else is given replaces the built-in value (a stand-in server under the
#:  name `github` gives its three addresses). For any other name all of
#:  client-id, authorize-url, token-url, user-url, id-field, handle-field
#:  and scope are needed: the service offers no provider that lacks one, and
#:  this script sends no such entry.
#:
#:TWO THINGS A PROVIDER NEEDS THAT THIS SCRIPT DOES NOT DO:
#:
#:  - ITS CLIENT SECRET IS IN THE NODE'S VAULT, under the name
#:    `x-signup.<name>`, and nowhere else: no argument, variable or member of
#:    the configuration carries it. Until it is there the provider is not
#:    offered (GET x-signup/secrets says `secret_set`; this script says so
#:    when it ends). An administrator sets it at the node's admin page
#:    (x-admin, Service secrets), with a touch of the passkey.
#:  - A PROVIDER WHOSE CERTIFICATE IS SIGNED BY A CA OF YOUR OWN (a stand-in
#:    server): the node asks token-url and user-url itself, and trusts that
#:    CA only if it was started with one more `--tls-trustfile <ca.pem>`.
#:    (The files so named stand in place of the system's store: a node
#:    started with any trusts the certificates in them and no others.)
#:
#:ENVIRONMENT:
#:
#:  TMPDIR   where its scratch directory is made (default /tmp). The script
#:           removes the files it made there and then the directory when it
#:           ends; a directory that holds anything else is left, and named.
#:
#:  The variables this script read before (INVITER, SIGNUP_CONFIG,
#:  INVITER_FUEL, INVITER_BALANCE) are refused where they are set: each is
#:  an argument now.
set -euo pipefail
usage() { sed -n 's/^#: \{0,1\}//p' "$0"; }
refuse() { echo "open-signup.sh: $*" >&2; echo "(open-signup.sh --help says every argument)" >&2; exit 2; }

# A variable of the interface this script had is refused, not ignored: a
# caller that still sets one is told, and does not get a configuration it
# did not ask for. (`SIGNUP_CONFIG` could carry `"dev_provider":true`.)
for old in INVITER SIGNUP_CONFIG INVITER_FUEL INVITER_BALANCE; do
    case "$(env | grep -c "^$old=" || true)" in 0) ;; *) refuse "the variable $old is no longer read: say it by an argument";; esac
done
BILLING= FROM= TOKEN= INVITER=signupsvc INVITER_FUEL=10000000 INVITER_BALANCE=1000000000
# Set where the chain was asked who bills and said nobody
NOBODY=
GIFT= FUEL= MAX_PER_DAY= MAX_TOTAL= DEV=0
P_NAME= P_LABEL= P_CLIENT_ID= P_AUTHORIZE_URL= P_TOKEN_URL= P_USER_URL= P_SCOPE= P_ID_FIELD= P_HANDLE_FIELD= P_TOKEN_AUTH=

while [ $# -gt 0 ]; do
    case "$1" in
        --help|-h) usage; exit 0;;
        --dev-provider) DEV=1; shift; continue;;
        --) shift; break;;
        --billing|--from|--token|--inviter|--inviter-fuel|--inviter-balance|--gift|--fuel|--max-per-day|--max-total|\
        --provider-name|--provider-label|--provider-client-id|--provider-authorize-url|--provider-token-url|\
        --provider-user-url|--provider-scope|--provider-id-field|--provider-handle-field|--provider-token-auth)
            [ $# -ge 2 ] || refuse "$1 needs a value";;
        --*) refuse "$1 is no argument of this script";;
        *) break;;
    esac
    case "$1" in
        --billing) BILLING=$2;;
        --from) FROM=$2;;
        --token) TOKEN=$2;;
        --inviter) INVITER=$2;;
        --inviter-fuel) INVITER_FUEL=$2;;
        --inviter-balance) INVITER_BALANCE=$2;;
        --gift) GIFT=$2;;
        --fuel) FUEL=$2;;
        --max-per-day) MAX_PER_DAY=$2;;
        --max-total) MAX_TOTAL=$2;;
        --provider-name) P_NAME=$2;;
        --provider-label) P_LABEL=$2;;
        --provider-client-id) P_CLIENT_ID=$2;;
        --provider-authorize-url) P_AUTHORIZE_URL=$2;;
        --provider-token-url) P_TOKEN_URL=$2;;
        --provider-user-url) P_USER_URL=$2;;
        --provider-scope) P_SCOPE=$2;;
        --provider-id-field) P_ID_FIELD=$2;;
        --provider-handle-field) P_HANDLE_FIELD=$2;;
        --provider-token-auth) P_TOKEN_AUTH=$2;;
    esac
    shift 2
done
[ $# -ge 3 ] || refuse "the node's socket, the network's name and the psibase command are needed"
SOCKET=$1
HOST=$2
CLI=$3
shift 3
CONN=("$@")

account() { # the argument's name, its value
    case "$2" in
        '') refuse "$1 is needed: this script has no default for it";;
        *[!a-z0-9-]*) refuse "$1: \"$2\" is not an account name";;
    esac
}
whole() { # the argument's name, its value
    case "$2" in ''|*[!0-9]*) refuse "$1: \"$2\" is not a whole number";; esac
}
[ -z "$BILLING" ] || account --billing "$BILLING"
account --from "$FROM"
account --inviter "$INVITER"
whole --inviter-fuel "$INVITER_FUEL"
whole --inviter-balance "$INVITER_BALANCE"
[ -z "$TOKEN" ] || whole --token "$TOKEN"
[ -z "$MAX_PER_DAY" ] || whole --max-per-day "$MAX_PER_DAY"
[ -z "$MAX_TOTAL" ] || whole --max-total "$MAX_TOTAL"
case "$P_TOKEN_AUTH" in ''|post|basic) ;; *) refuse "--provider-token-auth is post or basic";; esac
if [ -z "$P_NAME" ]; then
    [ -z "$P_LABEL$P_CLIENT_ID$P_AUTHORIZE_URL$P_TOKEN_URL$P_USER_URL$P_SCOPE$P_ID_FIELD$P_HANDLE_FIELD$P_TOKEN_AUTH" ] \
        || refuse "a provider's settings were given and no --provider-name"
else
    [ -n "$P_CLIENT_ID" ] || refuse "--provider-client-id is needed for the provider $P_NAME"
    case "$P_NAME" in
        github|x) ;;
        *)
            [ -n "$P_AUTHORIZE_URL" ] || refuse "--provider-authorize-url is needed: only github and x have one built in"
            [ -n "$P_TOKEN_URL" ] || refuse "--provider-token-url is needed: only github and x have one built in"
            [ -n "$P_USER_URL" ] || refuse "--provider-user-url is needed: only github and x have one built in"
            [ -n "$P_ID_FIELD" ] || refuse "--provider-id-field is needed: only github and x have one built in"
            [ -n "$P_HANDLE_FIELD" ] || refuse "--provider-handle-field is needed: only github and x have one built in"
            [ -n "$P_SCOPE" ] || refuse "--provider-scope is needed: only github and x have one built in"
            ;;
    esac
fi

# The configuration that is sent. `dev_provider` is always said, and is
# true only for the argument --dev-provider. A PUT sets the whole
# configuration: what is left out has the service's default.
CONFIG=$(OS_INVITER=$INVITER OS_DEV=$DEV OS_GIFT=$GIFT OS_FUEL=$FUEL OS_MAX_PER_DAY=$MAX_PER_DAY OS_MAX_TOTAL=$MAX_TOTAL \
    OS_P_NAME=$P_NAME OS_P_LABEL=$P_LABEL OS_P_CLIENT_ID=$P_CLIENT_ID OS_P_AUTHORIZE_URL=$P_AUTHORIZE_URL \
    OS_P_TOKEN_URL=$P_TOKEN_URL OS_P_USER_URL=$P_USER_URL OS_P_SCOPE=$P_SCOPE OS_P_ID_FIELD=$P_ID_FIELD \
    OS_P_HANDLE_FIELD=$P_HANDLE_FIELD OS_P_TOKEN_AUTH=$P_TOKEN_AUTH python3 -c '
import json, os
said = lambda name: os.environ.get("OS_" + name.upper(), "")
config = {"open": True, "inviter": said("inviter"), "dev_provider": said("dev") == "1"}
for name in ("gift", "fuel"):
    if said(name):
        config[name] = said(name)
for name in ("max_per_day", "max_total"):
    if said(name):
        config[name] = int(said(name))
if said("p_name"):
    provider = {"name": said("p_name")}
    for name in ("label", "client_id", "authorize_url", "token_url", "user_url", "scope",
                 "id_field", "handle_field", "token_auth"):
        if said("p_" + name):
            provider[name] = said("p_" + name)
    config["providers"] = [provider]
print(json.dumps(config, separators=(",", ":")))')

# Scratch files, in a directory of this run's own under TMPDIR. When the
# script ends, however it ends, THE FILES IT MADE THERE ARE REMOVED ONE BY
# ONE, BY NAME (the list below: every file this script writes there is in
# it), and then the directory, which is empty by then. Nothing is removed
# with what is under it: where the directory holds a file this script did
# not make it is left as it is, and the script says where. What a failure
# has to show is printed before that: nothing is left to look at afterwards.
TMP=${TMPDIR:-/tmp}
WORK=$(mktemp -d "${TMP%/}/open-signup.XXXXXX")
MADE="config.out inviter.pem create.log push.log accept.out"
tidy() {
    local name
    for name in $MADE; do rm -f -- "$WORK/$name"; done
    rmdir -- "$WORK" 2>/dev/null \
        || echo "open-signup.sh: its scratch directory holds what it did not make, and is left: $WORK" >&2
}
trap tidy EXIT

A() { curl -sS --unix-socket "$SOCKET" "$@"; }
cli() { local sub=$1; shift; "$CLI" "$sub" "$@" ${CONN[@]+"${CONN[@]}"}; }
push() { cli push - > "$WORK/push.log" 2>&1 || { cat "$WORK/push.log" >&2; return 1; }; }

code=$(A -o "$WORK/config.out" -w '%{http_code}' -X PUT "http://x-signup.$HOST/config" -H "Content-Type: application/json" \
    -d "$CONFIG")
[ "$code" = 200 ] || { echo "the sign-up configuration was refused ($code): $(cat "$WORK/config.out")" >&2; exit 1; }

# (`psibase create -k` takes the key as a file. Where the account exists
# already it stops, and what follows says whether the account that is there
# has this node's key.)
A -f "http://x-signup.$HOST/inviter" | python3 -c "import json,sys;open('$WORK/inviter.pem','w').write(json.load(sys.stdin)['key'])"
cli create -k "$WORK/inviter.pem" "$INVITER" > "$WORK/create.log" 2>&1 \
    || { echo "creating the account $INVITER failed (it may exist already):" >&2; tail -5 "$WORK/create.log" >&2; }

# WHO BILLS: the chain says, where the caller did not. `transact` is asked
# by a transaction --from sends, and the answer is read out of its trace:
# an account's name, or the empty name of the null account, which is
# NOBODY. Only an answer that is there and is one of the two is taken: a
# push that failed, a trace without the answer and an answer of another
# form all stop the script. None of them is "nobody bills".
if [ -z "$BILLING" ]; then
    asked=$(printf '[{"sender":"%s","service":"transact","method":"getBillingService","data":{}}]' "$FROM" | cli push --trace json - 2> "$WORK/push.log") \
        || { echo "the chain could not be asked who bills (transact.getBillingService, sent by $FROM):" >&2; tail -5 "$WORK/push.log" >&2
             echo "--billing <account> says it without asking." >&2; exit 1; }
    said=$(printf '%s' "$asked" | python3 -c '
import json, re, sys
def walk(x):
    if isinstance(x, dict):
        a = x.get("action")
        if isinstance(a, dict) and a.get("method") == "getBillingService" and isinstance(x.get("retval"), str) \
                and re.fullmatch("[a-z0-9-]*", x["retval"]):
            print("bills=" + x["retval"]); raise SystemExit(0)
        for v in x.values(): walk(v)
    elif isinstance(x, list):
        for v in x: walk(v)
try:
    walk(json.load(sys.stdin))
except ValueError:
    pass
raise SystemExit(1)') \
        || { echo "the chain was asked who bills (transact.getBillingService, sent by $FROM) and its answer could not be read: the trace shows no account's name for it." >&2
             echo "--billing <account> says it without asking." >&2; exit 1; }
    BILLING=${said#bills=}
    [ -n "$BILLING" ] || NOBODY=1
fi

# The token resources are billed in: the billing service says which, where
# the caller did not.
if [ -z "$NOBODY" ] && [ -z "$TOKEN" ]; then
    TOKEN=$(printf '[{"sender":"%s","service":"%s","method":"get_billing_token","data":{}}]' "$FROM" "$BILLING" | cli push --trace json - 2>/dev/null | python3 -c '
import json, sys
def walk(x):
    if isinstance(x, dict):
        a = x.get("action")
        if isinstance(a, dict) and a.get("method") == "get_billing_token" and x.get("retval") is not None:
            print(x["retval"]); raise SystemExit
        for v in x.values(): walk(v)
    elif isinstance(x, list):
        for v in x: walk(v)
walk(json.load(sys.stdin))' || true)
    case "$TOKEN" in ''|*[!0-9]*) echo "the billing service $BILLING named no token when $FROM asked it (get_billing_token): does this chain bill in a token yet? --token <number> says it without asking." >&2; exit 1;; esac
fi

own() { printf '{"trustee":"%s","beneficiary":"%s","kind":0,"tag":"0"}' "$1" "$1"; }
pay() { # to (an address, JSON), amount, memo
    printf '[{"sender":"%s","service":"tokens","method":"transfer","data":{"token_id":%s,"from":%s,"to":%s,"amount":{"value":%s},"memo":"%s","data":"","flags":0,"terms":0}}]' \
        "$FROM" "$TOKEN" "$(own "$FROM")" "$1" "$2" "$3" | push
}
# (What the billing service holds for an account as fuel: its kind 31.)
[ -n "$NOBODY" ] || pay "{\"trustee\":\"$BILLING\",\"beneficiary\":\"$INVITER\",\"kind\":31,\"tag\":\"0\"}" "$INVITER_FUEL" "fuel for the sign-up service"

# The node sees the account once it has the block.
for _ in $(seq 1 120); do
    case "$(A "http://x-signup.$HOST/inviter" || true)" in *'"ready":true'*) ready=1; break;; esac
    sleep 0.5
done
[ "${ready:-}" = 1 ] || { echo "the account $INVITER does not exist with this node's key. Creating it said:" >&2; tail -5 "$WORK/create.log" >&2; exit 1; }
if [ -n "$NOBODY" ]; then
    # Nothing to accept and nothing to pay: the account that exists with the
    # node's key is all an invite takes here.
    echo "nobody bills on this chain (transact names no billing service): $INVITER is paid no fuel and no tokens, and an invite gives nothing."
    [ -z "$TOKEN" ] || echo "NOTE: --token $TOKEN is not used: where nobody bills an invite gives in no token."
else
    code=$(A -o "$WORK/accept.out" -w '%{http_code}' -X POST "http://x-signup.$HOST/inviter/accept" -H "Content-Type: application/json" -d '{}')
    [ "$code" = 200 ] || { echo "$INVITER could not accept the network's token ($code): $(cat "$WORK/accept.out")" >&2; exit 1; }
    # (The acceptance is in a block before the payment is sent: a payment to an
    # account that has not accepted the token waits, and would have to be claimed.)
    sleep 4
    pay "$(own "$INVITER")" "$INVITER_BALANCE" "for the sign-up service to give"
fi

# (Open only once the account can pay for an invite: the payments above.
# Where nobody bills it needs none.)
for _ in $(seq 1 20); do
    STATUS=$(A "http://x-signup.$HOST/status" || true)
    case "$STATUS" in *'"open":true'*)
        echo "sign-up is open: $STATUS"
        # A provider that was named and is not offered: its secret is not
        # in the vault yet, or the vault is locked.
        if [ -n "$P_NAME" ] && ! printf '%s' "$STATUS" | OS_P_NAME=$P_NAME python3 -c '
import json, os, sys
raise SystemExit(0 if any(p.get("name") == os.environ["OS_P_NAME"] for p in json.load(sys.stdin).get("providers", [])) else 1)'; then
            echo "NOTE: the provider $P_NAME is not offered yet: its client secret is not in the node's vault under x-signup.$P_NAME (set at the admin page, Service secrets), or the vault is locked."
        fi
        exit 0;;
    esac
    sleep 0.5
done
echo "sign-up did not open: $STATUS" >&2
exit 1
