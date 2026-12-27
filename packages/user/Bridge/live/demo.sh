#!/bin/bash
# THE BRIDGE BETWEEN TWO LIVE CHAINS (gofractally/psibase#2449): a token of
# chain A is sent to chain B (locked on A, a wrapped token given out on B),
# part of it is sent back (taken back into the bridge's pool on B, released
# on A), a transfer to an account that does not exist stays on its way, and
# after every step the script prints what each chain shows and checks
#
#     vault for B on A = wrapped supply on B + on its way to B + on its way from B
#
# WHICH CHAINS. This script is for chains with THE RELAY THAT PROVES A HASH
# and THIS bridge: relay is given the hash of a transfer's body, the body is
# in the bridge's `sent` event, and whoever carries a transfer calls the
# bridge's `receive` with the proof and the body. The carrier program does
# exactly that: it reads the body from the sending bridge's `relayBody`
# query. The two demo chains of the first live run have the LANDED bridge,
# which relay calls and which burns a wrapped token sent home
# (gofractally/psibase#2457). This script does not run against them: it
# stops at its checks, saying which query is missing.
#
# A transfer is ON ITS WAY from when it is sent until the receiving bridge
# has received it, or the sending bridge has given it back after a void.
#
# WHAT A RUN CANNOT SHOW: a void. A transfer can be received for at least
# a day, and is voided only after that. The run ends by sending 1.00 to an
# account that does not exist on chain B, which nobody can receive, and
# prints the command that takes it back a day later:
#
#     TAKE_BACK="<token> <number>" demo.sh
#
# which voids it on chain B (the carrier's --void, which also carries the
# notice home), gives it back to its sender on chain A, and checks the
# invariant again.
#
# It checks each thing it needs first and says plainly which one is missing.
#
#   demo.sh            run it
#   ENDORSE=1 demo.sh  also have each chain's producers endorse the channel
#                      for the other, if they have not. An endorsement is
#                      for good: one channel a chain, once.
#
#   A, B          the two chains (default https://chaina.lvh.me:8823, https://chainb.lvh.me:8825)
#   DIR_A, DIR_B  each chain's directory: its socket and its fuel token (default /tmp/relay/chains/a, .../b)
#   BUILD         a build tree with rust/release/psibase
#   CARRY         the relay's carrier (packages/user/Relay/carrier, `carry`)
#   TAKE_BACK     "<token> <number>": only void and take back that transfer of an earlier run
#   FUEL          the script that gives an account fuel (packages/user/Relay/live/fuel.sh)
#   CA            the certificate authority of the chains' names (default ~/.psibase-dev-ca-lvh/ca.pem)
#   ALICE, BOB    the account on A and the account on B (default alice, bob; made and fuelled if missing)
#
# A transaction is paid by the sender of its first action. The chain's own
# accounts hold no fuel: what they send begins with an action of `prod`
# that changes nothing. Nothing signs it: these chains are booted without an
# account key, so `prod` is on auth-any, and the producers' authority is
# proven by the producers' accounts (gofractally/psibase#2536).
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
# The same for the chain's own accounts: paid by `prod`.
PAID_BY_PROD='{"sender":"prod","service":"relay","method":"chainId","data":{}}'
push_as_chain() { local out; out=$(tool "$1" push - <<<"[$PAID_BY_PROD,$2]" 2>&1); stop_on "$out"; printf '%s\n' "$out"; }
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
# `producers` shows the set that is decided and has not taken over, with
# the block it is pending from; none: no change is pending.
#
# `producers` answers an account that is signed in, and nobody else: the
# script signs in as the chain's `prod` (what `psibase login` prints,
# `Bearer <token>`), anew each time it is about to wait for a change to
# end.
SIGNED_IN_A=
SIGNED_IN_B=
sign_in() { # chain
    local token
    token=$(tool "$1" login prod 2>/dev/null)
    if [ "$1" = "$A" ]; then SIGNED_IN_A=$token; else SIGNED_IN_B=$token; fi
}
signed_in() { [ "$1" = "$A" ] && printf '%s' "$SIGNED_IN_A" || printf '%s' "$SIGNED_IN_B"; }
consensus_state() {
    local answer
    answer=$(curl_ -H 'Content-Type: application/graphql' -H "Authorization: $(signed_in "$1")" \
        --data 'query { network { pending { sinceBlock } } }' "$(host "$1" producers)/graphql" 2>/dev/null | jq -c '.data // empty' 2>/dev/null)
    [ -n "$answer" ] || { echo unknown; return; }
    # (a refused query answers `network` as null: not known, and not "none pending")
    jq -r 'if .network == null then "unknown" elif .network.pending == null then "yes" else "no" end' <<< "$answer"
}
settled() { # chain, name
    sign_in "$1"
    [ "$(consensus_state "$1")" != unknown ] || missing "chain $2 does not answer the producers query 'network' to its account prod, so it cannot be told whether a change of consensus is still pending there; nothing that could begin another is sent"
    wait_for "the change of consensus to end" consensus_state "$1" || missing "a change of consensus is still pending on chain $2 after $WAIT s: wait for it to end and run again"
}

