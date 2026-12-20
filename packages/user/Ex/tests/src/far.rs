//! A COVER AND THE BOOK'S LEVELS (`actions-2.md` at K4, the dated line of
//! 19 Dec: "A COVER TAKES A LEVEL ONLY WHEN THE POOL'S LEG HAS REACHED ITS
//! PRICE"; the coordinator's rulings A, B and D). The model's typed plays
//! of the far level (`model/tests/hand2.rs`, the block "THE FAR-LEVEL
//! PLAY"), on a chain, WITH THE MODEL'S ANSWERS:
//!
//! - B: an order of a third party at a price worse than the pool's never
//!   changes a cover step;
//! - A: a level at which a cover can trade nothing is no level, and no
//!   trial reads it as "cannot be covered": NO FALSE EVENT 19;
//! - B's other side: a level the pool's price HAS reached is taken;
//! - D: a level whose figures would not take the fill is no level for a
//!   cover, while a taker's own take there stays `overflow`.
//!
//! WHERE THE ANSWERS COME FROM. Each play is written here as a vector
//! without answers; THE MODEL OF THIS TREE WRITES THE ANSWERS WHEN THE
//! TEST RUNS (`ex_model::vector::write_unchecked`), and the stage 2
//! driver plays the result: every step's refusal, answer, transfers and
//! events compared, every audit made. Nothing of it is pinned to a file.
//! The model runs THE SERVICE'S RULE at K5 and K6 (`config.noBooking`).
//!
//! 19 Dec 2026: THESE PLAYS STAND ON A STATE THE MODEL'S OWN CHECKER
//! FAILS TODAY, and are tested anyway. A cover reaches a level beyond the
//! pool's price only where the pool can sell none of the token, and the
//! one door to that is the pool's FLOOR, which a provider's whole exit
//! beside standing debt still reaches: I16 does not hold from the clock
//! step that pays that exit, and the cover that is due there sells
//! nothing (the model's step check names it: the alarm). The exit slice's
//! rule (the coordinator's ruling C) is to make the state unreachable and
//! is not built. Until then the rulings about levels can be seen NOWHERE
//! ELSE, and a service without them says a false event 19 there. So each
//! play asserts that the model's own CHECKED run fails by I16 at exactly
//! the step of that clock step ([`modelled`]), and only then is the
//! driver's I16 audit switched off from that step on, by name
//! ([`I16Off`]). The day ruling C is in the model that assertion is red:
//! the switch goes and these plays are turned as the model's are.
//!
//! ONE THING IS SET BY HAND, as in the model's test: ruling D's level has
//! its accumulator one under the top of a u128 (no play is known to bring
//! one there). The tester writes the row between blocks.

use super::bench::*;
use super::driver::{fresh_chain, SHIFT};
use super::driver2::{push, stepped, stepped_i16_off, I16Off};
use crate::rules::spot;
use crate::tables::{GenRow, GenTable};
use ex_model::vector::{write, write_unchecked, Trouble};
use ex_model::Faults;
use psibase::*;
use serde_json::{json, Value};

/// The grid's top, (1023, 54): 1023 * 2^54 quote atoms a base atom.
const TOP: &str = "18428729675200069632";
const MOST: &str = "18446744073709551615";

fn at(time: u32, sender: &str, action: &str, args: Value) -> Value {
    json!({ "time": time, "sender": sender, "action": action, "args": args })
}
fn margin(token: u32, amount: u64) -> Value {
    json!({ "market": 1, "token": token, "amount": amount.to_string() })
}
/// A take of `amount` base: `side` 0 buys, 1 sells; `mode` 1 on margin.
fn take(mode: u8, side: u8, amount: u64, worst: (&str, &str)) -> Value {
    json!({ "market": 1, "mode": mode, "side": side, "amount": amount.to_string(),
        "worstPrice": { "quote": worst.0, "base": worst.1 }, "atLeast": "0" })
}
const ANY_SELL: (&str, &str) = ("1", MOST);
/// An ask of `amount` base at `quote / base`.
fn ask(amount: u64, quote: &str, base: &str) -> Value {
    json!({ "order": { "market": 1, "mode": 0, "side": 1, "amount": amount.to_string(),
        "limit": { "quote": quote, "base": base }, "kind": 0 } })
}
fn cover() -> Value {
    json!({ "market": 1, "max": 2 })
}

