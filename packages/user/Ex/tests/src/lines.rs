//! A person's own lines: `ex+2`'s rows of the account, a row a line,
//! answered by `me.history`. What the account itself did that no row of
//! `ex` keeps: its trades as the taker, the payouts of its orders, and the
//! pools it entered and left.
//! Every figure is held to what the actions themselves answered and to
//! what the order's own row said before it was paid.
//!
//! Which rows a page reads (`ex_index::person::page`) is held by the tests
//! without a chain at the end of this file, on the service's own function.

use super::bench::*;
use super::direct::world;
use super::indexed::{at, fee_of, held, on_the_tape, public};
use super::queries::ask;
use crate::rules::paid_row;
use crate::OrderInput;
use ex_pkg::ex_index::person::{self, Run, LINES};
use psibase::*;
use serde_json::{json, Value};

const DAY: u32 = 86400;
const LINE: &str =
    "n kind time market baseToken quoteToken side base quote fee px { m x } order seq";

/// `me.history` as `who` is answered it once the block of the last action
/// is finished (a query is answered as of the last finished block).
/// `page`: the arguments, or none.
fn history_of(b: &Bench, who: AccountNumber, page: &str, fields: &str) -> Value {
    b.chain.start_block();
    let query = format!("{{ me(user: \"{who}\") {{ history{page} {{ {fields} }} }} }}");
    ask(&b.chain, Some(who), &query).unwrap()["me"]["history"].clone()
}
fn history(b: &Bench, who: AccountNumber) -> Value {
    history_of(b, who, "", LINE)
}

/// A page of `who`'s lines as (number, seq), newest first.
fn numbered(b: &Bench, who: AccountNumber, page: &str) -> Vec<(u64, u64)> {
    history_of(b, who, page, "n seq")
        .as_array()
        .unwrap()
        .iter()
        .map(|l| (l["n"].as_u64().unwrap(), l["seq"].as_u64().unwrap()))
        .collect()
}

/// A market's records: handed over by `ex`, and taken by the index.
fn records(b: &Bench, market: u32) -> (u64, u64) {
    let p = public(b, &format!("indexed(market: {market}) {{ handed done }}"));
    (
        p["indexed"]["handed"].as_u64().unwrap(),
        p["indexed"]["done"].as_u64().unwrap(),
    )
}

/// What an order's own row says is left of it and is to be claimed.
fn figures(b: &Bench, who: AccountNumber, order: u64) -> (u64, u64) {
    let query =
        format!("{{ me(user: \"{who}\") {{ order(id: {order}) {{ remaining claimable }} }} }}");
    let o = ask(&b.chain, Some(who), &query).unwrap()["me"]["order"].clone();
    (
        o["remaining"].as_u64().expect("an order"),
        o["claimable"].as_u64().expect("an order"),
    )
}

/// What a claim or a cancel of an order PAYS now, worked out from the
/// service's own rows: ALL its generation is due when it is alone in it
/// (point 6, 3), the figure by its shares while it shares the generation.
/// SHOWN = PAID: the read's `claimable` (a person's "To collect") is this
/// figure (where the figure by shares is an atom of rounding under it
/// too: `direct::an_order_alone_in_its_generation_is_shown_what_its_claim_pays`).
fn to_be_paid(b: &Bench, who: AccountNumber, order: u64) -> u64 {
    let o = b.order(order).expect("the order");
    let g = b
        .gens()
        .into_iter()
        .find(|g| (g.market, g.side, g.rank, g.g) == (o.market, o.side, o.rank, o.g))
        .expect("the order's generation");
    let by_shares = crate::math::earned(o.s, g.acc, o.acc0).expect("it fits");
    let pays = if g.n == 1 { g.due } else { by_shares };
    assert_eq!(
        figures(b, who, order).1,
        pays,
        "what the read shows is not what a claim pays (by shares: {by_shares}; alone: {})",
        g.n == 1
    );
    pays
}

/// The line of a trade the sender made as the taker: the trade's event's
/// own figures (its fee too, which the tape does not hold), the market's
/// tokens, and the order the placing left.
fn took(t: &Done, n: u64, market: u32, tokens: (u32, u32), order: Option<u64>) -> Value {
    let e = on_the_tape(t);
    json!({
        "n": n, "kind": "TOOK", "time": e["time"], "market": market, "baseToken": tokens.0, "quoteToken": tokens.1,
        "side": e["side"], "base": e["base"], "quote": e["quote"], "fee": fee_of(t), "px": e["px"], "order": order, "seq": e["seq"],
    })
}