# ---- what a chain shows ----
chain_id() { query "$1" relay 'chainId' | jq -r '.chainId // empty'; }
endorsed() { query "$1" relay "endorsed(chain: \"$2\")" | jq -r '.endorsed // empty'; }
sent_count() { query "$1" relay "sent(toChain: \"$2\")" | jq -r '.sent // empty'; }
# What relay on a chain holds of a record on a channel: processed (accepted, or voided), and voided.
processed() { query "$1" relay "processed(channel: \"$2\", seq: \"$3\") { processed voided }" | jq -r '.processed | "\(.processed) \(.voided)"' 2>/dev/null; }
is_received() { [ "$(processed "$1" "$2" "$3")" = "true false" ] && echo yes || echo no; }
is_voided() { [ "$(processed "$1" "$2" "$3" | cut -d' ' -f2)" = true ] && echo yes || echo no; }
# The void the bridge on a chain recorded for its own transfer: "none", "recorded" or "refunded".
void_state() { query "$1" bridge "voided(channel: \"$2\", first: \"$3\") { seq refunded }" | jq -r --arg n "$3" '[.voided[] | select(.seq == $n)][0] | if . == null then "none" elif .refunded then "refunded" else "recorded" end'; }
is_refunded() { [ "$(void_state "$1" "$2" "$3")" = refunded ] && echo yes || echo no; }
is_void_recorded() { [ "$(void_state "$1" "$2" "$3")" != none ] && echo yes || echo no; }
# THE BODY of a transfer the bridge on a chain sent: hex, from its `sent` event.
body_of() { query "$1" bridge "relayBody(toChain: \"$2\", seq: \"$3\")" | jq -r '.relayBody // empty'; }
# What the bridge on a chain would do with a body from the other chain's bridge.
judged() { query "$1" bridge "judged(fromChain: \"$2\", fromService: \"bridge\", body: \"$3\") { would why }" | jq -r '.judged | "\(.would)\(if .why != "" then ": " + .why else "" end)"'; }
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
own() { printf '{"trustee":"%s","beneficiary":"%s","kind":0,"tag":"0"}' "$1" "$1"; }
deposit() { printf '{"trustee":"bridge","beneficiary":"%s","kind":16,"tag":"0"}' "$1"; }
balance() { returned "$1" "[{\"sender\":\"$2\",\"service\":\"tokens\",\"method\":\"getBalance\",\"data\":{\"token_id\":$3,\"account\":\"$2\"}}]"; }
in_deposit() { returned "$1" "[{\"sender\":\"$2\",\"service\":\"tokens\",\"method\":\"getEscrow\",\"data\":{\"token_id\":$3,\"address\":$(deposit "$2")}}]"; }
transfer() { # sender token from to amount memo
    printf '{"sender":"%s","service":"tokens","method":"transfer","data":{"token_id":%s,"from":%s,"to":%s,"amount":{"value":%s},"memo":"%s","data":"","flags":0,"terms":0}}' "$1" "$2" "$3" "$4" "$5" "$6"
}
accept() { printf '{"sender":"%s","service":"tokens","method":"accept","data":{"token_id":%s}}' "$1" "$2"; }
bridge_refund() { # sender channel seq body(hex)
    printf '{"sender":"%s","service":"bridge","method":"refund","data":{"channel":"%s","seq":%s,"body":"%s"}}' "$1" "$2" "$3" "$4"
}
bridge_send() { # sender token amount toChain receiver
    printf '{"sender":"%s","service":"bridge","method":"send","data":{"token":%s,"amount":{"value":%s},"toChain":"%s","receiver":"%s","days":1}}' "$1" "$2" "$3" "$4" "$5"
}

