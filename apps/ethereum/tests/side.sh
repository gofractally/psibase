#!/bin/bash
# One step of everybody else's part in the walk, asked for by browser.mjs
# between looks at the page: the treasury, the relay's publisher, the
# bridge's open actions (anyone's: here the account `publisher`), the
# providers' daemons, and the command line's own checks of what the chain
# holds (lib.sh says what is a test here). Each prints ONE line of JSON;
# what its commands say goes to $LOGS/walk-steps.log. A step that does not
# hold ends with 1.
#
#   side.sh fuel ACCOUNT        the treasury gives ACCOUNT fuel
#   side.sh queries ACCOUNT     the three queries the bridge's client plugin asks, as it writes them (what is ACCOUNT's own; batch 0)
#   side.sh state               ETH's coin in the bridge: its token, and what is in the vault, issued and locked of it (coinOf)
#   side.sh update BLOCK        a beacon slot later, the test committee signs BLOCK (deposit | completed) as final; the publisher brings it to the relay
#   side.sh deposit             the publisher proves the deposit's receipt
#   side.sh credited            CHECK: reserve and what is issued are both 1000000 units
#   side.sh deposit-again       CHECK: the same deposit proven again is refused
#   side.sh held NAME           CHECK: the query service's two answers browser.mjs left (read-NAME-{public,batch}.json):
#                               NAME is deposit | batch | settled
#   side.sh own N               CHECK: what the query service answered the account of her own rows at the walk's end
#                               (read-own-mine.json): her deposit, her N withdrawals, what is held
#   side.sh too-much            CHECK: an account cannot withdraw more than the bridge holds for it after the fee
#   side.sh batch N             anyone makes the batch due: it is batch N
#   side.sh gather N            the providers' daemons sign batch N's digest; two signatures are gathered
#   side.sh complete            the publisher proves the vault's BatchExecuted event
#   side.sh settled             CHECK: 200000 units in the vault and issued, nothing locked
#   side.sh complete-again      CHECK: the same execution proven again is refused
#   side.sh give-eth ADDRESS WEI            the development Ethereum node's faucet sends ADDRESS that many wei
#   side.sh give-coins COIN ADDRESS UNITS   and that many of the smallest units of the test coin at COIN
set -uo pipefail
. "$(dirname "$0")/lib.sh"
exec 2>> "$LOGS/walk-steps.log"
echo "== side.sh $*" >&2
TO=$(fixture evm.payments.0.address)
ok() { echo '{"ok":true}'; }
case "${1:-}" in
fuel)
    fuel "${2:?}" >&2 || exit 1
    ok
    ;;
queries)
    [ -n "$PUBLIC_QUERY" ] && [ -n "$MINE_FIELDS" ] && [ -n "$BATCH_FIELDS" ] || exit 1
    python3 -c 'import json,sys; print(json.dumps({"public": sys.argv[1], "mine": sys.argv[2], "batch": sys.argv[3]}))' \
        "$PUBLIC_QUERY" "query { mine(owner: \"${2:?}\") $MINE_FIELDS }" "query { batch(nonce: 0) $BATCH_FIELDS }"
    ;;
state)
    eth_coin || exit 1
    ;;
update)
    relay_update "${2:?}" >&2 || exit 1
    ok
    ;;
deposit)
    { bundle "$W/b-deposit.json" "[{\"sender\":\"publisher\",\"service\":\"eth\",\"method\":\"deposit\",\"data\":{\"block\":\"$(fixture evm.deposit.block.hash)\",\"fact_json\":$(fact_in deposit)}}]" deposit && submit "$W/b-deposit.json"; } >&2 || exit 1
    ok
    ;;
credited)
    eth_coin > "$W/state-1.json" && [ "$(field reserve < "$W/state-1.json")" = 1000000 ] && [ "$(field liability < "$W/state-1.json")" = 1000000 ] || exit 1
    ok
    ;;
