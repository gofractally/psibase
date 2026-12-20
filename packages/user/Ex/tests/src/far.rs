//! A COVER AND THE BOOK'S LEVELS (`actions-2.md` at K4, the dated line of
//! 19 Dec: "A COVER TAKES A LEVEL ONLY WHEN THE POOL'S LEG HAS REACHED ITS
//! PRICE"; the coordinator's rulings A, B and D). The model's typed tests
//! of the far level (`model/tests/hand2.rs`, the block "THE FAR-LEVEL
//! PLAY"), on a chain:
//!
//! - B: an order of a third party at a price worse than the pool's never
//!   changes a cover step;
//! - A: a level at which a cover can trade nothing is no level, and no
//!   trial reads it as "cannot be covered": NO FALSE EVENT 19;
//! - B's other side: a level the pool's price HAS reached is taken;
//! - D: a level whose figures would not take the fill is no level for a
//!   cover, while a taker's own take there stays `overflow`.
//!
//! 19 Dec 2026, RULING C: THE STATE THESE STAND ON IS NO LONGER REACHED BY
//! ACTIONS, AND IS WRITTEN BY HAND HERE. A cover reaches a level beyond the
//! pool's price only where the pool can sell none of the token, and the
//! one door to that was the pool's FLOOR beside standing debt, which a
//! provider's whole exit reached. Since ruling C a slice is cut where the
//! weakest can still be covered and where what is lent is within the debt
//! limit of the reserve above its floor (`leaving.rs` has those plays, by
//! actions, with the model's answers). The switch these tests ran under
//! until then (`I16Off` in the driver) is gone: it was seen red by its own
//! assertion at the merge of the model's 6a8cdcacec ("THE MODEL'S OWN
//! CHECKED RUN OF THIS PLAY NO LONGER FAILS BY I16 AT STEP 9 (it passes)").
//!
//! The model keeps its far-level tests by planting the rules of before
//! for the one clock step that pays the exit; a service has no such
//! switch. So here the play is made BY ACTIONS up to the provider's exit
//! (the model writes its answers when the test runs and the stage 2
//! driver compares every step), and then THE POOL'S ROW IS WRITTEN BY
//! HAND to the reserves the model's typed test stands on (what the hand
//! takes out of the reserves goes to the fee pots: the rows at the token
//! service are not touched). What follows is sent by hand and asserted as
//! the rulings' own properties and the model's typed figures.
//! NOT COUNTED AS ASSURANCE OF A REACHABLE STATE: no action is known to
//! bring a market there. They hold the rulings' branches of the sale
//! against a change that would break them unseen.
//!
//! ALSO BY HAND, as in the model's test: ruling D's level has its
//! accumulator one under the top of a u128.

use super::bench::*;
use super::driver::{fresh_chain, SHIFT};
use super::driver2::{push, stepped};
use crate::rules::spot;
use crate::tables::{GenRow, GenTable, PoolRow, PoolTable};
use ex_model::vector::write;
use ex_model::Faults;
use psibase::*;
use serde_json::{json, Value};

/// The grid's top, (1023, 54): 1023 * 2^54 quote atoms a base atom.
pub(super) const TOP: &str = "18428729675200069632";
pub(super) const MOST: &str = "18446744073709551615";

pub(super) fn at(time: u32, sender: &str, action: &str, args: Value) -> Value {
    json!({ "time": time, "sender": sender, "action": action, "args": args })
}
pub(super) fn margin(token: u32, amount: u64) -> Value {
    json!({ "market": 1, "token": token, "amount": amount.to_string() })
}
/// A take of `amount` base: `side` 0 buys, 1 sells; `mode` 1 on margin.
pub(super) fn take(mode: u8, side: u8, amount: u64, worst: (&str, &str)) -> Value {
    json!({ "market": 1, "mode": mode, "side": side, "amount": amount.to_string(),
        "worstPrice": { "quote": worst.0, "base": worst.1 }, "atLeast": "0" })
}
pub(super) const ANY_SELL: (&str, &str) = ("1", MOST);
pub(super) const ANY_BUY: (&str, &str) = (MOST, "1");
/// An ask of `amount` base at `quote / base`.
pub(super) fn ask(amount: u64, quote: &str, base: &str) -> Value {
    json!({ "order": { "market": 1, "mode": 0, "side": 1, "amount": amount.to_string(),
        "limit": { "quote": quote, "base": base }, "kind": 0 } })
}

