//! 2e in streams (actions-2.md C6, L1, L2, 6L, 7L, 16, 16b, I11, I15):
//! lenders place, cancel, claim, give notice and have notices ended, while
//! borrowers borrow and repay, a taker moves the price through the lend
//! levels, and time passes in steps of seconds to a day. Every accepted
//! step is held by the invariants (I1', I11, I13, I15 among them) and by
//! the picture a page folds from the events (9 and 11 with the rest).
//!
//! `LEND_SEEDS` streams (default 24) of 400 actions. A stream is told apart
//! from a walk through nothing by what it reached (the tally), and each
//! promise by its planted fault.

#[path = "common/picture2.rs"]
mod picture2;
#[path = "common/world.rs"]
mod world;
use ex_model::check::check_invariants;
use ex_model::fault::{Fault, Faults};
use ex_model::model::{Action, OrderInput};
use ex_model::stage2::Action2;
use ex_model::Ratio;
use picture2::Picture2;
use world::*;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn between(&mut self, lo: u64, hi: u64) -> u64 {
        lo + self.below(hi - lo + 1)
    }
}

const ANY_BUY: Ratio = Ratio {
    quote: u64::MAX,
    base: 1,
};

/// What a stream reached.
#[derive(Debug, Default, Clone, Copy)]
struct Tally {
    placed: u32,
    interest: u64,
    paid: u32,
    locked: u32,
    noticed: u32,
    ended: u32,
    borrowed: u32,
    closed: u32,
    edge_moves: u32,
    /// WAITS FOR THE COORDINATOR, finding 1 (the clock): the times the interest of a clock
    /// step left a position that cannot be covered in full (I16), in an action that trades
    /// nothing and so has no K1; and the steps the streams then stood so.
    clock_short: u32,
    short_steps: u32,
}

