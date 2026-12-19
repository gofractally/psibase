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
    /// C4's bound (run 5, 22:30, B): the clock steps that charged less than was due, and the
    /// interest not charged.
    cut: u32,
    forgone: u64,
    /// Run 5, C of 21:50 (no thinning). `waited`: leavings of an order whose notice had
    /// ended that were accepted with nothing moved (event 18 for the order). Of the orders
    /// so kept: `left_late` left later, the longest kept `kept_most` seconds from its first
    /// such press, the most presses one took `presses_most`; `pending` were still kept at
    /// their stream's end.
    waited: u32,
    left_late: u32,
    kept_most: u32,
    presses_most: u32,
    pending: u32,
}

/// One stream. `Err`: the first step the invariants or the picture refuse.
fn stream(seed: u64, faults: Faults) -> Result<Tally, String> {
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
    // The orders kept past their notice's end: the time of the first press, the presses.
    let mut kept: std::collections::BTreeMap<u64, (u32, u32)> = Default::default();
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
                    // (Run 5, the coordinator's 22:30 decision, A and B: the clock's
                    // exception is gone. K1 follows the interest in every clock step and
                    // interest is not charged past what the weakest can pay.)
                    if let Err(e) = ex_model::check2::no_default(&next) {
                        return Err(format!("seed {seed} step {step} ({who} {a:?}): {e}"));
                    }
                    // And at the pool as it stands (run 5, rule 15's thing 3).
                    if let Err(e) = ex_model::check2::no_default_at(&next, true) {
                        return Err(format!("seed {seed} step {step} ({who} {a:?}): {e}"));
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
                t.cut += !out.more.forgone.is_empty() as u32;
                t.forgone += out.more.forgone.iter().map(|f| f.2).sum::<u64>();
                for e in &out.more.events {
                    if let ex_model::stage2::Event2::CoversFirst { action, order, .. } = e {
                        if *action >= 3 && next.notice_ended(*order) {
                            t.waited += 1;
                            kept.entry(*order).or_insert((w.now, 0)).1 += 1;
                        }
                    }
                }
                kept.retain(|order, (since, presses)| {
                    if next.s2.lend_orders.get(order).is_some_and(|lo| lo.sl > 0) {
                        return true;
                    }
                    t.left_late += 1;
                    t.kept_most = t.kept_most.max(w.now - *since);
                    t.presses_most = t.presses_most.max(*presses);
                    false
                });
                w.m = next;
                t.closed += (w.m.s2.lend.len() < lend0) as u32;
                t.edge_moves += (edge(&w) != edge0) as u32;
            }
        }
        w.wait(1);
    }
    t.pending = kept.len() as u32;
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
        all.cut += t.cut;
        all.forgone += t.forgone;
        all.closed += t.closed;
        all.edge_moves += t.edge_moves;
        all.waited += t.waited;
        all.left_late += t.left_late;
        all.kept_most = all.kept_most.max(t.kept_most);
        all.presses_most = all.presses_most.max(t.presses_most);
        all.pending += t.pending;
    }
    println!("{} streams of lenders: {all:?}", seeds());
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
        // Run 5, C of 21:50: the level's one notice figure against its orders.
        (Fault::EndNoticeKeepsWeight, "I11"),
        // A noticed order counted less than whole: the engine's thinner count forgoes
        // interest (C4b) that the checker, with its own count from the orders, sees due.
        (Fault::NoticeCountedLess, "I7"),
    ] {
        let found = (1..=seeds())
            .filter_map(|seed| stream(seed, Faults::one(fault)).err())
            .next();
        let text = found.unwrap_or_else(|| panic!("{fault:?} passes the streams"));
        assert!(text.contains(expected), "{fault:?}: {text}");
    }
}