deposit-again)
    { ! submit "$W/b-deposit.json" >&2 && grep -q "ETH deposit already credited" "$LOGS/walk-steps.log"; } || exit 1
    ok
    ;;
held)
    # (What each of these also held of the ACCOUNT'S OWN rows is asked once,
    # at the walk's end, `own`: browser.mjs's header says why.)
    case "${2:-}" in
    deposit)
        held deposit >&2 <<'PY' || exit 1
assert (hx(bridge["vault"]), int(bridge["chainId"]), bridge["batch"]) == (f["evm"]["vault"], 1337, None), bridge
assert (int(bridge["withdrawalFee"]), bridge["batchSize"], bridge["treasury"], bridge["paused"]) == (1000, 1, "treasury", False), bridge
assert [(s["index"], s["provider"], hx(s["address"])) for s in bridge["signers"]] == list(zip((0, 1, 2), ("sigone", "sigtwo", "sigtri"), f["evm"]["signer_addresses"])), bridge
# The coins: ETH, of 18 decimals on Ethereum and 8 places here, and no other.
assert coins == [eth] and (eth["decimals"], eth["places"], int(eth["reserve"]), int(eth["locked"])) == (18, 8, 1000000, 0), coins
assert batches == [] and detail is None, (batches, detail)
PY
        ;;
    batch)
        held batch "$TO" >&2 <<'PY' || exit 1
to = args[0]
assert (int(eth["reserve"]), int(eth["locked"]), int(bridge["batch"])) == (1000000, 801000, 0), (eth, bridge)
b, = batches
# Outstanding, signers 0 and 1 gathered, its two signatures said, no block yet; it pays 800000 units of ETH to that address.
assert (int(b["nonce"]), b["status"], b["gathered"], [len(hx(s)) for s in b["signatures"]], set(hx(b["block"])) <= {"0"}, int(b["settled"])) == (0, 0, 3, [130, 130], True, 0), b
assert [(p["token"], hx(p["receiver"]), int(p["units"])) for p in b["payments"]] == [(eth["token"], to, 800000)], b
# What its signers signed and the call that executes it are the test evidence's vault's own.
assert (hx(b["digest"]), hx(detail["call"])) == (f["evm"]["digest"], f["evm"]["calldata"]), (b, detail)
assert (detail["batch"], detail["published"][:2]) == (b, [True, True]), detail
PY
        ;;
    settled)
        held settled >&2 <<'PY' || exit 1
assert (int(eth["reserve"]), int(eth["locked"]), bridge["batch"]) == (200000, 0, None), (eth, bridge)
b, = batches
assert (int(b["nonce"]), b["status"], b["gathered"], hx(b["block"])) == (0, 1, 3, f["evm"]["completed"]["block"]["hash"]), b
assert int(b["settled"]) >= int(b["made"]) > 0, b
PY
        ;;
    *) echo "side.sh held: unknown name '${2:-}'" >&2; exit 2 ;;
    esac
    ok
    ;;
own)
    # What the query service answered the account herself of her own rows, at
    # the walk's end (read-own-mine.json, left by browser.mjs): ARG is how
    # many withdrawals the walk asked for (4; 5 with the terminal's).
    python3 - "$W/read-own-mine.json" "$FIXTURE" "$TO" "${2:?}" >&2 <<'PY' || exit 1
import json, sys
read, f, to, made = json.load(open(sys.argv[1])), json.load(open(sys.argv[2])), sys.argv[3], int(sys.argv[4])
print(json.dumps(read))
assert not read.get("errors"), read
def hx(v):
    return v.lower() if isinstance(v, str) else bytes(v).hex()