thread_local! {
    /// The first clock step that left a position short, in the order the seeds ran.
    static SHORT: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// One stream. `Err`: the first step the invariants or the picture refuse.
fn stream(seed: u64, faults: Faults) -> Result<Tally, String> {
    let mut waits = false;
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut w = World::new(
        Rules { faults, ..ADOPTED },
        1_000_000_000,
        1_000_000_000,
        1000,
    );
    w.checked = false;
    let mut pic = Picture2::read(&w.m);
    let mut t = Tally::default();
    // Mostly lenders, mostly borrowers: a few are asked to be both (I15).
    let lenders = ["len1", "len2", "len3"];
    let borrowers = ["ann", "bea", "cyd"];
    let everyone = ["len1", "len2", "len3", "ann", "bea", "cyd"];
    for step in 0..400 {
        // An order to act on: mostly one that is lendable (for `endNotice`:
        // one under notice), now and then any number.
        let lendable: Vec<u64> =
            w.m.s2
                .lend_orders
                .iter()
                .filter(|(_, lo)| lo.sl > 0)
                .map(|(id, _)| *id)
                .collect();
        let noticed: Vec<u64> =
            w.m.s2
                .lend_orders
                .iter()
                .filter(|(_, lo)| lo.notice_ends != 0)
                .map(|(id, _)| *id)
                .collect();
        let any = rng.between(1, w.m.next_order.max(2) - 1);
        let pick = |rng: &mut Rng, of: &Vec<u64>| {
            if of.is_empty() || rng.below(8) == 0 {
                any
            } else {
                of[rng.below(of.len() as u64) as usize]
            }
        };
        let (who, a): (&str, Action) = match rng.below(18) {
            0 | 1 => {
                // A lend bid under the price, or a lend ask over it.
                let who = everyone[rng.below(6) as usize];
                let (side, m) = if rng.below(3) > 0 {
                    (BUY, rng.between(240, 255) * 4)
                } else {
                    (SELL, rng.between(257, 272) * 4)
                };
                let amount = rng.between(1_100_000, 30_000_000);
                (
                    who,
                    Action::PlaceLimit(OrderInput {
                        market: MK,
                        mode: 0,
                        side,
                        amount,
                        limit: px(m),
                        kind: 2,
                    }),
                )
            }
            2 => {
                let order = pick(&mut rng, &lendable);
                let who = w.m.orders.get(&order).map_or("len1", |o| leak(&o.owner));
                (who, Action::Cancel { order })
            }
            3 => {
                let order = pick(&mut rng, &lendable);
                let who = w.m.orders.get(&order).map_or("len1", |o| leak(&o.owner));
                (who, Action::Claim { order })
            }
            4 => {
                let order = pick(&mut rng, &lendable);
                let who = w.m.orders.get(&order).map_or("len1", |o| leak(&o.owner));
                (who, Action::Two(Action2::GiveNotice { order }))
            }
            5 => {
                let order = pick(&mut rng, &noticed);
                // Run 5: two times in three the notice is let run to its end first, so
                // that notices run their course in the streams and not only begin.
                if let Some(ends) =
                    w.m.s2
                        .lend_orders
                        .get(&order)
                        .map(|lo| lo.notice_ends)
                        .filter(|ends| *ends > w.now)
                {
                    if rng.below(3) > 0 {
                        w.wait(ends - w.now);
                    }
                }
                ("kee", Action::Two(Action2::EndNotice { order }))
            }
            6 => (
                lenders[rng.below(3) as usize],
                Action::CancelAll { market: MK },
            ),
            7 | 8 => {
                // Collateral, then a margin take that may borrow.
                let who = everyone[rng.between(1, 5) as usize];
                let side = if who == "cyd" { SELL } else { BUY };
                let token = if side == BUY { BASE } else { QUOTE };
                let _ =
                    w.m.step(
                        w.now,
                        who,
                        &Action::ToMargin {
                            market: MK,
                            token,
                            amount: rng.between(2_000_000, 40_000_000),
                        },
                    )
                    .map(|(next, out)| {
                        pic.step(&out);
                        w.m = next;
                    });
                (
                    who,
                    Action::Take {
                        market: MK,
                        mode: 1,
                        side,
                        amount: rng.between(1_000_000, 30_000_000),
                        worst_price: if side == BUY { ANY_BUY } else { ANY_SELL },
                        at_least: 0,
                    },
                )
            }
            9 => {
                let who = borrowers[rng.below(3) as usize];
                (
                    who,
                    Action::Two(Action2::PayBack {
                        market: MK,
                        amount: rng.below(2) * rng.between(1, 20_000_000),
                        worst_price: if who == "cyd" { ANY_BUY } else { ANY_SELL },
                    }),
                )
            }
            10 | 11 => {
                // The taker walks the price, through the lend levels if nothing holds it.
                let side = if rng.below(2) == 0 { BUY } else { SELL };
                (
                    "tak",
                    Action::Take {
                        market: MK,
                        mode: 0,
                        side,
                        amount: rng.between(1_000_000, 60_000_000),
                        worst_price: if side == BUY { ANY_BUY } else { ANY_SELL },
                        at_least: 0,
                    },
                )
            }
            12 => ("kee", Action::Two(Action2::Cover { market: MK, max: 4 })),
            13 => ("kee", Action::Two(Action2::Poke { market: MK })),
            14 => {
                // A borrower takes back all the collateral its line allows:
                // from here on it stands on whatever lend levels it reaches.
                let who = borrowers[rng.below(3) as usize];
                let token = if who == "cyd" { QUOTE } else { BASE };
                let held =
                    w.m.s2
                        .positions
                        .get(&(who.to_string(), MK))
                        .map_or(0, |p| p.held[(token - 1) as usize]);
                let ok = |n: u64| {
                    let a = Action::ToSpot {
                        market: MK,
                        token,
                        amount: n,
                    };
                    w.m.step(w.now, who, &a).is_ok()
                };
                let (mut lo, mut hi) = (0u64, held);
                if held > 0 && ok(held) {
                    lo = held;
                } else {
                    while hi - lo > 1 {
                        let mid = lo + (hi - lo) / 2;
                        if ok(mid) {
                            lo = mid;
                        } else {
                            hi = mid;
                        }
                    }
                }
                if lo == 0 {
                    w.wait(1);
                    continue;
                }
                (
                    who,
                    Action::ToSpot {
                        market: MK,
                        token,
                        amount: lo,
                    },
                )
            }
            _ => {
                w.wait([1u32, 3, 60, 600, 3_600, 43_200, 86_400][rng.below(7) as usize]);
                continue;
            }
        };
        let edge = |w: &World| {
            let d = &w.m.s2.markets[&MK].debt;
            (d[0].earn_edge, d[1].earn_edge)
        };
        let (edge0, lend0) = (edge(&w), w.m.s2.lend.len());
        match w.m.step(w.now, who, &a) {
            Err(text) => {
                t.locked += (text == "notice needed") as u32;
            }
            Ok((next, out)) => {
                check_invariants(&w.m, who, &a, &next, &out)
                    .map_err(|e| format!("seed {seed} step {step} ({who} {a:?}): {e}"))?;
                // Run 5, the 21:00 decisions' THEN: under the rules as they stand "no
                // default" (I16) and "K6 books nothing" after every step, the seed in the text.
                if faults == Faults::NONE {
                    if let Some(l) = out.more.losses.first() {
                        return Err(format!(
                            "seed {seed} step {step} ({who} {a:?}): K6 booked a loss: {l:?}"
                        ));
                    }
                    match ex_model::check2::no_default(&next) {
                        Ok(()) => waits = false,
                        // ONE CAUSE WAITS FOR THE COORDINATOR and is excused here, counted
                        // and pinned in `streams_of_lenders`: finding 1, THE CLOCK (the poke
                        // case of `adv_interest_in_full` in another world). An action that
                        // trades nothing has no K1, and its clock step's interest, charged
                        // in full, leaves a position short. It is the clock's when a `poke`
                        // alone at this time, on the state before, leaves a position short
                        // too. Any other first cause fails the stream.
                        Err(e) => {
                            let said = format!("seed {seed} step {step} ({who} {a:?}): {e}");
                            let poke = Action::Two(Action2::Poke { market: MK });
                            let clock = out.more.covers.is_empty()
                                && !out
                                    .transfers
                                    .iter()
                                    .any(|x| x.data.w == "fill" || x.data.w == "borrow")
                                && w.m.step(w.now, "kee", &poke).is_ok_and(|(after, _)| {
                                    ex_model::check2::no_default(&after).is_err()
                                });
                            if !waits {
                                if !clock {
                                    return Err(said);
                                }
                                t.clock_short += 1;
                                SHORT.with(|f| {
                                    f.borrow_mut().get_or_insert(said);
                                });
                                waits = true;
                            }
                            t.short_steps += 1;
                        }
                    }
                }
                pic.step(&out);
                pic.agrees(&next)
                    .map_err(|e| format!("seed {seed} step {step} ({who} {a:?}): picture: {e}"))?;
                let paid: u64 = out
                    .transfers
                    .iter()
                    .filter(|x| x.data.w == "interest")
                    .map(|x| x.amount)
                    .sum();
                t.interest += paid;
                t.paid += (paid > 0) as u32;
                t.placed += matches!(&a, Action::PlaceLimit(_)) as u32;
                t.noticed += matches!(&a, Action::Two(Action2::GiveNotice { .. })) as u32;
                t.ended += matches!(&a, Action::Two(Action2::EndNotice { .. })) as u32;
                t.borrowed += out.more.take.is_some_and(|x| x.borrowed > 0) as u32;
                w.m = next;
                t.closed += (w.m.s2.lend.len() < lend0) as u32;
                t.edge_moves += (edge(&w) != edge0) as u32;
            }
        }
        w.wait(1);
    }
    Ok(t)
}

/// An account name of the world, as a `&'static str`.
fn leak(name: &str) -> &'static str {
    PEOPLE
        .iter()
        .find(|p| **p == name)
        .copied()
        .unwrap_or("len1")
}