/// The line of proceeds paid to the sender: of one order, or summed.
fn paid(
    n: u64,
    time: u32,
    market: u32,
    tokens: (u32, u32),
    proceeds: (u64, u64),
    order: Option<u64>,
) -> Value {
    json!({
        "n": n, "kind": "PAID", "time": time, "market": market, "baseToken": tokens.0, "quoteToken": tokens.1,
        "side": "BUY", "base": proceeds.0, "quote": proceeds.1, "fee": 0, "px": { "m": 0, "x": 0 }, "order": order, "seq": 0,
    })
}

/// The line of a pool entered or left: what was pooled, of each token, and
/// nothing else.
fn pooled(
    kind: &str,
    n: u64,
    time: u32,
    market: u32,
    tokens: (u32, u32),
    amounts: (u64, u64),
) -> Value {
    json!({
        "n": n, "kind": kind, "time": time, "market": market, "baseToken": tokens.0, "quoteToken": tokens.1,
        "side": "BUY", "base": amounts.0, "quote": amounts.1, "fee": 0, "px": { "m": 0, "x": 0 }, "order": null, "seq": 0,
    })
}

/// A take leaves the TAKER's line and none of the maker's; a claim and a
/// cancel leave the line of the proceeds they paid, and never of what a
/// cancel gives back unfilled; a `cancelAll` leaves one line, summed; a
/// placing that trades and rests names the order it left. An order that
/// only rests, and a cancel or a `cancelAll` that pays nothing, hand the
/// index nothing and leave no line. Nobody is answered another's lines.
/// (alice made the market: her first line is that, `c0`.)
#[psibase::test_case(packages("Tokens", "Ex"))]
fn a_persons_lines_are_their_own_takes_and_their_orders_payouts(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    let d = (b.now() / DAY + 2) * DAY;
    at(&b, d);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    let tokens = (base, quote);
    let none = json!([]);
    let lines = |lines: &[&Value]| json!(lines);
    let c0 = pooled(
        "ENTERED",
        0,
        d,
        market,
        tokens,
        (1_000_000_000, 100_000_000_000),
    );

    // Orders that only rest: no record, no line.
    at(&b, d + 100);
    let a1 = b.post(bob, market, 1, 300_000, ratio(801, 8)).u64("order");
    let b1 = b.post(bob, market, 0, 300_000, ratio(799, 8)).u64("order");
    assert_eq!(records(&b, market), (1, 1), "the market's creation alone");
    assert_eq!(
        (history(&b, alice), history(&b, bob)),
        (lines(&[&c0]), none.clone())
    );

    // alice takes, from the pool and from bob's ask: HER line, the trade's own figures.
    at(&b, d + 200);
    let t1 = b.take(alice, market, 0, 0, 824_414, ratio(801, 8), 824_414);
    assert_eq!((t1.u64("base"), t1.u64("levels")), (824_414, 1));
    let l0 = took(&t1, 1, market, tokens, None);
    assert_eq!(
        (&l0["base"], &l0["time"]),
        (&json!(824_414), &json!(d + 200))
    );
    assert_eq!(history(&b, alice), lines(&[&l0, &c0]));
    // THE MAKER HAS NO LINE OF THE FILL: the record names its sender alone.
    assert_eq!(history(&b, bob), none, "a fill left a line of its maker");

    // bob claims: the line of the proceeds paid, with the order.
    let proceeds = b.at(quote, paid_row(EX, market));
    assert_eq!(proceeds, 20_025_000);
    at(&b, d + 300);
    b.claim(bob, a1).ok();
    let p0 = paid(0, d + 300, market, tokens, (0, proceeds), Some(a1));
    assert_eq!(history(&b, bob), lines(&[&p0]));
    assert_eq!(
        history(&b, alice),
        lines(&[&l0, &c0]),
        "a claim left a line of the taker"
    );

    // A cancel that pays no proceeds (the bid was never filled): nothing is handed, no line.
    let (handed, done) = records(&b, market);
    assert_eq!((handed, done), (3, 3), "the creation, the take, the claim");
    at(&b, d + 400);
    b.cancel(bob, b1).ok();
    assert_eq!(
        records(&b, market),
        (3, 3),
        "a cancel that paid nothing handed a record"
    );
    assert_eq!(history(&b, bob), lines(&[&p0]));

    // A part of what is left of the ask is bought; bob CANCELS it: the line is the proceeds paid (quote),
    // never the base the cancel gave back.
    at(&b, d + 500);
    let t2 = b.take(alice, market, 0, 0, 50_000, ratio(801, 8), 50_000);
    let (remaining, claimable) = figures(&b, bob, a1);
    assert!(
        remaining > 0 && claimable > 0,
        "the ask is to be filled in part: {remaining} left, {claimable} to claim"
    );
    let had = b.spot(bob, base);
    let pays = to_be_paid(&b, bob, a1);
    at(&b, d + 600);
    b.cancel(bob, a1).ok();
    assert_eq!(b.spot(bob, base), had + remaining);
    let p1 = paid(1, d + 600, market, tokens, (0, pays), Some(a1));
    assert_eq!(history(&b, bob), lines(&[&p1, &p0]));

    // `cancelAll`: ONE line, the proceeds of the orders it cancelled summed by token, and no order.
    at(&b, d + 700);
    let a2 = b.post(bob, market, 1, 300_000, ratio(801, 8)).u64("order");
    let b2 = b.post(bob, market, 0, 300_000, ratio(799, 8)).u64("order");
    at(&b, d + 800);
    let t3 = b.take(alice, market, 0, 0, 100_000, ratio(801, 8), 100_000);
    at(&b, d + 900);
    let t4 = b.take(alice, market, 0, 1, 1_400_000, ratio(799, 8), 0);
    let (quote_due, base_due) = (to_be_paid(&b, bob, a2), to_be_paid(&b, bob, b2));
    assert!(
        quote_due > 0 && base_due > 0,
        "both orders are to be filled: {quote_due}, {base_due}"
    );
    at(&b, d + 1000);
    assert_eq!(b.cancel_all(bob, market).u64("cancelled"), 2);
    let p2 = paid(2, d + 1000, market, tokens, (base_due, quote_due), None);
    assert_eq!(history(&b, bob), lines(&[&p2, &p1, &p0]));

    // A `cancelAll` that pays nothing: nothing is handed, no line.
    at(&b, d + 1100);
    b.post(bob, market, 1, 300_000, ratio(801, 8)).ok();
    let (handed, done) = records(&b, market);
    assert_eq!(handed, done);
    at(&b, d + 1200);
    assert_eq!(b.cancel_all(bob, market).u64("cancelled"), 1);
    assert_eq!(
        records(&b, market),
        (handed, handed),
        "a cancelAll that paid nothing handed a record"
    );
    assert_eq!(history(&b, bob), lines(&[&p2, &p1, &p0]));

    // A placing that trades and rests: the taker's line names the order it left resting.
    at(&b, d + 1300);
    let placed = b.place_limit(
        alice,
        OrderInput {
            market,
            mode: 0,
            side: 0,
            amount: 2_000_000,
            limit: ratio(801, 8),
            kind: 0,
        },
    );
    let order = placed.u64("order");
    assert!(
        placed.u64("base") > 0 && b.order(order).is_some(),
        "the placing is to trade and to rest"
    );
    let l4 = took(&placed, 5, market, tokens, Some(order));
    assert_eq!(l4["base"], json!(placed.u64("base")));
    let (l1, l2, l3) = (
        took(&t2, 2, market, tokens, None),
        took(&t3, 3, market, tokens, None),
        took(&t4, 4, market, tokens, None),
    );
    assert_eq!(history(&b, alice), lines(&[&l4, &l3, &l2, &l1, &l0, &c0]));
    assert_eq!(history(&b, bob), lines(&[&p2, &p1, &p0]));

    // Every record handed was taken: each action that traded or paid proceeds handed one.
    assert_eq!(
        records(&b, market),
        (9, 9),
        "the creation, five trades, a claim, a cancel and a cancelAll that paid"
    );

    // NOBODY IS ANSWERED ANOTHER'S LINES: not another account that is signed in, not a request without a session.
    let hers = "{ me(user: \"alice\") { history { n seq } } }";
    for other in [None, Some(bob)] {
        let refused = ask(&b.chain, other, hers).unwrap_err();
        assert!(refused.contains("permission denied"), "{refused}");
    }
    Ok(())
}

