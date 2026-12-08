#!/bin/bash
# THE BRIDGE BETWEEN TWO LIVE CHAINS (gofractally/psibase#2449): a token of
# chain A is sent to chain B (locked on A, a wrapped token given out on B),
# part of it is sent back (taken back into the bridge's pool on B, released
# on A), a transfer to an account that does not exist comes back to its
# sender, and after every step the script prints what each chain shows and
# checks
#
#     vault for B on A = wrapped supply on B + on its way to B + on its way from B
#
# WHICH CHAINS. This script is for chains with THE INBOX RELAY and THIS
# bridge: relay calls nobody, a carried message waits in relay's inbox, and
# the bridge takes it in `receive`, which anyone sends. The two demo chains
# of the first live run have the LANDED bridge, which relay calls and which
# burns a wrapped token sent home (gofractally/psibase#2457: a token's
# issued total only grows, so that bridge uses a wrapped token's issuance
# up). This script does not run against them: it stops at its checks,
# saying the bridge there has no `supply` query.
#
# A transfer is ON ITS WAY from when it is sent until the receiving bridge
# has applied it, sent it back or dropped it: delivered and waiting in
# relay's inbox, or held by the bridge, it still counts.
#
# It checks each thing it needs first and says plainly which one is missing.
#
#   demo.sh            run it
#   ENDORSE=1 demo.sh  also have each chain's producers endorse the channel
#                      for the other, if they have not. An endorsement is
#                      for good: one channel a chain, once.
#
#   A, B          the two chains (default https://chaina.lvh.me:8823, https://chainb.lvh.me:8825)
#   DIR_A, DIR_B  each chain's directory: its socket, its block key
#                 (block.key) and its fuel token (default /tmp/relay/chains/a, .../b)
#   BUILD         a build tree with rust/release/psibase
#   CARRY         the relay's carrier (packages/user/Relay/carrier, `carry`)
#   FUEL          the script that gives an account fuel (packages/user/Relay/live/fuel.sh)
#   CA            the certificate authority of the chains' names (default ~/.psibase-dev-ca-lvh/ca.pem)
#   ALICE, BOB    the account on A and the account on B (default alice, bob; made and fuelled if missing)
#
# A transaction is paid by the sender of its first action. The chain's own
# accounts hold no fuel: what they send begins with an action of `prod`
# that changes nothing, and is signed with the chain's block key.
#   WAIT        seconds to wait for anything the chains must come to show (default 300)
#
# Before anything that could change a chain's consensus, and after it, the
# script waits for the change of consensus to end.
#
# Every step waits on what a chain's public queries show, never on a
# push's exit alone.
set -uo pipefail
A=${A:-https://chaina.lvh.me:8823}
B=${B:-https://chainb.lvh.me:8825}
CA=${CA:-$HOME/.psibase-dev-ca-lvh/ca.pem}
DIR_A=${DIR_A:-/tmp/relay/chains/a}
DIR_B=${DIR_B:-/tmp/relay/chains/b}
HERE=$(cd "$(dirname "$0")" && pwd)
BUILD=${BUILD:-$HOME/agents/app/bridge-build}
PSIBASE=${PSIBASE:-$BUILD/rust/release/psibase}
CARRY=${CARRY:-$HOME/agents/app/relay-build/carrier-target/aarch64-apple-darwin/release/carry}
FUEL=${FUEL:-$HERE/../../Relay/live/fuel.sh}
ALICE=${ALICE:-alice}
BOB=${BOB:-bob}
WAIT=${WAIT:-300}
export RELAY_CARRIER_CA=${RELAY_CARRIER_CA:-$CA}

say() { printf '%s\n' "$*"; }
step() { printf '\n== %s\n' "$*"; }
missing() { printf '\nCANNOT RUN: %s\n' "$*" >&2; exit 2; }
# (From inside a $(...) too: the whole run stops, not only that part.)
trap 'exit 1' TERM
failed() { printf '\nFAILED: %s\n' "$*" >&2; [ "$BASH_SUBSHELL" -gt 0 ] && kill -TERM $$; exit 1; }

# The host of a service on a chain: https://chaina.lvh.me:8823 -> https://bridge.chaina.lvh.me:8823
host() { printf '%s' "$1" | sed -E "s#^(https?://)#\\1$2.#"; }
curl_() { if [ -f "$CA" ]; then curl -sS --max-time 20 --cacert "$CA" "$@"; else curl -sS --max-time 20 "$@"; fi; }
# query <chain> <service> <graphql body>: the answer's `data`, as JSON; empty if the chain does not answer.
query() {
    curl_ -H 'Content-Type: application/graphql' --data "query { $3 }" "$(host "$1" "$2")/graphql" 2>/dev/null | jq -c '.data // empty' 2>/dev/null
}
# What a push printed is looked at for the one refusal that must stop the run.
stop_on() {
    case "$1" in *"Missing required code"*) failed "a chain refused a block with 'Missing required code'. Nothing more is sent: report this as it is. What the tool printed: $1" ;; esac
}
# A chain's directory, and its name as a host (https://chaina.lvh.me:8823 -> chaina.lvh.me).
dir_of() { [ "$1" = "$A" ] && printf '%s' "$DIR_A" || printf '%s' "$DIR_B"; }
name_of() { printf '%s' "$1" | sed -E 's#^https?://##; s#[:/].*$##'; }
# The command line tool, to a chain, through its socket.
tool() { local chain=$1; shift; "$PSIBASE" "$@" -a "http://$(name_of "$chain")/" --proxy "unix:$(dir_of "$chain")/socket"; }
# push <chain> <actions as JSON>: what the tool printed.
push() { local out; out=$(tool "$1" push - <<<"$2" 2>&1); stop_on "$out"; printf '%s\n' "$out"; }
# The same for the chain's own accounts: paid by `prod`, signed with the block key.
PAID_BY_PROD='{"sender":"prod","service":"relay","method":"chainId","data":{}}'
push_as_chain() { local out; out=$(tool "$1" push --sign "$(dir_of "$1")/block.key" - <<<"[$PAID_BY_PROD,$2]" 2>&1); stop_on "$out"; printf '%s\n' "$out"; }
# wait_for <what, for the reader> <command that prints "yes" when it is so>
wait_for() {
    local what=$1 until=$((SECONDS + WAIT)); shift
    while [ "$("$@")" != yes ]; do
        [ $SECONDS -lt $until ] || return 1
        sleep 2
    done
}

# A CHANGE OF CONSENSUS MUST HAVE ENDED before the next step that could
# begin one (a staged transaction, a package with a verify service).
# `producers` shows the block a pending change began at; none: no change
# is pending.
consensus_state() {
    local answer
    answer=$(query "$1" producers 'jointStart')
    [ -n "$answer" ] || { echo unknown; return; }
    [ "$(jq -r '.jointStart' <<< "$answer")" = null ] && echo yes || echo no
}
settled() { # chain, name
    [ "$(consensus_state "$1")" != unknown ] || missing "chain $2 does not answer the producers query 'jointStart', so it cannot be told whether a change of consensus is still pending there; nothing that could begin another is sent"
    wait_for "the change of consensus to end" consensus_state "$1" || missing "a change of consensus is still pending on chain $2 after $WAIT s: wait for it to end and run again"
}

# ---- what a chain shows ----
chain_id() { query "$1" relay 'chainId' | jq -r '.chainId // empty'; }
endorsed() { query "$1" relay "endorsed(chain: \"$2\")" | jq -r '.endorsed // empty'; }
sent_count() { query "$1" relay "sent(toChain: \"$2\")" | jq -r '.sent // empty'; }
is_delivered() { [ "$(query "$1" relay "delivered(channel: \"$2\", seq: \"$3\")" | jq -r '.delivered')" = true ] && echo yes || echo no; }
# A message for bridge on a channel, as relay shows it: not-delivered, waiting (in the inbox), taken.
message_state() { query "$1" relay "message(channel: \"$2\", service: \"bridge\", seq: \"$3\") { state }" | jq -r '.message.state // "unknown"'; }
is_waiting() { [ "$(message_state "$1" "$2" "$3")" = waiting ] && echo yes || echo no; }
# Bridge's inbox at relay on a channel: "full" or "room", and the numbers that wait.
inbox_full() { [ "$(query "$1" relay "inbox(channel: \"$2\", service: \"bridge\") { full }" | jq -r '.inbox.full')" = true ] && echo yes || echo no; }
inbox_seqs() { query "$1" relay "inbox(channel: \"$2\", service: \"bridge\") { messages { seq } }" | jq -r '.inbox.messages[].seq' 2>/dev/null; }
inbox_count() { query "$1" relay "inbox(channel: \"$2\", service: \"bridge\") { waiting }" | jq -r '.inbox.waiting // 0'; }
# Why bridge holds a message, if it does (empty: it does not).
held_why() { query "$1" bridge "held(channel: \"$2\", first: \"$3\") { seq why }" | jq -r --arg n "$3" '[.held[] | select(.seq == $n)][0].why // empty'; }
# NO LONGER ON ITS WAY: taken by bridge out of relay's inbox, and not held (applied, sent back or dropped).
is_finished() { [ "$(message_state "$1" "$2" "$3")" = taken ] && [ -z "$(held_why "$1" "$2" "$3")" ] && echo yes || echo no; }
vault() { query "$1" bridge "vault(token: $2, chain: \"$3\")" | jq -r '.vault // empty'; }
wrapped() { query "$1" bridge "wrapped(homeChain: \"$2\", homeToken: $3)" | jq -r '.wrapped // empty'; }
# A token's own totals at the token service: issued less retired.
issued_less_retired() { query "$1" tokens "token(tokenId: $2) { issued retired }" | jq -r 'if .token then ((.token.issued|tonumber) - (.token.retired|tonumber)) else empty end'; }
issued() { query "$1" tokens "token(tokenId: $2) { issued }" | jq -r '.token.issued // empty'; }
token_exists() { [ -n "$(issued_less_retired "$1" "$2")" ] && echo yes || echo no; }
# A WRAPPED token's supply as the invariant means it: bridge's own answer
# (issued less retired less what bridge took back into its pool).
supply() { query "$1" bridge "supply(localToken: $2)" | jq -r '.supply // empty'; }
# An amount an action returned (`getBalance`, `getEscrow`): the last
# eight bytes of what the transaction's one action returned, the low byte
# first. "?" if the tool's trace could not be read that way.
returned() {
    tool "$1" push --trace json - <<<"$2" 2>/dev/null |
        jq -r 'try (.actionTraces[0].rawRetval | if length >= 8 then (.[-8:] | to_entries | map(.value * pow(256; .key)) | add) else "?" end) catch "?"' 2>/dev/null || echo "?"
}
own() { printf '{"trustee":"%s","beneficiary":"%s","kind":0,"tag":""}' "$1" "$1"; }
deposit() { printf '{"trustee":"bridge","beneficiary":"%s","kind":16,"tag":""}' "$1"; }
balance() { returned "$1" "[{\"sender\":\"$2\",\"service\":\"tokens\",\"method\":\"getBalance\",\"data\":{\"token_id\":$3,\"account\":\"$2\"}}]"; }
in_deposit() { returned "$1" "[{\"sender\":\"$2\",\"service\":\"tokens\",\"method\":\"getEscrow\",\"data\":{\"token_id\":$3,\"address\":$(deposit "$2")}}]"; }
transfer() { # sender token from to amount memo
    printf '{"sender":"%s","service":"tokens","method":"transfer","data":{"token_id":%s,"from":%s,"to":%s,"amount":{"value":%s},"memo":"%s","data":"","flags":0,"terms":0}}' "$1" "$2" "$3" "$4" "$5" "$6"
}
bridge_receive() { # sender channel seq
    printf '{"sender":"%s","service":"bridge","method":"receive","data":{"channel":"%s","seq":%s}}' "$1" "$2" "$3"
}
accept() { printf '{"sender":"%s","service":"tokens","method":"accept","data":{"token_id":%s}}' "$1" "$2"; }
# What bridge's `receive` answered, pushed alone: 0 nothing taken, 1
# applied, 2 held, 3 dropped, 4 sent back. "?" if the trace could not be read.
receive_outcome() { # chain sender channel seq
    tool "$1" push --trace json - <<<"[$(bridge_receive "$2" "$3" "$4")]" 2>/dev/null |
        jq -r 'try (.actionTraces[0].rawRetval | if length >= 1 then .[0] else "?" end) catch "?"' 2>/dev/null || echo "?"
}
bridge_send() { # sender token amount toChain receiver
    printf '{"sender":"%s","service":"bridge","method":"send","data":{"token":%s,"amount":{"value":%s},"toChain":"%s","receiver":"%s","days":1}}' "$1" "$2" "$3" "$4" "$5"
}

# A FULL INBOX IS EMPTIED FIRST: relay leaves a message out of a delivery
# while bridge's inbox on the channel is full. Anyone empties it: bridge's
# `receive` for the waiting numbers, at most 8 a transaction, while the
# count shrinks. Decided from relay's `inbox { full }`, not from any text.
drain() { # chain, as, channel
    local before now seqs actions
    [ "$(inbox_full "$1" "$3")" = yes ] || return 0
    say "bridge's inbox on that channel is full: receiving what waits there first"
    before=$(inbox_count "$1" "$3")
    while [ "$before" -gt 0 ]; do
        seqs=$(inbox_seqs "$1" "$3" | head -8)
        [ -n "$seqs" ] || break
        actions=$(for n in $seqs; do bridge_receive "$2" "$3" "$n"; done | paste -sd, -)
        push "$1" "[$actions]" | tail -1
        now=$(inbox_count "$1" "$3")
        [ "$now" -lt "$before" ] || break
        say "  $((before - now)) received"
        before=$now
    done
}

# THE CARRIER, until relay on the receiving chain shows the message
# WAITING in bridge's inbox (or taken already): a message can be proven
# only from the checkpoint after its block, so the carrier is asked again
# until then. It delivers only: it never calls the receiver. (It delivers
# what is provable and is not delivered; one already delivered is skipped;
# one left out because the inbox is full is carried again after a drain.)
carried() { # from, to, as, channel on `to`, seq
    local until=$((SECONDS + WAIT)) out last=""
    while [ "$(is_delivered "$2" "$4" "$5")" != yes ]; do
        [ $SECONDS -lt $until ] || return 1
        drain "$2" "$3" "$4"
        out=$("$CARRY" "$1" "$2" --as "$3" --channel "$4" --once 2>&1 | tail -3)
        stop_on "$out"
        [ "$out" = "$last" ] || printf '%s\n' "$out"
        last=$out
        [ "$(is_delivered "$2" "$4" "$5")" = yes ] || sleep 2
    done
}

# ---- what the script needs, each said plainly if missing ----
step "Checking what the run needs"
for tool in curl jq; do command -v $tool > /dev/null || missing "the command '$tool' is not installed"; done
command -v "$PSIBASE" > /dev/null || missing "the psibase command line tool was not found at $PSIBASE (set BUILD or PSIBASE)"
command -v "$CARRY" > /dev/null || missing "the relay's carrier was not found at $CARRY (set CARRY to packages/user/Relay/carrier's built 'carry')"
[ -f "$FUEL" ] || missing "the script that gives an account fuel was not found at $FUEL (set FUEL)"
for pair in "A:$DIR_A" "B:$DIR_B"; do
    [ -S "${pair#*:}/socket" ] || missing "chain ${pair%%:*}'s socket is not at ${pair#*:}/socket (set DIR_${pair%%:*})"
    [ -f "${pair#*:}/block.key" ] || missing "chain ${pair%%:*}'s block key is not at ${pair#*:}/block.key (set DIR_${pair%%:*})"
done
ID_A=$(chain_id "$A"); [ -n "$ID_A" ] || missing "chain A ($A) does not answer relay's query 'chainId': the chain is not up, or Relay is not installed on it"
ID_B=$(chain_id "$B"); [ -n "$ID_B" ] || missing "chain B ($B) does not answer relay's query 'chainId': the chain is not up, or Relay is not installed on it"
[ "$ID_A" != "$ID_B" ] || missing "the two chains have one chain id ($ID_A): they are copies of one chain"
say "chain A $ID_A"
say "chain B $ID_B"
for pair in "A:$A" "B:$B"; do
    [ -n "$(query "${pair#*:}" bridge 'wrappedTokens { token }')" ] || missing "chain ${pair%%:*} does not answer bridge's queries: the Bridge package is not installed there"
    [ -n "$(query "${pair#*:}" bridge 'supply(localToken: 0)')" ] || missing "bridge on chain ${pair%%:*} has no 'supply' query: it is the landed bridge, which relay calls and which burns (gofractally/psibase#2457). This script is for chains with the inbox relay and the bridge that receives from it"
    [ -n "$(query "${pair#*:}" relay "inbox(channel: \"$(printf '%064d' 0)\", service: \"bridge\") { waiting }")" ] || missing "relay on chain ${pair%%:*} has no 'inbox' query: it is the relay that calls the receiving service, not the one with an inbox"
done
endorse() { # chain, name, the other chain's id
    local channel
    [ -n "$(endorsed "$1" "$3")" ] && return 0
    channel=$(query "$1" relay 'chains { channel chain }' | jq -r --arg c "$3" '[.chains[] | select(.chain == $c)][0].channel // empty')
    [ -n "$channel" ] || missing "chain $2 holds no channel for the other chain: register it first (the carrier's --register)"
    [ "${ENDORSE:-}" = 1 ] || missing "chain $2's producers have not endorsed a channel for the other chain, and bridge uses no other. Run with ENDORSE=1 to endorse channel $channel there (an endorsement is for good)"
    settled "$1" "$2"
    say "chain $2: its producers endorse channel $channel"
    push_as_chain "$1" "{\"sender\":\"producers+3\",\"service\":\"relay\",\"method\":\"endorse\",\"data\":{\"channel\":\"$channel\"}}" | tail -2
    has() { [ -n "$(endorsed "$1" "$2")" ] && echo yes || echo no; }
    wait_for "the endorsement" has "$1" "$3" || missing "chain $2 still shows no endorsed channel after $WAIT s: the endorsement was not applied"
}
settled "$A" A
settled "$B" B
endorse "$A" A "$ID_B"
endorse "$B" B "$ID_A"
settled "$A" A
settled "$B" B
CH_AB=$(endorsed "$A" "$ID_B")   # on A, for messages from B
CH_BA=$(endorsed "$B" "$ID_A")   # on B, for messages from A
say "chain A accepts chain B's messages on channel $CH_AB"
say "chain B accepts chain A's messages on channel $CH_BA"
# An account that can pay for what it sends: made if it is not there, and
# given fuel from the chain's treasury.
account() { # chain, name
    tool "$1" create --sign "$(dir_of "$1")/block.key" -i "$2" > /dev/null 2>&1
    "$FUEL" "$BUILD" "$(dir_of "$1")" "$(name_of "$1")" "$2" > /dev/null 2>&1 || missing "account $2 could not be given fuel on $(name_of "$1") ($FUEL)"
}
account "$A" "$ALICE"
account "$B" "$BOB"
account "$A" "$BOB"     # so that what comes back to A can be sent to either
account "$B" "$ALICE"

# ---- the invariant ----
# The script made every send of this token, so it knows what is on its way:
# a message's amount counts until the receiving bridge has TAKEN it and
# applied it, sent it back or dropped it (waiting in relay's inbox, or
# held by bridge, it still counts). One sent back stops counting, and its
# answer, a message the other way, counts from then on.
TO_B=()   # "seq amount" of Locks
TO_A=()   # "seq amount" of Returns
on_its_way() { # receiving chain, its channel, entries...
    local chain=$1 channel=$2 total=0 entry; shift 2
    for entry in "$@"; do
        [ "$(is_finished "$chain" "$channel" "${entry% *}")" = yes ] || total=$((total + ${entry#* }))
    done
    echo $total
}
show() {
    local v s to from
    v=$(vault "$A" "$T" "$ID_B"); v=${v:-0}
    W=$(wrapped "$B" "$ID_A" "$T")
    s=0; [ -n "$W" ] && s=$(supply "$B" "$W")
    to=$(on_its_way "$B" "$CH_BA" ${TO_B[@]+"${TO_B[@]}"})
    from=$(on_its_way "$A" "$CH_AB" ${TO_A[@]+"${TO_A[@]}"})
    say "  on A: $ALICE has $(balance "$A" "$ALICE" "$T") in her balance, $(in_deposit "$A" "$ALICE" "$T") in her deposit; locked for B: $v"
    if [ -n "$W" ]; then
        say "  on B: the wrapped token is #$W, supply $s (issued $(issued "$B" "$W")); $BOB has $(balance "$B" "$BOB" "$W") in his balance, $(in_deposit "$B" "$BOB" "$W") in his deposit"
    else
        say "  on B: no wrapped token yet"
    fi
    say "  on its way to B: $to; on its way back to A: $from"
    if [ "$v" -eq $((s + to + from)) ]; then
        say "  INVARIANT HOLDS: locked $v = wrapped supply $s + on its way there $to + on its way back $from"
    else
        failed "the invariant does not hold: locked $v, wrapped supply $s, on its way there $to, on its way back $from"
    fi
}

# EVERY TOKEN OF CHAIN A THAT SOMETHING IS LOCKED OF FOR B, OR THAT HAS A
# WRAPPED TOKEN ON B: this run's and those earlier runs left. Of an
# earlier run's token the script does not know the messages, so what is on
# its way is what the two chains' numbers leave: locked less the wrapped
# supply, which is never less than nothing.
show_all() {
    local n v w s
    say "every token of chain A locked for chain B, or wrapped there:"
    for ((n = 1; n <= T; n++)); do
        v=$(vault "$A" "$n" "$ID_B"); v=${v:-0}
        w=$(wrapped "$B" "$ID_A" "$n")
        s=0; [ -n "$w" ] && s=$(supply "$B" "$w")
        [ "$v" -gt 0 ] || [ -n "$w" ] || continue
        if [ "$v" -ge "$s" ]; then
            say "  token #$n: locked $v = wrapped supply $s (wrapped token #${w:-none yet}) + on its way $((v - s))"
        else
            failed "token #$n of chain A: locked $v is less than the wrapped supply $s on chain B"
        fi
    done
}

# ---- the run (amounts in hundredths: the token has 2 decimal places) ----
step "1. On chain A, $ALICE creates a token its issuer can neither take back nor cancel, and mints 1000.00"
LAST=1; while [ "$(token_exists "$A" $((LAST + 1)))" = yes ]; do LAST=$((LAST + 1)); done
[ "$(token_exists "$A" $LAST)" = yes ] || LAST=0
T=$((LAST + 1))
out=$(push "$A" "[{\"sender\":\"$ALICE\",\"service\":\"tokens\",\"method\":\"createWith\",\"data\":{\"precision\":2,\"max_issued\":{\"value\":100000000000},\"settings\":5,\"may_proxy\":0}},
 {\"sender\":\"$ALICE\",\"service\":\"tokens\",\"method\":\"mint\",\"data\":{\"token_id\":$T,\"amount\":{\"value\":100000},\"memo\":\"for the demo\"}}]")
wait_for "the token" token_exists "$A" "$T" || failed "chain A does not show token #$T: $(tail -1 <<< "$out")"
[ "$(issued_less_retired "$A" "$T")" = 100000 ] || failed "token #$T on chain A is not the one just made (another token was created at the same moment): run again"
say "token #$T on chain A"
show

step "2. On chain A, one transaction: $ALICE opens the token to deposits at bridge, puts 10.00 in her deposit, and sends it to $BOB on chain B"
SEQ=$(sent_count "$A" "$ID_B"); SEQ=${SEQ:-0}
out=$(push "$A" "[{\"sender\":\"$ALICE\",\"service\":\"bridge\",\"method\":\"open\",\"data\":{\"token\":$T}},
 $(transfer "$ALICE" "$T" "$(own "$ALICE")" "$(deposit "$ALICE")" 1000 "to send to chain B"),
 $(bridge_send "$ALICE" "$T" 1000 "$ID_B" "$BOB")]")
was_sent() { [ "$(sent_count "$1" "$2")" -gt "$3" ] 2>/dev/null && echo yes || echo no; }
wait_for "the message" was_sent "$A" "$ID_B" "$SEQ" || failed "chain A shows no message sent to chain B: $(tail -1 <<< "$out")"
TO_B+=("$SEQ 1000")
say "message $SEQ from A to B: 10.00 locked, on its way"
show

step "3. The carrier takes the proof from chain A to chain B (as $BOB): the message waits in relay's inbox"
carried "$A" "$B" "$BOB" "$CH_BA" "$SEQ" || failed "chain B does not show message $SEQ delivered after $WAIT s. The carrier needs the sending chain's block to be final and its node to serve what a proof is made of; a node that cannot yet serve it leaves the amount locked, on its way, and it can be carried later"
wait_for "the message in the inbox" is_waiting "$B" "$CH_BA" "$SEQ" || failed "relay on chain B shows message $SEQ delivered and not waiting for bridge: somebody received it already"
say "delivered: message $SEQ waits in relay's inbox for bridge. Nothing is minted yet, and it is still on its way"
show

step "4. On chain B, $BOB has bridge receive it, accepts the wrapped token and takes it into his balance"
W=$(wrapped "$B" "$ID_A" "$T")
if [ -n "$W" ]; then
    # The wrapped token exists: ONE transaction.
    out=$(push "$B" "[$(bridge_receive "$BOB" "$CH_BA" "$SEQ"), $(accept "$BOB" "$W"),
 $(transfer "$BOB" "$W" "$(deposit "$BOB")" "$(own "$BOB")" 1000 "received from chain A")]")
else
    # THE TOKEN'S FIRST ARRIVAL: the receive makes the wrapped token, which
    # has no number before it. Two transactions.
    out=$(push "$B" "[$(bridge_receive "$BOB" "$CH_BA" "$SEQ")]")
    has_wrapped() { [ -n "$(wrapped "$B" "$ID_A" "$T")" ] && echo yes || echo no; }
    wait_for "the wrapped token" has_wrapped || failed "chain B shows no wrapped token after bridge's receive: $(tail -1 <<< "$out")"
    W=$(wrapped "$B" "$ID_A" "$T")
    say "received: 10.00 of wrapped token #$W is in $BOB's deposit on chain B"
    show
    out=$(push "$B" "[$(accept "$BOB" "$W"), $(transfer "$BOB" "$W" "$(deposit "$BOB")" "$(own "$BOB")" 1000 "received from chain A")]")
fi
tail -1 <<< "$out"
wait_for "the receive" is_finished "$B" "$CH_BA" "$SEQ" || failed "bridge on chain B has not taken message $SEQ, or holds it: $(held_why "$B" "$CH_BA" "$SEQ")"
show

step "5. A second receive answers 0 (nothing was taken), and a second delivery is skipped"
say "bridge.receive($SEQ) again answers: $(receive_outcome "$B" "$BOB" "$CH_BA" "$SEQ")"
"$CARRY" "$A" "$B" --as "$BOB" --channel "$CH_BA" --once 2>&1 | tail -3
[ "$(supply "$B" "$W")" = 1000 ] || failed "the wrapped supply changed on a second receive or delivery"
say "the wrapped supply is still 10.00"
show

step "6. On chain B, one transaction: $BOB puts 4.00 of the wrapped token in his deposit and sends it back to $ALICE on chain A"
SEQ=$(sent_count "$B" "$ID_A"); SEQ=${SEQ:-0}
out=$(push "$B" "[$(transfer "$BOB" "$W" "$(own "$BOB")" "$(deposit "$BOB")" 400 "to send home"),
 $(bridge_send "$BOB" "$W" 400 "$ID_A" "$ALICE")]")
wait_for "the message" was_sent "$B" "$ID_A" "$SEQ" || failed "chain B shows no message sent to chain A: $(tail -1 <<< "$out")"
TO_A+=("$SEQ 400")
say "message $SEQ from B to A: 4.00 taken back into bridge's pool on B (not burned: the token's issued total stays $(issued "$B" "$W")), on its way home"
show

step "7. The carrier takes the proof from chain B to chain A (as $ALICE); $ALICE has bridge receive it and takes the 4.00 into her balance, in one transaction"
carried "$B" "$A" "$ALICE" "$CH_AB" "$SEQ" || failed "chain A does not show message $SEQ delivered after $WAIT s: the 4.00 stays in bridge's pool on B and locked on A, on its way, and can be carried later"
say "delivered: message $SEQ waits in relay's inbox on chain A"
show
push "$A" "[$(bridge_receive "$ALICE" "$CH_AB" "$SEQ"), $(accept "$ALICE" "$T"),
 $(transfer "$ALICE" "$T" "$(deposit "$ALICE")" "$(own "$ALICE")" 400 "back from chain B")]" | tail -1
wait_for "the receive" is_finished "$A" "$CH_AB" "$SEQ" || failed "bridge on chain A has not taken message $SEQ, or holds it: $(held_why "$A" "$CH_AB" "$SEQ")"
say "received: 4.00 released from the vault, and in $ALICE's balance"
show

step "7b. A transfer to an account that does not exist on chain B comes back to its sender"
NOBODY=${NOBODY:-nosuchacct}
SEQ=$(sent_count "$A" "$ID_B"); SEQ=${SEQ:-0}
out=$(push "$A" "[$(transfer "$ALICE" "$T" "$(own "$ALICE")" "$(deposit "$ALICE")" 100 "to send to chain B"),
 $(bridge_send "$ALICE" "$T" 100 "$ID_B" "$NOBODY")]")
wait_for "the message" was_sent "$A" "$ID_B" "$SEQ" || failed "chain A shows no message sent to chain B: $(tail -1 <<< "$out")"
TO_B+=("$SEQ 100")
say "message $SEQ from A to B: 1.00 locked, for $NOBODY, who is not an account on chain B"
show
carried "$A" "$B" "$BOB" "$CH_BA" "$SEQ" || failed "chain B does not show message $SEQ delivered after $WAIT s"
BACK=$(sent_count "$B" "$ID_A"); BACK=${BACK:-0}
say "bridge.receive($SEQ) on chain B answers: $(receive_outcome "$B" "$BOB" "$CH_BA" "$SEQ") (4: sent back)"
wait_for "the answer" was_sent "$B" "$ID_A" "$BACK" || failed "bridge on chain B did not send the transfer back: $(held_why "$B" "$CH_BA" "$SEQ")"
TO_A+=("$BACK 100")
[ "$(supply "$B" "$W")" = 600 ] || failed "the wrapped supply changed for a transfer that was sent back"
say "sent back: nothing was minted on B; message $BACK from B to A carries the 1.00 home to $ALICE"
show
carried "$B" "$A" "$ALICE" "$CH_AB" "$BACK" || failed "chain A does not show the answer $BACK delivered after $WAIT s: the 1.00 stays locked, on its way back, and can be carried later"
push "$A" "[$(bridge_receive "$ALICE" "$CH_AB" "$BACK"), $(accept "$ALICE" "$T"),
 $(transfer "$ALICE" "$T" "$(deposit "$ALICE")" "$(own "$ALICE")" 100 "sent back from chain B")]" | tail -1
wait_for "the receive" is_finished "$A" "$CH_AB" "$BACK" || failed "bridge on chain A has not taken the answer $BACK, or holds it: $(held_why "$A" "$CH_AB" "$BACK")"
say "released at home into the sender's deposit, and taken into $ALICE's balance"
show

step "8. What bridge refuses, shown live"
say "a token sent to the chain it is already on (the two chains here have no third to try a wrapped token on):"
push "$B" "[$(transfer "$BOB" "$W" "$(own "$BOB")" "$(deposit "$BOB")" 100 "to try"), $(bridge_send "$BOB" "$W" 100 "$ID_B" "$ALICE")]" | grep -i -E "chain|refus|abort|error" | tail -1
say "a token its issuer can still take back:"
R=$((T + 1)); while [ "$(token_exists "$A" "$R")" = yes ]; do R=$((R + 1)); done
push "$A" "[{\"sender\":\"$ALICE\",\"service\":\"tokens\",\"method\":\"create\",\"data\":{\"precision\":2,\"max_issued\":{\"value\":1000000}}}]" > /dev/null
push "$A" "[{\"sender\":\"$ALICE\",\"service\":\"bridge\",\"method\":\"open\",\"data\":{\"token\":$R}}]" | grep -i -E "issuer|refus|abort|error" | tail -1
say "a Return for more than the vault holds cannot be shown between two honest chains: bridge on B takes the wrapped token back before it sends, so it never asks for more than was locked. In the tests, where a faulty chain's forged Return is played, it is held (rule_a_return_from_b_is_held_when_the_vault_for_b_is_short_and_applied_once_it_covers_it)."
show
say ""
show_all
say ""
say "DONE: 10.00 went to chain B, 4.00 came back, 1.00 for nobody went and was sent back; 6.00 stays locked on A behind 6.00 wrapped on B."
