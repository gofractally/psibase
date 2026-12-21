//! THE FORCED-COVER PRICE as one function (`cover::forced_cover`): the figure of play (a),
//! long and short, through it; that it is the cover rule's own test turned round; and that
//! the play's first forced sale comes when the market has passed it.

use ex_model::cover::{forced_cover, ForcedCover, LineOf};
use ex_model::fault::{Fault, Faults};
use ex_model::margin;
use ex_model::scenarios2::{play_model, play_streams, StreamOp, BTC, USD};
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
    let units = |m: &Model| m.s2.margin.positions[&("taker".to_string(), 1)].units;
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