/// THE MODEL'S MARKET (`far::W::new` with the fast queue): base precision 6
/// (the pool's base floor is one whole token, 1,000,000 atoms), quote
/// precision 4; pool 5,000,000 base and 500,000,000 quote, fee 1000; the
/// exit queue of `lend-earn-pool-short` (a whole exit is paid in one clock
/// step; rule 21's tie holds). Ann and tak have margin rows. THE SERVICE'S
/// RULE at K5 and K6 in the model. `steps` after that, in their order.
fn market(steps: Vec<Value>) -> Value {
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
        json!({ "base": 1, "quote": 2, "baseAmount": "5000000", "quoteAmount": "500000000", "feePpm": 1000 }),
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
        "note": "made by tests/src/far.rs; the model writes its answers when the test runs",
        "config": { "max_levels": 32, "open": 63, "noBooking": true,
            "params": { "exitRatePpm": 1000000, "exitDay": 600 } },
        "tokens": [ { "id": 1, "precision": 6, "listable": true },
            { "id": 2, "precision": 4, "listable": true } ],
        "accounts": people,
        "funds": funds,
        "steps": all,
        "final": { "rows": [], "queries": [] }
    })
}

/// Ann's short: she brings 3,000,000 quote and sells 100,000 base on
/// margin (the band ends the sale: 63,696 sold, 63,760 borrowed).
fn short() -> Vec<Value> {
    vec![
        at(1000, "ann", "toMargin", margin(2, 3_000_000)),
        at(1000, "ann", "take", take(1, 1, 100_000, ANY_SELL)),
    ]
}
/// She takes out all the margin limit allows; the provider leaves with all
/// 5,000,000 shares; ONE CLOCK STEP 600 s later pays the whole exit and
/// leaves the pool at its base floor: the last of these three steps.
fn out_and_exit() -> Vec<Value> {
    vec![
        at(1000, "ann", "toSpot", margin(2, 2_374_817)),
        at(
            1000,
            "lp",
            "exitPool",
            json!({ "market": 1, "shares": "5000000", "atLeast": { "base": "0", "quote": "0" } }),
        ),
        at(1600, "tak", "poke", json!({ "market": 1 })),
    ]
}

/// THE MODEL'S ANSWERS TO A PLAY, AND THE SWITCH THAT PLAY NEEDS.
/// First: the model's own CHECKED run of it must fail by I16 at exactly
/// the step `exit_paid`, the clock step that pays the provider's exit.
/// THE DAY IT DOES NOT, THIS IS RED: ruling C is in the model, the state
/// is no longer reached, `I16Off` goes and the play is turned.
fn modelled(play: &Value, exit_paid: usize) -> (Value, I16Off) {
    let checked = match write(play, Faults::NONE) {
        Ok(_) => "it passes".to_string(),
        Err(Trouble::Invariant(step, why))
            if step == exit_paid && why.starts_with("I16, no default") =>
        {
            String::new()
        }
        Err(other) => format!("{other}"),
    };
    assert!(
        checked.is_empty(),
        "THE MODEL'S OWN CHECKED RUN OF THIS PLAY NO LONGER FAILS BY I16 AT STEP {exit_paid} ({checked}): \
         take `I16Off` out of the driver and turn this play as the model's is turned"
    );
    let answers =
        write_unchecked(play, Faults::NONE).unwrap_or_else(|t| panic!("the model, unchecked: {t}"));
    (answers, I16Off { from: exit_paid })
}

/// The step of a vector whose action is `action`, the last such.
fn step_of<'v>(vector: &'v Value, action: &str) -> &'v Value {
    vector["steps"]
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .find(|s| s["action"] == action)
        .unwrap_or_else(|| panic!("no step {action}"))
}
/// How many events of a name a step's answer has.
fn events_named(expect: &Value, name: &str) -> usize {
    expect["events"]
        .as_array()
        .map_or(0, |e| e.iter().filter(|e| e["name"] == name).count())
}

/// Plays a vector the model answered, under the switch; the chain after.
fn played(answers: &Value, off: I16Off, what: &str) -> (Bench, super::people::People) {
    let (vector, people) = super::people::on_chain(answers).unwrap();
    let (run, _) = stepped_i16_off(fresh_chain(), &vector, off)
        .unwrap_or_else(|why| panic!("{what}: {why}\n  ({})", people.legend()));
    (run.b, people)
}