/// A POOL ENTERED OR LEFT IS A LINE of the person's: what went into the
/// pool for the shares, or came out of it for them, of each token. The
/// creation of a market is its pool's first entry. Where an entry
/// converted, the conversion's trade is on the tape as before, by the ONE
/// record the entry hands, and nothing of that trade is in the line.
/// Nobody else has a line of it.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn a_pool_entered_or_left_is_a_line_of_what_was_pooled(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    let d = (b.now() / DAY + 2) * DAY;
    at(&b, d);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    let tokens = (base, quote);
    let lines = |lines: &[&Value]| json!(lines);
    let pair = |v: &Value| (v["base"].as_u64().unwrap(), v["quote"].as_u64().unwrap());
    // The pool's two rows, pot included: what its shares own.
    let rows = |b: &Bench| {
        let p = b.pool(market);
        (p.x + p.fx, p.y + p.fy)
    };
    let tape =
        |b: &Bench| public(b, &format!("trades(market: {market}) {{ seq }}"))["trades"].clone();

    // THE CREATION: the maker's line, what they put in.
    let c0 = pooled(
        "ENTERED",
        0,
        d,
        market,
        tokens,
        (1_000_000_000, 100_000_000_000),
    );
    assert_eq!(
        (history(&b, alice), history(&b, bob)),
        (lines(&[&c0]), json!([]))
    );
    assert_eq!(records(&b, market), (1, 1));

    // An entry in the pool's own proportion converts nothing: no trade, and the line is what was given.
    at(&b, d + 100);
    let e1 = b.enter_pool(bob, market, 1_000_000, 100_000_000, 0);
    assert!(
        e1.ok().events.iter().all(|e| e["name"] != "traded"),
        "{:?}",
        e1.events
    );
    assert_eq!(pair(&e1.result["paidIn"]), (1_000_000, 100_000_000));
    let p1 = pooled(
        "ENTERED",
        0,
        d + 100,
        market,
        tokens,
        (1_000_000, 100_000_000),
    );
    assert_eq!(history(&b, bob), lines(&[&p1]));
    assert_eq!(records(&b, market), (2, 2));
    assert_eq!(tape(&b), json!([]));

    // An entry with base alone: half of it is sold to the pool first. THE TRADE IS ON THE TAPE, by the one
    // record the entry hands; THE LINE is what was then paid in for the shares, of BOTH tokens (the pool's
    // rows grew by the trade and by that, and by nothing else).
    at(&b, d + 200);
    let before = rows(&b);
    let e2 = b.enter_pool(bob, market, 2_000_000, 0, 0);
    let trade = on_the_tape(&e2);
    let (sold, bought, in2) = (
        pair(&e2.result["sold"]),
        pair(&e2.result["bought"]),
        pair(&e2.result["paidIn"]),
    );
    assert!(
        sold.0 > 0 && bought.1 > 0 && in2.0 > 0 && in2.1 > 0 && in2.0 < 2_000_000,
        "the entry is to convert: sold {sold:?}, bought {bought:?}, paid in {in2:?}"
    );
    assert_eq!(
        (trade["base"].as_u64(), trade["quote"].as_u64()),
        (Some(sold.0), Some(bought.1)),
        "the tape has the conversion"
    );
    let after = rows(&b);
    assert_eq!(
        (after.0 - before.0, before.1 + in2.1 - after.1),
        (sold.0 + e2.u64("fee") + in2.0, bought.1),
        "what went into the pool for the shares is not what the answer says"
    );
    let p2 = pooled("ENTERED", 1, d + 200, market, tokens, in2);
    assert_eq!(history(&b, bob), lines(&[&p2, &p1]));
    assert_eq!(
        records(&b, market),
        (3, 3),
        "one record for the trade and the line"
    );
    assert_eq!(tape(&b), json!([{ "seq": trade["seq"] }]));

    // `enterInProportion`: an entry like any other.
    at(&b, d + 300);
    let e3 = b.enter_in_proportion(bob, market, base, 500_000, u64::MAX);
    let in3 = pair(&e3.result["paidIn"]);
    assert!(in3.0 > 0 && in3.1 > 0, "{in3:?}");
    let p3 = pooled("ENTERED", 2, d + 300, market, tokens, in3);
    assert_eq!(history(&b, bob), lines(&[&p3, &p2, &p1]));

    // AN EXIT: what the shares were paid, of each token: what arrived in the leaver's balance.
    let had = (b.spot(bob, base), b.spot(bob, quote));
    at(&b, d + 400);
    b.exit_pool(
        bob,
        market,
        e1.u64("shares"),
        crate::Pair { base: 0, quote: 0 },
    )
    .ok();
    let got = (b.spot(bob, base) - had.0, b.spot(bob, quote) - had.1);
    assert!(got.0 > 0 && got.1 > 0, "{got:?}");
    let p4 = pooled("EXITED", 3, d + 400, market, tokens, got);
    assert_eq!(history(&b, bob), lines(&[&p4, &p3, &p2, &p1]));
    assert_eq!(records(&b, market), (5, 5));

    // Nobody else has a line of any of it.
    assert_eq!(history(&b, alice), lines(&[&c0]));
    // As the rows hold them: the kind, what was pooled, and nothing of the trade.
    let his = held(&b, bob);
    assert_eq!(
        his.lines
            .iter()
            .map(|r| (
                r.line.kind,
                r.line.base,
                r.line.quote,
                r.line.seq,
                r.line.fee,
                r.line.order
            ))
            .collect::<Vec<_>>(),
        vec![
            (crate::index::LINE_ENTERED, 1_000_000, 100_000_000, 0, 0, 0),
            (crate::index::LINE_ENTERED, in2.0, in2.1, 0, 0, 0),
            (crate::index::LINE_ENTERED, in3.0, in3.1, 0, 0, 0),
            (crate::index::LINE_EXITED, got.0, got.1, 0, 0, 0),
        ]
    );
    Ok(())
}

