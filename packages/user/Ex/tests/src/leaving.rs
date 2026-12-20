//! A PROVIDER LEAVES BESIDE STANDING DEBT (`actions-2.md`, the dated lines
//! of 19 Dec at C5, C3, C4b, K1c, M3, I8 and 9b: the coordinator's ruling C
//! and the ruling "a trade leaves the pool able to sell what is lent",
//! shape (a); the model's notes, items 26 and 27 of its builders' list).
//!
//! WHAT THE SERVICE FOLLOWS, and the play that holds each:
//! - C5, THE SLICE'S CUT: a slice is cut to the largest after which the
//!   weakest position of each token can still be covered in full, at the
//!   average and at the pool as it stands
//!   ([`an_exit_slice_stops_where_the_weakest_can_still_be_covered`],
//!   [`a_whole_exit_beside_a_short_whatever_rests_far_from_the_pool`]);
//! - K1c (b): K1 follows a clock step whose slice PAID, not only one that
//!   charged interest (the same two);
//! - ONE READING OF THE DEBT LIMIT, of the reserve above its floor: at the
//!   slice and at C3's "at its limit" (the second and the third; the
//!   borrow's is the vector `creation-debt-limit-floor`);
//! - SHAPE (a): a take's pool leg ends where `R[t] - floor[t] = SD[t]`
//!   ([`a_trade_leaves_the_pool_able_to_sell_what_is_lent`]; a `payBack`'s
//!   sale in the vector `hold-cannot-cover`);
//! - C4b ALSO ASKS THE TOKENS AT THE POOL AS IT STANDS (the same play);
//! - M3 AND I16 ASK `z >= floor[t]` (the same play's last step, and no
//!   more than that: the coordinator has ruled the floor OUT of the
//!   average's reading again, with the model's next tip).
//!
//! EVERY PLAY IS BY ACTIONS ONLY, and THE MODEL OF THIS TREE WRITES ITS
//! ANSWERS WHEN THE TEST RUNS, CHECKED (`ex_model::vector::write`: the
//! model's invariants after every step, I16 and "the pool can sell what is
//! lent" among them); the stage 2 driver then plays it: every step's
//! refusal, answer, transfers and events compared, every audit made, and
//! the final rows. Nothing is pinned to a file.
//!
//! A PLAY SAYS WHAT IT HOLDS: beside the answers each test asks the model
//! itself, with the rule planted off (the model's own fault of that name),
//! to answer the same play, and asserts that it answers DIFFERENTLY. The
//! day a change of the model takes a play's subject away, that is red.

use super::driver::fresh_chain;
use super::far::{ask, at, margin, market_of, short, take, ANY_BUY, ANY_SELL, MADE, TOP};
use ex_model::vector::{write, write_unchecked};
use ex_model::{Fault, Faults};
use serde_json::{json, Value};

/// The queue that pays a whole exit in one clock step (the model's
/// `fast_queue`; rule 21's tie holds).
fn fast() -> Value {
    json!({ "exitRatePpm": 1000000, "exitDay": 600 })
}
fn poke(time: u32) -> Value {
    at(time, "tak", "poke", json!({ "market": 1 }))
}
fn exit(shares: u64) -> Value {
    at(
        1000,
        "lp",
        "exitPool",
        json!({ "market": 1, "shares": shares.to_string(), "atLeast": { "base": "0", "quote": "0" } }),
    )
}

/// THE MODEL'S CHECKED ANSWERS to a play.
fn modelled(play: &Value, what: &str) -> Value {
    write(play, Faults::NONE).unwrap_or_else(|t| panic!("{what}: the model's checked run: {t}"))
}

/// The first step at which the model WITH A RULE PLANTED OFF answers a
/// play otherwise than the model as it stands. None: the play does not
/// hold that rule. (Unchecked: a planted model may break an invariant;
/// what is asked is only whether its answers move.)
fn moved_by(play: &Value, answers: &Value, fault: Fault) -> Option<usize> {
    let planted = match write_unchecked(play, Faults::one(fault)) {
        Ok(planted) => planted,
        // (It could not even answer the play: that is another answer.)
        Err(_) => return Some(0),
    };
    let (is, was) = (
        planted["steps"].as_array().unwrap(),
        answers["steps"].as_array().unwrap(),
    );
    (0..was.len()).find(|i| is[*i]["expect"] != was[*i]["expect"])
}

/// The service plays what the model answered: every step, and the end.
fn on_the_chain(answers: &Value, what: &str) {
    if let Err(why) = super::driver2::run(fresh_chain(), answers) {
        panic!("{what}: {why}");
    }
}

