#!/bin/bash
# Opens sign-up on a node: sets the sign-up service's configuration and
# makes its INVITING ACCOUNT ready (gofractally/psibase#2532).
#
# Every new account enters by an invite. The node's sign-up service
# (x-signup) makes one, as an account the operator controls, for a visitor a
# sign-in provider vouches for; what a new account starts with is what that
# invite carries, paid out of the inviting account's own balance. This does
# what an operator does for that, on a chain whose first producer `prod`
# holds the treasury (a chain booted with the Genesis package):
#
#   1. PUT x-signup/config: open, the inviting account, and what else is given
#   2. the account, created with the key the node signs as it with
#      (GET x-signup/inviter)
#   3. fuel for it, from the treasury
#   4. its acceptance of the network's token, which only the node can sign
#      (POST x-signup/inviter/accept)
#   5. tokens for it to give, from the treasury
#
#   open-signup.sh <socket> <host> <psibase> [the psibase command's connection arguments...]
#
#   <socket>   the node's own socket: what only its admin may ask goes over it
#   <host>     the network's name (x-signup is asked at x-signup.<host>)
#   <psibase>  the psibase command; what follows is given to each of its
#              subcommands (-a, --proxy, --sign ...)
#
# Environment:
#   INVITER           the inviting account (default signupsvc)
#   SIGNUP_CONFIG     further members of the configuration, as JSON members
#                     (default: "dev_provider":true). `gift`, `fuel`,
#                     `max_per_day`, `max_total`, `providers` go here.
#   INVITER_FUEL      its fuel, in the token's smallest unit (default 1,000.0000)
#   INVITER_BALANCE   what it is sent to give (default 100,000.0000)
#   TMPDIR            where its scratch directory is made (default /tmp); it is
#                     removed when the script ends
set -euo pipefail
USAGE="usage: open-signup.sh <socket> <host> <psibase> [connection arguments...]"
SOCKET=${1:?$USAGE}
HOST=${2:?$USAGE}
CLI=${3:?$USAGE}
shift 3
CONN=("$@")
INVITER=${INVITER:-signupsvc}
SIGNUP_CONFIG=${SIGNUP_CONFIG:-'"dev_provider":true'}
INVITER_FUEL=${INVITER_FUEL:-10000000}
INVITER_BALANCE=${INVITER_BALANCE:-1000000000}
# Scratch files, in a directory of this run's own under TMPDIR, removed when
# the script ends however it ends. What a failure has to show is printed
# before that: nothing is left to look at afterwards.
TMP=${TMPDIR:-/tmp}
WORK=$(mktemp -d "${TMP%/}/open-signup.XXXXXX")
trap 'rm -rf -- "$WORK"' EXIT

A() { curl -sS --unix-socket "$SOCKET" "$@"; }
cli() { local sub=$1; shift; "$CLI" "$sub" "$@" ${CONN[@]+"${CONN[@]}"}; }
push() { cli push - > "$WORK/push.log" 2>&1 || { cat "$WORK/push.log" >&2; return 1; }; }

code=$(A -o "$WORK/config.out" -w '%{http_code}' -X PUT "http://x-signup.$HOST/config" -H "Content-Type: application/json" \
    -d "{\"open\":true,\"inviter\":\"$INVITER\",$SIGNUP_CONFIG}")
[ "$code" = 200 ] || { echo "the sign-up configuration was refused ($code): $(cat "$WORK/config.out")" >&2; exit 1; }

A -f "http://x-signup.$HOST/inviter" | python3 -c "import json,sys;open('$WORK/inviter.pem','w').write(json.load(sys.stdin)['key'])"
cli create -k "$WORK/inviter.pem" "$INVITER" > "$WORK/create.log" 2>&1 \
    || { echo "creating the account $INVITER failed (it may exist already):" >&2; tail -5 "$WORK/create.log" >&2; }

# The network's token: the one the boot made, in which resources are billed.
TOKEN=$(echo '[{"sender":"prod","service":"genesis","method":"get_token","data":{}}]' | cli push --trace json - 2>/dev/null | python3 -c '
import json, sys
def walk(x):
    if isinstance(x, dict):
        a = x.get("action")
        if isinstance(a, dict) and a.get("method") == "get_token" and x.get("retval") is not None:
            print(x["retval"]); raise SystemExit
        for v in x.values(): walk(v)
    elif isinstance(x, list):
        for v in x: walk(v)
walk(json.load(sys.stdin))')
[ -n "$TOKEN" ] && [ "$TOKEN" != None ] || { echo "the chain has no network token: is the Genesis package installed?" >&2; exit 1; }

own() { printf '{"trustee":"%s","beneficiary":"%s","kind":0,"tag":"0"}' "$1" "$1"; }
pay() { # to (an address, JSON), amount, memo
    printf '[{"sender":"prod","service":"tokens","method":"transfer","data":{"token_id":%s,"from":%s,"to":%s,"amount":{"value":%s},"memo":"%s","data":"","flags":0,"terms":0}}]' \
        "$TOKEN" "$(own prod)" "$1" "$2" "$3" | push
}
# (What the billing service, `vserver`, holds for an account as fuel: its kind 31.)
pay "{\"trustee\":\"vserver\",\"beneficiary\":\"$INVITER\",\"kind\":31,\"tag\":\"0\"}" "$INVITER_FUEL" "fuel for the sign-up service"

# The node sees the account once it has the block.
for _ in $(seq 1 120); do
    case "$(A "http://x-signup.$HOST/inviter" || true)" in *'"ready":true'*) ready=1; break;; esac
    sleep 0.5
done
[ "${ready:-}" = 1 ] || { echo "the account $INVITER does not exist with this node's key. Creating it said:" >&2; tail -5 "$WORK/create.log" >&2; exit 1; }
code=$(A -o "$WORK/accept.out" -w '%{http_code}' -X POST "http://x-signup.$HOST/inviter/accept" -H "Content-Type: application/json" -d '{}')
[ "$code" = 200 ] || { echo "$INVITER could not accept the network's token ($code): $(cat "$WORK/accept.out")" >&2; exit 1; }
# (The acceptance is in a block before the payment is sent: a payment to an
# account that has not accepted the token waits, and would have to be claimed.)
sleep 4
pay "$(own "$INVITER")" "$INVITER_BALANCE" "for the sign-up service to give"

for _ in $(seq 1 20); do
    STATUS=$(A "http://x-signup.$HOST/status" || true)
    case "$STATUS" in *'"open":true'*) echo "sign-up is open: $STATUS"; exit 0;; esac
    sleep 0.5
done
echo "sign-up did not open: $STATUS" >&2
exit 1