/// WHAT WAS POOLED COMES WITH A POOL LINE AND WITH NO OTHER: the writer
/// takes no record that says otherwise, nor a line it does not know. (The
/// action is pushed here in a transaction, as anybody may: what it then
/// writes are rows of the chain's own database, which no query reads.) And
/// a record that leaves no pool line is the 91 bytes it always was: what
/// was pooled is its last field, and absent (109 bytes with it).
#[psibase::test_case(packages("Tokens", "Ex"))]
fn the_writer_takes_what_was_pooled_with_a_pool_line_and_with_no_other(
    chain: Chain,
) -> Result<(), Error> {
    use crate::index::{
        Pooled, Record, LINE_ENTERED, LINE_EXITED, LINE_NONE, LINE_PAID, LINE_TOOK, POOL,
    };
    let (b, alice, _bob, _base, _quote) = world(chain);
    let record = |line: u8, pooled: Option<Pooled>| Record {
        kind: POOL,
        px: crate::Px { m: 0, x: 0 },
        market: 1,
        side: 0,
        traded_base: 0,
        traded_quote: 0,
        fee: 0,
        seq: 0,
        base: 1,
        quote: 1,
        shares: 1,
        time: b.now(),
        sender: alice,
        line,
        order: 0,
        pooled,
        loan: None,
    };
    let some = Some(Pooled { base: 7, quote: 9 });
    assert_eq!(psio::to_pssz(&record(LINE_TOOK, None)).len(), 91);
    assert_eq!(psio::to_pssz(&record(LINE_EXITED, some)).len(), 109);
    assert_eq!(
        psio::from_pssz::<Record>(&psio::to_pssz(&record(LINE_EXITED, some))).unwrap(),
        record(LINE_EXITED, some)
    );
    let said = |r: Record| -> Option<String> {
        let pushed = ex_pkg::ex_index::Wrapper::push_from(&b.chain, alice).index(
            EX,
            vec![],
            Some(psio::to_pssz(&r)),
            0,
            0,
            0,
            BlockTime::from_ticks(b.now()),
        );
        refusal(&pushed.trace)
    };
    for (line, pooled, taken) in [
        (LINE_NONE, None, true),
        (LINE_TOOK, None, true),
        (LINE_PAID, None, true),
        (LINE_ENTERED, some, true),
        (LINE_EXITED, some, true),
        (LINE_ENTERED, None, false),
        (LINE_EXITED, None, false),
        (LINE_NONE, some, false),
        (LINE_TOOK, some, false),
        (LINE_PAID, some, false),
        (LINE_EXITED + 1, None, false),
        (LINE_EXITED + 1, some, false),
    ] {
        let answer = said(record(line, pooled));
        assert_eq!(
            answer.as_deref().map(|text| text.contains("not a record")),
            if taken { None } else { Some(true) },
            "line {line}, pooled {pooled:?}: {answer:?}"
        );
    }
    Ok(())
}