/// The fields of the events of a name in a step's answer.
fn events<'v>(answers: &'v Value, step: usize, name: &str) -> Vec<&'v Value> {
    answers["steps"][step]["expect"]["events"]
        .as_array()
        .map_or(vec![], |e| {
            e.iter()
                .filter(|e| e["name"] == name)
                .map(|e| &e["fields"])
                .collect()
        })
}
/// Event 13's (sold, raised, penalty) of every cover step of a step.
fn covers(answers: &Value, step: usize) -> Vec<(String, String, String)> {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    events(answers, step, "covered")
        .iter()
        .map(|f| (text(&f[2]), text(&f[3]), text(&f[4])))
        .collect()
}
/// What a step's event 7 says is lent of the token `token` (1 base, 2
/// quote) and its rate; None: the step said none.
fn lent(answers: &Value, step: usize, token: u32) -> Option<(u64, u64)> {
    events(answers, step, "debtChanged")
        .iter()
        .find(|f| f[1] == token)
        .map(|f| {
            (
                f[2].as_str().unwrap().parse().unwrap(),
                f[4].as_u64().unwrap(),
            )
        })
}
/// The pool's reserves (base, quote) after a step that moved them.
fn pool(answers: &Value, step: usize) -> (u64, u64) {
    let said = events(answers, step, "poolChanged");
    let f = said.last().expect("the step moved the pool");
    (
        f[1].as_str().unwrap().parse().unwrap(),
        f[2].as_str().unwrap().parse().unwrap(),
    )
}
fn refused(answers: &Value, step: usize) -> &Value {
    &answers["steps"][step]["expect"]["refused"]
}

/// C5'S CUT AND K1c (b) (the model's
/// `an_exit_slice_stops_where_the_weakest_can_still_be_covered`, finding B
/// of the far-level play under ruling C). Pool 5,000,000,000 base and
/// 2,000,000 quote, the fast queue. Ann brings 6,000 quote and buys
/// 60,000,000 base on margin (18,317 quote borrowed), then takes out what
/// the margin limit allows: 49,301,601 base held. The provider leaves with
/// everything.
///   ONE CLOCK STEP: the slice pays 3,932,507,724 of the 5,000,000,000
///   shares and STOPS where she can still be covered in full; no interest
///   is due after 600 s (18,317 at 5% a year), and K1 follows the slice
///   that paid: 19,177,128 of her base are sold at the pool for 7,718 of
///   her debt. THE NEXT: the slice goes on, and her last 10,599 are covered
///   for 28,324,377 base. THE THIRD: nothing is lent, and the pool goes to
///   its quote floor, 2,048.
/// A service whose slice does not ask the weakest pays the whole exit at
/// once and leaves her a position that cannot be covered in full; one
/// whose K1 follows only interest leaves her outside her line.
#[test]
fn an_exit_slice_stops_where_the_weakest_can_still_be_covered() {
    let what = "an exit slice beside a long at the margin limit";
    let steps = vec![
        at(1000, "ann", "toMargin", margin(2, 6_000)),
        at(1000, "ann", "take", take(1, 0, 60_000_000, ANY_BUY)),
        at(1000, "ann", "toSpot", margin(1, 10_698_400)),
        at(1000, "ann", "toSpot", margin(1, 10_698_399)),
        exit(5_000_000_000),
        poke(1600),
        poke(2200),
        poke(2800),
    ];
    let play = market_of(5_000_000_000, 2_000_000, fast(), steps);
    let answers = modelled(&play, what);
    // THE PLAY IS THE ONE MEANT, by the model's own answers.
    let first = MADE + 5;
    assert_eq!(refused(&answers, MADE + 2), "over the margin limit");
    assert_eq!(play["steps"][first]["action"], "poke");
    let text = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
    assert_eq!(
        covers(&answers, first),
        vec![text("19177128", "7718", "19177")],
        "the first clock step's cover"
    );
    // (No interest was charged in that step: what is lent fell by the cover alone.)
    assert_eq!(lent(&answers, first, 2).map(|l| l.0), Some(18_317 - 7_718));
    assert_eq!(
        events(&answers, first, "queueChanged")[0][2],
        "1067492276",
        "the shares still waiting"
    );
    assert_eq!(
        covers(&answers, first + 1),
        vec![text("28324377", "10599", "28324")],
        "the second clock step's cover"
    );
    assert_eq!(covers(&answers, first + 2), vec![]);
    assert_eq!(pool(&answers, first + 2), (5_778_386, 2_048));
    // WHAT IT HOLDS: the model with each rule planted off answers the first clock step otherwise.
    for fault in [Fault::SliceUnaskedI16, Fault::ClockK1ChargedOnly] {
        assert_eq!(
            moved_by(&play, &answers, fault),
            Some(first),
            "the play no longer holds {}",
            fault.name()
        );
    }
    on_the_chain(&answers, what);
}