/// RULINGS A AND B, THE PROPERTY: AN ORDER OF A THIRD PARTY AT A PRICE
/// WORSE THAN THE POOL'S NEVER CHANGES A COVER STEP; and under the
/// service's rule it says NO SHORTFALL (the model's
/// `an_order_worse_than_the_pool_never_changes_a_cover` and
/// `under_the_service_rule_a_far_ask_says_no_shortfall`).
///
/// One clock step leaves the pool at its base floor (x 1,000,000, y
/// 97,500,028: it sells no base); ann owes 63,760 base against 6,914,660
/// quote and is outside her line. `cover` makes two steps that sell
/// nothing and a spot sale's K1 the same two, then K1a ends the sale
/// before its first leg, WHATEVER RESTS ON THE BOOK above the pool's price
/// (97.5): nothing, an ask of 3,000 at the grid's top, at 10,000,000, at
/// 600,000 (eleven atoms of which she could pay), or an honest ask of
/// 100,000 at 105. No event 19 in any of them.
///
/// A service with the reading before 19 Dec answers `nothing to cover` and
/// says event 19 with her WHOLE debt as the shortfall at the first far ask
/// (a position worth more than it owes); with the pool's own reach alone
/// taken out it pays 6,600,704 for eleven atoms of the ask at 600,000.
#[test]
fn an_order_worse_than_the_pool_never_changes_a_cover() {
    let asks: [Option<(u64, &str)>; 5] = [
        None,
        Some((3_000, TOP)),
        Some((3_000, "10000000")),
        Some((3_000, "600000")),
        Some((100_000, "105")),
    ];
    let mut without: Option<(Value, Value)> = None;
    for resting in asks {
        let what = match resting {
            None => "no ask".to_string(),
            Some((amount, quote)) => format!("an ask of {amount} at {quote}"),
        };
        let mut steps = short();
        // (One atom more is over the margin limit: she is at it.)
        steps.push(at(1000, "ann", "toSpot", margin(2, 2_374_818)));
        let exit_paid = 5 + steps.len() + 2;
        steps.extend(out_and_exit());
        if let Some((amount, quote)) = resting {
            steps.push(at(1600, "mal", "placeLimit", ask(amount, quote, "1")));
        }
        steps.push(at(1601, "tak", "cover", cover()));
        steps.push(at(1601, "tak", "take", take(0, 1, 1_000, ANY_SELL)));
        let play = market(steps);
        assert_eq!(play["steps"][exit_paid]["action"], "poke");
        let (answers, off) = modelled(&play, exit_paid);

        // THE PLAY IS THE ONE MEANT, by the model's own answers: she is at the margin limit; the cover
        // makes two steps that sell nothing; the sale's K1 makes the same two and K1a ends it; and
        // nothing says a shortfall.
        assert_eq!(
            answers["steps"][7]["expect"]["refused"], "over the margin limit",
            "{what}"
        );
        let (covered, sold) = (
            &step_of(&answers, "cover")["expect"],
            &step_of(&answers, "take")["expect"],
        );
        assert_eq!(
            (
                &covered["refused"],
                &covered["result"],
                covered["transfers"].as_array().map(|t| t.len()),
                events_named(covered, "covered"),
                events_named(covered, "coverShort"),
            ),
            (&Value::Null, &json!(2), Some(0), 2, 0),
            "{what}: the model's cover: {covered}"
        );
        assert_eq!(
            (
                &sold["refused"],
                &sold["result"]["covers"],
                &sold["result"]["stopped"],
                sold["transfers"].as_array().map(|t| t.len()),
                events_named(sold, "coverShort"),
            ),
            (&Value::Null, &json!(2), &json!(2), Some(0), 0),
            "{what}: the model's sale: {sold}"
        );
        // THE PROPERTY, in the model: the same answers, transfers and events with the ask as without.
        match &without {
            None => without = Some((covered.clone(), sold.clone())),
            Some((c, s)) => assert_eq!((c, s), (covered, sold), "{what} changes the model's cover"),
        }

        // THE SERVICE ANSWERS EVERY STEP AS THE MODEL DOES.
        let (b, people) = played(&answers, off, &what);
        let ann = acct(people.name("ann").unwrap());
        let (pool, hers) = (b.pool(1), b.position(ann, 1).expect("ann's position"));
        assert_eq!((pool.x, pool.y), (1_000_000, 97_500_028), "{what}");
        assert_eq!(
            (hers.held_base, hers.held_quote, b.debts(1)[0].sd),
            (0, 6_914_660, 63_760),
            "{what}: what she holds and owes"
        );
    }
}