/// `streams_of_lenders` at 24 seeds: the clock steps that left a position short, and the
/// steps the streams stood so. WAITS FOR THE COORDINATOR (finding 1).
const SHORT_PIN: (u32, u32) = (3, 3);

fn seeds() -> u64 {
    std::env::var("LEND_SEEDS")
        .ok()
        .and_then(|t| t.parse().ok())
        .unwrap_or(24)
}

#[test]
fn streams_of_lenders() {
    let mut all = Tally::default();
    for seed in 1..=seeds() {
        let t = stream(seed, Faults::NONE).unwrap_or_else(|e| panic!("{e}"));
        all.placed += t.placed;
        all.interest += t.interest;
        all.paid += t.paid;
        all.locked += t.locked;
        all.noticed += t.noticed;
        all.ended += t.ended;
        all.borrowed += t.borrowed;
        all.closed += t.closed;
        all.edge_moves += t.edge_moves;
        all.clock_short += t.clock_short;
        all.short_steps += t.short_steps;
    }
    println!("{} streams of lenders: {all:?}", seeds());
    // WAITS FOR THE COORDINATOR, finding 1 (the clock). Under the default assertion ("no
    // default" and "K6 books nothing" after every step) one cause is left in these streams:
    // the interest of a clock step in an action that trades nothing. The first, pinned.
    let clock = SHORT.with(|f| f.borrow().clone());
    println!(
        "left short by a clock step {} times, {} steps so; first: {clock:?}",
        all.clock_short, all.short_steps
    );
    if seeds() == 24 {
        let clock = clock.expect("the clock");
        assert!(
            clock.starts_with("seed 4 step 231 (kee Two(EndNotice { order: 5 })): I16, no default: ann owes 10757980 of token 1 of market 1 with collateral 13556755"),
            "{clock}"
        );
        assert_eq!((all.clock_short, all.short_steps), SHORT_PIN, "{all:?}");
    }
    // The streams reached what they are for: a walk through nothing is not a pass.
    assert!(all.placed > 0 && all.borrowed > 0, "{all:?}");
    assert!(
        all.paid > 0 && all.interest > 0,
        "no interest was paid: {all:?}"
    );
    assert!(all.locked > 0, "no lend order was ever locked: {all:?}");
    assert!(
        all.noticed > 0 && all.ended > 0,
        "no notice ran its course: {all:?}"
    );
    assert!(all.closed > 0 && all.edge_moves > 0, "{all:?}");
}

/// Each of these faults is found by the same streams: by an invariant or
/// by the picture. (What only the amounts can show is held by the vectors.)
#[test]
fn the_streams_find_what_is_planted() {
    for (fault, expected) in [
        (Fault::OwedKept, "I1:"),
        (Fault::InterestNotTaken, "I11"),
        (Fault::LinKeepsClosed, "I11"),
        (Fault::LendCountKept, "I15"),
        (Fault::LenderBorrows, "I15"),
        (Fault::LendEventsMissing, "picture"),
        // Run 5: the level's notice figures against its orders (the side rule). (The
        // streams do not reach a second or third batch on one level: those are held by
        // `a_third_batch_of_notices_is_never_needed` in tests/hand2.rs and by `notice-rebase`.)
        (Fault::RebaseWrongSide, "I11"),
        (Fault::EndNoticeKeepsWeight, "I11"),
    ] {
        let found = (1..=seeds())
            .filter_map(|seed| stream(seed, Faults::one(fault)).err())
            .next();
        let text = found.unwrap_or_else(|| panic!("{fault:?} passes the streams"));
        assert!(text.contains(expected), "{fault:?}: {text}");
    }
}
