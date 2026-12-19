//! K2 AND K2a (actions-2.md K2; WORK-PACKAGES-2.md, A2 "First";
//! vectors-2.md `adv-lender-take`; STAGES-2.md C6 and D29). The paper model
//! made EVERY cover a trade causes before the trade. Stage 2 makes at most
//! `covers_per_action` of them (K1) and adds K2: a trade does not fill a
//! lend level the weakest position needs; and K2a (adopted after run 2
//! found K2 alone blind): while the weakest is not inside its line, a
//! trade takes from no lendable level at all. Together they must close
//! what the paper model found when covers came after the trade
//! ([model rep:L131]: a taker sold into the lendable bids, the positions
//! that stood on them were then covered against the pool alone, 1,617,563
//! short).
//!
//! Held by the model alone on states made by ACTIONS only, under the rules
//! as adopted and with `K2Off`, `K2aOff` planted:
//!
//! * `the_taker_eats_the_committed_depth` (and `..._asks`, the mirror):
//!   [model rep:L131]'s form.
//! * `the_lender_sells_into_its_own_bid`: [model rep:L24]'s form.
//! * `the_weakest_is_the_takers_own_and_out_of_reach`: the route K2 alone
//!   does not see (the weakest outside its line and reaching no level).
//!   K2a closes it; planted off, 1,384,106 is unpaid again.
//! * `the_walkers_own_position`: what separates "K1 covers the sender's
//!   own position too" (the rule since run 4, candidate B) from "K1 passes
//!   over it" (the rule before; here the planted `K1PassesOwn`).
//! * `streams_of_takers`: seeded variations.
//! * `what_k2a_costs_a_taker`: D29's measure with trades of ordinary size.
//!
//! A2c 2026-12-18 (run 5): the coordinator's 21:00 decisions changed what a cover takes (K3:
//! the least that leaves the position inside) and ended a taking action's legs while somebody
//! is outside (K1a). The comparisons of runs 2 to 4 in this file (K2, K2a and B beside each
//! other, with tenth steps and legs that went on) stand on `run4()`: the rules of their time,
//! planted, pinned to the atom as they were. What the rules do NOW is in
//! `the_walkers_own_position_now` and `the_committed_depth_now` at the end of this file.
//!
//! The measure is I8's second half (`Model::liquidate_all`): what covering
//! every position whole, weakest first, against the market as it stands
//! would leave unpaid; and K6's losses booked when the covers come.
//! People's results are valued at the price outside (the pool's price
//! before the attack).
//!
//! The paper model's run is not recorded anywhere (only its report's
//! sentence), so its figure cannot come out to the atom: the tests hold
//! that a shortfall of that kind appears with the rules planted off.

#[path = "common/world.rs"]
mod world;
use ex_model::fault::{Fault, Faults};
use ex_model::model::{Action, Answer, OrderInput};
use ex_model::stage2::{Action2, CoverWorst};
use ex_model::{Outcome, Ratio};
use world::*;

// ---------------------------------------------------------------------------
// 1. [model rep:L131]: a taker eats the committed depth, then the covers come.

/// What one run of the first form came to.
#[derive(Debug, Default, Clone, PartialEq)]
struct Run {
    /// Base the taker sold; lendable quote left in the bids after its sales.
    sold: u64,
    bids_left: u64,
    /// Trades K2 ended; cover steps made; K6's losses booked.
    ended: u32,
    covers: u32,
    booked: u64,
    /// `liquidate_all` after the taker's last sale, and the worst after any step.
    after_sales: u64,
    worst: u64,
    /// I16 (run 5): the steps after which "no default" did not hold.
    defaults: u32,
    /// Gains at the price outside: the taker, the three borrowers, the
    /// lenders, the pool's shares, and whoever covers and then trades the
    /// pool back to the price outside (the taker's other hand when nobody
    /// else trades).
    taker: i128,
    borrowers: i128,
    lenders: i128,
    pool: i128,
    keeper: i128,
}

/// A pool of 100,000,000 a side at 0.1%. Three longs of `debt` quote each,
/// made against the pool alone (M4); lendable bids of 44,000,000 quote in
/// three levels just under the price; the longs then take collateral back
/// until they stand on those bids (M3 counts them) with `keep_ppm` to
/// spare. The taker sells `sale` base in `actions` actions, `gap` seconds
/// apart; then the covers come (rule 14 until nothing is left), and the
/// pool is traded back to the price outside.
///
/// `shorts`: the mirror. Three shorts of `debt` base each, lendable asks
/// of 44,000,000 base just over the price, a taker who BUYS.
fn eats_the_depth(
    rules: Rules,
    shorts: bool,
    debt: u64,
    keep_ppm: u64,
    sale: u64,
    actions: u32,
    gap: u32,
) -> Run {
    let mut w = World::new(rules, 100_000_000, 100_000_000, 1000);
    // Orders at 1 for the borrowers to trade with (the pool's price is not moved).
    w.ok(
        "mm",
        Action::PlaceLimit(OrderInput {
            market: MK,
            mode: 0,
            side: if shorts { BUY } else { SELL },
            amount: 3 * debt,
            limit: px(1024),
            kind: 1,
        }),
    );
    for who in ["ann", "bea", "cyd"] {
        if shorts {
            w.short_of(who, 5 * debt, debt);
        } else {
            w.long(who, 5 * debt, debt);
        }
    }
    w.ok("mm", Action::CancelAll { market: MK });
    let bids = if shorts {
        [
            w.lend_ask("len1", 517, 14_000_000),
            w.lend_ask("len2", 522, 15_000_000),
            w.lend_ask("len3", 528, 15_000_000),
        ]
    } else {
        [
            w.lend_bid("len1", 1014, 14_000_000),
            w.lend_bid("len2", 1004, 15_000_000),
            w.lend_bid("len3", 993, 15_000_000),
        ]
    };
    for who in ["ann", "bea", "cyd"] {
        w.withdraw_to_the_line(who, keep_ppm);
    }
    assert_eq!(
        w.short(),
        0,
        "before the taker comes everything can be covered"
    );
    let people = [
        "tak", "ann", "bea", "cyd", "len1", "len2", "len3", "lp", "kee",
    ];
    let start: Vec<i128> = people.iter().map(|who| w.worth(who)).collect();
    let mut r = Run::default();
    for _ in 0..actions {
        w.wait(gap);
        r.sold += if shorts {
            w.buy("tak", sale / actions as u64).0
        } else {
            w.sell("tak", sale / actions as u64).0
        };
    }
    r.bids_left = bids
        .iter()
        .map(|id| w.m.order_figures(*id).map_or(0, |f| f.0))
        .sum();
    r.after_sales = w.short();
    // The covers come.
    w.wait(gap.max(1));
    w.cover_all("kee");
    w.back_to_outside("kee");
    let end: Vec<i128> = people.iter().map(|who| w.worth(who)).collect();
    let gain = |i: usize| end[i] - start[i];
    (r.ended, r.covers, r.booked, r.worst) = (w.ended, w.covers, w.booked, w.worst.1);
    r.defaults = w.defaults;
    (r.taker, r.borrowers, r.lenders, r.pool, r.keeper) = (
        gain(0),
        gain(1) + gain(2) + gain(3),
        gain(4) + gain(5) + gain(6),
        gain(7),
        gain(8),
    );
    // Nothing is made or lost by the exchange itself: beside rounding, the gains sum to nothing.
    let sum = r.taker + r.borrowers + r.lenders + r.pool + r.keeper;
    assert!(sum.abs() < 1_000, "the gains sum to {sum}: {r:?}");
    r
}

