//! THE FORCED-COVER PRICE as one function (`cover::forced_cover`): the figure of play (a),
//! long and short, through it; that it is the cover rule's own test turned round; that the
//! play's first forced sale comes when the market has passed it; the figure a day on
//! against a run that lets a day pass; the due time against a run that reaches it.

use ex_model::cover::{forced_cover, ForcedCover, LineOf};
use ex_model::fault::{Fault, Faults};
use ex_model::margin;
use ex_model::scenarios2::{play_model, play_model_then, play_streams, StreamOp, BTC, USD};
use ex_model::Model;

/// A play's borrower (`taker`) after its first `ops` steps: what the rule reads of her,
/// the function's answer, and the model.
fn line(play: &str, ops: usize, faults: Faults) -> (LineOf, ForcedCover, Model) {
    let (m, now) = play_model(play, ops, faults);
    let (_, of) = m.line_of("taker", 1).expect("she has a position");
    let line = forced_cover(&of, now, faults).expect("she owes");
    (of, line, m)
}

/// The price of a pool, USD a BTC, in hundredths of a USD (rounded down).
fn cents(base: u64, quote: u64) -> u64 {
    (quote as u128 * 100 * BTC as u128 / (base as u128 * USD as u128)) as u64
}

/// The rule's own test with the pool's reserve of the token owed at `r`.
fn holds(of: &LineOf, r: u64) -> bool {
    margin::line_ok(of.shares, of.sd, of.ratio, r, of.k, of.fee_ppm, &of.params)
}

/// PLAY (a), LONG: 0.1 BTC bought at 54,000 with a loan of 4,000 USD. What the function
/// says of her, right after the loan.
fn long_says(faults: Faults) -> Result<(), String> {
    let (of, line, _) = line("long", 2, faults);
    let at = line.at;
    if !of.quote_owed {
        return Err("she owes the quote".to_string());
    }
    // The figure: the pool standing at her price, and the price.
    if (at.base, at.quote, cents(at.base, at.quote)) != LONG_AT {
        return Err(format!(
            "the long's price: {:?}",
            (at.base, at.quote, cents(at.base, at.quote))
        ));
    }
    // The rule's test turned round: it holds there, and not an atom under.
    if !holds(&of, at.quote) || holds(&of, at.quote - 1) {
        return Err("the long's price is not the least reserve that holds".to_string());
    }
    Ok(())
}
/// 1,126.22973418 BTC and 47,947,588.6322 USD: a price of 42,573.54.
const LONG_AT: (u64, u64, u64) = (112_622_973_418, 479_475_886_322, 4_257_354);

/// THE SAME BORROWER SHORT: 0.1 BTC sold on a loan with 1,800 USD of her own.
fn short_says(faults: Faults) -> Result<(), String> {
    let (of, line, _) = line("short", 2, faults);
    let at = line.at;
    if of.quote_owed {
        return Err("she owes the base".to_string());
    }
    if (at.base, at.quote, cents(at.base, at.quote)) != SHORT_AT {
        return Err(format!(
            "the short's price: {:?}",
            (at.base, at.quote, cents(at.base, at.quote))
        ));
    }
    if !holds(&of, at.base) || holds(&of, at.base - 1) {
        return Err("the short's price is not the least reserve that holds".to_string());
    }
    Ok(())
}
/// 892.21002106 BTC and 60,523,866.2706 USD: a price of 67,835.89.
const SHORT_AT: (u64, u64, u64) = (89_221_002_106, 605_238_662_706, 6_783_589);

#[test]
fn the_price_of_play_a_long_and_short() {
    assert_eq!(long_says(Faults::NONE), Ok(()));
    assert_eq!(short_says(Faults::NONE), Ok(()));
    // Seen red: the read answers one atom under the least reserve that holds.
    let off = Faults::one(Fault::CvLineOff);
    assert!(long_says(off).is_err_and(|e| e.starts_with("the long's price: ")));
    assert!(short_says(off).is_err_and(|e| e.starts_with("the short's price: ")));
}

/// THE RUN BESIDE IT. In play (a) the price falls about 1% an hour and the average follows
/// within the hour. The first forced sale is made by the first hourly action AFTER the pool
/// came to stand under the function's price: the hour before, the pool stood above it.
fn the_run_says(faults: Faults) -> Result<(), String> {
    let play = &play_streams()
        .iter()
        .find(|p| p.0 == "long")
        .expect("the play")
        .2;
    // (The read: her units as they truly are, whatever her row was last written with.)
    let units = |m: &Model| m.position("taker", 1).map_or(0, |n| n.units);
    let (_, _, opened) = line("long", 2, faults);
    // The first step that takes of her position.
    let first = (3..=play.len())
        .find(|n| units(&play_model("long", *n, faults).0) < units(&opened))
        .ok_or("no forced sale in the play")?;
    if !matches!(play[first - 1], StreamOp::Take(..)) {
        return Err("the sale is made by an hourly action".to_string());
    }
    // The pool as the action before it left it, and as the one before that did.
    let stood = |n: usize| {
        let (_, line, m) = line("long", n, faults);
        (m.markets[&1].y, line.at.quote)
    };
    let (before, at) = stood(first - 2);
    if before >= at {
        return Err(format!(
            "the pool stood at {before}, not under her price {at}"
        ));
    }
    let (earlier, at) = stood(first - 4);
    if earlier <= at {
        return Err(format!(
            "an hour earlier the pool stood at {earlier}, under her price {at}"
        ));
    }
    Ok(())
}