/// NO FALSE EVENT 19 (the model's
/// `under_the_service_rule_a_far_ask_says_no_shortfall`, the sale alone):
/// the same state, with nothing on the book and with an ask of 3,000 at
/// the grid's top. Tak sells 1,000 base at the spot: its K1 makes two
/// steps that sell nothing and SAYS NO SHORTFALL, then K1a ends the sale
/// before its first leg (`covers` 2, `stopped` 2, nothing moved); the
/// model's answer is the same with the ask as without.
///
/// THE SALE IS SENT BY HAND (the driver plays the state before it), so
/// that what is asked FIRST is the event: a service with the reading
/// before 19 Dec makes no step there and says event 19 with ann's WHOLE
/// debt, 63,760, as the shortfall, for a position worth more than it owes.
#[test]
fn a_far_ask_says_no_shortfall() {
    let mut without: Option<Value> = None;
    for far_ask in [false, true] {
        let what = if far_ask {
            "an ask at the grid's top"
        } else {
            "no ask"
        };
        let mut steps = short();
        let exit_paid = 5 + steps.len() + 2;
        steps.extend(out_and_exit());
        if far_ask {
            steps.push(at(1600, "mal", "placeLimit", ask(3_000, TOP, "1")));
        }
        steps.push(at(1601, "tak", "take", take(0, 1, 1_000, ANY_SELL)));
        let play = market(steps);
        let (mut answers, off) = modelled(&play, exit_paid);
        // The model's sale: two empty steps, no shortfall, nothing sold; the same with the ask.
        let mut last = answers["steps"]
            .as_array_mut()
            .unwrap()
            .pop()
            .expect("the sale");
        let sold = last["expect"].take();
        assert_eq!(
            (
                &sold["refused"],
                &sold["result"]["covers"],
                &sold["result"]["stopped"],
                sold["transfers"].as_array().map(|t| t.len()),
                events_named(&sold, "covered"),
                events_named(&sold, "coverShort"),
            ),
            (&Value::Null, &json!(2), &json!(2), Some(0), 2, 0),
            "{what}: the model's sale: {sold}"
        );
        match &without {
            None => without = Some(sold["result"].clone()),
            Some(result) => assert_eq!(result, &sold["result"], "{what} changes the model's sale"),
        }
        // The state, by the driver; then the sale.
        let (b, people) = played(&answers, off, what);
        let tak = acct(people.name("tak").unwrap());
        super::events::taken2(&b.chain);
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
        let said = super::events::taken2(&b.chain);
        let named = |name: &str| -> Vec<&Value> {
            said.iter()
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
        assert!(
            super::driver::same(&sold["result"], &result),
            "{what}: the sale answers {result}, the model {}",
            sold["result"]
        );
        let mut sent = Vec::new();
        collect(&trace.action_traces, &mut sent);
        assert!(sent.is_empty(), "{what}: the sale moved {sent:?}");
    }
}

/// The play of ruling B's other side and of ruling D (the model's
/// `a_level_whose_figures_would_not_fit_is_no_level_for_a_cover`): ann's
/// short; mal asks 100,000 base at 99.5; tak buys 60,000 up to that price
/// (the pool's leg ends where one more atom would pass 99.5, then 8,852
/// atoms of the ask); she takes out to the margin limit; the provider
/// leaves, and one clock step leaves the pool at its base floor with its
/// price AT the ask's (x 1,000,000, y 99,499,896). `then`: what follows.
fn reached(then: Vec<Value>) -> (Value, usize) {
    let mut steps = short();
    steps.push(at(1000, "mal", "placeLimit", ask(100_000, "199", "2")));
    steps.push(at(1000, "tak", "take", take(0, 0, 60_000, ("199", "2"))));
    let exit_paid = 5 + steps.len() + 2;
    steps.extend(out_and_exit());
    steps.extend(then);
    let play = market(steps);
    assert_eq!(play["steps"][exit_paid]["action"], "poke");
    (play, exit_paid)
}

/// RULING B's OTHER SIDE: A LEVEL THE POOL'S PRICE HAS REACHED IS TAKEN,
/// also where the pool itself can sell nothing. The pool stands at its
/// base floor and its price at the ask's, 99.5: `cover` buys 24,919 atoms
/// of the ask for ceil(24,919 * 99.5) = 2,479,441 (fee 2,480, penalty
/// 2,479); she owes 38,841 against 4,430,260 and is inside her line.
#[test]
fn a_level_the_pools_price_has_reached_is_taken() {
    let (play, exit_paid) = reached(vec![at(1601, "tak", "cover", cover())]);
    let (answers, off) = modelled(&play, exit_paid);
    let covered = &step_of(&answers, "cover")["expect"];
    let leg: Vec<&Value> = covered["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["name"] == "covered")
        .collect();
    assert_eq!(
        (&covered["refused"], &covered["result"], leg.len()),
        (&Value::Null, &json!(1), 1),
        "the model's cover: {covered}"
    );
    // Event 13: (market, token, sold, raised, penalty, time).
    assert_eq!(
        leg[0]["fields"].as_array().unwrap()[2..5],
        [json!("2479441"), json!("24919"), json!("2479")],
        "the model's cover leg"
    );
    let (b, people) = played(&answers, off, "a level the pool's price has reached");
    let ann = acct(people.name("ann").unwrap());
    let hers = b.position(ann, 1).expect("ann's position");
    assert_eq!(
        (hers.held_base, hers.held_quote, b.debts(1)[0].sd),
        (0, 4_430_260, 38_841)
    );
}

/// BY HAND, as the model's test sets it: every level's accumulator one
/// under the top of a u128. The tester writes the rows between blocks,
/// with the tree's coders (as `measure2` writes the exit queue's rows).
fn accumulators_at_the_top(b: &mut Bench) {
    // (Between blocks: the play's last block is finished.)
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
    let rows = b.gens();
    assert!(!rows.is_empty(), "a level rests on the book");
    for row in rows {
        let row = GenRow {
            acc: u128::MAX - 1,
            ..row
        };
        let mut key = psio::to_key(&(EX, GenTable::TABLE_INDEX));
        key.extend_from_slice(&psio::to_key(&0u8));
        key.extend_from_slice(&psio::to_key(&(row.market, row.side, row.rank, row.g)));
        b.chain
            .kv_put_bytes(DbId::Service, &key, &psio::to_pssz(&row));
    }
    b.chain.commit_state_with_delta(&reference);
    assert!(
        b.gens().iter().all(|g| g.acc == u128::MAX - 1),
        "the accumulators set by hand are not what the chain reads"
    );
}

/// RULING D: A LEVEL WHOSE FIGURES WOULD NOT TAKE THE FILL IS NO LEVEL FOR
/// A COVER (under C4c: never a refusal inside the clock step or K1). The
/// state of [`a_level_the_pools_price_has_reached_is_taken`] before its
/// cover, with ONE THING SET BY HAND: the level's accumulator one under
/// the top of a u128 (no play is known to bring one there: this state is
/// not reached by actions). A fill there would not fit, so the level is no
/// level: `cover` makes two steps that sell nothing, her position stands,
/// and THE MARKET GOES ON: three hourly pokes (the third charges interest
/// and its K1 makes the two empty steps again) and a bystander's deposit.
/// The answers are those of the model's typed test.
///
/// A service that makes the fill unasked answers `overflow` to the cover,
/// and to every action of the market from the first clock step that
/// charges interest.
#[test]
fn a_level_whose_figures_would_not_fit_is_no_level_for_a_cover() {
    let (play, exit_paid) = reached(vec![]);
    let (answers, off) = modelled(&play, exit_paid);
    let (mut b, people) = played(&answers, off, "the state before the cover");
    let who = |name: &str| acct(people.name(name).unwrap());
    let (ann, tak) = (who("ann"), who("tak"));
    let pool = b.pool(1);
    assert_eq!((pool.x, pool.y), (1_000_000, 99_499_896));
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
    // What a block of one action says of covers: (event 13 with nothing sold, with something sold, event 19).
    let said = |b: &Bench| {
        b.chain.finish_block();
        let mut counts = (0, 0, 0);
        for (_, _, e) in super::events::taken2(&b.chain) {
            match e["name"].as_str() {
                Some("covered") if e["fields"][2] == "0" && e["fields"][3] == "0" => counts.0 += 1,
                Some("covered") => counts.1 += 1,
                Some("coverShort") => counts.2 += 1,
                _ => {}
            }
        }
        counts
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
        said(&b),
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
        let covers = said(&b);
        assert_eq!((covers.1, covers.2), (0, 0), "hour {hour}: {covers:?}");
        if hour == 3 {
            assert_eq!(
                covers.0, 2,
                "the clock step that charges makes K1's two empty steps"
            );
        }
    }
    now += 1;
    b.chain.start_block_at(BlockTime::from_ticks(now));
    let quote = b.market(1).quote;
    let trace = push(&b.chain, ex(tak).toMargin(1, quote, 1_000));
    assert_eq!(refusal(&trace), None, "a bystander's deposit");
    // (No audit of the rows at the end: a level's accumulator was set by hand.)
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