/// A person's FIRST line adds their head and ONE line row, and each line
/// after it one row more: what a record adds follows use. (The bytes are
/// those of the index thread's database, keys and values.)
#[psibase::test_case(packages("Tokens", "Ex"))]
fn a_persons_first_line_adds_their_head_and_one_row(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    let d = (b.now() / DAY + 2) * DAY;
    at(&b, d);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    let nothing = held(&b, bob);
    assert!(
        nothing.head.is_none() && nothing.lines.is_empty(),
        "rows before the first line"
    );

    at(&b, d + 100);
    let t = b.take(bob, market, 0, 0, 10_000, ratio(900, 8), 0);
    let first = held(&b, bob);
    assert_eq!(
        first.head.as_ref().map(|h| h.1.written),
        Some(1),
        "the record of the first line was lost"
    );
    println!(
        "MEASURE ex+2 person after 1 line: head key {} + value {} bytes, line rows (key, value) {:?}, {} bytes in all",
        first.head.as_ref().unwrap().0,
        first.head_bytes - first.head.as_ref().unwrap().0,
        first.line_bytes,
        first.bytes()
    );
    // ONE line row, in slot 0, the trade's own.
    assert_eq!(
        first.lines.len(),
        1,
        "the first line made {} rows",
        first.lines.len()
    );
    assert_eq!(
        (first.lines[0].slot, json!(first.lines[0].line.seq)),
        (0, on_the_tape(&t)["seq"].clone())
    );
    assert_eq!(
        (first.head_bytes, first.line_bytes.clone()),
        (19 + 17, vec![(21, 66)])
    );

    at(&b, d + 200);
    b.take(bob, market, 0, 1, 10_000, ratio(700, 8), 0).ok();
    let second = held(&b, bob);
    assert_eq!(second.head.as_ref().map(|h| h.1.written), Some(2));
    assert_eq!(
        second.lines.iter().map(|l| l.slot).collect::<Vec<_>>(),
        vec![0, 1]
    );
    // The second line added one row and nothing else.
    assert_eq!(second.bytes(), first.bytes() + 21 + 66);
    Ok(())
}