/// THE MODEL'S MARKET (`far::W::new` with the fast queue): base precision 6
/// (the pool's base floor is one whole token, 1,000,000 atoms), quote
/// precision 4; pool 5,000,000 base and 500,000,000 quote, fee 1000; the
/// exit queue of `lend-earn-pool-short` (a whole exit is paid in one clock
/// step; rule 21's tie holds). Ann and tak have margin rows. THE SERVICE'S
/// RULE at K5 and K6 in the model. `steps` after that, in their order.
fn market(steps: Vec<Value>) -> Value {
    market_of(
        5_000_000,
        500_000_000,
        json!({ "exitRatePpm": 1000000, "exitDay": 600 }),
        steps,
    )
}

/// A market of the model's `far::W`: the two tokens of precision 6 and 4,
/// a pool of `base` and `quote` made by lp at 1000 with a fee of 1000,
/// the defaults with `params` over them (set before the market is made),
/// margin rows for ann and tak; everybody holds 2^50 of both tokens.
/// `steps` after that. Without answers: the model writes them.
pub(super) fn market_of(base: u64, quote: u64, params: Value, steps: Vec<Value>) -> Value {
    let people = ["lp", "ann", "mal", "tak"];
    let funds: Vec<Value> = people
        .iter()
        .flat_map(|who| {
            [1, 2].map(
                |token| json!({ "account": who, "token": token, "spot": (1u64 << 50).to_string() }),
            )
        })
        .collect();
    let mut all = vec![at(
        1000,
        "lp",
        "createMarket",
        json!({ "base": 1, "quote": 2, "baseAmount": base.to_string(),
            "quoteAmount": quote.to_string(), "feePpm": 1000 }),
    )];
    for who in ["ann", "tak"] {
        for token in [1, 2] {
            all.push(at(
                1000,
                who,
                "openMargin",
                json!({ "market": 1, "token": token }),
            ));
        }
    }
    all.extend(steps);
    json!({
        "v": 1,
        "name": "far",
        "rules": ["K4"],
        "note": "made by the service's tests; the model writes its answers when the test runs",
        "config": { "max_levels": 32, "open": 63, "noBooking": true, "params": params },
        "tokens": [ { "id": 1, "precision": 6, "listable": true },
            { "id": 2, "precision": 4, "listable": true } ],
        "accounts": people,
        "funds": funds,
        "steps": all,
        "final": { "rows": [], "queries": [] }
    })
}

/// The steps of a market made by [`market_of`] before its own: the market
/// and the four margin rows.
pub(super) const MADE: usize = 5;

/// Ann's short: she brings 3,000,000 quote and sells 100,000 base on
/// margin (the band ends the sale: 63,696 sold, 63,760 borrowed).
pub(super) fn short() -> Vec<Value> {
    vec![
        at(1000, "ann", "toMargin", margin(2, 3_000_000)),
        at(1000, "ann", "take", take(1, 1, 100_000, ANY_SELL)),
    ]
}
/// She takes out all the margin limit allows (one atom more is refused)
/// and holds 6,914,660 quote against the 63,760 base; 600 s later a poke
/// steps the clock, as the clock step that paid the exit did in the play.
fn out_and_wait() -> Vec<Value> {
    vec![
        at(1000, "ann", "toSpot", margin(2, 2_374_818)),
        at(1000, "ann", "toSpot", margin(2, 2_374_817)),
        at(1600, "tak", "poke", json!({ "market": 1 })),
    ]
}

/// Plays a market's steps BY ACTIONS, with the model's CHECKED answers
/// written when the test runs; the chain after its last block.
fn played(steps: Vec<Value>, what: &str) -> (Bench, super::people::People) {
    let play = market(steps);
    let answers = write(&play, Faults::NONE).unwrap_or_else(|t| panic!("{what}: the model: {t}"));
    // The play is the one meant: she is AT the margin limit.
    let refused: Vec<&Value> = answers["steps"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["expect"]["refused"] != Value::Null)
        .collect();
    assert_eq!(refused.len(), 1, "{what}: {refused:?}");
    assert_eq!(refused[0]["expect"]["refused"], "over the margin limit");
    let (vector, people) = super::people::on_chain(&answers).unwrap();
    let (run, _) = stepped(fresh_chain(), &vector)
        .unwrap_or_else(|why| panic!("{what}: {why}\n  ({})", people.legend()));
    (run.b, people)
}

