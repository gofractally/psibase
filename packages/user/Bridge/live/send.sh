#!/bin/bash
# SEND TO SOMEBODY ON ANOTHER NETWORK, FROM THE TERMINAL
# (gofractally/psibase#2449):
#
#     send.sh <amount> <token> <name@network> [days]
#     send.sh 10 PSI bob@closed.localhost
#
# It sends on the network you are signed in on, and then RECEIVES IT ON
# THE OTHER NETWORK AS YOU, with your account there: no carrier program
# and nobody else is needed. It ends with "Arrived on <network>."
#
# WHY A SCRIPT. The terminal client (clpsi) is signed in on ONE network
# for each home directory it keeps (`session.json`), and a plugin runs
# against that one network. So this script runs clpsi twice, once for
# each network, each with its own home:
#
#   CLPSI_HOME_HERE   the home signed in on the network you send from
#                     (default: $CLPSI_HOME, else ~/.clpsi)
#   CLPSI_HOME_THERE  the home signed in on the network you send to.
#                     NOT SET, or nobody signed in there: the transfer is
#                     sent and this says so plainly: it arrives when
#                     somebody with an account there opens its link.
#   CLPSI             the terminal client (default: clpsi on PATH)
#   CLPSI_ARGS        more arguments for every clpsi call (--ca <directory> …)
#   YES=1             answer yes to what this script asks (the first send
#                     to a network; the wallet's question): for scripts.
#
# Every step is a call of the bridge's own client plugin, the same calls
# its page makes:
#   here:   send_to (and, the first time, meet + use_provider)
#   there:  follows            how far that network has followed this one
#   here:   export             the transfer, with what shows it was sent
#   there:  receive_given      one transaction, as your account there
#   here:   arrived            this device notes it
set -euo pipefail
[ $# -ge 3 ] || { sed -n '2,12p' "$0" | sed 's/^# \{0,1\}//'; exit 2; }
AMOUNT=$1; TOKEN=$2; TO=$3; DAYS=${4:-7}
case "$TO" in *@*) ;; *) echo "write who receives it as name@network, as in bob@closed.localhost" >&2; exit 2 ;; esac
NETWORK=${TO#*@}
CL=${CLPSI:-clpsi}
HERE_HOME=${CLPSI_HOME_HERE:-${CLPSI_HOME:-$HOME/.clpsi}}
THERE_HOME=${CLPSI_HOME_THERE:-}
command -v "$CL" > /dev/null || { echo "the terminal client was not found: $CL (set CLPSI)" >&2; exit 2; }
command -v python3 > /dev/null || { echo "python3 is needed to read the answers" >&2; exit 2; }

# One call of the bridge's plugin on a network: prints the answer's JSON
# (its last line); a refusal is printed as it is and fails.
call() { # home method json [--yes]
    local home=$1 method=$2 json=$3; shift 3
    # shellcheck disable=SC2086
    CLPSI_HOME="$home" "$CL" ${CLPSI_ARGS:-} call bridge "$method" "$json" "$@" 2>&1
}
json_of() { python3 -c '
import json, sys
for line in reversed(sys.stdin.read().strip().splitlines()):
    line = line.strip()
    if line[:1] in "{[\"" or line in ("null", "true", "false") or line.lstrip("-").isdigit():
        try:
            print(json.dumps(json.loads(line))); sys.exit(0)
        except ValueError:
            pass
sys.exit(1)'; }
field() { python3 -c 'import json,sys; v=json.load(sys.stdin); print(v if not isinstance(v, dict) else v.get(sys.argv[1], ""))' "$1"; }
ask() { # question: yes with YES=1, else asked
    [ "${YES:-}" = 1 ] && return 0
    local answer; read -r -p "$1 [y/N] " answer; [ "$answer" = y ] || [ "$answer" = Y ]
}
FROM='{"trustee":"","kind":0,"tag":""}'
SEND="{\"token\":\"$TOKEN\",\"amount\":\"$AMOUNT\",\"to\":\"$TO\",\"days\":$DAYS,\"from\":$FROM}"

# ---- 1. send, on this network ----
out=""
for attempt in 1 2 3 4; do
    if out=$(call "$HERE_HOME" send_to "$SEND" --yes); then break; fi
    case "$out" in
        *"not-met: "*)
            # THE FIRST SEND TO THIS NETWORK: it is shown first.
            seen=$(call "$HERE_HOME" meet "{\"network\":\"$NETWORK\"}") || { echo "$seen" | tail -1 >&2; exit 1; }
            seen=$(echo "$seen" | json_of)
            name=$(echo "$seen" | field name)
            if [ -n "$name" ]; then called="It calls itself $name."; else called="Its name is not confirmed here yet."; fi
            echo "You have not sent to $NETWORK before. $called"
            ask "Send to $NETWORK?" || { echo "Nothing was sent."; exit 1; }
            call "$HERE_HOME" use_provider "{\"provider\":\"$NETWORK\",\"chain\":\"$(echo "$seen" | field chain)\"}" > /dev/null
            ;;
        *"needs-user: tokens "*)
            # THE WALLET ASKS: its own sentence, and the decision is made in the wallet (its plugin, as its own view).
            line=$(echo "$out" | grep -o 'needs-user: tokens [^ :]*: .*' | tail -1)
            id=$(echo "$line" | sed 's/^needs-user: tokens \([^ :]*\): .*/\1/')
            echo "Your wallet asks: ${line#needs-user: tokens "$id": }"
            ask "Approve?" || { CLPSI_HOME="$HERE_HOME" "$CL" ${CLPSI_ARGS:-} call tokens decide "{\"id\":\"$id\",\"allow\":false}" > /dev/null 2>&1 || true; echo "Declined. Nothing was sent."; exit 1; }
            CLPSI_HOME="$HERE_HOME" "$CL" ${CLPSI_ARGS:-} call tokens decide "{\"id\":\"$id\",\"allow\":true}" > /dev/null 2>&1 || { echo "the wallet did not take the decision" >&2; exit 1; }
            ;;
        *) echo "$out" | tail -2 >&2; exit 1 ;;
    esac
    [ "$attempt" -lt 4 ] || { echo "$out" | tail -2 >&2; exit 1; }
