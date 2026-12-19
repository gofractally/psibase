//! Rule 4b's read `inProportion` UNDER STAGE 2, as far as this build goes
//! (2a, 2b, 2f). The rule is stage 1's (`proportion.rs`); what stage 2
//! makes of it is the note of 19 Dec at rule 4 of `actions-2.md`:
//!
//! (1) THE FIGURE. The read and rule 4's conversion measure the pool by
//!     ONE function, the reserve plus the fee pot of each token as `ex`
//!     counts them. Under stage 2 the pool's ROW of the token service
//!     holds more than that (I1'): in this build, what the exit queue has
//!     put aside for leavers. In stage 1 the two are equal, so no test of
//!     stage 1 can tell a read that answers from the row.
//! (2) THE READ IS NO CLOCK STEP: it changes nothing and says nothing,
//!     the clock included.
//!
//! WHEN AN ANSWER IS EXACT for a later entry was still moving in the
//! model's text on 19 Dec: a cover made before the entry's legs moves the
//! pool after the read. What every shape of it agrees on is held here: in
//! one transaction, after a `poke`, an entry with the read's answer
//! converts nothing. This build has no covers, so nothing else could
//! move the pool between the two.
//!
//! No vector this build plays has the read under stage 2 (the model's
//! `hold-read-answers` needs covers). The four `proportion-` vectors are
//! played by stage 1's driver on this service, which holds that a read
//! leaves the picture as it was, stage 2's rows with it
//! (`Bench::picture`).

use super::bench::*;
use super::direct::world;
use super::direct2f::{ask, enter, ex, sent, set_params};
use crate::params::part;
use crate::rules::pool_row;
use crate::{EnterResult, MarginParams};
use psibase::*;

/// `ceil(amount * other / given)`: rule 4b on two totals.
fn least(amount: u64, given: u64, other: u64) -> u64 {
    (amount as u128 * other as u128).div_ceil(given as u128) as u64
}

/// (1), and the entry after a `poke`. Bob's shares leave by the queue: a clock
/// step pays them, and what they are paid stays in the pool's row of the
/// token service until he claims it. A take then moves the pool's price,
/// so the row (the pool's figures and the dues, which were put aside at
/// the price before) is in another proportion than the pool. The read
/// answers by the pool's figures, and ONE TRANSACTION of `poke`, the
/// read and `enterPool` with that answer converts nothing.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn the_read_measures_the_pool_by_its_figures_not_by_what_its_row_holds(
    chain: Chain,
) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    enter(&b, bob, market, 50_000_000, 5_000_000_000);
    // Everything that waits is paid at the next clock step.
    set_params(
        &b,
        market,
        MarginParams {
            exitRatePpm: 1_000_000,
            exitDay: 1,
            ..MarginParams::DEFAULTS
        },
    );
    sent("setOpen", &ex(&b, EX).setOpen(part::QUEUE).trace);
    ask(&b, bob, market, 10_000_000);
    // The take's clock step pays the queue; its legs then move the price by about a tenth.
    b.take(alice, market, 0, 0, 50_000_000, ratio(1000, 1), 0)
        .ok();
    let (p, q) = (b.pool(market), b.queue(market).expect("the queue's row"));
    assert!(
        q.live.is_empty() && q.due_base > 0 && q.due_quote > 0,
        "the fixture: nothing was put aside for bob: {q:?}"
    );
    let at = pool_row(EX, market);
    let row = (b.at(base, at), b.at(quote, at));
    assert_eq!(
        row,
        (p.x + p.fx + q.due_base, p.y + p.fy + q.due_quote),
        "I1': the pool's row holds the pool's figures and what is put aside"
    );
    let amount = 1_000_000;
    let (by_figures, by_row) = (
        least(amount, p.x + p.fx, p.y + p.fy),
        least(amount, row.0, row.1),
    );
    assert!(
        by_figures.abs_diff(by_row) > 1_000,
        "the fixture: the row is in the pool's own proportion ({by_figures}, {by_row})"
    );

    // ONE TRANSACTION, in a later block: its `poke` is the block's clock step (nothing waits: it moves
    // no figure of the pool), so the entry has none left.
    let me = crate::Wrapper::pack_from(bob);
    let (done, returned) = b.push_all(vec![
        me.poke(market),
        me.inProportion(market, base, amount),
        me.enterPool(market, amount, by_figures, 0),
    ]);
    assert_eq!(done.refused, None);
    assert_eq!(
        psio::from_pssz::<u64>(&returned[1]).unwrap(),
        by_figures,
        "the read's answer; by the pool's row of the token service it would be {by_row}"
    );
    let e: EnterResult = psio::from_pssz(&returned[2]).unwrap();
    assert_eq!(
        (e.sold.base, e.sold.quote, e.bought.base, e.bought.quote),
        (0, 0, 0, 0),
        "an entry with the answer converted: {:?}",
        (e.fee, e.levels)
    );
    assert_eq!((e.fee, e.levels), (0, 0));
    // The poke moved no figure: what the entry paid in (to the reserves and, in their part, the pots) is
    // all that the pool's totals changed by.
    let after = b.pool(market);
    assert_eq!(
        (after.x + after.fx, after.y + after.fy),
        (p.x + p.fx + e.paidIn.base, p.y + p.fy + e.paidIn.quote),
        "the pool's totals after the transaction"
    );
    b.sound();
    assert_eq!(b.audit2(), Vec::<String>::new());
    Ok(())
}

