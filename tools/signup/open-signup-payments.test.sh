#!/bin/bash
# What open-signup.sh sends the chain, and as whom:
#
#   - THE BILLING SERVICE AND THE PAYING ACCOUNT ARE THE ONES ITS ARGUMENTS
#     NAME, and no other: the token is asked of --billing, the inviting
#     account's fuel is paid into what --billing holds for it, and both
#     payments are sent by --from out of its own balance. No account's name
#     is the script's own (it asked a service `genesis`, paid as `prod` and
#     paid fuel to `vserver`, whatever the network).
#   - with --token the billing service is not asked.
#   - WITH --billing LEFT OUT THE CHAIN IS ASKED WHO BILLS
#     (`transact.getBillingService`, sent by --from), and the account it
#     names is the one asked and paid into.
#   - WHERE THE CHAIN SAYS NOBODY BILLS nothing is paid and no token is
#     asked for: the account is made, and sign-up opens. The inviting
#     account is not asked to accept a token there is not.
#   - AN ANSWER THAT DID NOT COME, OR CANNOT BE READ, IS NOT "NOBODY BILLS":
#     the script stops, in words, and has paid nothing.
#
#   bash tools/signup/open-signup-payments.test.sh
#
# No node and no chain are needed: `curl`, the psibase command and `sleep`
# are stand-ins. `curl` answers as a node whose inviting account is ready;
# the psibase command notes what it is given and what it is sent. What the
# test made is removed file by file when it ends.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd -P)
ROOT=$(mktemp -d "${TMPDIR:-/tmp}/open-signup-payments-test.XXXXXX")
mkdir "$ROOT/bin" "$ROOT/tmp"
cat > "$ROOT/bin/curl" <<STUB
#!/bin/bash
out= fmt= url= method=GET
while [ \$# -gt 0 ]; do
    case "\$1" in
        -o) out=\$2; shift;;
        -w) fmt=\$2; shift;;
        -X) method=\$2; shift;;
        -d|-H|--unix-socket) shift;;
        http://*) url=\$1;;
    esac
    shift
done
printf '%s %s\n' "\$method" "\$url" >> "$ROOT/asked"
say() { if [ -n "\$out" ]; then printf '%s' "\$1" > "\$out"; else printf '%s' "\$1"; fi; }
case "\$method \$url" in
    "PUT http://x-signup.test.localhost/config") say '{}';;
    "GET http://x-signup.test.localhost/inviter") say '{"account":"host-inviter","key":"-----BEGIN PUBLIC KEY-----\nAAAA\n-----END PUBLIC KEY-----\n","ready":true}';;
    "POST http://x-signup.test.localhost/inviter/accept") say '{}';;
    "GET http://x-signup.test.localhost/status") say '{"open":true,"providers":[]}';;
    *) exit 22;;
esac
[ -z "\$fmt" ] || printf '200'
STUB
cat > "$ROOT/bin/psibase" <<STUB
#!/bin/bash
sub=\$1; shift
case "\$sub" in
    create) [ -s "\$2" ] && grep -q 'BEGIN PUBLIC KEY' "\$2" && key=a-key-file || key=NO-KEY-FILE
        printf 'create %s %s %s | %s\n' "\$1" "\$key" "\$3" "\${*:4}" >> "$ROOT/commands";;
    push) printf 'push | %s\n' "\$*" >> "$ROOT/commands"
        sent=\$(cat)
        printf '%s\n' "\$sent" >> "$ROOT/pushed"
        case "\$sent" in
            *get_billing_token*) printf '%s\n' '{"actionTraces":[{"action":{"method":"get_billing_token"},"retval":7}]}';;
            # Who bills, as the chain of this run says it ($ROOT/who): an
            # account's name; nobody (the null account: the empty name); an
            # answer the command could not decode; or no answer at all.
            *getBillingService*)
                case "\$(cat "$ROOT/who" 2>/dev/null)" in
                    nobody) printf '%s\n' '{"actionTraces":[{"action":{"method":"getBillingService"},"retval":""}]}';;
                    undecoded) printf '%s\n' '{"actionTraces":[{"action":{"method":"getBillingService"},"rawRetval":"0000000000000000"}]}';;
                    fails) echo "the node did not answer" >&2; exit 1;;
                    *) printf '{"actionTraces":[{"action":{"method":"getBillingService"},"retval":"%s"}]}\n' "\$(cat "$ROOT/who")";;
                esac;;
        esac;;