done
receipt=$(echo "$out" | json_of) || { echo "the send's answer could not be read: $out" >&2; exit 1; }
SEQ=$(echo "$receipt" | field seq)
LINK=$(echo "$receipt" | field link)
BODY=$(printf '%s' "$LINK" | sed -n 's/.*[?&]body=\([A-Za-z0-9_-]*\).*/\1/p')
case "$TOKEN" in *[!0-9]*) SHOWN=$TOKEN ;; *) SHOWN="#$TOKEN" ;; esac
echo "Sent $AMOUNT $SHOWN to $TO."

# ---- 2. receive it on the other network, as yourself ----
waits() { echo "It arrives when somebody with an account on $NETWORK opens it there:"; echo "  https://bridge.$NETWORK$LINK"; }
if [ -z "$THERE_HOME" ]; then
    echo "This terminal is not signed in on $NETWORK (CLPSI_HOME_THERE is not set)."
    waits; exit 0
fi
if ! CLPSI_HOME="$THERE_HOME" "$CL" ${CLPSI_ARGS:-} whoami > /dev/null 2>&1; then
    echo "Nobody is signed in on $NETWORK in $THERE_HOME."
    waits; exit 0
fi
THIS=$(call "$HERE_HOME" this_chain '{}' | json_of | field x)
THAT=$(call "$HERE_HOME" meet "{\"network\":\"$NETWORK\"}" | json_of | field chain)
changes=$(call "$THERE_HOME" follows "{\"from_chain\":\"$THIS\"}") || { echo "$NETWORK cannot hear from this network: $(echo "$changes" | tail -1)" >&2; waits; exit 1; }
changes=$(echo "$changes" | json_of | field x)
proof=""
for _ in $(seq 1 30); do
    if proof=$(call "$HERE_HOME" export "{\"to_chain\":\"$THAT\",\"seq\":$SEQ,\"changes\":$changes}"); then proof=$(echo "$proof" | json_of | field x); break; fi
    case "$proof" in *"not-ready: "*) proof=""; sleep 2 ;; *) echo "$proof" | tail -1 >&2; waits; exit 1 ;; esac
done
[ -n "$proof" ] || { echo "After a minute this network still cannot show that it was sent." >&2; waits; exit 1; }
got=$(call "$THERE_HOME" receive_given "{\"from_chain\":\"$THIS\",\"seq\":$SEQ,\"body\":\"$BODY\",\"proof\":\"$proof\"}" --yes) || { echo "It was not received on $NETWORK: $(echo "$got" | tail -1)" >&2; waits; exit 1; }
call "$HERE_HOME" arrived "{\"to_chain\":\"$THAT\",\"seq\":$SEQ}" > /dev/null 2>&1 || true
echo "Arrived on $NETWORK."
