//! Direct tests of stage 2: what no vector this build plays reaches.
//!
//! Rule 20's refusals: the vectors that reach `not built` and `missing
//! part` are written for a build that has every part (`open-bits-*`), so
//! a build with fewer parts is tested here, against its own `BUILT`.

use super::bench::*;
use super::direct::world;
use crate::params::part;
use psibase::*;
use serde_json::{json, Value};

/// `setOpen(bits)` by `sender`: its refusal, and the `openChanged` it said.
fn set_open(b: &Bench, sender: AccountNumber, bits: u32) -> (Option<String>, Vec<Value>) {
    let trace = crate::Wrapper::push_from(&b.chain, sender)
        .setOpen(bits)
        .trace;
    let said = super::events::taken2(&b.chain)
        .into_iter()
        .filter(|(_, index, _)| *index == crate::ui::OPEN_CHANGED)
        .map(|(_, _, e)| e["fields"].clone())
        .collect();
    (refusal(&trace), said)
}

fn refused(text: &str) -> (Option<String>, Vec<Value>) {
    (Some(text.to_string()), Vec::new())
}

#[psibase::test_case(packages("Tokens", "Ex"))]
fn set_open_is_exs_alone_opens_only_what_is_built_and_never_clears_a_kept_part(
    chain: Chain,
) -> Result<(), Error> {
    let (b, alice, _bob, _base, _quote) = world(chain);
    super::events::taken2(&b.chain);
    // The lowest part this build does not have, and a bit that is no part at all.
    let lacking = (0..10)
        .map(|i| 1u32 << i)
        .find(|bit| part::BUILT & bit == 0)
        .expect("a build with every part plays the vectors `open-bits-*` instead");
    assert_eq!(
        part::BUILT & (part::MARGIN | part::BAND),
        part::MARGIN | part::BAND,
        "this test opens MARGIN and BAND"
    );

    // `not owner` comes first, whatever the bits.
    for bits in [part::MARGIN, lacking, 0] {
        assert_eq!(
            set_open(&b, alice, bits),
            refused("not owner"),
            "setOpen({bits}) by another account"
        );
    }
    // `not built`: a part the build lacks, alone or beside one it has; a bit beyond the ten.
    for bits in [lacking, lacking | part::MARGIN, 1 << 10, 1 << 31] {
        assert_eq!(
            set_open(&b, EX, bits),
            refused("not built"),
            "setOpen({bits})"
        );
    }
    assert_eq!(b.config2().open, 0, "a refused setOpen opened something");

    // Accepted: event 17 with what is open, what the build has, and no borrowing yet.
    let said = json!([part::MARGIN, part::BUILT, 0]);
    assert_eq!(set_open(&b, EX, part::MARGIN), (None, vec![said.clone()]));
    assert_eq!(b.config2().open, part::MARGIN);
    // The same value again is accepted and says 17 again.
    assert_eq!(set_open(&b, EX, part::MARGIN), (None, vec![said]));
    // The query service's `marginOpen` is bit 1.
    let answer =
        super::queries::ask(&b.chain, None, "{ public { config { marginOpen } } }").unwrap();
    assert_eq!(
        answer,
        json!({ "public": { "config": { "marginOpen": true } } })
    );

    let both = part::MARGIN | part::BAND;
    assert_eq!(
        set_open(&b, EX, both),
        (None, vec![json!([both, part::BUILT, 0])])
    );
    // MARGIN and BAND are never cleared once set: `missing part`, and nothing changes.
    for bits in [0, part::MARGIN, part::BAND] {
        assert_eq!(
            set_open(&b, EX, bits),
            refused("missing part"),
            "setOpen({bits}) while {both} is open"
        );
        assert_eq!(
            b.config2().open,
            both,
            "a refused setOpen({bits}) changed what is open"
        );
    }
    // `not built` is answered before `missing part`.
    assert_eq!(set_open(&b, EX, lacking), refused("not built"));
    Ok(())
}

/// Rule 20 for the part 2e brought: LEND opens only with BORROW. The
/// vector that reaches rule 20's refusals (`open-bits-each`) was written
/// for a build without LEND: its steps 1 and 7 (`setOpen(16)`,
/// `setOpen(17)`) expect `not built` and are not played by this build
/// (`driver2::other_build`). What this build answers there is held here.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn lend_opens_only_with_borrow(chain: Chain) -> Result<(), Error> {
    let (b, _alice, _bob, _base, _quote) = world(chain);
    super::events::taken2(&b.chain);
    assert_eq!(
        part::BUILT & part::LEND,
        part::LEND,
        "this test is of a build that has LEND"
    );
    // LEND alone; beside MARGIN; beside all that BORROW needs, without BORROW.
    let needed = part::MARGIN | part::BAND | part::COVER | part::QUEUE;
    for bits in [part::LEND, part::LEND | part::MARGIN, part::LEND | needed] {
        assert_eq!(
            set_open(&b, EX, bits),
            refused("missing part"),
            "setOpen({bits})"
        );
    }
    assert_eq!(b.config2().open, 0, "a refused setOpen opened something");
    // With BORROW it opens, and event 17 says what is open and what the build has.
    let all = needed | part::BORROW | part::LEND;
    let (refusal, said) = set_open(&b, EX, all);
    assert_eq!(refusal, None, "setOpen({all})");
    assert_eq!(
        said.iter()
            .map(|e| (e[0].clone(), e[1].clone()))
            .collect::<Vec<_>>(),
        vec![(json!(all), json!(part::BUILT))]
    );
    assert_eq!(b.config2().open, all);
    // BORROW does not close under LEND; LEND itself closes again.
    assert_eq!(
        set_open(&b, EX, all & !part::BORROW),
        refused("missing part")
    );
    assert_eq!(set_open(&b, EX, all & !part::LEND).0, None);
    assert_eq!(b.config2().open, all & !part::LEND);
    Ok(())
}