#[test]
fn the_first_forced_sale_of_play_a_comes_when_the_pool_has_passed_the_price() {
    assert_eq!(the_run_says(Faults::NONE), Ok(()));
    // Seen red: the step past its line is passed over, and no sale is made.
    assert_eq!(
        the_run_says(Faults::one(Fault::CvDueSkipped)),
        Err("no forced sale in the play".to_string())
    );
}

/// The one who moves the price in a play (`other`): here he only steps the clock.
const OTHER: usize = 4;

/// A DAY ON. `in_a_day` is the `at` the same position has after that day, PROVIDED NOTHING
/// ELSE HAPPENS, which means all of: nobody touches the market in the day (it is ONE gap,
/// so interest runs the whole of it at the rate stored when it began; a clock step inside
/// it would step the rate and the day's interest would be another); no cover falls due in
/// it; nobody else borrows or repays the token; no trade moves the pool's product. The run:
/// play (a) right after the loan, a day with no action, one clock step.
fn a_day_on_says(play: &str, faults: Faults) -> Result<(), String> {
    let (of, told, _) = line(play, 2, faults);
    let day = [StreamOp::Wait(86_400), StreamOp::Poke(OTHER)];
    let (m, then) = play_model_then(play, 2, faults, &day);
    let (_, after) = m.line_of("taker", 1).ok_or("no position after the day")?;
    let found = forced_cover(&after, then, faults).ok_or("nothing owed after the day")?;
    // What the day did to what the rule reads: interest on the debt, and nothing else.
    let stood = (after.ratio, after.shares, after.k) == (of.ratio, of.shares, of.k);
    if !stood || after.sd <= of.sd || after.since != then {
        return Err(format!("{play}: the day moved more than the interest"));
    }
    if found.at != told.in_a_day || told.in_a_day == told.at {
        return Err(format!(
            "{play}: a day on the run stands at {:?}; foretold {:?}, from {:?}",
            found.at, told.in_a_day, told.at
        ));
    }
    // The rule's own test with what the RUN charged: it holds at the foretold reserve of
    // the token owed, and not an atom under.
    let r = if of.quote_owed {
        told.in_a_day.quote
    } else {
        told.in_a_day.base
    };
    if !holds(&after, r) || holds(&after, r - 1) {
        return Err(format!(
            "{play}: the price foretold for a day on is not the least reserve that holds after it"
        ));
    }
    Ok(())
}

#[test]
fn the_price_a_day_on_is_the_price_after_a_day_of_nothing_else() {
    for play in ["long", "short"] {
        assert_eq!(a_day_on_says(play, Faults::NONE), Ok(()));
        // Seen red: the read answers one atom under the least reserve that holds. (The
        // run's own `at` is then an atom under too, so the two still agree with each other:
        // it is the rule's test with the run's debt that tells.)
        assert_eq!(
            a_day_on_says(play, Faults::one(Fault::CvLineOff)),
            Err(format!(
                "{play}: the price foretold for a day on is not the least reserve that holds after it"
            ))
        );
    }
}

/// THE DUE TIME. Play (d): the rate at its top, the price standing still. After her loan
/// and the first daily clock step (the average then stands at the pool's own price), the
/// function says when interest alone brings her cover. Two runs from there, each ONE clock
/// step and nothing else: a second before that time she is not covered; at it she is.
fn the_due_time_says(faults: Faults) -> Result<(), String> {
    let play = &play_streams()
        .iter()
        .find(|p| p.0 == "interest")
        .expect("the play")
        .2;
    let loan = play
        .iter()
        .position(|op| matches!(op, StreamOp::Buy(2, _)))
        .ok_or("her loan")?;
    let n = loan + 3;
    if !matches!(
        play[loan + 1..n],
        [StreamOp::Wait(86_400), StreamOp::Poke(OTHER)]
    ) {
        return Err("a day and a clock step follow her loan".to_string());
    }
    let (_, told, m) = line("interest", n, faults);
    let now = play_model("interest", n, faults).1;
    let due = told.due_at.ok_or("interest never brings her cover")?;
    if due <= now + 86_400 {
        return Err(format!("due at {due}, within a day of {now}"));
    }
    // (The read: her units as they truly are, whatever her row was last written with.)
    let units = |m: &Model| m.position("taker", 1).map_or(0, |n| n.units);
    let covered = |at: u32| {
        let step = [StreamOp::Wait(at - now), StreamOp::Poke(OTHER)];
        units(&play_model_then("interest", n, faults, &step).0) < units(&m)
    };
    match (covered(due - 1), covered(due)) {
        (false, true) => Ok(()),
        other => Err(format!(
            "covered a second before the due time, and at it: {other:?}"
        )),
    }
}

#[test]
fn interest_brings_the_cover_at_the_time_foretold_and_not_a_second_before() {
    assert_eq!(the_due_time_says(Faults::NONE), Ok(()));
    // Seen red: the step past its line is passed over, and she is covered at neither.
    assert_eq!(
        the_due_time_says(Faults::one(Fault::CvDueSkipped)),
        Err("covered a second before the due time, and at it: (false, false)".to_string())
    );
}