/// An account holds its newest `LINES` lines and never a row more: line
/// `LINES` takes the place of line 0. `me.history` answers them newest
/// first with their numbers, page after page, across the wrap, and nothing
/// for a page older than the oldest line held.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn a_persons_newest_lines_are_held_and_read_across_the_wrap(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    let d = (b.now() / DAY + 2) * DAY;
    at(&b, d);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    let kept = LINES as u64;
    // The seq of each of bob's trades, oldest first: line `k` is `traded[k]`.
    let mut traded: Vec<u64> = Vec::new();
    for i in 1..=kept + 30 {
        at(&b, d + 100 * i as u32);
        let side = (i % 2) as u8;
        let worst = if side == 0 {
            ratio(900, 8)
        } else {
            ratio(700, 8)
        };
        let t = b.take(bob, market, 0, side, 10_000, worst, 0);
        traded.push(on_the_tape(&t)["seq"].as_u64().unwrap());
        if ![1, 2, kept - 1, kept, kept + 1, kept + 5, kept + 30].contains(&i) {
            continue;
        }
        let has = i.min(kept);
        // The lines `from..to`, newest first, as they are to be answered.
        let lines = |from: u64, to: u64| -> Vec<(u64, u64)> {
            (from..to).rev().map(|n| (n, traded[n as usize])).collect()
        };

        // THE ROWS: the head counts every line; never more than `LINES` line rows.
        let his = held(&b, bob);
        println!(
            "MEASURE ex+2 person after {i} lines: {} line rows, {} bytes in all (head {})",
            his.lines.len(),
            his.bytes(),
            his.head_bytes
        );
        assert_eq!(
            his.head.as_ref().map(|h| h.1.written),
            Some(i),
            "after {i} lines"
        );
        assert_eq!(his.lines.len() as u64, has, "after {i} lines");
        assert_eq!(his.bytes() as u64, 36 + 87 * has, "after {i} lines");

        // THE ANSWER, whole: pages of 100 by the cursor, until an empty one.
        let mut all: Vec<(u64, u64)> = Vec::new();
        let mut page = String::new();
        let mut under: Option<u64> = None;
        loop {
            let rows = numbered(&b, bob, &page);
            assert!(
                rows.len() <= 100 && rows.iter().all(|r| under.is_none_or(|u| r.0 < u)),
                "the page under {under:?}: {rows:?}"
            );
            let Some(last) = rows.last() else { break };
            under = Some(last.0);
            page = format!("(before: {})", last.0);
            all.extend(rows);
        }
        assert_eq!(all, lines(i - has, i), "after {i} lines");

        // A page of 20 from the top, and the page under a cursor in the middle of what is held
        // (after `LINES + 5` lines the first lies across the wrap: slots 4 to 0, then the last 15).
        assert_eq!(
            numbered(&b, bob, "(last: 20)"),
            lines(i.saturating_sub(20).max(i - has), i),
            "after {i} lines"
        );
        let mid = i - has / 2;
        assert_eq!(
            numbered(&b, bob, &format!("(last: 20, before: {mid})")),
            lines(mid.saturating_sub(20).max(i - has), mid),
            "after {i} lines"
        );
        if i >= kept + 4 {
            // Under a cursor, across the wrap: the lines of slots 3 to 0, then of the last 16.
            assert_eq!(
                numbered(&b, bob, &format!("(last: 20, before: {})", kept + 4)),
                lines(kept - 16, kept + 4),
                "after {i} lines"
            );
        }
        // Under the oldest line held there is nothing, and a cursor past the newest is the top.
        assert_eq!(numbered(&b, bob, &format!("(before: {})", i - has)), vec![]);
        assert_eq!(
            numbered(&b, bob, &format!("(last: 3, before: {})", i + 9)),
            lines(i.saturating_sub(3), i)
        );
        assert_eq!(numbered(&b, bob, "(last: 0)"), vec![]);
    }
    assert_eq!(
        records(&b, market),
        (kept + 31, kept + 31),
        "records were lost"
    );
    Ok(())
}