esac
STUB
cat > "$ROOT/bin/sleep" <<STUB
#!/bin/bash
exit 0
STUB
chmod +x "$ROOT/bin/curl" "$ROOT/bin/psibase" "$ROOT/bin/sleep"

tidy() {
    rm -f -- "$ROOT/bin/curl" "$ROOT/bin/psibase" "$ROOT/bin/sleep" "$ROOT/asked" "$ROOT/commands" "$ROOT/pushed" "$ROOT/out" "$ROOT/who"
    rmdir -- "$ROOT/bin" "$ROOT/tmp" "$ROOT"
}
fail() { echo "FAIL $1" >&2; [ ! -f "$ROOT/out" ] || sed 's/^/     | /' "$ROOT/out" >&2; tidy; exit 1; }
same() { [ "$1" = "$2" ] || fail "$3:
     got      $1
     expected $2"; }

# Runs the script to its end with these arguments, against the stand-ins.
run() {
    rm -f -- "$ROOT/asked" "$ROOT/commands" "$ROOT/pushed" "$ROOT/out"
    PATH="$ROOT/bin:$PATH" TMPDIR="$ROOT/tmp" bash "$HERE/open-signup.sh" "$@" "$ROOT/no-socket" test.localhost "$ROOT/bin/psibase" -a http://node/ --sign a-key \
        > "$ROOT/out" 2>&1 || fail "the script failed: $*"
    grep -q '^sign-up is open: ' "$ROOT/out" || fail "the script did not say sign-up is open"
}
# Runs it where it must stop: it fails, says `$1`, and does not say sign-up
# is open. The rest are its arguments.
stops() {
    local says=$1; shift
    rm -f -- "$ROOT/asked" "$ROOT/commands" "$ROOT/pushed" "$ROOT/out"
    if PATH="$ROOT/bin:$PATH" TMPDIR="$ROOT/tmp" bash "$HERE/open-signup.sh" "$@" "$ROOT/no-socket" test.localhost "$ROOT/bin/psibase" -a http://node/ --sign a-key \
        > "$ROOT/out" 2>&1; then
        fail "the script went on to its end: $*"
    fi
    grep -q -- "$says" "$ROOT/out" || fail "the script stopped and did not say \"$says\""
    ! grep -q 'sign-up is open' "$ROOT/out" || fail "the script said sign-up is open, and failed"
}
# What was sent to the chain, one line an action: who sent it, to which
# service, which method; for a transfer its token, where from, where to
# (trustee/beneficiary/kind) and how much
pushed() {
    python3 -I -c '
import json, sys
place = lambda a: "%s/%s/%s" % (a["trustee"], a["beneficiary"], a["kind"])
for line in open(sys.argv[1]):
    for act in json.loads(line):
        said = [act["sender"], act["service"], act["method"]]
        d = act["data"]
        if act["method"] == "transfer":
            said += ["token %s" % d["token_id"], place(d["from"]), "to " + place(d["to"]), str(d["amount"]["value"])]
        print(" ".join(said))' "$ROOT/pushed" 2>&1 || true
}

# 1. A network whose billing service and treasury have names of their own.
run --billing billsvc --from treasury --inviter host-inviter --inviter-fuel 123 --inviter-balance 456
same "$(pushed)" "treasury billsvc get_billing_token
treasury tokens transfer token 7 treasury/treasury/0 to billsvc/host-inviter/31 123
treasury tokens transfer token 7 treasury/treasury/0 to host-inviter/host-inviter/0 456" "what was sent to the chain"
# (The account is made with the key the node showed, as a file; each
# command is given the connection arguments.)
same "$(cat "$ROOT/commands")" "create -k a-key-file host-inviter | -a http://node/ --sign a-key
push | --trace json - -a http://node/ --sign a-key
push | - -a http://node/ --sign a-key
push | - -a http://node/ --sign a-key" "the psibase commands"
same "$(cat "$ROOT/asked")" "PUT http://x-signup.test.localhost/config
GET http://x-signup.test.localhost/inviter
GET http://x-signup.test.localhost/inviter
POST http://x-signup.test.localhost/inviter/accept
GET http://x-signup.test.localhost/status" "what the node was asked, in order"
# No name of the script's own in anything it sent.
for name in genesis prod vserver; do
    ! grep -q -w -- "$name" "$ROOT/pushed" "$ROOT/commands" || fail "the script named \`$name\`, which no argument did"
done

# 2. With the token's number given, the billing service is not asked.
run --billing billsvc --from treasury --token 12
same "$(pushed)" "treasury tokens transfer token 12 treasury/treasury/0 to billsvc/signupsvc/31 10000000
treasury tokens transfer token 12 treasury/treasury/0 to signupsvc/signupsvc/0 1000000000" "what was sent to the chain with --token"

# 3. --billing LEFT OUT: the chain is asked who bills, as --from, and the
#    account it names is asked for the token and paid the fuel into.
echo billsvc > "$ROOT/who"
run --from treasury --inviter host-inviter --inviter-fuel 123 --inviter-balance 456
same "$(pushed)" "treasury transact getBillingService
treasury billsvc get_billing_token
treasury tokens transfer token 7 treasury/treasury/0 to billsvc/host-inviter/31 123
treasury tokens transfer token 7 treasury/treasury/0 to host-inviter/host-inviter/0 456" "what was sent to the chain with --billing left out"
for name in genesis prod vserver; do
    ! grep -q -w -- "$name" "$ROOT/pushed" "$ROOT/commands" || fail "with --billing left out the script named \`$name\`, which nobody did"
done

# 4. THE CHAIN SAYS NOBODY BILLS: the account is made, nothing is paid, no
#    token is asked for, the inviting account is not asked to accept one,
#    and sign-up opens.
echo nobody > "$ROOT/who"
run --from treasury --inviter host-inviter
same "$(pushed)" "treasury transact getBillingService" "what was sent to the chain where nobody bills"
same "$(cat "$ROOT/commands")" "create -k a-key-file host-inviter | -a http://node/ --sign a-key
push | --trace json - -a http://node/ --sign a-key" "the psibase commands where nobody bills"
same "$(cat "$ROOT/asked")" "PUT http://x-signup.test.localhost/config
GET http://x-signup.test.localhost/inviter
GET http://x-signup.test.localhost/inviter
GET http://x-signup.test.localhost/status" "what the node was asked where nobody bills, in order"
grep -q 'nobody bills on this chain' "$ROOT/out" || fail "where nobody bills the script did not say so"
# ... and a token's number given there is said to be of no use, and nothing
# is paid in it.
run --from treasury --inviter host-inviter --token 12
same "$(pushed)" "treasury transact getBillingService" "what was sent to the chain where nobody bills, with --token"
grep -q -- '--token 12 is not used' "$ROOT/out" || fail "where nobody bills the script did not say --token is not used"

# 5. NO ANSWER IS NOT "NOBODY": where the chain cannot be asked, or its
#    answer is not one the command decoded, the script stops and has paid
#    nothing, accepted nothing and not looked whether sign-up opened.
for how in fails undecoded; do
    echo "$how" > "$ROOT/who"
    case "$how" in
        fails) stops "could not be asked who bills" --from treasury --inviter host-inviter;;
        undecoded) stops "could not be read" --from treasury --inviter host-inviter;;
    esac
    grep -q -- '--billing <account> says it without asking' "$ROOT/out" || fail "($how) the script did not say how to go on"
    ! grep -q 'nobody bills' "$ROOT/out" || fail "($how) no answer was taken for nobody bills"
    same "$(pushed)" "treasury transact getBillingService" "($how) what was sent to the chain"
    ! grep -q -e 'inviter/accept' -e '/status' "$ROOT/asked" || fail "($how) the script went on to the node after no answer"
done

tidy
echo "ok   open-signup.sh pays as --from, into what the billing service holds (--billing, or the one the chain names), and pays nothing where nobody bills"