/// A WHOLE EXIT BESIDE A SHORT AT THE MARGIN LIMIT IS PAID AS FAST AS SHE
/// IS COVERED, AND AN ORDER OF A THIRD PARTY FAR FROM THE POOL'S PRICE
/// CHANGES NOTHING OF IT (ruling C on the play's own market; ruling B's
/// property as a play). Pool 5,000,000 base (its floor a fifth of it) and
/// 500,000,000 quote, the fast queue. Ann sells 100,000 base on margin
/// (63,760 owed) and takes out to the margin limit; the provider asks for
/// all its shares. Before ruling C one clock step paid the whole exit and
/// left the pool at its floor beside her debt. Now:
///   600 s: the slice stops where she can still be covered in full, and
///   K1 follows it (no interest is due): 25,438 base bought for her;
///   1,200 s: the slice goes on and stops where what is lent is half of
///   the base reserve ABOVE ITS FLOOR; 2,908 more are covered;
///   1,800 s: the same bound to the atom: x - 1,000,000 = 2 * 35,414;
///   3,600 s: the rate of base climbs by the most a step allows, 50,000 to
///   52,500: "at its limit" is read of what the pool can sell. (Of the
///   whole reserve the pool is a long way under its limit and the rate
///   falls.)
/// Then `cover` is `nothing to cover` and a spot sale is taken.
/// THE SAME WITH AN ASK RESTING since before the exit at the grid's top,
/// at 600,000 or at 105 (above the pool's price, 97.5 to 102): every step
/// is answered the same.
#[test]
fn a_whole_exit_beside_a_short_whatever_rests_far_from_the_pool() {
    let books: [Option<(u64, &str)>; 4] = [
        None,
        Some((3_000, TOP)),
        Some((3_000, "600000")),
        Some((100_000, "105")),
    ];
    let mut without: Option<Vec<Value>> = None;
    for resting in books {
        let what = match resting {
            None => "no ask".to_string(),
            Some((amount, quote)) => format!("an ask of {amount} at {quote}"),
        };
        let mut steps = short();
        steps.push(at(1000, "ann", "toSpot", margin(2, 2_374_817)));
        if let Some((amount, quote)) = resting {
            steps.push(at(1000, "mal", "placeLimit", ask(amount, quote, "1")));
        }
        steps.push(exit(5_000_000));
        let first = MADE + steps.len();
        for i in 1..=6 {
            steps.push(poke(1000 + 600 * i));
        }
        steps.push(at(4601, "tak", "cover", json!({ "market": 1, "max": 2 })));
        steps.push(at(4601, "tak", "take", take(0, 1, 1_000, ANY_SELL)));
        let play = market_of(5_000_000, 500_000_000, fast(), steps);
        let answers = modelled(&play, &what);

        // THE PLAY IS THE ONE MEANT, by the model's own answers.
        let text = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
        assert_eq!(play["steps"][first]["action"], "poke", "{what}");
        assert_eq!(
            covers(&answers, first),
            vec![text("2526759", "25438", "2526")],
            "{what}: the cover that follows the first slice"
        );
        assert_eq!(lent(&answers, first, 1).map(|l| l.0), Some(63_760 - 25_438));
        assert_eq!(
            covers(&answers, first + 1),
            vec![text("295071", "2908", "295")],
            "{what}"
        );
        let (x, _) = pool(&answers, first + 2);
        assert_eq!(
            (x, x - 1_000_000),
            (1_070_828, 2 * 35_414),
            "{what}: the slice stops where what is lent is half of the reserve above its floor"
        );
        assert_eq!(
            lent(&answers, first + 5, 1),
            Some((35_414, 52_500)),
            "{what}: the rate climbs: the pool is at its limit by what it can sell"
        );
        assert_eq!(refused(&answers, first + 6), "nothing to cover", "{what}");
        assert_eq!(refused(&answers, first + 7), &Value::Null, "{what}");
        // WHAT IT HOLDS, asked once (the book changes none of it).
        if resting.is_none() {
            for (fault, step) in [
                (Fault::SliceUnaskedI16, first),
                (Fault::ClockK1ChargedOnly, first),
                (Fault::SliceIgnoresDebtLimit, first + 1),
                (Fault::DebtLimitOfReserve, first + 1),
            ] {
                assert_eq!(
                    moved_by(&play, &answers, fault),
                    Some(step),
                    "the play no longer holds {}",
                    fault.name()
                );
            }
        }
        // THE PROPERTY, in the model: every step but the far order's own is answered the same.
        let expects: Vec<Value> = answers["steps"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|s| s["action"] != "placeLimit")
            .map(|s| s["expect"].clone())
            .collect();
        match &without {
            None => without = Some(expects),
            Some(plain) => assert_eq!(plain, &expects, "{what} changes an answer of the model"),
        }
        // THE SERVICE ANSWERS EVERY STEP AS THE MODEL DOES.
        on_the_chain(&answers, &what);
    }
}