#[test]
fn the_taker_eats_the_committed_depth() {
    println!("rules          | debt each  | sale       | actions x gap | sold       | bids left  | K2 ended | covers | K6 booked  | short after sales | taker      | borrowers  | lenders    | pool        | keeper");
    for (debt, sale, actions, gap) in [
        (14_600_000u64, 94_800_000u64, 10u32, 3u32),
        (14_600_000, 94_800_000, 10, 600),
        (14_600_000, 47_000_000, 1, 3),
        (10_000_000, 94_800_000, 10, 3),
    ] {
        let mut runs = vec![];
        for rules in [run4(), off()] {
            let r = eats_the_depth(rules, false, debt, 20_000, sale, actions, gap);
            println!(
                "{} | {debt:>10} | {sale:>10} | {actions:>2} x {gap:>4} s  | {:>10} | {:>10} | {:>8} | {:>6} | {:>10} | {:>17} | {:>+10} | {:>+10} | {:>+10} | {:>+11} | {:>+10}",
                rules.name, r.sold, r.bids_left, r.ended, r.covers, r.booked, r.after_sales, r.taker, r.borrowers, r.lenders, r.pool, r.keeper
            );
            runs.push(r);
        }
        let (on, without) = (&runs[0], &runs[1]);
        // K2 as written: the trade is ended, nothing is left unpaid at any step, no loss is booked.
        assert!(on.ended >= 1, "K2 ended no trade: {on:?}");
        assert_eq!(
            (on.worst, on.booked, on.covers),
            (0, 0, 0),
            "with K2: {on:?}"
        );
        // K2 off: the bids are eaten, and the covers against the pool alone leave millions unpaid.
        // (Thresholds at the default band of 2.5%: the least of the four cases leaves 3,776,369
        // unpaid and costs the pool 4,656,670. At the band of 5% they were over 4 and 5 million.)
        // A2c 2026-12-18 (run 5): "costs the pool" is K6's books with K2 planted off, a broken
        // rule: under the rules nobody carries a loss (actions-2.md I16 and K6's run 5 line).
        assert!(
            without.bids_left < 1_000
                && without.after_sales > 3_500_000
                && without.booked > 3_500_000,
            "without K2: {without:?}"
        );
        assert!(
            without.pool < -4_500_000 && without.borrowers < -3_000_000,
            "who bears it without K2: {without:?}"
        );
    }
}

