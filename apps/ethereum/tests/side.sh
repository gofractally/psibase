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
#   side.sh coin NAME           the evidence's coin NAME (coin | tether) in the bridge: its token and its counts (coinOf)
#   side.sh register NAME       the publisher proves the vault's registration of the coin NAME: its token
#   side.sh name NAME WORD      the bridge's account names the coin NAME's token WORD, with the token service's setName
#   side.sh deposit [NAME]      the publisher proves the deposit's receipt: ETH's, or the coin NAME's
#   side.sh credited            CHECK: reserve and what is issued are both 1000000 units
#   side.sh deposit-again       CHECK: the same deposit proven again is refused
#   side.sh held NAME           CHECK: the query service's two answers browser.mjs left (read-NAME-{public,batch}.json):
#                               NAME is deposit | coins | batch | settled | mixed
#   side.sh own N NAME OWN      CHECK: what the query service answered the account of her own rows at the walk's end
#                               (read-own-mine.json): her deposits (the ones NAME brought over herself, which OWN
#                               lists as JSON, the newest first, and the three the publisher proved), her N
#                               withdrawals, what is held
#   side.sh too-much            CHECK: an account cannot withdraw more than the bridge holds for it after the fee
#   side.sh announce FEE PART   CHECK: nobody but the bridge's own account announces another deposit fee; then that
#                               account does (setDepFees: FEE hundredths of a percent, PART of it the prover's)
#   side.sh batch-early         CHECK: a batch of fewer than three requests is not made before the oldest waited five minutes
#   side.sh batch N             anyone makes the batch due: it is batch N
#   side.sh gather N            the providers' daemons sign batch N's digest; two signatures are gathered
#   side.sh complete [NAME]     the publisher proves the vault's BatchExecuted event: batch 0's, or batch 1's (mixed) or 2's (kept)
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
coin)
    coin_at "$(contract_of "${2:?}")" || exit 1
    ;;
register)
    # The vault's Registered event for the coin, in the block the vault was
    # configured in (which the relay holds from its checkpoint).
    PROOF=registered_${2:?}
    { bundle "$W/b-$PROOF.json" "[{\"sender\":\"publisher\",\"service\":\"eth\",\"method\":\"register\",\"data\":{\"block\":\"$(fixture "evm.$PROOF.block.hash")\",\"fact_json\":$(fact_in "$PROOF")}}]" "$PROOF" && submit "$W/b-$PROOF.json"; } >&2 || exit 1
    coin_at "$(contract_of "$2")" || exit 1
    ;;
name)
    # THE TOKEN SERVICE'S OWN ACTION, by the token's issuer: the bridge's account.
    TOKEN=$(coin_at "$(contract_of "${2:?}")" | field token) || exit 1
    push "[{\"sender\":\"eth\",\"service\":\"tokens\",\"method\":\"setName\",\"data\":{\"token_id\":$TOKEN,\"name\":\"${3:?}\"}}]" >&2 || exit 1
    echo "{\"token\":$TOKEN}"
    ;;
deposit)
    PROOF=deposit${2:+_$2}
    { bundle "$W/b-$PROOF.json" "[{\"sender\":\"publisher\",\"service\":\"eth\",\"method\":\"deposit\",\"data\":{\"block\":\"$(fixture "evm.$PROOF.block.hash")\",\"fact_json\":$(fact_in "$PROOF")}}]" "$PROOF" && submit "$W/b-$PROOF.json"; } >&2 || exit 1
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
assert (int(bridge["withdrawalFee"]), bridge["batchSize"], bridge["treasury"], bridge["paused"]) == (1000, 3, "treasury", False), bridge
# The fee on a deposit, as the chain has it from the first day: 1%, half of it for whoever brings the deposit over; and no other is announced.
assert (bridge["feeBps"], bridge["publisherBps"], bridge["nextFeeBps"], bridge["nextPublisherBps"], int(bridge["nextFeeAt"])) == (100, 5000, 100, 5000, 0), bridge
assert [(s["index"], s["provider"], hx(s["address"])) for s in bridge["signers"]] == list(zip((0, 1, 2), ("sigone", "sigtwo", "sigtri"), f["evm"]["signer_addresses"])), bridge
# The coins: ETH, of 18 decimals on Ethereum and 8 places here, and no other.
assert coins == [eth] and (eth["decimals"], eth["places"], int(eth["reserve"]), int(eth["locked"])) == (18, 8, 1000000, 0), coins
assert batches == [] and detail is None, (batches, detail)
PY
        ;;
    coins)
        held coins >&2 <<'PY' || exit 1