/// Rows written BY HAND between blocks (the play's last block is
/// finished), with the tree's coders, as `measure2` writes the exit
/// queue's rows.
fn by_hand(b: &mut Bench, rows: Vec<(Vec<u8>, Vec<u8>)>) {
    let status: StatusRow = b
        .chain
        .kv_get(StatusRow::DB, &status_key())
        .unwrap()
        .expect("the status row");
    let head = status.head.expect("a head block").blockId;
    let reference = b
        .chain
        .delta_ref(&head)
        .expect("the head's entry names its state delta");
    for (key, row) in rows {
        b.chain.kv_put_bytes(DbId::Service, &key, &row);
    }
    b.chain.commit_state_with_delta(&reference);
}

/// BY HAND: THE POOL AT ITS BASE FLOOR, its reserves `(1,000,000, y)`, as
/// the provider's whole exit left it before ruling C. What the hand takes
/// out of the two reserves is put into the two fee pots, so that the
/// pool's rows at the token service, which are not touched, still add up.
fn pool_at_its_floor(b: &mut Bench, y: u64) {
    let was = b.pool(1);
    let x = crate::math::minx(b.market(1).bp);
    assert_eq!(x, 1_000_000, "the base floor of this market");
    assert!(was.x > x && was.y > y, "the hand only takes out");
    let row = PoolRow {
        x,
        y,
        fx: was.fx + (was.x - x),
        fy: was.fy + (was.y - y),
        ..was
    };
    let mut key = psio::to_key(&(EX, PoolTable::TABLE_INDEX));
    key.extend_from_slice(&psio::to_key(&0u8));
    key.extend_from_slice(&psio::to_key(&row.id));
    by_hand(b, vec![(key, psio::to_pssz(&row))]);
    let is = b.pool(1);
    assert_eq!(
        (is.x, is.y),
        (x, y),
        "the pool set by hand is not what the chain reads"
    );
}

/// What a block of one action says of covers: (event 13 with nothing
/// sold, event 13 with something sold, event 19), and the events 13.
fn said(b: &Bench) -> ((usize, usize, usize), Vec<Value>) {
    b.chain.finish_block();
    let (mut counts, mut legs) = ((0, 0, 0), vec![]);
    for (_, _, e) in super::events::taken2(&b.chain) {
        match e["name"].as_str() {
            Some("covered") => {
                if e["fields"][2] == "0" && e["fields"][3] == "0" {
                    counts.0 += 1;
                } else {
                    counts.1 += 1;
                }
                legs.push(e["fields"].clone());
            }
            Some("coverShort") => counts.2 += 1,
            _ => {}
        }
    }
    (counts, legs)
}

/// THE FLOOR STATE of the model's `far::short_at_the_line(fast)`: ann's
/// short at the margin limit (63,760 base owed against 6,914,660 quote),
/// `resting` on the book since before, and the pool BY HAND at its base
/// floor, x 1,000,000 and y 97,500,028: it sells no base, and she is
/// outside her line.
fn at_the_floor(resting: Option<(u64, &str)>, what: &str) -> (Bench, super::people::People) {
    let mut steps = short();
    if let Some((amount, quote)) = resting {
        steps.push(at(1000, "mal", "placeLimit", ask(amount, quote, "1")));
    }
    steps.extend(out_and_wait());
    let (mut b, people) = played(steps, what);
    pool_at_its_floor(&mut b, 97_500_028);
    let ann = acct(people.name("ann").unwrap());
    let hers = b.position(ann, 1).expect("ann's position");
    assert_eq!(
        (hers.held_base, hers.held_quote, b.debts(1)[0].sd),
        (0, 6_914_660, 63_760),
        "{what}: what she holds and owes"
    );
    super::events::taken2(&b.chain);
    (b, people)
}

const BOOKS: [Option<(u64, &str)>; 5] = [
    None,
    Some((3_000, TOP)),
    Some((3_000, "10000000")),
    Some((3_000, "600000")),
    Some((100_000, "105")),
];

fn book_text(resting: Option<(u64, &str)>) -> String {
    match resting {
        None => "no ask".to_string(),
        Some((amount, quote)) => format!("an ask of {amount} at {quote}"),
    }
}