/// SHAPE (a), C4b'S TOKENS AT THE POOL AS IT STANDS, AND READING (alpha).
/// The play's market with a slow average (`slowWindow` a day) and a rate
/// that starts at its ceiling (500% a year: interest of whole atoms within
/// the hour), the fast queue. Ann brings 3,000,000 quote and sells 10,400
/// base on margin: she owes 10,411 base and holds 4,037,841 quote, nearly
/// four times her debt. The provider asks for all its shares.
///   600 s: the slice stops where what is lent is half of the base reserve
///   above its floor: x = 1,000,000 + 2 * 10,411.
///   A TAKER BUYS 20,000 BASE: the pool's leg ends where the reserve above
///   its floor IS what is lent, x = 1,010,411, `stopped` 3: he gets 10,411.
///   (Down to what is lent, the reading before, he would get them all.)
///   AN HOUR LATER a poke: interest is due and NONE IS CHARGED: at the
///   average the weakest could pay it, but the tokens are not there at the
///   pool as it stands, which is at its bound.
///   30 DAYS LATER a poke. 19 Dec 2026, A FINDING REPORTED TO THE
///   COORDINATOR, NOT A RULING: by then the average has reached the pool's
///   price, and the reference reserve at a converged average reads ONE
///   ATOM UNDER the pool's own; so `z = RR - SD` is one atom under the
///   floor, ann is outside her line whatever she holds, and under (alpha)
///   the cover's target is all she owes: K1 covers her WHOLE, 1,069,276
///   quote for the 10,411, penalty 1,069. The service follows the model
///   there; this is the one place a play by actions is known to show `z >=
///   floor` rather than `z > 0`. RULED SINCE (the coordinator, the same
///   day): the floor leaves the average's reading; it comes with the
///   model's next tip, where she is NOT covered. The day the model no
///   longer covers her there, the assertion on its answer is red and this
///   step is turned.
#[test]
fn a_trade_leaves_the_pool_able_to_sell_what_is_lent() {
    let what = "a taker's buy to the bound, and the interest after it";
    const DAY: u32 = 86_400;
    let steps = vec![
        at(1000, "ann", "toMargin", margin(2, 3_000_000)),
        at(1000, "ann", "take", take(1, 1, 10_400, ANY_SELL)),
        exit(5_000_000),
        poke(1600),
        at(1601, "tak", "take", take(0, 0, 20_000, ANY_BUY)),
        poke(5201),
        poke(5201 + 30 * DAY),
    ];
    let params = json!({ "exitRatePpm": 1000000, "exitDay": 600,
        "slowWindow": DAY, "rateInitialPpm": 5000000 });
    let play = market_of(5_000_000, 500_000_000, params, steps);
    let answers = modelled(&play, what);
    // THE PLAY IS THE ONE MEANT, by the model's own answers.
    let slice = MADE + 3;
    assert_eq!(play["steps"][slice]["action"], "poke");
    assert_eq!(
        answers["steps"][MADE + 1]["expect"]["result"]["borrowed"],
        "10411"
    );
    assert_eq!(
        pool(&answers, slice).0,
        1_000_000 + 2 * 10_411,
        "the slice stops at the debt limit of the reserve above its floor"
    );
    let bought = &answers["steps"][slice + 1]["expect"]["result"];
    assert_eq!(
        (&bought["base"], &bought["stopped"], &bought["covers"]),
        (&json!("10411"), &json!(3), &json!(0)),
        "the taker's buy: {bought}"
    );
    assert_eq!(
        pool(&answers, slice + 1).0,
        1_000_000 + 10_411,
        "the pool can sell exactly what is lent"
    );
    assert_eq!(
        (
            lent(&answers, slice + 2, 1).map(|l| l.0),
            covers(&answers, slice + 2)
        ),
        (Some(10_411), vec![]),
        "an hour later: nothing charged, nobody covered"
    );
    // THE FINDING (see above): the whole cover of a position worth nearly four times its debt.
    assert_eq!(
        covers(&answers, slice + 3),
        vec![(
            "1069276".to_string(),
            "10411".to_string(),
            "1069".to_string()
        )],
        "the model no longer covers her whole at the converged average: turn this step"
    );
    assert_eq!(pool(&answers, slice + 3).0, 1_000_000);
    // WHAT IT HOLDS: the model with each rule planted off answers these steps otherwise.
    for (fault, step) in [
        (Fault::DebtLimitOfReserve, slice),
        (Fault::LegReadsWholeReserve, slice + 1),
        (Fault::InterestPastSellable, slice + 2),
    ] {
        assert_eq!(
            moved_by(&play, &answers, fault),
            Some(step),
            "the play no longer holds {}",
            fault.name()
        );
    }
    on_the_chain(&answers, what);
}