/// `n` payouts of bob's and nothing else of his: each of his asks is
/// bought whole and claimed. The records these hand are for his line alone
/// (nothing the index keeps of the market changes), under their own gas
/// limit (`ex::index::GAS_PAID`): a record over it would be lost, and its
/// line with it.
fn payouts(chain: Chain, n: u64) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    let d = (b.now() / DAY + 2) * DAY;
    at(&b, d);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    let mut proceeds: Vec<u64> = Vec::new();
    for i in 1..=n {
        at(&b, d + 100 * i as u32);
        let order = b.post(bob, market, 1, 300_000, ratio(801, 8)).u64("order");
        b.take(alice, market, 0, 0, 1_000_000, ratio(801, 8), 0)
            .ok();
        let due = b.at(quote, paid_row(EX, market));
        b.claim(bob, order).ok();
        proceeds.push(due);
    }
    assert!(proceeds.iter().all(|p| *p > 0));
    // Every payout was handed as a record of its own and taken: the creation, and a take and a claim each time.
    assert_eq!(
        records(&b, market),
        (1 + 2 * n, 1 + 2 * n),
        "records were lost"
    );
    // Bob's rows hold every payout: read as they are stored.
    let his = held(&b, bob);
    assert_eq!(his.head.as_ref().map(|h| h.1.written), Some(n));
    assert_eq!(his.lines.len() as u64, n.min(LINES as u64));
    for row in &his.lines {
        // The newest payout whose number is in this slot.
        let newest = (0..n)
            .rev()
            .find(|k| k % LINES as u64 == row.slot as u64)
            .unwrap();
        assert_eq!(
            (row.line.kind, row.line.base, row.line.quote),
            (crate::index::LINE_PAID, 0, proceeds[newest as usize]),
            "slot {}",
            row.slot
        );
    }
    Ok(())
}

/// A payout's record that makes the person's head and first line is taken
/// within the payout's own gas (measured with this test: gas2.py).
#[psibase::test_case(packages("Tokens", "Ex"))]
fn a_payout_alone_writes_a_persons_first_line(chain: Chain) -> Result<(), Error> {
    payouts(chain, 1)
}