# THE CARRIER, until relay on the receiving chain shows the transfer
# processed: a record can be proven only from the checkpoint after its
# block, so the carrier is asked again until then. It fetches the record
# and its proof, reads the body from the sending bridge's `relayBody`, and
# posts the receiving bridge's `receive`, as the account given. One
# already received is skipped.
carried() { # from, to, as, channel on `to`, seq
    local until=$((SECONDS + WAIT)) out last=""
    while [ "$(is_received "$2" "$4" "$5")" != yes ]; do
        [ $SECONDS -lt $until ] || return 1
        out=$("$CARRY" "$1" "$2" --as "$3" --from-seq "$5" --once 2>&1 | tail -3)
        stop_on "$out"
        [ "$out" = "$last" ] || printf '%s\n' "$out"
        last=$out
        [ "$(is_received "$2" "$4" "$5")" = yes ] || sleep 2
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
done
ID_A=$(chain_id "$A"); [ -n "$ID_A" ] || missing "chain A ($A) does not answer relay's query 'chainId': the chain is not up, or Relay is not installed on it"
ID_B=$(chain_id "$B"); [ -n "$ID_B" ] || missing "chain B ($B) does not answer relay's query 'chainId': the chain is not up, or Relay is not installed on it"
[ "$ID_A" != "$ID_B" ] || missing "the two chains have one chain id ($ID_A): they are copies of one chain"
say "chain A $ID_A"
say "chain B $ID_B"
for pair in "A:$A" "B:$B"; do
    [ -n "$(query "${pair#*:}" bridge 'wrappedTokens { token }')" ] || missing "chain ${pair%%:*} does not answer bridge's queries: the Bridge package is not installed there"
    [ -n "$(query "${pair#*:}" bridge 'supply(localToken: 0)')" ] || missing "bridge on chain ${pair%%:*} has no 'supply' query: it is the landed bridge, which relay calls and which burns (gofractally/psibase#2457). This script is for chains with the relay that proves a hash and the bridge that checks the body"
    [ -n "$(query "${pair#*:}" bridge "relayBody(toChain: \"$(printf '%064d' 0)\", seq: \"0\")")" ] || missing "bridge on chain ${pair%%:*} has no 'relayBody' query: it is an earlier bridge, not the one that keeps a transfer's body for its carrier"
    [ -n "$(query "${pair#*:}" relay "processed(channel: \"$(printf '%064d' 0)\", seq: \"0\") { processed }")" ] || missing "relay on chain ${pair%%:*} has no 'processed' query: it is an earlier relay, not the one that proves a hash"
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
# ONLY_ENDORSE=1: the checks and the two endorsements, and no transfer (a pair set up for people to use).
if [ "${ONLY_ENDORSE:-}" = 1 ]; then
    say "each chain's producers endorse the other's channel: nothing was sent"
    exit 0
fi
CH_AB=$(endorsed "$A" "$ID_B")   # on A, for messages from B
CH_BA=$(endorsed "$B" "$ID_A")   # on B, for messages from A
say "chain A accepts chain B's messages on channel $CH_AB"
say "chain B accepts chain A's messages on channel $CH_BA"
# An account that can pay for what it sends: made if it is not there, and
# given fuel from the chain's treasury.
account() { # chain, name
    tool "$1" create -i "$2" > /dev/null 2>&1
    "$FUEL" "$BUILD" "$(dir_of "$1")" "$(name_of "$1")" "$2" > /dev/null 2>&1 || missing "account $2 could not be given fuel on $(name_of "$1") ($FUEL)"
}
account "$A" "$ALICE"
account "$B" "$BOB"
account "$A" "$BOB"     # so that what comes back to A can be sent to either
account "$B" "$ALICE"

# THE CHANNEL THE BRIDGE LISTENS ON. Nobody declares it here: the bridge
# declares the endorsed channel itself, when it first sends to a chain and
# inside its first `receive` from one; and the carrier, where the bridge
# has declared none yet, proves for the channel the receiving chain's
# producers endorsed. (`bridge.listen(chain)` exists for one case: to let
# a transfer be VOIDED on a chain whose bridge has never sent to nor
# received from the sending chain.)
listening() { query "$1" relay "listening(service: \"bridge\", chain: \"$2\")" | jq -r '.listening // empty'; }
said_listening() { local on; on=$(listening "$1" "$3"); say "bridge on chain $2 listens to the other chain on: ${on:-nothing declared yet}"; }
said_listening "$A" A "$ID_B"
said_listening "$B" B "$ID_A"

# ---- the invariant ----
# The script made every send of this token, so it knows what is on its way:
# a transfer's amount counts until relay on the receiving chain shows it
# received, or the bridge on the sending chain shows it given back.
TO_B=()   # "seq amount" of Locks
TO_A=()   # "seq amount" of Returns
on_its_way() { # receiving chain, its channel, sending chain, its channel, entries...
    local chain=$1 channel=$2 home=$3 home_channel=$4 total=0 entry; shift 4
    for entry in "$@"; do
        [ "$(is_received "$chain" "$channel" "${entry% *}")" = yes ] || [ "$(is_refunded "$home" "$home_channel" "${entry% *}")" = yes ] || total=$((total + ${entry#* }))
    done
    echo $total
}
show() {
    local v s to from
    v=$(vault "$A" "$T" "$ID_B"); v=${v:-0}
    W=$(wrapped "$B" "$ID_A" "$T")
    s=0; [ -n "$W" ] && s=$(supply "$B" "$W")
    to=$(on_its_way "$B" "$CH_BA" "$A" "$CH_AB" ${TO_B[@]+"${TO_B[@]}"})
    from=$(on_its_way "$A" "$CH_AB" "$B" "$CH_BA" ${TO_A[@]+"${TO_A[@]}"})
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
# earlier run's token the script does not know the transfers, so what is on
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

# ---- a day later: void, and take back ----
if [ -n "${TAKE_BACK:-}" ]; then
    T=${TAKE_BACK% *}; SEQ=${TAKE_BACK#* }
    step "Taking back transfer $SEQ of token #$T, which chain B did not receive in time"
    BODY=$(body_of "$A" "$ID_B" "$SEQ")
    [ -n "$BODY" ] || failed "chain A's node no longer has what transfer $SEQ said (its history was pruned), and it is taken back only with that"
    BEFORE=$(vault "$A" "$T" "$ID_B")
    if [ "$(is_refunded "$A" "$CH_AB" "$SEQ")" = yes ]; then say "it was taken back already"; exit 0; fi
    if [ "$(is_void_recorded "$A" "$CH_AB" "$SEQ")" != yes ]; then
        say "the carrier voids what expired on chain B (as $BOB) and carries each notice home to chain A (as $BOB there)"
        out=$("$CARRY" "$A" "$B" --as "$BOB" --void --from-seq "$SEQ" --once 2>&1 | tail -4); stop_on "$out"; printf '%s\n' "$out"
        [ "$(is_voided "$B" "$CH_BA" "$SEQ")" = yes ] || failed "relay on chain B has not voided transfer $SEQ: it has not expired yet (a transfer can be received for at least a day), or the time to void it (7 days after) has passed"
        wait_for "the notice at home" is_void_recorded "$A" "$CH_AB" "$SEQ" || failed "chain A has not been told of the void after $WAIT s: run again, the carrier carries the notice when it can be proven"
    fi
    say "chain A was told: transfer $SEQ was voided on chain B"
    push "$A" "[$(bridge_refund "$ALICE" "$CH_AB" "$SEQ" "$BODY")]" | tail -1
    wait_for "the refund" is_refunded "$A" "$CH_AB" "$SEQ" || failed "bridge on chain A has not given transfer $SEQ back"
    AFTER=$(vault "$A" "$T" "$ID_B")
    say "given back into its sender's deposit: locked for B was $BEFORE, is $AFTER"
    W=$(wrapped "$B" "$ID_A" "$T"); S=0; [ -n "$W" ] && S=$(supply "$B" "$W")
    [ "$AFTER" -ge "$S" ] || failed "locked $AFTER is less than the wrapped supply $S on chain B"
    say "locked $AFTER = wrapped supply $S + on its way $((AFTER - S))"
    say "its sender takes it from the deposit into the balance (tokens.accept, tokens.transfer), or sends it again"
    exit 0
fi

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
has_body() { [ -n "$(body_of "$1" "$2" "$3")" ] && echo yes || echo no; }
wait_for "the transfer" was_sent "$A" "$ID_B" "$SEQ" || failed "chain A shows no message sent to chain B: $(tail -1 <<< "$out")"
wait_for "what the transfer says" has_body "$A" "$ID_B" "$SEQ" || failed "bridge on chain A does not answer what transfer $SEQ says (relayBody): its node keeps no history of events, and without it nobody can carry the transfer"
TO_B+=("$SEQ 1000")
say "transfer $SEQ from A to B: 10.00 locked, on its way. Relay has its hash; what it says is in bridge's own event:"
say "  $(body_of "$A" "$ID_B" "$SEQ")"
say "  chain B's bridge would: $(judged "$B" "$ID_A" "$(body_of "$A" "$ID_B" "$SEQ")")"
show

step "3. The carrier takes the proof from chain A to chain B (as $BOB), first WITH A WRONG BODY: bridge there refuses it"
until=$((SECONDS + WAIT))
while :; do
    out=$("$CARRY" "$A" "$B" --as "$BOB" --from-seq "$SEQ" --once --demonstrate wrong-body 2>&1 | tail -3); stop_on "$out"
    grep -q "not received" <<< "$out" && break
    [ $SECONDS -lt $until ] || failed "the carrier could not prove transfer $SEQ to chain B within $WAIT s: $out"
    sleep 3
done
printf '%s\n' "$out"
[ "$(is_received "$B" "$CH_BA" "$SEQ")" = no ] || failed "chain B received a transfer with a body that was not its own"
say "refused, and nothing kept: the true proof beside another body moves nothing"
show

step "3b. The carrier brings the body from chain A's bridge (relayBody): bridge on chain B receives it"
carried "$A" "$B" "$BOB" "$CH_BA" "$SEQ" || failed "chain B does not show transfer $SEQ received after $WAIT s. The carrier needs the sending chain's block to be final and its node to serve what a proof is made of; a node that cannot yet serve it leaves the amount locked, on its way, and it can be carried later"
W=$(wrapped "$B" "$ID_A" "$T")
[ -n "$W" ] || failed "chain B shows no wrapped token after bridge's receive"
said_listening "$B" B "$ID_A"
[ "$(listening "$B" "$ID_A")" = "$CH_BA" ] || failed "bridge on chain B received a transfer and does not listen on the endorsed channel $CH_BA"
say "received: 10.00 of wrapped token #$W is in $BOB's deposit on chain B, not yet in his balance"
show

step "4. On chain B, a second transaction: $BOB accepts the wrapped token and takes it into his balance"
push "$B" "[$(accept "$BOB" "$W"), $(transfer "$BOB" "$W" "$(deposit "$BOB")" "$(own "$BOB")" 1000 "received from chain A")]" | tail -1
show

step "5. Carried a second time, nothing happens"
"$CARRY" "$A" "$B" --as "$BOB" --from-seq "$SEQ" --once 2>&1 | tail -3
[ "$(supply "$B" "$W")" = 1000 ] || failed "the wrapped supply changed on a second carry"
say "the wrapped supply is still 10.00"
show

step "6. On chain B, one transaction: $BOB puts 4.00 of the wrapped token in his deposit and sends it back to $ALICE on chain A"
SEQ=$(sent_count "$B" "$ID_A"); SEQ=${SEQ:-0}
out=$(push "$B" "[$(transfer "$BOB" "$W" "$(own "$BOB")" "$(deposit "$BOB")" 400 "to send home"),
 $(bridge_send "$BOB" "$W" 400 "$ID_A" "$ALICE")]")
wait_for "the transfer" was_sent "$B" "$ID_A" "$SEQ" || failed "chain B shows no message sent to chain A: $(tail -1 <<< "$out")"
wait_for "what the transfer says" has_body "$B" "$ID_A" "$SEQ" || failed "bridge on chain B does not answer what transfer $SEQ says (relayBody)"
TO_A+=("$SEQ 400")
say "transfer $SEQ from B to A: 4.00 taken back into bridge's pool on B (not burned: the token's issued total stays $(issued "$B" "$W")), on its way home"
show

step "7. The carrier takes it from chain B to chain A (as $ALICE): bridge there releases 4.00; $ALICE takes it into her balance"
carried "$B" "$A" "$ALICE" "$CH_AB" "$SEQ" || failed "chain A does not show transfer $SEQ received after $WAIT s: the 4.00 stays in bridge's pool on B and locked on A, on its way, and can be carried later"
say "received: 4.00 released from the vault into $ALICE's deposit"
show
push "$A" "[$(accept "$ALICE" "$T"), $(transfer "$ALICE" "$T" "$(deposit "$ALICE")" "$(own "$ALICE")" 400 "back from chain B")]" | tail -1
show

step "8. A transfer to an account that does not exist on chain B cannot be received: it stays on its way"
NOBODY=${NOBODY:-nosuchacct}
SEQ=$(sent_count "$A" "$ID_B"); SEQ=${SEQ:-0}
out=$(push "$A" "[$(transfer "$ALICE" "$T" "$(own "$ALICE")" "$(deposit "$ALICE")" 100 "to send to chain B"),
 $(bridge_send "$ALICE" "$T" 100 "$ID_B" "$NOBODY")]")
wait_for "the transfer" was_sent "$A" "$ID_B" "$SEQ" || failed "chain A shows no message sent to chain B: $(tail -1 <<< "$out")"
wait_for "what the transfer says" has_body "$A" "$ID_B" "$SEQ" || failed "bridge on chain A does not answer what transfer $SEQ says (relayBody)"
TO_B+=("$SEQ 100")
say "transfer $SEQ from A to B: 1.00 locked, for $NOBODY, who is not an account on chain B"
say "  chain B's bridge would: $(judged "$B" "$ID_A" "$(body_of "$A" "$ID_B" "$SEQ")")"
"$CARRY" "$A" "$B" --as "$BOB" --from-seq "$SEQ" --once 2>&1 | tail -3
[ "$(is_received "$B" "$CH_BA" "$SEQ")" = no ] || failed "chain B received a transfer for an account that does not exist"
[ "$(supply "$B" "$W")" = 600 ] || failed "the wrapped supply changed for a transfer that was refused"
say "refused on chain B, and nothing kept: the 1.00 stays locked on A, on its way"
show
NOT_RECEIVED=$SEQ

step "8b. It has not expired: relay on chain B refuses to void it"
until=$((SECONDS + WAIT))
while :; do
    out=$("$CARRY" "$A" "$B" --as "$BOB" --from-seq "$SEQ" --once --demonstrate void-early 2>&1 | tail -3); stop_on "$out"
    grep -q "not voided" <<< "$out" && break
    [ $SECONDS -lt $until ] || failed "the carrier did not come to try the void within $WAIT s: $out"
    sleep 3
done
printf '%s\n' "$out"
[ "$(is_voided "$B" "$CH_BA" "$SEQ")" = no ] || failed "relay on chain B voided a transfer that has not expired"
say "a transfer can be received for at least a day, and is voided only after that: the void, the notice home and the take-back are shown on tester chains (service/src/real_tests.rs)"
show

step "9. What bridge refuses, shown live"
say "a token sent to the chain it is already on (the two chains here have no third to try a wrapped token on):"
push "$B" "[$(transfer "$BOB" "$W" "$(own "$BOB")" "$(deposit "$BOB")" 100 "to try"), $(bridge_send "$BOB" "$W" 100 "$ID_B" "$ALICE")]" | grep -i -E "chain|refus|abort|error" | tail -1
say "a token its issuer can still take back:"
R=$((T + 1)); while [ "$(token_exists "$A" "$R")" = yes ]; do R=$((R + 1)); done
push "$A" "[{\"sender\":\"$ALICE\",\"service\":\"tokens\",\"method\":\"create\",\"data\":{\"precision\":2,\"max_issued\":{\"value\":1000000}}}]" > /dev/null
push "$A" "[{\"sender\":\"$ALICE\",\"service\":\"bridge\",\"method\":\"open\",\"data\":{\"token\":$R}}]" | grep -i -E "issuer|refus|abort|error" | tail -1
say "a Return for more than the vault holds, a transfer on a channel that is not the endorsed one, and a forged notice cannot be shown between two honest chains: the tests play them (service/src/tests.rs)."
show
say ""
show_all
say ""
say "DONE: 10.00 went to chain B and 4.00 came back: 6.00 is locked on A behind 6.00 wrapped on B. 1.00 more is locked on A for $NOBODY, on its way, and cannot be received."
say "It can be received for one day. After that, this takes it back:"
say "    TAKE_BACK=\"$T $NOT_RECEIVED\" $0"