own = read["data"]["mine"]
assert int(own["held"]) == 116000, own
d, = own["deposits"]
assert (int(d["id"]), int(d["amount"]), int(d["credited"]), int(d["fee"]), int(d["bounty"]), d["publisher"], hx(d["block"])) == (1, 1000000, 999000, 1000, 500, "publisher", f["evm"]["deposit"]["block"]["hash"]), d
# (id, amount, state, batch): paid in batch 0; cancelled; in batch 1; waiting; and the terminal's, cancelled.
want = [(1, 800000, 2, 0), (2, 50000, 3, None), (3, 50000, 1, 1), (4, 30000, 0, None), (5, 20000, 3, None)][:made]
got = sorted((int(w["id"]), int(w["amount"]), w["status"], None if w["batch"] is None else int(w["batch"])) for w in own["withdrawals"])
assert got == want, got
assert all(hx(w["receiver"]) == to and int(w["fee"]) == 1000 for w in own["withdrawals"]), own
# Each is of ETH: of the one coin her deposit was of.
assert {w["token"] for w in own["withdrawals"]} == {d["token"]}, own
PY
    ok
    ;;
too-much)
    # THE CHAIN'S OWN RULE, asked of the chain. It was asked as the depositor;
    # she is a person now, whom the command line cannot sign for (and on the
    # page the app's plugin never sends such a withdrawal: it asks the wallet
    # for what is missing first, which this walk does not walk). So it is
    # asked as `publisher`, for whom the bridge holds the bounty of the
    # deposit's proof (500 units): 500 and the fee of 1000 are more.
    eth_coin > "$W/state-too-much.json" && [ "$(field liability < "$W/state-too-much.json")" = 1000000 ] || exit 1
    ! push "[{\"sender\":\"publisher\",\"service\":\"eth\",\"method\":\"withdraw\",\"data\":{\"token\":$(field token < "$W/state-too-much.json"),\"receiver\":\"$TO\",\"amount\":500}}]" >&2 || exit 1
    # (And it is the amount that is refused, by the token service, in its
    # words: nothing was locked.)
    grep -q "insufficient balance" "$LOGS/walk-steps.log" || exit 1
    [ "$(eth_coin | field locked)" = 0 ] || exit 1
    ok
    ;;
batch)
    BATCH=$(answer publisher eth makeBatch '{}') && [ "$BATCH" = "${2:?}" ] || exit 1
    echo "{\"batch\":$BATCH}"
    ;;
gather)
    N=${2:?}
    gathered() { push "[{\"sender\":\"publisher\",\"service\":\"eth\",\"method\":\"gather\",\"data\":{\"batch\":$N,\"signer\":0}}]" && push "[{\"sender\":\"publisher\",\"service\":\"eth\",\"method\":\"gather\",\"data\":{\"batch\":$N,\"signer\":1}}]"; }
    until_true 20 gathered >&2 || exit 1
    ok
    ;;
complete)
    { bundle "$W/b-complete.json" "[{\"sender\":\"publisher\",\"service\":\"eth\",\"method\":\"complete\",\"data\":{\"batch\":0,\"block\":\"$(fixture evm.completed.block.hash)\",\"fact_json\":$(fact_in completed)}}]" completed && submit "$W/b-complete.json"; } >&2 || exit 1
    ok
    ;;
settled)
    eth_coin > "$W/state-2.json" &&
        python3 -c 'import json,sys; s=json.load(open(sys.argv[1])); sys.exit(0 if (int(s["reserve"]), int(s["liability"]), int(s["locked"])) == (200000, 200000, 0) else 1)' "$W/state-2.json" || exit 1
    ok
    ;;
complete-again)
    { ! submit "$W/b-complete.json" >&2 && grep -q "ETH batch already completed" "$LOGS/walk-steps.log"; } || exit 1
    ok
    ;;
give-eth)
    # (The development node's own line: the block it put the transfer in, and its hash.)
    "$DEVNODE" give-eth --port "$(devnode_port)" --key-file "$FAUCET_KEY" "${2:?}" "${3:?}" || exit 1
    ;;
give-coins)
    "$DEVNODE" give-coins --port "$(devnode_port)" --key-file "$FAUCET_KEY" "${2:?}" "${3:?}" "${4:?}" || exit 1
    ;;
*) echo "side.sh: unknown step '${1:-}'" >&2; exit 2 ;;
esac