/// RULINGS A AND B, THE PROPERTY: AN ORDER OF A THIRD PARTY AT A PRICE
/// WORSE THAN THE POOL'S NEVER CHANGES A COVER STEP (the model's
/// `an_order_worse_than_the_pool_never_changes_a_cover`). ON THE FLOOR
/// STATE, WRITTEN BY HAND ([`at_the_floor`]): NOT COUNTED, no action
/// reaches it since ruling C.
///
/// The pool stands at its base floor and sells no base; ann is outside her
/// line. `cover` makes two steps that sell nothing, WHATEVER RESTS ON THE
/// BOOK above the pool's price (97.5): nothing, an ask of 3,000 at the
/// grid's top, at 10,000,000, at 600,000 (eleven atoms of which she could
/// pay), or an honest ask of 100,000 at 105. It answers 2, sends nothing,
/// says no event 19, and leaves the pool and her position as they were:
/// the model's typed answers, the same for every book.
///
/// A service with the reading before 19 Dec answers `nothing to cover` at
/// the first far ask; with the pool's own reach alone taken out it pays
/// 6,600,704 for eleven atoms of the ask at 600,000.
#[test]
fn an_order_worse_than_the_pool_never_changes_a_cover() {
    for resting in BOOKS {
        let what = book_text(resting);
        let (b, people) = at_the_floor(resting, &what);
        let who = |name: &str| acct(people.name(name).unwrap());
        b.chain.start_block_at(BlockTime::from_ticks(SHIFT + 1601));
        let trace = push(&b.chain, crate::Wrapper::pack_from(who("tak")).cover(1, 2));
        assert_eq!(
            (refusal(&trace), super::driver2::returned::<u32>(&trace)),
            (None, Some(2)),
            "{what}: the cover"
        );
        let mut sent = Vec::new();
        collect(&trace.action_traces, &mut sent);
        assert!(sent.is_empty(), "{what}: the cover moved {sent:?}");
        assert_eq!(
            said(&b).0,
            (2, 0, 0),
            "{what}: two steps that sell nothing, no shortfall said"
        );
        let (pool, hers) = (
            b.pool(1),
            b.position(who("ann"), 1).expect("ann's position"),
        );
        assert_eq!((pool.x, pool.y), (1_000_000, 97_500_028), "{what}");
        assert_eq!(
            (hers.held_base, hers.held_quote, b.debts(1)[0].sd),
            (0, 6_914_660, 63_760),
            "{what}: what she holds and owes"
        );
    }
}

/// NO FALSE EVENT 19 (the model's
/// `under_the_service_rule_a_far_ask_says_no_shortfall`): the same state
/// BY HAND (NOT COUNTED), with nothing on the book and with an ask of
/// 3,000 at the grid's top. Tak sells 1,000 base at the spot: its K1 makes
/// two steps that sell nothing and SAYS NO SHORTFALL, then K1a ends the
/// sale before its first leg (`covers` 2, `stopped` 2, nothing moved): the
/// model's typed answer, the same with the ask as without.
///
/// What is asked FIRST is the event: a service with the reading before 19
/// Dec makes no step there and says event 19 with ann's WHOLE debt,
/// 63,760, as the shortfall, for a position worth more than it owes.
#[test]
fn a_far_ask_says_no_shortfall() {
    for resting in [None, Some((3_000, TOP))] {
        let what = book_text(resting);
        let (b, people) = at_the_floor(resting, &what);
        let tak = acct(people.name("tak").unwrap());
        b.chain.start_block_at(BlockTime::from_ticks(SHIFT + 1601));
        let sale = crate::Wrapper::pack_from(tak).take(
            1,
            0,
            1,
            1_000,
            crate::Ratio {
                quote: 1,
                base: u64::MAX,
            },
            0,
        );
        let trace = push(&b.chain, sale);
        b.chain.finish_block();
        let events = super::events::taken2(&b.chain);
        let named = |name: &str| -> Vec<&Value> {
            events
                .iter()
                .map(|(_, _, e)| e)
                .filter(|e| e["name"] == name)
                .collect()
        };
        assert_eq!(
            named("coverShort"),
            Vec::<&Value>::new(),
            "{what}: A FALSE EVENT 19: a shortfall is said of a position worth more than it owes"
        );
        assert_eq!(named("covered").len(), 2, "{what}: K1's two steps");
        assert_eq!(refusal(&trace), None, "{what}");
        let result = super::driver2::returned::<crate::TakeResult>(&trace)
            .map(|t| super::driver2::take_json(&t))
            .expect("the sale's answer");
        assert_eq!(
            (&result["covers"], &result["stopped"], &result["base"]),
            (&json!(2), &json!(2), &json!(0)),
            "{what}: the sale answers {result}"
        );
        let mut sent = Vec::new();
        collect(&trace.action_traces, &mut sent);
        assert!(sent.is_empty(), "{what}: the sale moved {sent:?}");
    }
}