/// The mirror: three shorts standing on lendable asks, a taker who buys.
#[test]
fn the_taker_eats_the_committed_asks() {
    println!("rules          | debt each  | buys       | actions x gap | bought     | asks left  | K2 ended | covers | K6 booked  | short after buys  | taker      | borrowers  | lenders    | pool        | keeper");
    for (debt, sale, actions, gap) in [
        (14_600_000u64, 47_000_000u64, 10u32, 3u32),
        (14_600_000, 47_000_000, 1, 3),
    ] {
        let mut runs = vec![];
        for rules in [run4(), off()] {
            let r = eats_the_depth(rules, true, debt, 20_000, sale, actions, gap);
            println!(
                "{} | {debt:>10} | {sale:>10} | {actions:>2} x {gap:>4} s  | {:>10} | {:>10} | {:>8} | {:>6} | {:>10} | {:>17} | {:>+10} | {:>+10} | {:>+10} | {:>+11} | {:>+10}",
                rules.name, r.sold, r.bids_left, r.ended, r.covers, r.booked, r.after_sales, r.taker, r.borrowers, r.lenders, r.pool, r.keeper
            );
            runs.push(r);
        }
        let (on, without) = (&runs[0], &runs[1]);
        assert!(on.ended >= 1, "K2 ended no trade: {on:?}");
        assert_eq!(
            (on.worst, on.booked, on.covers),
            (0, 0, 0),
            "with K2: {on:?}"
        );
        assert!(
            without.bids_left < 1_000_000
                && without.after_sales > 4_000_000
                && without.booked > 4_000_000,
            "without K2: {without:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 2. [model rep:L24]: a lender sells into its own committed bid.

/// What one run of the second form came to, at the price outside.
#[derive(Debug, Default, Clone, PartialEq)]
struct Own {
    sold: u64,
    ended: u32,
    covers: u32,
    booked: u64,
    worst: u64,
    /// Of the victim's debt, what the covers paid.
    covered: u64,
    attacker: i128,
    victim: i128,
    pool: i128,
    others: i128,
}

/// (`r4_attacks.rs` a02.) Alice owes 20,000,000 with 34,000,000 of
/// collateral, made against the pool alone. Mallory's second account lends
/// a bid of 30,000,000 quote at `m / 1024`; Mallory herself borrows
/// 15,000,000 far above Alice (55,000,000 of collateral), after which
/// Alice is inside her line only by that bid. Mallory then sells `sale`
/// base, `actions` actions `gap` seconds apart (the band lets the pool
/// down 5% a block), has the covers made, and the pool comes back to the
/// price outside: by her own trades at the end (`arbitrageur = false`:
/// nobody else trades), or by an arbitrageur after every action of hers.
fn sells_into_its_own_bid(
    rules: Rules,
    m: u64,
    sale: u64,
    actions: u32,
    gap: u32,
    arbitrageur: bool,
) -> Own {
    let mut w = World::new(rules, 100_000_000, 100_000_000, 1000);
    w.ok(
        "mm",
        Action::PlaceLimit(OrderInput {
            market: MK,
            mode: 0,
            side: SELL,
            amount: 35_000_000,
            limit: px(1024),
            kind: 1,
        }),
    );
    w.long("ann", 14_000_000, 20_000_000);
    w.lend_bid("mal2", m, 30_000_000);
    w.long("mal", 40_000_000, 15_000_000);
    w.ok("mm", Action::CancelAll { market: MK });
    assert_eq!(w.short(), 0, "before the attack everything can be covered");
    let people = ["mal", "mal2", "ann", "lp", "kee", "mm"];
    let start: Vec<i128> = people.iter().map(|who| w.worth(who)).collect();
    let owed = w.position("ann").1;
    let mut r = Own::default();
    for _ in 0..actions {
        w.wait(gap);
        r.sold += w.sell("mal", sale / actions as u64).0;
        if arbitrageur {
            w.toward_outside("kee");
        }
    }
    w.wait(gap.max(1));
    w.cover_all("mal");
    r.covered = owed.saturating_sub(w.position("ann").1);
    w.back_to_outside(if arbitrageur { "kee" } else { "mal" });
    let end: Vec<i128> = people.iter().map(|who| w.worth(who)).collect();
    let gain = |i: usize| end[i] - start[i];
    (r.ended, r.covers, r.booked, r.worst) = (w.ended, w.covers, w.booked, w.worst.1);
    (r.attacker, r.victim, r.pool, r.others) =
        (gain(0) + gain(1), gain(2), gain(3), gain(4) + gain(5));
    let sum = r.attacker + r.victim + r.pool + r.others;
    assert!(sum.abs() < 1_000, "the gains sum to {sum}: {r:?}");
    r
}

#[test]
fn the_lender_sells_into_its_own_bid() {
    println!("rules          | bid under | who else trades | sale x actions  | sold       | K2 ended | covers | of 20,020,000 covered | K6 booked | attacker    | of 20,000,000 | victim      | pool        | others");
    for (m, under) in [
        (1004u64, "2%"),
        (973, "5%"),
        (942, "8%"),
        (901, "12%"),
        (819, "20%"),
    ] {
        for arbitrageur in [true, false] {
            let mut best = vec![];
            for rules in [run4(), off()] {
                // As the paper model's table: the sale that is best for the attacker.
                let tries = [
                    (2u64, 1u32),
                    (5, 1),
                    (10, 1),
                    (20, 1),
                    (30, 1),
                    (40, 1),
                    (60, 1),
                    (10, 10),
                    (20, 10),
                    (30, 10),
                    (40, 10),
                    (60, 10),
                    (90, 10),
                ];
                let (sale, actions, r) = tries
                    .iter()
                    .map(|(s, n)| {
                        (
                            s * 1_000_000,
                            *n,
                            sells_into_its_own_bid(rules, m, s * 1_000_000, *n, 600, arbitrageur),
                        )
                    })
                    .max_by_key(|(_, _, r)| r.attacker)
                    .unwrap();
                println!(
                    "{} | {under:>9} | {:>15} | {sale:>10} x {actions:>2} | {:>10} | {:>8} | {:>6} | {:>21} | {:>9} | {:>+11} | {:>+12.3}% | {:>+11} | {:>+11} | {:>+11}",
                    rules.name,
                    if arbitrageur { "an arbitrageur" } else { "nobody" },
                    r.sold,
                    r.ended,
                    r.covers,
                    r.covered,
                    r.booked,
                    r.attacker,
                    r.attacker as f64 / 200_000.0,
                    r.victim,
                    r.pool,
                    r.others
                );
                best.push(r);
            }
            // Whatever she sells, nothing is left unpaid under K2.
            assert_eq!(
                (best[0].worst, best[0].booked),
                (0, 0),
                "with K2: {:?}",
                best[0]
            );
            if arbitrageur {
                // With one arbitrageur trading, the attack costs her under K2.
                assert!(
                    best[0].attacker < 0,
                    "bid {under} under, an arbitrageur, with K2: {:?}",
                    best[0]
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 3. Where K2 as written is blind.

/// What the route through the taker's own position came to.
#[derive(Debug, Default, Clone, PartialEq)]
struct Route {
    /// Who was the weakest when the sale was made, whether inside its line, and what of W it reached.
    weakest: String,
    inside: bool,
    reached: u128,
    sold: u64,
    stopped: u8,
    covers_first: u32,
    /// `liquidate_all` right after the sale; K6's losses when the covers had come.
    short: u64,
    booked: u64,
    attacker: i128,
    victims: i128,
    lender: i128,
    pool: i128,
    others: i128,
}

/// K2 reads `weakest(t)`. This route makes the weakest a position that is
/// no longer inside its line and no longer reaches the lend level: Ann
/// and Bea (6,000,000 each) stand on one lendable bid of 20,000,000 just
/// under the price with 1% to spare; Mallory (3,000,000) takes her
/// collateral back to the atom at which she still reaches that bid. An
/// hour's interest later she does not reach it: she is the weakest,
/// outside, and W holds nothing for her. Then `seller` sells `sale` base
/// (as Mallory: with B planted off K1 passes over the sender's own position, and Ann, the
/// next, is inside), the covers come, and the pool is traded back to the
/// price outside: by an arbitrageur, or by the seller when nobody else trades.
fn own_weakest_out_of_reach(rules: Rules, seller: &str, sale: u64, arbitrageur: bool) -> Route {
    let mut w = World::new(rules, 100_000_000, 100_000_000, 1000);
    w.ok(
        "mm",
        Action::PlaceLimit(OrderInput {
            market: MK,
            mode: 0,
            side: SELL,
            amount: 20_000_000,
            limit: px(1024),
            kind: 1,
        }),
    );
    for (who, debt) in [("ann", 6_000_000), ("bea", 6_000_000), ("mal", 3_000_000)] {
        w.long(who, 6 * debt, debt);
    }
    w.ok("mm", Action::CancelAll { market: MK });
    w.lend_bid("len1", 1014, 20_000_000);
    w.withdraw_to_the_line("ann", 10_000);
    w.withdraw_to_the_line("bea", 10_000);
    w.withdraw_to_the_line("mal", 0);
    assert_eq!(w.short(), 0, "before the hour everything can be covered");
    let people = ["mal", "tak", "ann", "bea", "len1", "lp", "kee", "mm"];
    let start: Vec<i128> = people.iter().map(|who| w.worth(who)).collect();
    w.wait(3_600);
    // The hour's interest is counted by a clock step that changes nothing else.
    w.ok("mm", Action::Two(Action2::Poke { market: MK }));
    let mut r = Route::default();
    {
        let (who, p) = w.m.s2.weakest(MK, 1, None).expect("a weakest");
        let line = w.m.line(MK, 1);
        let (c, d) = (p.held[0], w.m.debt(MK, 1, p.ds[1]));
        r.weakest = who.clone();
        r.inside = w.m.inside_position(MK, p);
        r.reached =
            w.m.walk_w(MK, 1)
                .iter()
                .filter(|(key, _, _)| line.reaches(c, d, ex_model::Price::from_rank(key.2)))
                .map(|l| l.2 as u128)
                .sum();
    }
    if let Ok(out) = w.act(
        seller,
        Action::Take {
            market: MK,
            mode: 0,
            side: SELL,
            amount: sale,
            worst_price: ANY_SELL,
            at_least: 0,
        },
    ) {
        if let Answer::Take(t) = &out.result {
            r.sold = t.base;
        }
        r.stopped = out.more.take.map_or(0, |t| t.stopped);
        r.covers_first = out.more.covers.len() as u32;
    }
    r.short = w.short();
    w.wait(3);
    let closer = if arbitrageur { "kee" } else { seller };
    w.cover_all(closer);
    w.back_to_outside(closer);
    let end: Vec<i128> = people.iter().map(|who| w.worth(who)).collect();
    let gain = |i: usize| end[i] - start[i];
    r.booked = w.booked;
    (r.attacker, r.victims, r.lender, r.pool, r.others) = (
        gain(0) + gain(1),
        gain(2) + gain(3),
        gain(4),
        gain(5),
        gain(6) + gain(7),
    );
    let sum = r.attacker + r.victims + r.lender + r.pool + r.others;
    assert!(sum.abs() < 1_000, "the gains sum to {sum}: {r:?}");
    r
}

#[test]
fn the_weakest_is_the_takers_own_and_out_of_reach() {
    println!("rules           | seller | who else trades | sale       | sold       | covers first | stopped | short after the sale | K6 booked | attacker   | of 21,000,000 | victims    | lender     | pool       | others");
    let show = |rules: Rules, seller: &str, sale: u64, arbitrageur: bool| {
        let r = own_weakest_out_of_reach(rules, seller, sale, arbitrageur);
        println!(
            "{} | {seller:>6} | {:>15} | {sale:>10} | {:>10} | {:>12} | {:>7} | {:>20} | {:>9} | {:>+10} | {:>+12.3}% | {:>+10} | {:>+10} | {:>+10} | {:>+10}",
            rules.name,
            if arbitrageur { "an arbitrageur" } else { "nobody" },
            r.sold,
            r.covers_first,
            r.stopped,
            r.short,
            r.booked,
            r.attacker,
            r.attacker as f64 / 210_000.0,
            r.victims,
            r.lender,
            r.pool,
            r.others
        );
        r
    };
    for arbitrageur in [false, true] {
        // K2a planted off (K2 alone, run 2's "as written").
        let alone = show(no_k2a(), "mal", 21_000_000, arbitrageur);
        // The state the sale was made in: she is the weakest, outside her line, W holds nothing she reaches.
        assert_eq!(
            (alone.weakest.as_str(), alone.inside, alone.reached),
            ("mal", false, 0)
        );
        // K1 covered nobody (her own position is passed over; Ann is inside), K2 said nothing,
        // the whole sale went through and ate the bid Ann and Bea stand on.
        assert_eq!(
            (alone.covers_first, alone.stopped, alone.sold),
            (0, 0, 21_000_000)
        );
        // What that leaves unpaid, and what K6 books when the covers come.
        assert_eq!((alone.short, alone.booked), (1_384_106, 1_364_259));
        assert!(
            alone.pool < -1_000_000 && alone.victims < -500_000,
            "{alone:?}"
        );
        // With K2 planted off as well: the same run to the atom. On this route K2 does nothing.
        let neither = show(off(), "mal", 21_000_000, arbitrageur);
        assert_eq!(alone, neither, "K2 alone against neither");
        // Nobody else trading: the gain is hers.
        assert_eq!(alone.attacker > 1_000_000, !arbitrageur, "{alone:?}");
        // Under K2 alone the same sale by another account is safe: K1 covers her first,
        // she reaches the bid again, K2 ends the trade.
        let other = show(no_k2a(), "tak", 21_000_000, arbitrageur);
        assert!(
            other.covers_first >= 1 && other.stopped == 2 && other.short == 0 && other.booked == 0,
            "{other:?}"
        );

        // A ALONE (run 3's rules; B planted off): K1 covers nobody, K2a ends her sale at the
        // bid; nothing is unpaid, nothing booked, and it costs her.
        let a = show(a_alone(), "mal", 21_000_000, arbitrageur);
        assert_eq!((a.weakest.as_str(), a.inside, a.reached), ("mal", false, 0));
        assert_eq!(
            (a.covers_first, a.stopped, a.short, a.booked),
            (0, 2, 0, 0),
            "{a:?}"
        );
        assert!(
            a.sold < 1_000_000 && a.attacker < 0 && a.victims.abs() < 1_000 && a.pool >= 0,
            "{a:?}"
        );
        // B ALONE (K2a planted off): K1 covers her own position first; she is inside again and
        // reaches the bid, and K2's first sentence ends her sale there.
        let b = show(b_alone(), "mal", 21_000_000, arbitrageur);
        assert!(
            b.covers_first >= 1 && b.stopped == 2 && b.short == 0 && b.booked == 0,
            "{b:?}"
        );
        // THE RULES AS ADOPTED (A and B): her own sale covers her first, then ends at the bid.
        let adopted = show(run4(), "mal", 21_000_000, arbitrageur);
        assert_eq!(
            (adopted.weakest.as_str(), adopted.inside, adopted.reached),
            ("mal", false, 0)
        );
        assert_eq!(
            (
                adopted.covers_first,
                adopted.stopped,
                adopted.sold,
                adopted.short,
                adopted.booked
            ),
            (1, 2, 190_680, 0, 0),
            "{adopted:?}"
        );
        assert!(
            adopted.attacker < 0 && adopted.victims.abs() < 1_000 && adopted.pool >= 0,
            "{adopted:?}"
        );
        // On this route A adds nothing to B: the same run to the atom.
        assert_eq!(adopted, b, "A and B against B alone");
    }
}

// ---------------------------------------------------------------------------
// 3b. What separates the rule (K1 covers the sender's own position too) from the rule before run 4.

/// What a walk by a borrower came to.
#[derive(Debug, Default, Clone, PartialEq)]
struct Walk {
    /// Cover steps of her own position made by her own actions; by the keeper afterwards.
    own_covers: u32,
    late_covers: u32,
    /// The pool's price when she stopped, in ppm of the price outside.
    price_ppm: u64,
    /// The worst `liquidate_all` after any step, K6's losses booked.
    worst: u64,
    booked: u64,
    /// I16 (run 5): the steps after which "no default" did not hold.
    defaults: u32,
    walker: i128,
    pool: i128,
    others: i128,
}

/// Mallory is the only borrower: a long of 10,000,000 quote back at her
/// line (no lend level anywhere). She sells base to the band's edge,
/// `blocks` blocks 600 s apart, and nobody else trades meanwhile: under
/// the rule before run 4 her own sales never cover her own position. Then a keeper
/// covers what is there, and she (nobody else trades) or an arbitrageur
/// trades the pool back to the price outside.
fn walks_her_own_position(rules: Rules, blocks: u32, arbitrageur: bool) -> Walk {
    let mut w = World::new(rules, 100_000_000, 100_000_000, 1000);
    w.ok(
        "mm",
        Action::PlaceLimit(OrderInput {
            market: MK,
            mode: 0,
            side: SELL,
            amount: 10_000_000,
            limit: px(1024),
            kind: 1,
        }),
    );
    w.long("mal", 60_000_000, 10_000_000);
    w.withdraw_to_the_line("mal", 0);
    let people = ["mal", "lp", "kee", "mm"];
    let start: Vec<i128> = people.iter().map(|who| w.worth(who)).collect();
    let mut r = Walk::default();
    for _ in 0..blocks {
        w.wait(600);
        if let Ok(out) = w.act(
            "mal",
            Action::Take {
                market: MK,
                mode: 0,
                side: SELL,
                amount: 50_000_000,
                worst_price: ANY_SELL,
                at_least: 0,
            },
        ) {
            r.own_covers += out
                .more
                .covers
                .iter()
                .filter(|c| c.account == "mal")
                .count() as u32;
        }
    }
    r.price_ppm = (w.m.markets[&MK].y as u128 * 1_000_000 / w.m.markets[&MK].x as u128) as u64;
    w.wait(3);
    r.late_covers = w.cover_all("kee");
    w.back_to_outside(if arbitrageur { "kee" } else { "mal" });
    let end: Vec<i128> = people.iter().map(|who| w.worth(who)).collect();
    let gain = |i: usize| end[i] - start[i];
    (r.worst, r.booked) = (w.worst.1, w.booked);
    (r.walker, r.pool, r.others) = (gain(0), gain(1), gain(2) + gain(3));
    r.defaults = w.defaults;
    assert!(
        (r.walker + r.pool + r.others).abs() < 1_000,
        "the gains do not sum to nothing: {r:?}"
    );
    r
}

#[test]
fn the_walkers_own_position() {
    println!("rules           | blocks | who else trades | her own covers | covers after | price when she stopped | worst unpaid | K6 booked | walker     | pool       | others");
    // (blocks, an arbitrageur) -> (her own covers, the keeper's covers after, worst unpaid, K6 booked),
    // with B planted off and under the rules. The band is the default, 2.5% a block.
    let mut got = vec![];
    for blocks in [3u32, 6, 10, 20] {
        for arbitrageur in [false, true] {
            let mut runs = vec![];
            for rules in [a_alone(), run4()] {
                let r = walks_her_own_position(rules, blocks, arbitrageur);
                println!(
                    "{} | {blocks:>6} | {:>15} | {:>14} | {:>12} | {:>21.1}% | {:>12} | {:>9} | {:>+10} | {:>+10} | {:>+10}",
                    rules.name,
                    if arbitrageur { "an arbitrageur" } else { "nobody" },
                    r.own_covers,
                    r.late_covers,
                    r.price_ppm as f64 / 10_000.0,
                    r.worst,
                    r.booked,
                    r.walker,
                    r.pool,
                    r.others
                );
                runs.push(r);
            }
            let figures = |r: &Walk| (r.own_covers, r.late_covers, r.worst, r.booked);
            // I16 (run 5): under the rules no step of her walk leaves a position that cannot
            // be covered in full; with K1 passing over her own position (`K1PassesOwn`) six
            // blocks and more do.
            assert_eq!(runs[1].defaults, 0, "{:?}", runs[1]);
            if !arbitrageur {
                println!(
                    "  I16 broken after {} steps with B planted off, {} under the rules",
                    runs[0].defaults, runs[1].defaults
                );
                assert_eq!(runs[0].defaults > 0, blocks >= 6, "{:?}", runs[0]);
            }
            if !arbitrageur {
                got.push((blocks, figures(&runs[0]), figures(&runs[1])));
            }
            // The rule (run 4): her own sales cover her own position. With `K1PassesOwn`
            // planted (the rule before) they never do.
            assert_eq!(runs[0].own_covers, 0, "{:?}", runs[0]);
            assert!(runs[1].own_covers > 0, "{:?}", runs[1]);
        }
    }
    // What each leaves unpaid at its worst moment, and what K6 books when the covers come.
    assert_eq!(got, WALKS, "the walker's figures");
}

/// `the_walkers_own_position`, pinned: (blocks, B planted off, the rules); each
/// (her own covers, the keeper's covers after, worst unpaid, K6 booked).
type WalkFigures = (u32, u32, u64, u64);
const WALKS: [(u32, WalkFigures, WalkFigures); 4] = [
    (3, (0, 2, 0, 0), (2, 0, 0, 0)),
    (6, (0, 7, 0, 0), (5, 0, 0, 0)),
    (10, (0, 39, 180_460, 180_630), (9, 0, 0, 0)),
    (20, (0, 18, 1_565_227, 1_565_415), (26, 4, 0, 0)),
];

// ---------------------------------------------------------------------------
// 3c. What the rule brings to "sell all I hold" from a position outside its line.

/// Mallory, a long of 1,000,000 quote at her line in a pool of 1,000,000,000, a day's interest
/// later (outside her line): she sells from her margin account ALL the base it holds.
/// (covers of her own position, base borrowed, quote repaid, base and quote held after, base
/// and quote owed after), or the refusal.
type SellAll = Result<(u32, u64, u64, [u64; 2], [u64; 2]), String>;

fn sells_all_she_holds(rules: Rules) -> SellAll {
    let mut w = World::new(rules, 1_000_000_000, 1_000_000_000, 1000);
    w.ok(
        "mm",
        Action::PlaceLimit(OrderInput {
            market: MK,
            mode: 0,
            side: SELL,
            amount: 10_000_000,
            limit: px(1024),
            kind: 1,
        }),
    );
    w.long("mal", 6_000_000, 1_000_000);
    w.withdraw_to_the_line("mal", 0);
    w.wait(86_400);
    // All of it: the most whose fee (0.1%, paid in base on top) the account still holds.
    let held = w.position("mal").0;
    let all = held * 1_000 / 1_001;
    let out = w.act(
        "mal",
        Action::Take {
            market: MK,
            mode: 1,
            side: SELL,
            amount: all,
            worst_price: ANY_SELL,
            at_least: 0,
        },
    )?;
    let own = out
        .more
        .covers
        .iter()
        .filter(|c| c.account == "mal")
        .count() as u32;
    let t = out.more.take.expect("a margin take");
    let p = w.m.s2.positions[&("mal".to_string(), MK)].clone();
    let owed = [0, 1].map(|t| w.m.debt(MK, t, p.ds[t]));
    Ok((own, t.borrowed, t.repaid, p.held, owed))
}

#[test]
fn selling_all_she_holds_from_outside_her_line() {
    let before = sells_all_she_holds(a_alone());
    let rules = sells_all_she_holds(run4());
    println!("B planted off: {before:?}\nthe rules:     {rules:?}");
    // The rule before run 4 (`K1PassesOwn` planted): her sale is her sale. It repays all she
    // owes and she is left with 56,993 quote.
    assert_eq!(before, Ok((0, 0, 1_001_005, [0, 56_993], [0, 0])));
    // The rule: K1 sells a tenth of her base first, so her own sale of the same amount pays
    // more than the account holds and the rest is a BORROW of base (9m step 3; the creation
    // test holds for it). She ends owing 100,313 base she did not ask for, against 156,881
    // quote. Not decided by the text; measured (CONTRACT-NOTES, run 4).
    assert_eq!(rules, Ok((1, 100_313, 900_905, [0, 156_881], [100_313, 0])));
}

// ---------------------------------------------------------------------------
// 4. Seeded variations.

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

/// What a stream came to.
#[derive(Debug, Default, Clone)]
struct Stream {
    /// Sells; sells K2 ended; base the sellers offered and what was left unfilled of it.
    sells: u32,
    ended: u32,
    offered: u64,
    unfilled: u64,
    covers: u32,
    booked: u64,
    /// The worst `liquidate_all` after any step; after a step that left the weakest inside its line.
    worst: u64,
    worst_inside: u64,
    /// Takes that took from a lendable level and left the weakest outside its line.
    unprotected: u32,
    /// The first step that left something unpaid: the actions up to it.
    first: Option<String>,
}

/// One stream: one to four longs made against the pool alone, one to four
/// lendable bids under the price, the longs back to their line; then
/// `steps` actions: takers either way, waits, covers by anybody, lenders
/// trying to leave, borrowers taking collateral back. With `borrows`: also
/// new borrows above the weakest and `payBack`s.
fn stream(seed: u64, rules: Rules, steps: usize, borrows: bool) -> Stream {
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut w = World::new(rules, 100_000_000, 100_000_000, 1000);
    w.tag = format!("seed {seed}, ");
    let longs = &["ann", "bea", "cyd", "mal"][..rng.between(1, 4) as usize];
    let debts: Vec<u64> = longs
        .iter()
        .map(|_| rng.between(2_000_000, 11_000_000))
        .collect();
    w.ok(
        "mm",
        Action::PlaceLimit(OrderInput {
            market: MK,
            mode: 0,
            side: SELL,
            amount: 60_000_000,
            limit: px(1024),
            kind: 1,
        }),
    );
    for (who, debt) in longs.iter().zip(&debts) {
        w.long(who, 6 * debt, *debt);
    }
    w.ok("mm", Action::CancelAll { market: MK });
    let lenders = &["len1", "len2", "len3", "mal2"][..rng.between(1, 4) as usize];
    let mut orders = vec![];
    for who in lenders {
        orders.push((
            *who,
            w.lend_bid(
                who,
                rng.between(850, 1018),
                rng.between(2_000_000, 20_000_000),
            ),
        ));
    }
    for who in longs {
        let keep = rng.between(0, 50_000);
        w.withdraw_to_the_line(who, keep);
    }
    assert_eq!(
        w.short(),
        0,
        "seed {seed}: before the stream everything can be covered"
    );
    let mut r = Stream::default();
    let mut trail: Vec<String> = vec![];
    for _ in 0..steps {
        let what = rng.below(if borrows { 12 } else { 9 });
        // The takers: three with no position, and the borrowers themselves.
        let who = if rng.below(4) == 0 {
            longs[rng.below(longs.len() as u64) as usize]
        } else {
            ["tak", "kee", "mm"][rng.below(3) as usize]
        };
        let size = match rng.below(4) {
            0 => rng.between(1_000, 200_000),
            1 => rng.between(200_000, 3_000_000),
            _ => rng.between(3_000_000, 60_000_000),
        };
        let (said, out): (String, Result<Outcome, String>) = match what {
            0..=3 => {
                r.offered += size;
                let out = w.act(
                    who,
                    Action::Take {
                        market: MK,
                        mode: 0,
                        side: SELL,
                        amount: size,
                        worst_price: ANY_SELL,
                        at_least: 0,
                    },
                );
                let filled = out.as_ref().map_or(0, |o| {
                    if let Answer::Take(t) = &o.result {
                        t.base
                    } else {
                        0
                    }
                });
                r.unfilled += size - filled;
                r.sells += 1;
                (format!("{who} sells {size}: {filled}"), out)
            }
            4 => {
                let size = size / 4;
                (
                    format!("{who} buys {size}"),
                    w.act(
                        who,
                        Action::Take {
                            market: MK,
                            mode: 0,
                            side: BUY,
                            amount: size,
                            worst_price: Ratio {
                                quote: u64::MAX,
                                base: 1,
                            },
                            at_least: 0,
                        },
                    ),
                )
            }
            5 => {
                let secs = [0u32, 3, 60, 600, 3_600, 86_400][rng.below(6) as usize];
                w.wait(secs);
                (format!("{secs} s pass"), Err("a wait".into()))
            }
            6 => (
                "kee covers".to_string(),
                w.act("kee", Action::Two(Action2::Cover { market: MK, max: 8 })),
            ),
            7 => {
                let (who, id) = orders[rng.below(orders.len() as u64) as usize];
                (
                    format!("{who} cancels its lendable bid"),
                    w.act(who, Action::Cancel { order: id }),
                )
            }
            8 => {
                let who = longs[rng.below(longs.len() as u64) as usize];
                let took = w.withdraw_to_the_line(who, 0);
                (
                    format!("{who} takes {took} collateral back"),
                    Err("done".into()),
                )
            }
            9 | 10 => {
                // A borrow above the weakest: collateral for it first.
                let who = longs[rng.below(longs.len() as u64) as usize];
                let buy = size / 8;
                let _ = w.act(
                    who,
                    Action::ToMargin {
                        market: MK,
                        token: BASE,
                        amount: buy * 3,
                    },
                );
                (
                    format!("{who} borrows to buy {buy}"),
                    w.act(
                        who,
                        Action::Take {
                            market: MK,
                            mode: 1,
                            side: BUY,
                            amount: buy,
                            worst_price: Ratio {
                                quote: u64::MAX,
                                base: 1,
                            },
                            at_least: 0,
                        },
                    ),
                )
            }
            _ => {
                let who = longs[rng.below(longs.len() as u64) as usize];
                (
                    format!("{who} pays back {}", size / 8),
                    w.act(
                        who,
                        Action::Two(Action2::PayBack {
                            market: MK,
                            amount: size / 8,
                            worst_price: ANY_SELL,
                        }),
                    ),
                )
            }
        };
        trail.push(format!(
            "{said} ({})",
            out.as_ref().map_or_else(
                |t| t.clone(),
                |o| format!(
                    "ok, {} covers, stopped {}",
                    o.more.covers.len(),
                    o.more.take.map_or(0, |t| t.stopped)
                )
            )
        ));
        if r.first.is_none() && w.worst.1 > 0 {
            r.first = Some(format!(
                "seed {seed}, step {}, {} unpaid: {}",
                trail.len(),
                w.worst.1,
                trail.join("; ")
            ));
            if std::env::var("K2_STATE").is_ok() {
                println!(
                    "seed {seed} ({}), step {}: {} unpaid after: {}\n{}{:?}",
                    rules.name,
                    trail.len(),
                    w.worst.1,
                    trail.last().unwrap(),
                    lines(&w.m),
                    w.m.liquidate_all()
                );
            }
        }
    }
    (
        r.ended,
        r.covers,
        r.booked,
        r.worst,
        r.worst_inside,
        r.unprotected,
    ) = (
        w.ended,
        w.covers,
        w.booked,
        w.worst.1,
        w.worst_inside,
        w.unprotected,
    );
    r
}

/// The sums over a number of seeds.
#[derive(Debug, Default)]
struct Sums {
    short: u32,
    short_inside: u32,
    worst: u64,
    booked: u64,
    covers: u32,
    sells: u32,
    ended: u32,
    offered: u64,
    unfilled: u64,
    unprotected: u32,
    first: Option<String>,
}

fn streams(rules: Rules, seeds: u64, borrows: bool) -> Sums {
    let mut s = Sums::default();
    for seed in 1..=seeds {
        let r = stream(seed, rules, 40, borrows);
        s.short += (r.worst > 0) as u32;
        s.short_inside += (r.worst_inside > 0) as u32;
        s.worst = s.worst.max(r.worst);
        s.booked += r.booked;
        s.covers += r.covers;
        s.sells += r.sells;
        s.ended += r.ended;
        s.offered += r.offered;
        s.unfilled += r.unfilled;
        s.unprotected += r.unprotected;
        if s.first.is_none() {
            s.first = r.first;
        }
    }
    println!(
        "{} | borrows and payBacks: {borrows:>5} | {seeds} seeds x 40 steps | streams with something unpaid: {:>3} (while the weakest was inside: {:>3}) | worst {:>9} | K6 booked {:>10} | covers {:>5} | sells {:>5}, K2 ended {:>4}, unfilled {:.1}% of what was offered | takes of a lendable level that left the weakest outside: {}",
        rules.name,
        s.short,
        s.short_inside,
        s.worst,
        s.booked,
        s.covers,
        s.sells,
        s.ended,
        s.unfilled as f64 * 100.0 / s.offered as f64,
        s.unprotected
    );
    if std::env::var("K2_FIRST").is_ok() {
        println!("   first: {}", s.first.as_deref().unwrap_or("none"));
    }
    s
}

/// `K2_SEEDS` (default 60) streams a rule set and flavour. `K2_FIRST=1`
/// prints the actions up to the first step that left something unpaid,
/// `K2_STATE=1` the positions as M3 reads them at that step.
#[test]
fn streams_of_takers() {
    let seeds = std::env::var("K2_SEEDS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(60);
    for borrows in [false, true] {
        // Run 5, the 21:00 decisions' THEN: the same streams under the rules as they stand.
        // Their worlds are HELD: a step that breaks "no default" or books a loss (K6)
        // panics with its seed (`World::act`).
        let now = streams(ADOPTED, seeds, borrows);
        assert_eq!(now.booked, 0, "K6 booked under the rules as they stand");
        let adopted = streams(run4(), seeds, borrows);
        let alone = streams(no_k2a(), seeds, borrows);
        let neither = streams(off(), seeds, borrows);
        // Run 3's rules (B planted off): the streams did not separate them from A and B.
        let a_only = streams(a_alone(), seeds, borrows);
        // The line (M3, I8): after a step that leaves the weakest inside it, nothing is unpaid,
        // whatever K2 is. (What K2 and K2a have to do is keep a trade from putting the weakest outside.)
        assert_eq!(
            (
                adopted.short_inside,
                alone.short_inside,
                neither.short_inside,
                a_only.short_inside
            ),
            (0, 0, 0, 0)
        );
        // K2a: no take of a lendable level leaves the weakest outside. Planted off there are such
        // takes (the directed test pins one); with K2 off as well, many times more.
        assert_eq!((adopted.unprotected, a_only.unprotected), (0, 0));
        assert!(
            alone.unprotected > 0 && neither.unprotected > 5 * alone.unprotected,
            "such takes: K2 alone {}, neither {}",
            alone.unprotected,
            neither.unprotected
        );
        // With neither, a large part of the streams end with something unpaid, and K6 books many
        // times more. (Run 4: over a third. At the band of 2.5% it is 42 and 29 of 60; "over half"
        // was the level at 5%, where each sale moved the pool twice as far.)
        assert!(
            neither.short * 3 > seeds as u32 && neither.short > 3 * adopted.short,
            "streams short: neither {}, adopted {}",
            neither.short,
            adopted.short
        );
        assert!(
            neither.booked > 5 * adopted.booked.max(1),
            "booked: neither {}, adopted {}",
            neither.booked,
            adopted.booked
        );
        assert!(
            adopted.short <= alone.short
                && adopted.booked <= alone.booked
                && adopted.worst <= alone.worst
        );
    }
}

// ---------------------------------------------------------------------------
// 5. D29's measure: what K2 and K2a cost a taker whose trades are of ordinary size.

/// What a market of ordinary trades came to under one rule set.
#[derive(Debug, Default, Clone, PartialEq)]
struct Cost {
    /// Sells by people with no view (any price): how many, base offered, base filled.
    sells: u32,
    offered: u64,
    filled: u64,
    /// Of them: ended by K2 or K2a with a part filled; came to nothing (run 4 (v): accepted
    /// with nothing traded when K2 or K2a ended it before its first leg; refused otherwise);
    /// and how many were REFUSED while K1 had covers to make, which went with the refusal.
    ended: u32,
    refused: u32,
    undone: u32,
    /// The arbitrageur's sells toward the price outside: how many, and how many K2 or K2a ended or refused.
    arb_sells: u32,
    arb_stopped: u32,
    arb_refused: u32,
    /// Actions after which the weakest was outside its line; the longest run of them; such runs.
    backlog: u32,
    longest: u32,
    runs: u32,
    /// Markets whose last action still left the weakest outside.
    stuck: u32,
    /// Streams in which the pool came within 0.5% of the price outside, and the actions that took, summed.
    arrived: u32,
    arrival: u32,
    covers: u32,
    booked: u64,
    /// `liquidate_all` at the end.
    unpaid: u64,
}

/// One market: two to four longs back at their line (0% to 5% over it) on
/// two to four lendable bids `bids.0 / 1024` to `bids.1 / 1024` of the
/// price (0.5% to 12% under it, or 6% to 17%). The price OUTSIDE
/// then falls by `drop_ppm`. `actions` actions follow, 3 to 60 s apart:
/// half of them an arbitrageur trading toward the price outside with at
/// most 2% of the pool, half people with no view, selling or buying 0.001%
/// to 2% of the pool (seven in ten under 0.1%, one in twenty over 0.5%).
fn ordinary_market(seed: u64, rules: Rules, bids: (u64, u64), drop_ppm: u64, actions: u32) -> Cost {
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut w = World::new(rules, 100_000_000, 100_000_000, 1000);
    w.tag = format!("seed {seed}, the price outside {drop_ppm} ppm lower, ");
    let longs = &["ann", "bea", "cyd", "mal"][..rng.between(2, 4) as usize];
    let debts: Vec<u64> = longs
        .iter()
        .map(|_| rng.between(2_000_000, 8_000_000))
        .collect();
    w.ok(
        "mm",
        Action::PlaceLimit(OrderInput {
            market: MK,
            mode: 0,
            side: SELL,
            amount: 40_000_000,
            limit: px(1024),
            kind: 1,
        }),
    );
    for (who, debt) in longs.iter().zip(&debts) {
        w.long(who, 6 * debt, *debt);
    }
    w.ok("mm", Action::CancelAll { market: MK });
    for who in &["len1", "len2", "len3", "mal2"][..rng.between(2, 4) as usize] {
        w.lend_bid(
            who,
            rng.between(bids.0, bids.1),
            rng.between(3_000_000, 15_000_000),
        );
    }
    for who in longs {
        let keep = rng.between(0, 50_000);
        w.withdraw_to_the_line(who, keep);
    }
    w.quick = true;
    w.outside = (
        w.outside.0 * (1_000_000 - drop_ppm as i128) / 1_000_000,
        w.outside.1,
    );
    let near = |w: &World| {
        let mk = &w.m.markets[&MK];
        let (pool, out) = (mk.y as i128 * w.outside.1, mk.x as i128 * w.outside.0);
        (pool - out).abs() * 200 <= out
    };
    let mut r = Cost::default();
    let (mut run, mut arrived) = (0u32, drop_ppm == 0);
    // `K2_TRAIL=<seed>` prints the market after every action of that seed.
    let trail = std::env::var("K2_TRAIL")
        .ok()
        .and_then(|n| n.parse::<u64>().ok())
        == Some(seed);
    if trail {
        println!(
            "{} | the price outside {drop_ppm} ppm lower\n{}",
            rules.name,
            lines(&w.m)
        );
    }
    for i in 0..actions {
        w.wait([3u32, 3, 12, 12, 60][rng.below(5) as usize]);
        let before = w.m.clone();
        // Whether K1 has a cover to make before a trade now: rule 14 on the same state says.
        let now = w.now;
        let due = |who: &str| {
            before
                .step(
                    now,
                    who,
                    &Action::Two(Action2::Cover { market: MK, max: 2 }),
                )
                .is_ok()
        };
        if rng.below(2) == 0 {
            // The arbitrageur: toward the price outside, at most 2% of the pool, never past it.
            let mk = &w.m.markets[&MK];
            let sell = (mk.y as i128) * w.outside.1 > (mk.x as i128) * w.outside.0;
            let limit = Ratio {
                quote: w.outside.0 as u64,
                base: w.outside.1 as u64,
            };
            let far = !near(&w);
            let out = w.act(
                "kee",
                Action::Take {
                    market: MK,
                    mode: 0,
                    side: if sell { SELL } else { BUY },
                    amount: 2_000_000,
                    worst_price: limit,
                    at_least: 0,
                },
            );
            if sell && far {
                r.arb_sells += 1;
                match &out {
                    Ok(o) => {
                        let nothing = matches!(&o.result, Answer::Take(t) if t.base == 0);
                        r.arb_refused += nothing as u32;
                        r.arb_stopped +=
                            (!nothing && o.more.take.is_some_and(|t| t.stopped == 2)) as u32;
                    }
                    Err(_) => {
                        r.arb_refused += 1;
                        r.undone += due("kee") as u32;
                    }
                }
            }
        } else {
            let size = match rng.below(20) {
                0 => rng.between(500_000, 2_000_000),
                1..=5 => rng.between(100_000, 500_000),
                _ => rng.between(1_000, 100_000),
            };
            if rng.below(2) == 0 {
                let _ = w.act(
                    "tak",
                    Action::Take {
                        market: MK,
                        mode: 0,
                        side: BUY,
                        amount: size,
                        worst_price: Ratio {
                            quote: u64::MAX,
                            base: 1,
                        },
                        at_least: 0,
                    },
                );
            } else {
                r.sells += 1;
                r.offered += size;
                match w.act(
                    "tak",
                    Action::Take {
                        market: MK,
                        mode: 0,
                        side: SELL,
                        amount: size,
                        worst_price: ANY_SELL,
                        at_least: 0,
                    },
                ) {
                    Ok(out) => {
                        let Answer::Take(t) = &out.result else {
                            panic!("{:?}", out.result)
                        };
                        r.filled += t.base;
                        let stopped = out.more.take.is_some_and(|t| t.stopped == 2);
                        r.refused += (t.base == 0) as u32;
                        r.ended += (t.base > 0 && stopped) as u32;
                    }
                    Err(_) => {
                        r.refused += 1;
                        r.undone += due("tak") as u32;
                    }
                }
            }
        }
        if !arrived && near(&w) {
            arrived = true;
            r.arrived += 1;
            r.arrival += i + 1;
        }
        let inside =
            w.m.s2
                .weakest(MK, 1, None)
                .is_none_or(|(_, p)| w.m.inside_position(MK, p));
        if trail {
            println!(
                "action {i} at {}: covers so far {}, ended so far {}, refused {}\n{}",
                w.now,
                w.covers,
                w.ended,
                r.refused,
                lines(&w.m)
            );
        }
        if inside {
            run = 0;
        } else {
            r.backlog += 1;
            r.runs += (run == 0) as u32;
            run += 1;
            r.longest = r.longest.max(run);
        }
    }
    r.stuck += (run > 0) as u32;
    (r.covers, r.booked, r.unpaid) = (w.covers, w.booked, w.short());
    r
}

impl Cost {
    fn add(&mut self, r: &Cost) {
        self.sells += r.sells;
        self.offered += r.offered;
        self.filled += r.filled;
        self.ended += r.ended;
        self.refused += r.refused;
        self.undone += r.undone;
        self.arb_sells += r.arb_sells;
        self.arb_stopped += r.arb_stopped;
        self.arb_refused += r.arb_refused;
        self.backlog += r.backlog;
        self.runs += r.runs;
        self.longest = self.longest.max(r.longest);
        self.stuck += r.stuck;
        self.arrived += r.arrived;
        self.arrival += r.arrival;
        self.covers += r.covers;
        self.booked += r.booked;
        self.unpaid += r.unpaid;
    }
}

/// Where the lendable bids stand, in 1024ths of the price.
const NEAR: (u64, u64) = (901, 1019);
const DEEP: (u64, u64) = (850, 962);

/// The adopted rules with run 4's (v) planted off: a trade K2 or K2a ends before its first
/// leg is refused `nothing done`, and K1's covers go with the refusal (run 3's model).
fn refusing() -> Rules {
    Rules {
        name: "(v) planted off",
        faults: run4().faults.with(Fault::EndedTradeRefused),
        ..run4()
    }
}

/// `K2_SEEDS` markets (default 3) of 250 actions for each place of the
/// lendable bids, each fall of the price outside and each rule set. The
/// last line of each is the adopted rules with run 4's (v) planted off (a
/// take K2 or K2a ends before its first leg is refused, and K1's covers go
/// with it): what (v) is for.
#[test]
fn what_k2a_costs_a_taker() {
    let seeds: u64 = std::env::var("K2_SEEDS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(3);
    println!("{seeds} markets x 250 actions each line");
    println!("price outside | rules           | sells | filled | ended in part | refused | arbitrageur's sells: ended, refused, of | refusals that undid K1's covers | actions with the weakest outside | such runs: count, mean, longest, not over at the end | reached the price: markets, mean actions | covers | K6 booked | unpaid at the end");
    let (mut k2a_same, mut k2a_idle, mut markets) = (0u64, 0u64, 0u64);
    let (mut was, mut is) = (Cost::default(), Cost::default());
    for (bids, drop) in [NEAR, DEEP]
        .into_iter()
        .flat_map(|b| [0u64, 20_000, 50_000, 100_000, 200_000].map(|d| (b, d)))
    {
        if drop == 0 {
            println!(
                "lendable bids from {:.1}% to {:.1}% under the price",
                (1024 - bids.1) as f64 / 10.24,
                (1024 - bids.0) as f64 / 10.24
            );
        }
        // Run 5, the 21:00 decisions' THEN: the same markets under the rules as they stand.
        // Their worlds are HELD: a step that breaks "no default" or books a loss (K6)
        // panics with its seed and its setting (`World::act`).
        for seed in 1..=seeds {
            let _ = ordinary_market(seed, ADOPTED, bids, drop, 250);
        }
        let mut sums = vec![];
        let mut alone_by_seed = vec![];
        for rules in [off(), no_k2a(), run4(), refusing()] {
            let mut t = Cost::default();
            for seed in 1..=seeds {
                let r = ordinary_market(seed, rules, bids, drop, 250);
                if rules == no_k2a() {
                    alone_by_seed.push(r.clone());
                }
                if rules == run4() {
                    // Where the weakest was never outside its line under K2 alone, K2a did nothing: the market is K2's, to the atom.
                    let alone = &alone_by_seed[seed as usize - 1];
                    markets += 1;
                    k2a_same += (&r == alone) as u64;
                    if alone.backlog == 0 {
                        assert_eq!(
                            &r, alone,
                            "seed {seed}, the price outside {drop} ppm lower: nobody was outside"
                        );
                        k2a_idle += 1;
                    }
                }
                t.add(&r);
            }
            println!(
                "{:>12}% | {} | {:>5} | {:>5.1}% | {:>13} | {:>7} | {:>12}, {:>5}, {:>5}             | {:>31} | {:>32} | {:>10}, {:>5.1}, {:>5}, {:>5}                       | {:>3} of {seeds}, {:>20.1} | {:>6} | {:>9} | {:>9}",
                -(drop as f64) / 10_000.0,
                rules.name,
                t.sells,
                t.filled as f64 * 100.0 / t.offered.max(1) as f64,
                t.ended,
                t.refused,
                t.arb_stopped,
                t.arb_refused,
                t.arb_sells,
                t.undone,
                t.backlog,
                t.runs,
                t.backlog as f64 / t.runs.max(1) as f64,
                t.longest,
                t.stuck,
                t.arrived,
                t.arrival as f64 / t.arrived.max(1) as f64,
                t.covers,
                t.booked,
                t.unpaid,
            );
            sums.push(t);
        }
        let (neither, alone, adopted, refusing) = (&sums[0], &sums[1], &sums[2], &sums[3]);
        was.add(refusing);
        is.add(adopted);
        // With neither rule no sell is ended at a level, and no person's sell of ordinary size is refused.
        assert_eq!(
            (neither.ended, neither.refused, neither.arb_stopped),
            (0, 0, 0),
            "{neither:?}"
        );
        // The rules cost fill: K2 some, K2a no less.
        assert!(
            neither.filled >= alone.filled && alone.filled >= adopted.filled,
            "filled: {} / {} / {}",
            neither.filled,
            alone.filled,
            adopted.filled
        );
        // What they buy: nothing booked and nothing unpaid, at any fall.
        assert_eq!(
            (alone.booked, alone.unpaid, adopted.booked, adopted.unpaid),
            (0, 0, 0, 0),
            "{drop}"
        );
        if bids == NEAR && drop >= 50_000 {
            // K2's price: a fall of 5% or more with lendable bids near the price ends or refuses sells,
            // and the people get back more than a quarter of what they offered.
            assert!(
                alone.ended + alone.refused > 0 && alone.filled * 4 < alone.offered * 3,
                "{alone:?}"
            );
        }
    }
    println!("markets where nobody was outside under K2 alone (K2a must change nothing, asserted): {k2a_idle} of {markets}; markets where K2 + K2a came to K2 alone to the atom: {k2a_same} of {markets}");
    println!(
        "run 4 (v), all falls and both places of the bids together: sells refused while K1 had covers to make {} (planted off: {}); actions with the weakest outside its line {} ({}); longest run of them {} ({}); filled {:.1}% ({:.1}%)",
        is.undone,
        was.undone,
        is.backlog,
        was.backlog,
        is.longest,
        was.longest,
        is.filled as f64 * 100.0 / is.offered.max(1) as f64,
        was.filled as f64 * 100.0 / was.offered.max(1) as f64,
    );
    // (v): a sell K2 or K2a ends before its first leg no longer takes K1's covers with it.
    // (Any other refusal still does: a floor of the taker's own, the band's stop.)
    assert!(
        was.undone > 0 && is.undone < was.undone,
        "refused with covers to make: {} with (v), {} without",
        is.undone,
        was.undone
    );
}

// ---------------------------------------------------------------------------
// 6. Run 5, after the coordinator's 21:00 decisions: the rules as they stand.

/// `the_walkers_own_position_now`, pinned: (blocks, the rules, B planted off); each (her own
/// covers, the keeper's covers after, the pool's price when she stopped in ppm of the first).
type WalkNow = (u32, u32, u64);
const WALKS_NOW: [(u32, WalkNow, WalkNow); 4] = [
    (3, (4, 1, 914_188), (0, 1, 1_000_000)),
    (6, (7, 1, 832_317), (0, 1, 1_000_000)),
    (10, (11, 1, 739_037), (0, 1, 1_000_000)),
    (20, (21, 1, 578_236), (0, 1, 1_000_000)),
];
// (Run 5, point 6: K1b gives her one cover step more in each walk, the one her own sale
// would cause, made before its legs. Part one: 3, 6, 10 and 20 steps, the price at 914,173,
// 832,305, 739,027 and 578,234.)

/// The walker's own position under the rules as they stand (K3: the least that leaves her
/// inside; K1a): at 3, 6, 10 and 20 blocks, whoever trades beside her, no step leaves a
/// position that cannot be covered in full (I16), nothing is unpaid at any step and K6 books
/// nothing. With B planted off (`K1PassesOwn`) that holds NOW too: ten minutes' interest put her
/// outside, and K1a ends every sale of hers before its first leg (the price never moves; run
/// 4's walk needed legs that went on, and with those planted as well I16 breaks again,
/// asserted). What B still brings: her own sale covers her first, and then goes on.
#[test]
fn the_walkers_own_position_now() {
    // (19 Dec 01:20: the clock's K1 covers the sender's own position too; "B planted off" is
    // the rule before both: no K1 of her own action, the take's or the clock's, covers her.)
    let passes = Rules {
        name: "B planted off  ",
        faults: Faults::one(Fault::K1PassesOwn).with(Fault::ClockPassesOwn),
        worst: CoverWorst::Off,
    };
    let mut got = vec![];
    for blocks in [3u32, 6, 10, 20] {
        for arbitrageur in [false, true] {
            let now = walks_her_own_position(ADOPTED, blocks, arbitrageur);
            let off = walks_her_own_position(passes, blocks, arbitrageur);
            for (name, r) in [("the rules      ", &now), (passes.name, &off)] {
                println!(
                    "{name} | {blocks:>2} blocks | {:>14} | her own covers {:>2} | covers after {:>2} | price when she stopped {:>5.1}% | worst unpaid {} | K6 booked {} | I16 broken {} | walker {:>+9} | pool {:>+8}",
                    if arbitrageur { "an arbitrageur" } else { "nobody else" },
                    r.own_covers,
                    r.late_covers,
                    r.price_ppm as f64 / 10_000.0,
                    r.worst,
                    r.booked,
                    r.defaults,
                    r.walker,
                    r.pool
                );
                assert_eq!(
                    (r.defaults, r.worst, r.booked),
                    (0, 0, 0),
                    "{name}, {blocks} blocks: {r:?}"
                );
            }
            assert!(now.own_covers > 0, "{blocks} blocks: {now:?}");
            assert_eq!(off.own_covers, 0, "{blocks} blocks: {off:?}");
            if !arbitrageur {
                got.push((
                    blocks,
                    (now.own_covers, now.late_covers, now.price_ppm),
                    (off.own_covers, off.late_covers, off.price_ppm),
                ));
            }
        }
    }
    println!("{got:?}");
    assert_eq!(got, WALKS_NOW, "the walker's figures now");
    // What keeps I16 with B planted off is K1a: with the legs going on as well, ten blocks
    // leave a position that cannot be covered in full.
    let both = Rules {
        name: "B, K1a off     ",
        faults: Faults::one(Fault::K1PassesOwn)
            .with(Fault::ClockPassesOwn)
            .with(Fault::LegsPastBacklog),
        worst: CoverWorst::Off,
    };
    let r = walks_her_own_position(both, 10, false);
    assert!(r.defaults > 0 && r.booked > 0, "{r:?}");
}

/// `the_committed_depth_now`, pinned, a row a case: under the rules (trades ended, cover
/// steps), and with K2 and K2a planted off (trades ended, cover steps, K6 booked, the worst
/// unpaid on the way, steps that broke I16).
type DepthNow = ((u32, u32), (u32, u32, u64, u64, u32));
/// The same six cases under the rules as they stand with K2 and K2a planted off (K1b in
/// force): trades ended, cover steps, K6 booked, the worst unpaid on the way, steps that
/// broke I16. Nothing is unpaid, booked or broken: MEASURED, for the question whether K2
/// and K2a are still needed beside K1b (actions-2.md K1b; not decided here).
const DEPTH_AHEAD: [(u32, u32, u64, u64, u32); 6] = [
    (2, 9, 0, 0, 0),
    (7, 21, 0, 0, 0),
    (1, 2, 0, 0, 0),
    (2, 10, 0, 0, 0),
    (5, 15, 0, 0, 0),
    (1, 2, 0, 0, 0),
];
const DEPTH_NOW: [DepthNow; 6] = [
    ((10, 0), (4, 13, 72_712, 455_204, 4)),
    ((10, 0), (8, 23, 0, 376_340, 4)),
    ((1, 0), (0, 3, 12_483_468, 12_458_934, 1)),
    ((9, 0), (8, 19, 0, 0, 0)),
    ((10, 0), (7, 20, 0, 15_780, 4)),
    ((1, 0), (0, 3, 12_463_691, 12_439_143, 1)),
];

/// The committed depth under the rules as they stand: the four cases of
/// `the_taker_eats_the_committed_depth` and the two of its mirror. Under the rules nothing is
/// unpaid at any step, K6 books nothing and I16 holds. With K2 and K2a planted off, K1a ends
/// the taker's legs once somebody is outside AFTER K1, but the legs of the action that puts
/// them there still eat the levels they stand on: K2 is still what keeps those. (K2a planted
/// off alone changes none of the six, to the atom: asserted. Where K1 is open K1a ends at
/// least what K2a ends; the question is at actions-2.md K1a.)
#[test]
fn the_committed_depth_now() {
    let no_k2a = less("K2a off        ", Fault::K2aOff);
    // Part one's rules (no cover ahead, no least position) with K2 and K2a planted off: the
    // comparison this report was written for, its pins to the atom.
    let without = Rules {
        name: "K2, K2a, K1b off",
        faults: part_one().faults.with(Fault::K2Off).with(Fault::K2aOff),
        worst: CoverWorst::Off,
    };
    // Run 5, point 6: the rules as they stand with K2 and K2a planted off. K1b's trial of the
    // legs sees whom they would leave outside: in these six cases it alone keeps the promise.
    let ahead_only = Rules {
        name: "K2, K2a off    ",
        faults: Faults::one(Fault::K2Off).with(Fault::K2aOff),
        worst: CoverWorst::Off,
    };
    let (mut got, mut ahead) = (vec![], vec![]);
    for (shorts, debt, sale, actions, gap) in [
        (false, 14_600_000u64, 94_800_000u64, 10u32, 3u32),
        (false, 14_600_000, 94_800_000, 10, 600),
        (false, 14_600_000, 47_000_000, 1, 3),
        (false, 10_000_000, 94_800_000, 10, 3),
        (true, 14_600_000, 47_000_000, 10, 3),
        (true, 14_600_000, 47_000_000, 1, 3),
    ] {
        let on = eats_the_depth(ADOPTED, shorts, debt, 20_000, sale, actions, gap);
        let off = eats_the_depth(without, shorts, debt, 20_000, sale, actions, gap);
        for (name, r) in [("the rules      ", &on), (without.name, &off)] {
            println!(
                "{name} | {} of {debt} each | {sale} in {actions:>2} x {gap:>3} s | traded {:>10} | levels left {:>10} | ended {:>2} | covers {:>2} | K6 booked {:>8} | worst unpaid {:>8} | I16 broken {:>2} | taker {:>+9} | borrowers {:>+9} | lenders {:>+9} | pool {:>+9}",
                if shorts { "shorts" } else { "longs " },
                r.sold, r.bids_left, r.ended, r.covers, r.booked, r.worst, r.defaults, r.taker, r.borrowers, r.lenders, r.pool
            );
        }
        assert_eq!((on.worst, on.booked, on.defaults), (0, 0, 0), "{on:?}");
        let alone = eats_the_depth(no_k2a, shorts, debt, 20_000, sale, actions, gap);
        assert_eq!(format!("{alone:?}"), format!("{on:?}"), "K2a planted off");
        let k1b = eats_the_depth(ahead_only, shorts, debt, 20_000, sale, actions, gap);
        ahead.push((k1b.ended, k1b.covers, k1b.booked, k1b.worst, k1b.defaults));
        got.push((
            (on.ended, on.covers),
            (off.ended, off.covers, off.booked, off.worst, off.defaults),
        ));
    }
    println!("{got:?}\n{ahead:?}");
    assert_eq!(got, DEPTH_NOW);
    assert_eq!(ahead, DEPTH_AHEAD);
}