# The bridge's three coins, by their tokens: ETH, then the evidence's two as the vault registered them (the decimals
# each contract said, the places an amount has here), with what was deposited of each in the vault.
assert [c["token"] for c in coins] == sorted(c["token"] for c in coins) and coins[0] == eth and len(coins) == 3, coins
assert (coin["decimals"], coin["places"], int(coin["reserve"]), int(coin["locked"])) == (18, 8, 500000000, 0), coin
assert (tether["decimals"], tether["places"], int(tether["reserve"]), int(tether["locked"])) == (6, 6, 250000000, 0), tether
PY
        ;;
    mixed)
        held mixed >&2 <<'PY' || exit 1
# Batch 1, the newest: outstanding, signed by two, and it pays three coins, in the order the requests were made.
b = batches[0]
assert (int(b["nonce"]), b["status"], b["gathered"], int(bridge["batch"])) == (1, 0, 3, 1), (b, bridge)
want = [(eth["token"], p["address"], p["amount"]) if set(p["coin"]) == {"0"} else (next(c["token"] for c in coins if hx(c["contract"]) == p["coin"]), p["address"], p["amount"]) for p in f["evm"]["mixed"]["payments"]]
assert [(p["token"], hx(p["receiver"]), int(p["units"])) for p in b["payments"]] == want, (b, want)
assert len({p["token"] for p in b["payments"]}) == 3, b
# What its signers signed is the digest the evidence's vault says of these payments.
assert hx(b["digest"]) == f["evm"]["mixed"]["digest"], b
assert (int(eth["locked"]), int(coin["locked"]), int(tether["locked"])) == (101000, 300000000, 200000000), coins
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
    # many withdrawals the walk asked for (7; 8 with the terminal's last);
    # then her name, and the deposits SHE BROUGHT OVER HERSELF (no relayer:
    # her own proofs), the newest first, as browser.mjs kept them: each its
    # coin (eth | tether), amount, what was credited, the fee, and the part
    # of the fee for whoever brings a deposit over, which is hers.
    python3 - "$W/read-own-mine.json" "$FIXTURE" "$TO" "${2:?}" "${3:?}" "${4:?}" >&2 <<'PY' || exit 1
import json, sys
read, f, to, made = json.load(open(sys.argv[1])), json.load(open(sys.argv[2])), sys.argv[3], int(sys.argv[4])
name, brought = sys.argv[5], json.loads(sys.argv[6])
print(json.dumps(read))
assert not read.get("errors"), read
def hx(v):
    return v.lower() if isinstance(v, str) else bytes(v).hex()
own = read["data"]["mine"]
# What is held of ETH: 990000 credited, less 800000, 100000 and 50000 paid out with a fee of 1000 each; and of each
# deposit of ETH she brought over herself, what it credited and the publisher's part of its fee.
assert int(own["held"]) == 37000 + sum(b["credited"] + b["bounty"] for b in brought if b["coin"] == "eth"), own
# Her deposits, the newest first: the ones she brought over herself; then the three the publisher proved: 250 of the
# Tether-like coin, 5 of the standard one, 0.01 ETH; each credited less 1%.
assert len(own["deposits"]) == len(brought) + 3, own
*hers, t, c, d = own["deposits"]
assert (int(d["id"]), int(d["amount"]), int(d["credited"]), int(d["fee"]), int(d["bounty"]), d["publisher"], hx(d["block"])) == (1, 1000000, 990000, 10000, 5000, "publisher", f["evm"]["deposit"]["block"]["hash"]), d
assert (int(c["amount"]), int(c["credited"]), int(t["amount"]), int(t["credited"])) == (500000000, 495000000, 250000000, 247500000), (c, t)
E, C, T = d["token"], c["token"], t["token"]
assert len({E, C, T}) == 3, own
# FAULT CAUGHT: a deposit credited twice (one row more), or to another account; the publisher's part paid to anybody
# but the account that published the proof; a fee other than 1%, of which half is the publisher's.
for got, want in zip(hers, brought):
    assert (got["token"], int(got["amount"]), int(got["credited"]), int(got["fee"]), int(got["bounty"]), got["publisher"]) == ({"eth": E, "tether": T}[want["coin"]], want["amount"], want["credited"], want["fee"], want["bounty"], name), (got, want)
    assert int(got["credited"]) + int(got["fee"]) == int(got["amount"]) and set(hx(got["block"])) != {"0"}, got