/// (2). With the band and the queue open, shares waiting and the pool's
/// price away from its average, a block later a clock step has all of
/// this to do: move the clock, pay a slice, say events 8 and 12. The read
/// does none of it: every row of `ex` is as it was and no event is said.
/// The `poke` after it shows that the step was there to be made.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn the_read_is_no_clock_step(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    enter(&b, bob, market, 50_000_000, 5_000_000_000);
    sent("setOpen", &ex(&b, EX).setOpen(part::BUILT).trace);
    // A take inside the band moves the price off the average; then bob's shares wait.
    b.take(alice, market, 0, 0, 5_000_000, ratio(1000, 1), 0)
        .ok();
    ask(&b, bob, market, 10_000_000);
    super::events::taken2(&b.chain);

    let rows = |b: &Bench| {
        (
            b.picture(),
            b.clock(market).expect("the clock"),
            b.queue(market).expect("the queue's row"),
        )
    };
    let (before, p, began) = (rows(&b), b.pool(market), b.now());
    let answer = ex(&b, bob)
        .inProportion(market, base, 1_000_000)
        .get()
        .expect("an answer");
    assert_eq!(answer, least(1_000_000, p.x + p.fx, p.y + p.fy));
    assert!(
        b.now() > began && before.1.time < b.now(),
        "the fixture: the read was not in a later block than the clock's last step"
    );
    assert_eq!(rows(&b), before, "the read changed a row of `ex`");
    assert_eq!(
        super::events::taken2(&b.chain),
        Vec::new(),
        "the read said an event"
    );

    // The step the read left to be made.
    sent("poke", &ex(&b, bob).poke(market).trace);
    let (after, said) = (rows(&b), super::events::taken2(&b.chain));
    assert!(
        after.1.time > before.1.time
            && after.1.slow != before.1.slow
            && after.2.retired > before.2.retired
            && after.2.paid_at > before.2.paid_at,
        "the fixture: a clock step after the read had nothing to do: {:?}, {:?}",
        (&before.1, &before.2),
        (&after.1, &after.2)
    );
    let numbers: Vec<u8> = said.iter().map(|(_, index, _)| *index).collect();
    assert!(
        numbers.contains(&crate::ui::CLOCK_CHANGED) && numbers.contains(&crate::ui::QUEUE_CHANGED),
        "the fixture: the poke said {numbers:?}"
    );
    b.sound();
    assert_eq!(b.audit2(), Vec::<String>::new());
    Ok(())
}