/// C1's own list of the actions that do NOT step a market's clock:
/// `cancel`, `claim` and `cancelAll` (of orders that are not of kind
/// LEND: 7L steps it for those), `open`, `openMargin`, `setMaxLevels`.
/// Each is sent in a block later than the clock's and does its work; the
/// clock stays, and no `clockChanged` is said.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn the_actions_c1_leaves_out_do_not_step_the_clock(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    assert_eq!(set_open(&b, EX, part::MARGIN).0, None);
    let ask = b.post(bob, market, 1, 300_000, ratio(801, 8)).u64("order");
    let bid = b.post(bob, market, 0, 300_000, ratio(799, 8)).u64("order");
    b.post(bob, market, 0, 300_000, ratio(798, 8)).ok();
    // The ask is filled: there is something to claim.
    b.take(alice, market, 0, 0, 824_414, ratio(801, 8), 824_414)
        .ok();
    let clock = b.clock(market).expect("the market's clock");
    super::events::taken2(&b.chain);

    let w = |who: AccountNumber| crate::Wrapper::push_from(&b.chain, who);
    let had = b.spot(bob, quote);
    let sent = [
        ("claim", refusal(&w(bob).claim(ask).trace)),
        ("cancel", refusal(&w(bob).cancel(bid).trace)),
        ("cancelAll", refusal(&w(bob).cancelAll(market).trace)),
        ("open", refusal(&w(bob).open(base).trace)),
        (
            "openMargin",
            refusal(&w(bob).openMargin(market, base).trace),
        ),
        ("setMaxLevels", refusal(&w(EX).setMaxLevels(16).trace)),
    ];
    for (name, refused) in &sent {
        assert_eq!(*refused, None, "{name}");
    }
    assert!(
        b.spot(bob, quote) > had && b.orders().is_empty(),
        "the claim and the cancels did their work"
    );
    assert!(
        b.now() > clock.time + sent.len() as u32,
        "every action was in a later block than the clock's"
    );
    assert_eq!(
        b.clock(market),
        Some(clock),
        "an action C1 leaves out stepped the clock"
    );
    let said: Vec<u8> = super::events::taken2(&b.chain)
        .into_iter()
        .map(|(_, index, _)| index)
        .collect();
    assert!(
        said.contains(&crate::ui::ORDER_CHANGED) && !said.contains(&crate::ui::CLOCK_CHANGED),
        "the events of the actions C1 leaves out: {said:?}"
    );
    // Rule 22 opened the ONE row it named, and not the row of the pair's other token.
    let at = crate::rules::margin_row(EX, bob, market);
    assert!(b.escrow(base, at).exists, "openMargin(base) opened no row");
    assert!(
        !b.escrow(quote, at).exists,
        "openMargin(base) opened the quote's margin row too"
    );
    // The next action that names the market steps it.
    let now = b.now();
    assert_eq!(refusal(&w(alice).poke(market).trace), None);
    assert_eq!(b.clock(market).map(|c| c.time), Some(now));
    Ok(())
}

/// 9m: a margin take is paid from the margin account ALONE. The sender's
/// spot row of the token it pays holds nothing, and the take is made:
/// nothing is asked of that row and nothing reaches a spot row. (The
/// vectors' takers have funds in both, so a build that asked the spot row
/// too would pass them.) The amounts are stage 1's pinned pool leg.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn a_margin_take_asks_nothing_of_the_spot_row(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    assert_eq!(set_open(&b, EX, part::MARGIN).0, None);
    let w = |who: AccountNumber| crate::Wrapper::push_from(&b.chain, who);
    // All bob has of the quote goes to his margin account of the market.
    let (all, had_base) = (b.spot(bob, quote), b.spot(bob, base));
    assert_eq!(refusal(&w(bob).toMargin(market, quote, all).trace), None);
    assert_eq!(b.spot(bob, quote), 0);
    let took = w(bob).take(
        market,
        1,
        0,
        1_000_000,
        crate::Ratio {
            quote: 801,
            base: 8,
        },
        0,
    );
    assert_eq!(
        refusal(&took.trace),
        None,
        "a margin take by an account whose spot row of the token it pays is empty"
    );
    assert_eq!(
        (b.spot(bob, quote), b.spot(bob, base)),
        (0, had_base),
        "a margin take reached a spot row"
    );
    assert_eq!(
        b.margin(bob, &b.market(market)),
        [624_414, all - 62_542_895],
        "what the take delivered and what it took, in the margin account"
    );
    Ok(())
}