/// The state of ruling B's other side and of ruling D (the model's
/// `a_level_whose_figures_would_not_fit_is_no_level_for_a_cover`): ann's
/// short; mal asks 100,000 base at 99.5; tak buys 60,000 up to that price
/// (the pool's leg ends where one more atom would pass 99.5, then 8,852
/// atoms of the ask); she takes out to the margin limit; and BY HAND the
/// pool at its base floor with its price AT the ask's, x 1,000,000 and y
/// 99,499,896 (NOT COUNTED: no action reaches it since ruling C).
fn reached(what: &str) -> (Bench, super::people::People) {
    let mut steps = short();
    steps.push(at(1000, "mal", "placeLimit", ask(100_000, "199", "2")));
    steps.push(at(1000, "tak", "take", take(0, 0, 60_000, ("199", "2"))));
    steps.extend(out_and_wait());
    let (mut b, people) = played(steps, what);
    pool_at_its_floor(&mut b, 99_499_896);
    super::events::taken2(&b.chain);
    (b, people)
}

/// RULING B's OTHER SIDE: A LEVEL THE POOL'S PRICE HAS REACHED IS TAKEN,
/// also where the pool itself can sell nothing (the state BY HAND: NOT
/// COUNTED). The pool stands at its base floor and its price at the ask's,
/// 99.5. Under ruling C's reading (alpha) no smaller amount than the whole
/// debt brings her inside beside a pool at its floor, so the one step buys
/// all 63,760 atoms of the ask for ceil(63,760 * 99.5) = 6,344,120 (fee
/// 6,345, penalty 6,344): the model's typed figures. She owes nothing.
#[test]
fn a_level_the_pools_price_has_reached_is_taken() {
    let (b, people) = reached("a level the pool's price has reached");
    let who = |name: &str| acct(people.name(name).unwrap());
    b.chain.start_block_at(BlockTime::from_ticks(SHIFT + 1601));
    let trace = push(&b.chain, crate::Wrapper::pack_from(who("tak")).cover(1, 2));
    assert_eq!(
        (refusal(&trace), super::driver2::returned::<u32>(&trace)),
        (None, Some(1)),
        "the cover"
    );
    let (counts, legs) = said(&b);
    assert_eq!(counts, (0, 1, 0), "one step that buys, no shortfall said");
    // Event 13: (market, token, sold, raised, penalty, time).
    assert_eq!(
        legs[0].as_array().unwrap()[2..5],
        [json!("6344120"), json!("63760"), json!("6344")],
        "the cover leg"
    );
    let hers = b.position(who("ann"), 1);
    assert_eq!(
        (hers.map(|p| (p.held_base, p.held_quote)), b.debts(1)[0].sd),
        (Some((0, 6_914_660 - 6_344_120 - 6_345 - 6_344)), 0)
    );
}

/// BY HAND, as the model's test sets it: every level's accumulator one
/// under the top of a u128. The tester writes the rows between blocks,
/// with the tree's coders (as `measure2` writes the exit queue's rows).
fn accumulators_at_the_top(b: &mut Bench) {
    let rows = b.gens();
    assert!(!rows.is_empty(), "a level rests on the book");
    let written = rows
        .into_iter()
        .map(|row| {
            let row = GenRow {
                acc: u128::MAX - 1,
                ..row
            };
            let mut key = psio::to_key(&(EX, GenTable::TABLE_INDEX));
            key.extend_from_slice(&psio::to_key(&0u8));
            key.extend_from_slice(&psio::to_key(&(row.market, row.side, row.rank, row.g)));
            (key, psio::to_pssz(&row))
        })
        .collect();
    by_hand(b, written);
    assert!(
        b.gens().iter().all(|g| g.acc == u128::MAX - 1),
        "the accumulators set by hand are not what the chain reads"
    );
}