/// So is every later one: those that find the head, and the one that takes
/// the place of the person's oldest line.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn a_payout_alone_writes_a_line_over_a_persons_oldest(chain: Chain) -> Result<(), Error> {
    payouts(chain, LINES as u64 + 1)
}

// ------------------------------------------------ the page, without a chain

/// The lines a page's runs read, newest first: (slot, number).
fn read(runs: &[Run]) -> Vec<(u16, u64)> {
    runs.iter()
        .flat_map(|r| (r.low..=r.high).rev().map(|s| (s, r.line(s))))
        .collect()
}

/// A page is the lines asked for and no row more, each from the slot of
/// its number: before the wrap, at it, across it and far past it; from the
/// top and under a cursor; one run, and two only where the page lies
/// across the wrap.
#[test]
fn a_page_reads_the_slots_of_its_lines_and_no_other() {
    let kept = LINES as u64;
    for written in [
        0,
        1,
        2,
        kept - 1,
        kept,
        kept + 1,
        kept + 5,
        2 * kept,
        5 * kept + 17,
    ] {
        let oldest = written - written.min(kept);
        let cursors = [
            None,
            Some(0),
            Some(oldest),
            Some(oldest + 1),
            Some(written.saturating_sub(3)),
            Some(written),
            Some(written + 9),
        ];
        for before in cursors {
            for last in [0, 1, 20, 100, LINES, LINES + 1] {
                let end = before.map_or(written, |c| c.min(written));
                let from = oldest.max(end.saturating_sub(last as u64));
                let asked: Vec<(u16, u64)> = (from..end.max(from))
                    .rev()
                    .map(|k| ((k % kept) as u16, k))
                    .collect();
                let runs = person::page(written, before, last);
                let what = format!("{written} written, before {before:?}, last {last}");
                assert_eq!(read(&runs), asked, "{what}");
                assert_eq!(
                    runs.iter().map(Run::rows).sum::<usize>(),
                    asked.len(),
                    "{what}"
                );
                // Two runs only across the wrap: the first down to slot 0, the second from the last slot.
                let across = asked.windows(2).any(|w| w[0].0 < w[1].0);
                assert_eq!(
                    runs.len(),
                    if asked.is_empty() {
                        0
                    } else {
                        1 + across as usize
                    },
                    "{what}"
                );
            }
        }
    }
}

/// THE MARGIN PART OF A LINE IS THAT LINE'S ALONE. It is a row of its own
/// under the line's slot, and a slot is used again every `LINES` lines. A
/// move into the margin account is bob's line 0: MOVED, to MARGIN, mode
/// MARGIN. `LINES` spot takes later his line `LINES` lies in slot 0, and
/// the move's row still lies under that slot (nothing removes it): the
/// take's line says SPOT, no figure and no `to`, because the row carries
/// another line's number.
/// (Planted: the row of a slot is taken for whatever line lies there.)
#[psibase::test_case(packages("Tokens", "Ex"))]
fn a_slot_used_again_does_not_show_the_old_lines_margin_part(chain: Chain) -> Result<(), Error> {
    const PART: &str = "n kind mode borrowed repaid interest loanToken to";
    let (mut b, alice, bob, base, quote) = world(chain);
    let d = (b.now() / DAY + 2) * DAY;
    at(&b, d);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    assert_eq!(b.set_open(EX, 3).refused, None);
    let moved = b.ex(bob).toMargin(market, quote, 1_000_000).trace;
    assert_eq!(moved.error_text(), None);
    assert_eq!(
        history_of(&b, bob, "(last: 1)", PART),
        json!([{ "n": 0, "kind": "MOVED", "mode": "MARGIN", "borrowed": 0, "repaid": 0, "interest": 0, "loanToken": null, "to": "MARGIN" }])
    );
    for i in 1..=LINES as u32 {
        at(&b, d + 100 * i);
        let side = (i % 2) as u8;
        let worst = if side == 0 {
            ratio(900, 8)
        } else {
            ratio(700, 8)
        };
        assert_eq!(b.take(bob, market, 0, side, 10_000, worst, 0).refused, None);
    }
    assert_eq!(person::slot(LINES as u64), person::slot(0));
    assert_eq!(
        history_of(&b, bob, "(last: 1)", PART),
        json!([{ "n": LINES, "kind": "TOOK", "mode": "SPOT", "borrowed": 0, "repaid": 0, "interest": 0, "loanToken": null, "to": null }])
    );
    Ok(())
}