assert len({int(x["id"]) for x in own["deposits"]}) == len(own["deposits"]) and [int(x["id"]) for x in own["deposits"]] == sorted((int(x["id"]) for x in own["deposits"]), reverse=True), own
refuser, to_2 = f["evm"]["refuser"], f["evm"]["mixed"]["payments"][2]["address"]
# (id, coin, to, amount, fee, state, batch): paid in batch 0; cancelled; batch 1's three, of three coins; batch 2's
# two, of which the vault kept the first for the address that refused it (PAID all the same: the bridge's part is
# done); and the terminal's last, cancelled. A coin's withdrawal has no fee.
want = [(1, E, to, 800000, 1000, 2, 0), (2, E, to, 50000, 1000, 3, None), (3, E, to, 100000, 1000, 2, 1), (4, C, to, 300000000, 0, 2, 1), (5, T, to_2, 200000000, 0, 2, 1),
        (6, E, refuser, 50000, 1000, 2, 2), (7, C, to, 100000000, 0, 2, 2), (8, E, to, 20000, 1000, 3, None)][:made]
got = sorted((int(w["id"]), w["token"], hx(w["receiver"]), int(w["amount"]), int(w["fee"]), w["status"], None if w["batch"] is None else int(w["batch"])) for w in own["withdrawals"])
assert got == want, got
PY
    ok
    ;;
too-much)
    # THE CHAIN'S OWN RULE, asked of the chain. It was asked as the depositor;
    # she is a person now, whom the command line cannot sign for (and on the
    # page the app's plugin never sends such a withdrawal: it asks the wallet
    # for what is missing first, which this walk does not walk). So it is
    # asked as `publisher`, for whom the bridge holds the bounty of the
    # deposit's proof (5000 units): 5000 and the fee of 1000 are more.
    eth_coin > "$W/state-too-much.json" && [ "$(field liability < "$W/state-too-much.json")" = 1000000 ] || exit 1
    ! push "[{\"sender\":\"publisher\",\"service\":\"eth\",\"method\":\"withdraw\",\"data\":{\"token\":$(field token < "$W/state-too-much.json"),\"receiver\":\"$TO\",\"amount\":5000}}]" >&2 || exit 1
    # (And it is the amount that is refused, by the token service, in its
    # words: nothing was locked.)
    grep -q "insufficient balance" "$LOGS/walk-steps.log" || exit 1
    [ "$(eth_coin | field locked)" = 0 ] || exit 1
    ok
    ;;
announce)
    ! push "[{\"sender\":\"publisher\",\"service\":\"eth\",\"method\":\"setDepFees\",\"data\":{\"fee_bps\":${2:?},\"publisher_bps\":${3:?}}}]" >&2 || exit 1
    push "[{\"sender\":\"eth\",\"service\":\"eth\",\"method\":\"setDepFees\",\"data\":{\"fee_bps\":$2,\"publisher_bps\":$3}}]" >&2 || exit 1
    ok
    ;;
batch-early)
    # THE CHAIN'S OWN RULE: one request waits, the batch is of three, and five minutes have not passed.
    ! push '[{"sender":"publisher","service":"eth","method":"makeBatch","data":{}}]' >&2 || exit 1
    grep -q "ETH batch waits five minutes or request threshold" "$LOGS/walk-steps.log" || exit 1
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
    # (The three executions are in one Ethereum block: the relay holds it once the first is proven.)
    case "${2:-}" in "") N=0 PROOF=completed FILE=b-complete ;; mixed) N=1 PROOF=completed_mixed FILE=b-complete-mixed ;; kept) N=2 PROOF=completed_kept FILE=b-complete-kept ;; *) exit 2 ;; esac
    { bundle "$W/$FILE.json" "[{\"sender\":\"publisher\",\"service\":\"eth\",\"method\":\"complete\",\"data\":{\"batch\":$N,\"block\":\"$(fixture "evm.$PROOF.block.hash")\",\"fact_json\":$(fact_in "$PROOF")}}]" "$PROOF" && submit "$W/$FILE.json"; } >&2 || exit 1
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
    "$DEVNODE" give-eth --evidence --port "$(devnode_port)" "${2:?}" "${3:?}" || exit 1
    ;;
give-coins)
    "$DEVNODE" give-coins --evidence --port "$(devnode_port)" "${2:?}" "${3:?}" "${4:?}" || exit 1
    ;;
*) echo "side.sh: unknown step '${1:-}'" >&2; exit 2 ;;
esac