/// RULING D: A LEVEL WHOSE FIGURES WOULD NOT TAKE THE FILL IS NO LEVEL FOR
/// A COVER (under C4c: never a refusal inside the clock step or K1). The
/// state of [`a_level_the_pools_price_has_reached_is_taken`] before its
/// cover (BY HAND: NOT COUNTED), with ONE MORE THING SET BY HAND: the
/// level's accumulator one under the top of a u128 (no play is known to
/// bring one there). A fill there would not fit, so the level is no
/// level: `cover` makes two steps that sell nothing, her position stands,
/// and THE MARKET GOES ON: three hourly pokes (the third has interest due
/// and its K1 makes the two empty steps again) and a bystander's deposit.
/// The answers are those of the model's typed test.
///
/// A service that makes the fill unasked answers `overflow` to the cover,
/// and to every action of the market from the first clock step whose
/// interest is due.
#[test]
fn a_level_whose_figures_would_not_fit_is_no_level_for_a_cover() {
    let (mut b, people) = reached("the state before the cover");
    let who = |name: &str| acct(people.name(name).unwrap());
    let (ann, tak) = (who("ann"), who("tak"));
    accumulators_at_the_top(&mut b);

    let ex = |sender: AccountNumber| crate::Wrapper::pack_from(sender);
    let stands = |b: &Bench, what: &str| {
        let hers = b.position(ann, 1).expect("ann's position");
        assert_eq!(
            (hers.held_base, hers.held_quote, b.debts(1)[0].sd > 0),
            (0, 6_914_660, true),
            "{what}: what she holds, and that she owes"
        );
    };
    super::events::taken2(&b.chain);
    let mut now = SHIFT + 1601;
    b.chain.start_block_at(BlockTime::from_ticks(now));
    let trace = push(&b.chain, ex(tak).cover(1, 2));
    assert_eq!(
        (refusal(&trace), super::driver2::returned::<u32>(&trace)),
        (None, Some(2)),
        "the cover beside a level whose accumulator stands at its top"
    );
    assert_eq!(b.debts(1)[0].sd, 63_760);
    stands(&b, "after the cover");
    assert_eq!(
        said(&b).0,
        (2, 0, 0),
        "two steps that sell nothing, no shortfall said"
    );
    // THE MARKET GOES ON.
    for hour in 1..=3 {
        now += 3_600;
        b.chain.start_block_at(BlockTime::from_ticks(now));
        let trace = push(&b.chain, ex(tak).poke(1));
        assert_eq!(refusal(&trace), None, "the poke of hour {hour}");
        stands(&b, "after a poke");
        let covers = said(&b).0;
        assert_eq!((covers.1, covers.2), (0, 0), "hour {hour}: {covers:?}");
        if hour == 3 {
            assert_eq!(
                covers.0, 2,
                "the clock step whose interest is due makes K1's two empty steps"
            );
        }
    }
    now += 1;
    b.chain.start_block_at(BlockTime::from_ticks(now));
    let quote = b.market(1).quote;
    let trace = push(&b.chain, ex(tak).toMargin(1, quote, 1_000));
    assert_eq!(refusal(&trace), None, "a bystander's deposit");
    // (No audit of the rows at the end: they were set by hand.)
}

/// RULING D's OTHER HALF: A TAKER'S OWN TAKE AT SUCH A LEVEL STAYS
/// `overflow` (the sender's own action; nobody else is stopped by it). A
/// market with nothing owed: mal asks 100,000 base at 101, the level's
/// accumulator is set BY HAND one under the top of a u128, and tak buys
/// 60,000 up to 101: the pool's leg, then a fill of that level, which does
/// not fit. Refused whole.
#[test]
fn a_takers_own_take_at_a_level_that_would_not_fit_is_overflow() {
    let play = market(vec![at(
        1000,
        "mal",
        "placeLimit",
        ask(100_000, "101", "1"),
    )]);
    let answers = write(&play, Faults::NONE).unwrap_or_else(|t| panic!("the model: {t}"));
    let (vector, people) = super::people::on_chain(&answers).unwrap();
    let (run, _) = stepped(fresh_chain(), &vector)
        .unwrap_or_else(|why| panic!("the market and the ask: {why}"));
    let mut b = run.b;
    accumulators_at_the_top(&mut b);
    let tak = acct(people.name("tak").unwrap());
    b.chain.start_block_at(BlockTime::from_ticks(SHIFT + 1001));
    let (base, quote) = (b.market(1).base, b.market(1).quote);
    let before = (b.at(base, spot(EX, tak)), b.at(quote, spot(EX, tak)));
    let buy = crate::Wrapper::pack_from(tak).take(
        1,
        0,
        0,
        60_000,
        crate::Ratio {
            quote: 101,
            base: 1,
        },
        0,
    );
    assert_eq!(refusal(&push(&b.chain, buy)).as_deref(), Some("overflow"));
    assert_eq!(
        (b.at(base, spot(EX, tak)), b.at(quote, spot(EX, tak))),
        before,
        "a refused take moves nothing"
    );
}
