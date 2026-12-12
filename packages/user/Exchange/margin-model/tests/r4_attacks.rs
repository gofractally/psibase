//! Stage 6: the attack suite under rules revision 4, the attacker knowing
//! everything (every script reads the whole state and tries a grid of
//! sizes; the best for the attacker is reported). Each result is given
//! against Q / (fee x depth): Q the victim's debt the attack acts on,
//! depth the relay's reserve of that token, fee the base taker fee, so
//! fee x depth is what the fee takes on a trade the size of the relay
//! (100,000 here) and Q / (fee x depth) says how large the prize is in
//! those units. Values at 1 quote per base, the price nobody outside has
//! moved. Written to findings/r4-attacks.txt.
use exchange_margin_model::check::invariants;
use exchange_margin_model::model::*;
use exchange_margin_model::params::*;
use exchange_margin_model::settings::setting;
use exchange_margin_model::sim;
use exchange_margin_model::wide::muldiv_ceil;
use std::fmt::Write;
use std::sync::Mutex;

const LP: Acct = 0;
const ALICE: Acct = 1;
const BOB: Acct = 2;
const CAROL: Acct = 3;
const DAVE: Acct = 4;
const MAL: Acct = 5;
const M2: Acct = 6;
const ARB: Acct = 7;
const NAMES: [&str; 8] = ["lp", "alice", "bob", "carol", "dave", "mallory", "mallory2", "arb"];
const DEPTH: u64 = 100_000_000;
const Q: u64 = 20_000_000;
static OUT: Mutex<Vec<(u32, String)>> = Mutex::new(Vec::new());

fn note(order: u32, text: String) {
    println!("{text}");
    let mut o = OUT.lock().unwrap();
    o.push((order, text));
    o.sort();
    let head = "THE ATTACK SUITE UNDER RULES r4. Relay 100,000,000 / 100,000,000, base taker fee 0.1%: fee x depth = 100,000. Unless said otherwise the victim alice owes Q = 20,000,000 quote at the lowest level she is admitted at: Q / (fee x depth) = 200. The attacker knows the whole state; each line is its BEST result over the sizes tried. 'default': speed limit 5% of a 600 s average, margin 5%. 'slow relay': 2% of a 3600 s average, margin 2% (setting r4-slow-relay). Values at 1 quote per base.\n\n";
    let all: String = o.iter().map(|x| x.1.clone() + "\n").collect();
    std::fs::write(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("findings").join("r4-attacks.txt"), format!("{head}{all}")).unwrap();
}
fn mk(p: &Params) -> Market {
    Market::genesis(p.clone(), &NAMES, &[[100_000_000_000; 2]; 8], LP, DEPTH, DEPTH)
}
fn run(m: &mut Market, a: Action) {
    m.apply(&a).unwrap_or_else(|e| panic!("{a} refused: {}", e.0));
    invariants(m).unwrap_or_else(|e| panic!("after {a}: {e}"));
}
fn ok(m: &mut Market, a: Action) -> bool {
    m.apply(&a).is_ok()
}
fn refused(m: &Market, a: Action) -> Option<&'static str> {
    let mut c = m.clone();
    c.apply(&a).err().map(|e| e.0)
}
fn debt_of(m: &Market, d: usize, a: Acct) -> u64 {
    m.debt[d].pos[a].map_or(0, |p| ceil_atoms(muldiv_ceil(p.units, m.debt[d].sd, m.debt[d].shares)))
}
/// Everything an account has at 1 quote per base: wallet, orders, interest and proceeds due, collateral less debt, relay shares.
fn worth(m: &Market, a: Acct) -> i128 {
    let mut w = m.wallet[a][0] as i128 + m.wallet[a][1] as i128;
    let due = m.rq_view(a).1;
    w += due[0] as i128 + due[1] as i128;
    for h in 0..2 {
        for (t, _) in &m.book[h] {
            w += m.order_size(a, h, *t).unwrap_or(0) as i128;
        }
        w += (m.claims[a][h] >> FP) as i128;
        if let Some(p) = m.debt[h].pos[a] {
            w += m.locked_at(h, p.units, p.level) as i128 - debt_of(m, h, a) as i128;
        }
    }
    let shares = (m.eq[a] + m.rq_pending_of(a)) as i128;
    w + shares * (m.res[0] as i128 + m.res[1] as i128) / m.eq_total as i128
}
/// Relay equity at 1 quote per base: the curve and its accounts outside it, less losses.
fn equity(m: &Market) -> i128 {
    let out: u128 = (0..2).map(|t| m.fees[t] + m.surcharge[t] + m.penalty[t] + m.equity_interest[t]).sum();
    let loss: u128 = m.loss[0] + m.loss[1];
    m.res[0] as i128 + m.res[1] as i128 + (out >> FP) as i128 - (loss >> FP) as i128
}
fn lowest(m: &Market, acct: Acct, d: usize, amount: u64) -> i32 {
    let mut level = m.min_creation_level(d).unwrap();
    while refused(m, Action::Borrow { acct, debt: d, amount, level }).is_some() {
        level += m.p.ratio_stride;
        assert!(level < m.p.ticks);
    }
    level
}
fn alice(p: &Params) -> Market {
    let mut m = mk(p);
    let la = lowest(&m, ALICE, QUOTE, Q);
    run(&mut m, Action::Borrow { acct: ALICE, debt: QUOTE, amount: Q, level: la });
    m
}
fn covered(m: &Market) -> (u64, u64) {
    let mut c = (0, 0);
    for e in &m.events {
        if let Event::Batch(b) = e {
            c = (c.0 + b.bought, c.1 + 1);
        }
    }
    c
}
/// Trade back toward the outside price of 1.0 as far as it gains (several orders: the relay may stop at its limit).
fn back(m: &mut Market, who: Acct) {
    for _ in 0..6 {
        if sim::arbitrage(m, who, 1 << 32, 0).is_none() {
            break;
        }
    }
}
/// Sell base until the relay's price is `ppm` of 1.0 (or as near as the relay goes). Nothing if it is already there.
fn push_down_to(m: &mut Market, who: Acct, ppm: u64) {
    let target = exchange_margin_model::wide::isqrt(m.k * 1_000_000 / ppm as u128) as u64;
    if target > m.res[0] + 20_000 {
        let amount = (target - m.res[0]) as u128 * 1_010 / 1_000;
        let _ = m.apply(&Action::Trade { acct: who, sell: BASE, amount: amount as u64, min_out: 0 });
    }
}
/// What follows an attack: `secs` of blocks of 60 s, with an arbitrageur in each if `arb`.
fn then(m: &mut Market, secs: u64, arb: bool) {
    for _ in 0..secs / 60 {
        m.apply(&Action::NewBlock { dt: 60 }).unwrap();
        if arb {
            let _ = sim::arbitrage(m, ARB, 1 << 32, 0);
        }
    }
}
/// The three ways an attack ends: trade back at once; wait out the no-chase window alone and trade back; the same with an arbitrageur in every block of the wait.
const ENDS: [(&str, bool, bool); 3] = [("she trades back as soon as it gains, over the next 12 minutes, nobody else trading", false, false), ("she waits out the no-chase window, nobody else trades, then trades back", true, false), ("the same wait with an arbitrageur in every block", true, true)];
fn finish(c: &mut Market, who: Acct, wait: bool, arb: bool) {
    if wait {
        let w = c.p.nochase_window.max(600) + 120;
        then(c, w, arb);
    }
    for _ in 0..12 {
        back(c, who);
        then(c, 60, arb);
    }
}
fn row(attack: &str, setting: &str, q: u64, attacker: i128, victim: i128, eq: i128, what: &str) -> String {
    format!("  | {attack} | {setting} | {:.0} | {attacker:+} | {victim:+} | {eq:+} | {:+.3}% | {what} |", q as f64 / (DEPTH as f64 * 0.001), attacker as f64 * 100.0 / q as f64)
}
const HEAD: &str = "  | attack | setting | Q / (fee x depth) | attacker | victim | relay equity | attacker / Q | what happened |\n  |---|---|---|---|---|---|---|---|\n";
fn sets() -> Vec<(&'static str, Params)> {
    vec![("default", Params::default()), ("slow relay", setting("r4-slow-relay").unwrap()), ("default, whole levels", setting("r4-whole-level").unwrap()), ("default, no chase", setting("r4-no-chase").unwrap())]
}

// ------------------------------------------------------------ 2d / T1: a borrow puts a weaker level past the edge

#[test]
fn a01_a_borrow_that_covers_the_weakest() {
    let mut out = String::from("1. 2d AND T1: A BORROW PUTS THE WEAKEST LEVEL PAST THE EDGE (rules r3: the borrower paid the cover above spot, and the weakest gained 11,112 by being displaced). Mallory borrows far above alice, as much as the market admits; alice is covered at her own cost. Mallory then trades the price back, or not.\n");
    out.push_str(HEAD);
    for (name, p) in sets() {
        for (end, wait, arb) in ENDS {
            let m = alice(&p);
            let (w0, a0, e0, r0) = (worth(&m, MAL), worth(&m, ALICE), equity(&m), worth(&m, ARB));
            let mut best: Option<(i128, i128, i128, String)> = None;
            for x in [1u64, 2, 5, 8, 12, 16, 20, 25, 30].map(|x| x * 1_000_000) {
                let mut c = m.clone();
                let lb = lowest(&c, MAL, QUOTE, x.min(1_000_000)) + 60;
                if !ok(&mut c, Action::Borrow { acct: MAL, debt: QUOTE, amount: x, level: lb }) {
                    continue;
                }
                let (cov, n) = covered(&c);
                finish(&mut c, MAL, wait, arb);
                run(&mut c, Action::Repay { acct: MAL, debt: QUOTE, ppm: 1_000_000 });
                let r = (worth(&c, MAL) - w0, worth(&c, ALICE) - a0, equity(&c) - e0, format!("she borrows {x}: {cov} of alice's debt covered in {n} batch(es); {end}; arbitrageur {:+}", worth(&c, ARB) - r0));
                if best.as_ref().map_or(true, |b| r.0 > b.0) {
                    best = Some(r);
                }
            }
            let b = best.unwrap();
            writeln!(out, "{}", row("borrow above the weakest", name, Q, b.0, b.1, b.2, &b.3)).unwrap();
        }
    }
    out.push_str("  The weakest no longer gains by being displaced (it pays its own cover), and the borrower pays nothing for it. What is left: (a) GRIEF: a borrower can have a weaker level covered at that level's cost, for the price of her own interest; (b) the cover's price move. No chase holds the reversal side at the price before the cover and lets it fall over the window: a descending-price sale of the cover's discount. With one arbitrageur present it is taken near the outside price and relay equity keeps the difference; with nobody else trading the attacker waits the window out and takes it all.\n");
    note(1, out);
}

// ------------------------------------------------------------ B1 / T2 and what replaces them

/// Alice stands on a lendable bid of `who` (30M, `pct`% under the price) after mallory's borrow far above.
fn standing(p: &Params, who: Acct, ppm: u64) -> Option<(Market, i32)> {
    let mut m = alice(p);
    let t = m.tick_at(QUOTE, ppm);
    run(&mut m, Action::PostLend { acct: who, hold: QUOTE, tick: t, amount: 30_000_000 });
    let lb = lowest(&m, MAL, QUOTE, 1_000_000) + 60;
    if !ok(&mut m, Action::Borrow { acct: MAL, debt: QUOTE, amount: 15_000_000, level: lb }) || covered(&m).1 > 0 {
        return None;
    }
    Some((m, t))
}

#[test]
fn a02_the_lender_leaves_or_forces_its_own_fill() {
    let mut out = String::from("2. B1, T2 AND THE CANCEL: THE LENDER WHO WANTS OUT (rules r3: a cancel was charged the displacement, up to 11 times the order, or B1 paid 11,112). Alice stands on a lendable bid of 30,000,000 after mallory's own borrow of 15,000,000 far above her.\n");
    out.push_str(HEAD);
    for (name, p) in sets() {
        // The order is mallory's second account's: cancel it, move it away.
        let Some((m, t)) = standing(&p, M2, 50_000) else { continue };
        let why = refused(&m, Action::Cancel { acct: M2, hold: QUOTE, tick: t });
        let far = m.tick_at(QUOTE, 600_000);
        let why2 = refused(&m, Action::Move { acct: M2, hold: QUOTE, from: t, to: far });
        writeln!(out, "{}", row("B1: borrow, then cancel the order she stood on", name, Q, 0, 0, 0, &format!("cancel: {}; move 60% away: {}", why.map_or("accepted", |_| "REFUSED"), why2.map_or("accepted", |_| "REFUSED")))).unwrap();
        assert!(why.is_some() && why2.is_some());
        // T2: an honest maker's small order beside it.
        let mut c = m.clone();
        run(&mut c, Action::PostLend { acct: DAVE, hold: QUOTE, tick: t, amount: 100_000 });
        let w = worth(&c, DAVE);
        let r = c.apply(&Action::Cancel { acct: DAVE, hold: QUOTE, tick: t });
        writeln!(out, "{}", row("T2: an honest 100,000 order beside it is cancelled", name, Q, 0, worth(&c, DAVE) - w, 0, if r.is_ok() { "accepted, the whole order back, nothing charged" } else { "REFUSED (locked), nothing charged" })).unwrap();
        // What replaces it: she sells base into her own committed bid. The cover is made first and reaches her bid at her price.
        for ppm in [20_000u64, 50_000, 80_000, 120_000, 200_000] {
            let Some((m, _)) = standing(&p, M2, ppm) else { continue };
            let (w0, a0, e0) = (worth(&m, MAL) + worth(&m, M2), worth(&m, ALICE), equity(&m));
            let mut best: Option<(i128, i128, i128, String)> = None;
            for s in [2u64, 5, 10, 20, 30, 40, 60].map(|x| x * 1_000_000) {
                let mut c = m.clone();
                if !ok(&mut c, Action::Trade { acct: MAL, sell: BASE, amount: s, min_out: 0 }) {
                    continue;
                }
                let (cov, n) = covered(&c);
                let _ = c.apply(&Action::Repay { acct: MAL, debt: QUOTE, ppm: 1_000_000 });
                let r = (worth(&c, MAL) + worth(&c, M2) - w0, worth(&c, ALICE) - a0, equity(&c) - e0, format!("bid {}% under; she sells {s} base into the book: {cov} of alice's debt covered first ({n} batch(es)), her own bid filled by it and by her sale", ppm as f64 / 1e4));
                if best.as_ref().map_or(true, |b| r.0 > b.0) {
                    best = Some(r);
                }
            }
            if let Some(b) = best {
                writeln!(out, "{}", row("the lender sells into its own committed bid", name, Q, b.0, b.1, b.2, &b.3)).unwrap();
            }
        }
    }
    out.push_str("  A cancel is free or refused. The route that is left: a committed order can still be TAKEN (it is an order), and when a sale would take it the borrowers it backs are covered first, into that order at its own price. A lender who arranged the dependence (her own borrow above the victim) and then sells into her own bid buys the victim's collateral at her bid's discount. She pays the fee on the sale and ends holding base bought under the outside price; the table values it at the outside price.\n");
    note(2, out);
}

// ------------------------------------------------------------ C3: push the price and trade back

#[test]
fn a03_push_the_price_and_trade_back() {
    let mut out = String::from("3. C3: PUSH THE PRICE AND TRADE BACK (rules r3: +229,240 by one order or split, +291,109 by waiting for interest). Alice owes 20,000,000 at her lowest level, no orders. Mallory sells base as far as the relay will go.\n");
    out.push_str(HEAD);
    for (name, p) in sets() {
        let m = alice(&p);
        let (w0, a0, e0) = (worth(&m, MAL), worth(&m, ALICE), equity(&m));
        // One order and back; split in ten.
        for (label, pieces) in [("one order, back at once", 1u64), ("split in ten, back at once", 10)] {
            let mut c = m.clone();
            let mut n = 0;
            for _ in 0..pieces {
                let _ = c.apply(&Action::Trade { acct: MAL, sell: BASE, amount: 50_000_000 / pieces, min_out: 0 });
                n += covered(&c).1;
            }
            back(&mut c, MAL);
            writeln!(out, "{}", row(label, name, Q, worth(&c, MAL) - w0, worth(&c, ALICE) - a0, equity(&c) - e0, &format!("the relay stops at its limit (price {:.4} at the push's end); {n} covers", 1.0 - p.speed_ppm as f64 / 1e6))).unwrap();
            assert_eq!(n, 0, "a trade does not trigger a cover by moving spot");
        }
        // Held over blocks at 5% (or the limit) under: the average follows and the covers come. Then the three ends.
        let under = 1_000_000 - p.speed_ppm;
        for walk in [false, true] {
            for arb in [false, true] {
                let mut best: Option<(i128, i128, i128, String)> = None;
                for hold in [600u64, 1800, 3600, 10_800] {
                    for (end, wait, _) in ENDS {
                        let mut c = m.clone();
                        let (mut cov, mut n) = (0u64, 0u64);
                        for _ in 0..hold / 60 {
                            c.apply(&Action::NewBlock { dt: 60 }).unwrap();
                            if arb {
                                let _ = sim::arbitrage(&mut c, ARB, 1 << 32, 0);
                                let k = covered(&c);
                                cov += k.0;
                                n += k.1;
                            }
                            if walk {
                                let _ = c.apply(&Action::Trade { acct: MAL, sell: BASE, amount: 30_000_000, min_out: 0 });
                            } else {
                                push_down_to(&mut c, MAL, under);
                            }
                            let k = covered(&c);
                            cov += k.0;
                            n += k.1;
                        }
                        let low = c.res[1] as f64 / c.res[0] as f64;
                        finish(&mut c, MAL, wait, arb);
                        let r = (worth(&c, MAL) - w0, worth(&c, ALICE) - a0, equity(&c) - e0, format!("held {hold} s (price {low:.4} at the end); {cov} of alice's debt covered in {n} minimum covers; {end}; arbitrageur {:+}", worth(&c, ARB) - worth(&m, ARB)));
                        if best.as_ref().map_or(true, |b| r.0 > b.0) {
                            best = Some(r);
                        }
                    }
                }
                let b = best.unwrap();
                let label = format!("{}, {}", if walk { "WALKED down: a sale to the limit every 60 s" } else { "HELD at the first limit under the opening price" }, if arb { "an arbitrageur in every block" } else { "nobody else trading" });
                writeln!(out, "{}", row(&label, name, Q, b.0, b.1, b.2, &b.3)).unwrap();
            }
        }
        // The interest route: hold the price at the limit and let interest (rate at the ceiling) do it.
        let pc = Params { rate_initial: p.rate_ceiling, rate_floor: p.rate_ceiling, ..p.clone() };
        let m = alice(&pc);
        let (w0, a0, e0) = (worth(&m, MAL), worth(&m, ALICE), equity(&m));
        let run_days = |push: bool, arb: bool| {
            let mut c = m.clone();
            let (mut cov, mut n) = (0u64, 0u64);
            for _ in 0..288 {
                c.apply(&Action::NewBlock { dt: 300 }).unwrap();
                if arb {
                    let _ = sim::arbitrage(&mut c, ARB, 1 << 32, 0);
                    let k = covered(&c);
                    cov += k.0;
                    n += k.1;
                }
                if push {
                    push_down_to(&mut c, MAL, under);
                }
                let _ = c.apply(&Action::Poke { acct: LP });
                let k = covered(&c);
                cov += k.0;
                n += k.1;
            }
            finish(&mut c, MAL, true, arb);
            (worth(&c, MAL) - w0, worth(&c, ALICE) - a0, equity(&c) - e0, cov, n)
        };
        for arb in [false, true] {
            let (quiet, pushed) = (run_days(false, arb), run_days(true, arb));
            writeln!(out, "{}", row(&format!("the interest route: rate at 500%, the price held at the limit for 24 h, {}", if arb { "an arbitrageur in every block" } else { "nobody else trading" }), name, Q, pushed.0, pushed.1 - quiet.1, pushed.2 - quiet.2, &format!("victim and relay equity against the same day with no push (alice {:+}, {} covered in {} covers by interest alone); with the push {} covered in {} covers", quiet.1, quiet.3, quiet.4, pushed.3, pushed.4))).unwrap();
        }
    }
    out.push_str("  In one block, single or split, nothing is covered and the round trip costs the pusher the fee and the surcharge. Held over blocks the average follows the pushed price and the covers come, by minimum cover; whether the pusher gains depends on who else trades: see the two rows.\n");
    note(3, out);
}

// ------------------------------------------------------------ the tiny relay beside debt on the book

#[test]
fn a04_the_tiny_relay_beside_debt_on_the_book() {
    let mut out = String::from("4. THE TINY-RELAY ATTACK (rules r3: -39.6 million to the maker after 24 hours' notice; under 5% a day +1.3M on day 1, +7.3M on day 5, +40.2M on day 37; continuous redemption with rules r3: +1.2M, +7.3M, +40.2M). Carol rests a LENDABLE bid of 60,000,000 quote 11% under the price; mallory borrows 40,000,000 quote at the lowest level she is admitted at; the LP asks for everything; the relay thins by 5% a day, paid every 600 s; an arbitrageur keeps the relay at the outside price in every block. On each day the attack is tried on a copy: mallory's second account pushes the price as far as the relay goes, then carol cancels.\n  | setting | day | relay quote | mallory's debt | carol's cancel after the push | carol since day 0 | mallory since day 0 | covers so far (debt) | carol's bid left |\n  |---|---|---|---|---|---|---|---|---|\n");
    for (name, p) in [("default", Params::default()), ("slow relay", setting("r4-slow-relay").unwrap())] {
        let mut m = mk(&p);
        let t = m.tick_at(QUOTE, 110_000);
        run(&mut m, Action::PostLend { acct: CAROL, hold: QUOTE, tick: t, amount: 60_000_000 });
        let lm = lowest(&m, MAL, QUOTE, 40_000_000);
        run(&mut m, Action::Borrow { acct: MAL, debt: QUOTE, amount: 40_000_000, level: lm });
        let all = m.eq[LP];
        run(&mut m, Action::RequestRedeem { acct: LP, shares: all });
        let (c0, m0) = (worth(&m, CAROL), worth(&m, MAL) + worth(&m, M2));
        let (mut cov, mut worst_gain) = (0u64, i128::MIN);
        let mut best_day = (0u64, String::new());
        let mut locked_blocks = 0u64;
        for day in 0..=60u64 {
            if day > 0 {
                for _ in 0..144 {
                    run(&mut m, Action::NewBlock { dt: 600 });
                    // An arbitrageur keeps the relay at the outside price; else an action that does nothing.
                    if sim::arbitrage(&mut m, ARB, 1 << 32, 0).is_none() {
                        run(&mut m, Action::Poke { acct: LP });
                    }
                    cov += covered(&m).0;
                    locked_blocks += u64::from(m.order_size(CAROL, QUOTE, t).is_some() && m.r4_locked(CAROL, QUOTE, t));
                }
            }
            // the attack on a copy
            let mut c = m.clone();
            let before = (worth(&c, CAROL), worth(&c, MAL) + worth(&c, M2));
            let _ = c.apply(&Action::Trade { acct: M2, sell: QUOTE, amount: 90_000_000, min_out: 0 });
            let left = c.order_size(CAROL, QUOTE, t);
            let r = if left.is_some() { c.apply(&Action::Cancel { acct: CAROL, hold: QUOTE, tick: t }) } else { Ok(()) };
            let gain = worth(&c, MAL) + worth(&c, M2) - before.1;
            let carol = worth(&c, CAROL) - before.0;
            if gain > worst_gain {
                worst_gain = gain;
                best_day = (day, format!("day {day}: push leaves the relay at {:.4}; {} of mallory's debt covered in the push's action; carol {carol:+}, attacker {gain:+}", c.res[1] as f64 / c.res[0] as f64, covered(&c).0));
            }
            assert!(carol >= 0, "{name}, day {day}: the cancel cost carol {carol}");
            if [0, 1, 5, 10, 20, 37, 60].contains(&day) {
                writeln!(out, "  | {name} | {day} | {} | {} | {}: carol {carol:+}, attacker {gain:+} | {:+} | {:+} | {cov} | {} |", m.res[1], debt_of(&m, QUOTE, MAL), match (&r, left) { (_, None) => "no order left", (Ok(()), _) => "accepted", _ => "REFUSED" }, worth(&m, CAROL) - c0, worth(&m, MAL) + worth(&m, M2) - m0, m.order_size(CAROL, QUOTE, t).unwrap_or(0)).unwrap();
            }
        }
        writeln!(out, "  {name}: the attacker's best day: {worst_gain:+}; carol is never charged for her cancel. {}. Carol's cancel would have been refused in {locked_blocks} of the 8,640 blocks ({:.1} days in all).", best_day.1, locked_blocks as f64 / 144.0).unwrap();
    }
    out.push_str("  The attack is gone: a cancel charges nothing, and the push moves no price that anyone is charged. What the thinning relay does instead: mallory's level reaches the edge and is covered a little every block, into the relay and carol's bid at carol's own price; carol is locked while her bid is what keeps mallory inside.\n");
    note(4, out);
}

// ------------------------------------------------------------ D9, D10: who is paid interest

#[test]
fn a05_dust_positions_and_second_accounts_in_the_interest_split() {
    let mut out = String::from("5. D9 AND D10: WHO IS PAID (rules r3: a 100-atom position at the bound halved the band, +153 without price risk; a second account's order earned +205). Bob owes 20,000,000 quote far above his line; dave rests a lendable bid of 20,000,000 2% under the price; 30 days at the opening rate.\n  | case | mallory's result | dave's interest | relay equity's interest |\n  |---|---|---|---|\n");
    let p = Params::default();
    let base = |f: &dyn Fn(&mut Market)| -> (i128, u128, u128) {
        let mut m = mk(&p);
        let lb = lowest(&m, BOB, QUOTE, Q) + 40;
        run(&mut m, Action::Borrow { acct: BOB, debt: QUOTE, amount: Q, level: lb });
        let t = m.tick_at(QUOTE, 20_000);
        run(&mut m, Action::PostLend { acct: DAVE, hold: QUOTE, tick: t, amount: 20_000_000 });
        let w0 = worth(&m, MAL) + worth(&m, M2);
        f(&mut m);
        for _ in 0..30 {
            run(&mut m, Action::NewBlock { dt: 86_400 });
            run(&mut m, Action::Poke { acct: LP });
        }
        (worth(&m, MAL) + worth(&m, M2) - w0, m.claims[DAVE][QUOTE] >> FP, m.equity_interest[QUOTE] >> FP)
    };
    let honest = base(&|_| {});
    writeln!(out, "  | nobody else | {:+} | {} | {} |", honest.0, honest.1, honest.2).unwrap();
    let deep = base(&|m| {
        let t = m.tick_at(QUOTE, 300_000);
        run(m, Action::PostLend { acct: MAL, hold: QUOTE, tick: t, amount: 20_000_000 });
    });
    writeln!(out, "  | mallory rests a lendable bid of 20,000,000 30% under the price (beyond the edge) | {:+} | {} | {} |", deep.0, deep.1, deep.2).unwrap();
    let d9 = base(&|m| {
        let t = m.tick_at(QUOTE, 300_000);
        run(m, Action::PostLend { acct: MAL, hold: QUOTE, tick: t, amount: 20_000_000 });
        let l = lowest(m, M2, QUOTE, 10_000);
        run(m, Action::Borrow { acct: M2, debt: QUOTE, amount: 10_000, level: l });
    });
    writeln!(out, "  | D9: the same, and her second account opens the least position (10,000) at the lowest level | {:+} | {} | {} |", d9.0, d9.1, d9.2).unwrap();
    assert!(d9.0 <= deep.0 + 5, "a dust position must not bring a far order inside the edge");
    let near = base(&|m| {
        let t = m.tick_at(QUOTE, 10_000);
        run(m, Action::PostLend { acct: MAL, hold: QUOTE, tick: t, amount: 20_000_000 });
    });
    writeln!(out, "  | mallory rests a lendable bid of 20,000,000 1% under the price (inside the edge: an honest lender, locked like dave) | {:+} | {} | {} |", near.0, near.1, near.2).unwrap();
    let own = base(&|m| {
        let l = lowest(m, MAL, QUOTE, Q) + 40;
        run(m, Action::Borrow { acct: MAL, debt: QUOTE, amount: Q, level: l });
        let t = m.tick_at(QUOTE, 10_000);
        run(m, Action::PostLend { acct: MAL, hold: QUOTE, tick: t, amount: 20_000_000 });
    });
    let own2 = base(&|m| {
        let l = lowest(m, MAL, QUOTE, Q) + 40;
        run(m, Action::Borrow { acct: MAL, debt: QUOTE, amount: Q, level: l });
        let t = m.tick_at(QUOTE, 10_000);
        run(m, Action::PostLend { acct: M2, hold: QUOTE, tick: t, amount: 20_000_000 });
    });
    let alone = base(&|m| {
        let l = lowest(m, MAL, QUOTE, Q) + 40;
        run(m, Action::Borrow { acct: MAL, debt: QUOTE, amount: Q, level: l });
    });
    writeln!(out, "  | mallory borrows 20,000,000 herself, no order | {:+} | {} | {} |", alone.0, alone.1, alone.2).unwrap();
    writeln!(out, "  | D10: and rests the bid under her OWN account (it earns nothing on this side) | {:+} | {} | {} |", own.0, own.1, own.2).unwrap();
    writeln!(out, "  | D10: and rests it under a SECOND account | {:+} | {} | {} |", own2.0, own2.1, own2.2).unwrap();
    out.push_str("  The edge is set by total debt against depth, not by the worst ratio, so a dust position moves it by its own size and no more: D9 is gone. D10 is not: 'earns nothing on its own debt' is by account, and a second account is another account. It gets back most of the interest the first one pays; the money is locked like any lender's while it does.\n");
    note(5, out);
}

// ------------------------------------------------------------ the relay's fee: volatility inflation, wash, sandwich, routing

#[test]
fn a06_the_surcharge_gamed() {
    let mut out = String::from("6. THE SURCHARGE: VOLATILITY INFLATION, WASH TRADES, SANDWICH, ROUTING ROUND IT (setting A of rules r3: washes before each volatility sample made an 8% buy 1.3 to 1.6 million cheaper; the free leg made the trade back free). Pool 100,000,000 a side, no debt.\n");
    for (name, p) in [("default (time-weighted samples)", Params::default()), ("samples at the boundary, as setting A measured", Params { vol_twap: false, ..Params::default() })] {
        // Twelve pushes of 1%, each one second before a 300 s sample boundary and taken back right after it; then a buy to the limit.
        let buy = |inflate: bool, arb: bool| -> (i128, u64, u64) {
            let mut m = mk(&p);
            let w0 = worth(&m, MAL);
            if inflate {
                for _ in 0..12 {
                    m.apply(&Action::NewBlock { dt: 299 }).unwrap();
                    let before = m.wallet[MAL][0];
                    let _ = m.apply(&Action::Trade { acct: MAL, sell: QUOTE, amount: 1_000_000, min_out: 0 });
                    let got = m.wallet[MAL][0] - before;
                    m.apply(&Action::NewBlock { dt: 1 }).unwrap();
                    if arb {
                        let _ = sim::arbitrage(&mut m, ARB, 1 << 32, 0);
                    }
                    let _ = m.apply(&Action::Trade { acct: MAL, sell: BASE, amount: got, min_out: 0 });
                }
            } else {
                m.apply(&Action::NewBlock { dt: 3600 }).unwrap();
                m.apply(&Action::Poke { acct: LP }).unwrap();
            }
            let sigma = m.sigma_q32();
            let before = worth(&m, MAL);
            let _ = m.apply(&Action::Trade { acct: MAL, sell: QUOTE, amount: 3_000_000, min_out: 0 });
            let sur = m.events.iter().map(|e| if let Event::Trade { surcharge, .. } = e { *surcharge } else { 0 }).sum::<u64>();
            let _ = before;
            (worth(&m, MAL) - w0, sur, sigma / 6196)
        };
        let (plain, inflated, inflated_arb) = (buy(false, false), buy(true, false), buy(true, true));
        writeln!(out, "  VOLATILITY INFLATION, {name}: a purchase with 3,000,000 quote pays {} of surcharge plainly (one deviation {:.2}%). After twelve one-second pushes of 1%: {} (one deviation {:.2}%); the washes and the purchase together cost her {} against {} plainly: {:+}. With an arbitrageur taking each push back: {:+}.", plain.1, plain.2 as f64 / 1e4, inflated.1, inflated.2 as f64 / 1e4, -inflated.0, -plain.0, inflated.0 - plain.0, inflated_arb.0 - plain.0).unwrap();
    }
    let p = Params::default();
    // A wash round trip of 1% in one block.
    let mut m = mk(&p);
    let w0 = worth(&m, MAL);
    let b0 = m.wallet[MAL][0];
    run(&mut m, Action::Trade { acct: MAL, sell: QUOTE, amount: 1_000_000, min_out: 0 });
    let got = m.wallet[MAL][0] - b0;
    run(&mut m, Action::Trade { acct: MAL, sell: BASE, amount: got, min_out: 0 });
    writeln!(out, "  WASH: a round trip of 1% of the pool in one block costs {} (the flat fee: 2,000 and slippage; there is no free leg).", w0 - worth(&m, MAL)).unwrap();
    // Sandwich: the victim buys with 1,000,000 quote and accepts 3% slack.
    let mut best = (i128::MIN, 0i128, 0u64);
    for front in [200_000u64, 500_000, 1_000_000, 1_500_000, 2_000_000, 3_000_000] {
        let mut m = mk(&p);
        let (w0, v0) = (worth(&m, MAL), worth(&m, BOB));
        let plain = {
            let mut c = m.clone();
            run(&mut c, Action::Trade { acct: BOB, sell: QUOTE, amount: 1_000_000, min_out: 0 });
            c.wallet[BOB][0] - m.wallet[BOB][0]
        };
        let b0 = m.wallet[MAL][0];
        if !ok(&mut m, Action::Trade { acct: MAL, sell: QUOTE, amount: front, min_out: 0 }) {
            continue;
        }
        let got = m.wallet[MAL][0] - b0;
        if !ok(&mut m, Action::Trade { acct: BOB, sell: QUOTE, amount: 1_000_000, min_out: plain * 97 / 100 }) {
            continue;
        }
        let _ = m.apply(&Action::Trade { acct: MAL, sell: BASE, amount: got, min_out: 0 });
        let r = (worth(&m, MAL) - w0, worth(&m, BOB) - v0, front);
        if r.0 > best.0 {
            best = r;
        }
    }
    writeln!(out, "  SANDWICH: bob buys with 1,000,000 quote and accepts 3% less than the quote he saw. Mallory's best front-run ({}): she ends {:+}, bob {:+} (flat fee of rules r3: +246,941 / -269,665 on a pool ten times this one).", best.2, best.0, best.1).unwrap();
    // Routing round the surcharge: asks resting inside the move.
    let route = |asks: bool| -> (u64, u64, u64) {
        let mut m = mk(&p);
        if asks {
            for ppm in [5_000u64, 10_000, 20_000, 30_000, 40_000] {
                let t = m.tick_at(BASE, ppm);
                let _ = m.apply(&Action::Post { acct: DAVE, hold: BASE, tick: t, amount: 600_000 });
            }
        }
        run(&mut m, Action::Trade { acct: BOB, sell: QUOTE, amount: 4_000_000, min_out: 0 });
        m.events.iter().find_map(|e| if let Event::Trade { fee, surcharge, book_out, .. } = e { Some((*fee, *surcharge, *book_out)) } else { None }).unwrap()
    };
    let (alone, with) = (route(false), route(true));
    writeln!(out, "  ROUTING: a purchase with 4,000,000 quote pays {} of surcharge against the relay alone; with five asks of 600,000 base resting inside the move it pays {} ({} base came from the asks, at the flat fee). The router compares after fees, so the makers and not the relay sell into the move: by the owner's rule that fills carry no surcharge.", alone.1, with.1, with.2).unwrap();
    note(6, out);
}

// ------------------------------------------------------------ own dust orders to lead the relay; the debt limit; a large shareholder

#[test]
fn a07_dust_orders_the_debt_limit_and_a_large_shareholder() {
    let mut out = String::from("7. OWN DUST ORDERS, THE DEBT LIMIT, A LARGE SHAREHOLDER.\n");
    let p = Params::default();
    // Dust orders beyond the limit: does buying through them move the relay or the average?
    let m = alice(&p);
    let mut c = m.clone();
    for ppm in [55_000u64, 70_000, 90_000, 120_000, 160_000, 200_000] {
        let t = c.tick_at(QUOTE, ppm);
        let _ = c.apply(&Action::Post { acct: M2, hold: QUOTE, tick: t, amount: 10_000 });
    }
    let w0 = worth(&c, MAL) + worth(&c, M2);
    let _ = c.apply(&Action::Trade { acct: MAL, sell: BASE, amount: 50_000_000, min_out: 0 });
    let px = c.res[1] as f64 / c.res[0] as f64;
    let n = covered(&c).1;
    c.apply(&Action::NewBlock { dt: 60 }).unwrap();
    c.apply(&Action::Poke { acct: LP }).unwrap();
    let n2 = covered(&c).1;
    writeln!(out, "  OWN DUST ORDERS TO LEAD THE RELAY: mallory rests six bids of 10,000 from 5.5% to 20% under the price and sells 50,000,000 base through them. The relay stops at {px:.4}; her own bids fill beyond it; the relay's price and the average do not follow an order's fill. Covers: {n} in the trade, {n2} in the next block. It cost her {}. (The speed limit is against the average whatever rests on the book, so dust orders lead nothing.)", w0 - worth(&c, MAL) - worth(&c, M2)).unwrap();
    assert_eq!(n, 0);

    // The debt limit: a price move alone, and the LP's lever.
    out.push_str("  THE DEBT LIMIT (0.5 of the relay's reserve; at or above it the rate steps up 5% a period, nothing is covered for it).\n");
    let near = |f: &dyn Fn(&mut Market, u64)| -> (u128, i128, f64) {
        let mut m = mk(&p);
        // three longs far above their lines owe 96% of the limit
        for a in [ALICE, BOB, CAROL] {
            let l = lowest(&m, a, QUOTE, 1_000_000) + 120;
            run(&mut m, Action::Borrow { acct: a, debt: QUOTE, amount: 16_000_000, level: l });
        }
        let w0 = worth(&m, MAL) + equity_share(&m, MAL);
        let mut top = 0u128;
        for hour in 0..24 * 30u64 {
            m.apply(&Action::NewBlock { dt: 3600 }).unwrap();
            f(&mut m, hour);
            let _ = m.apply(&Action::Poke { acct: LP });
            top = top.max(m.debt[QUOTE].rate);
        }
        (m.debt[QUOTE].cum_charged >> FP, worth(&m, MAL) + equity_share(&m, MAL) - w0, top as f64 / 18446744073709551616.0 * YEAR as f64 * 100.0)
    };
    let quiet = near(&|_, _| {});
    let pushed = near(&|m, _| {
        // hold the relay 5% under the opening price: the quote reserve falls under debt / 0.5
        push_down_to(m, MAL, 950_000);
    });
    writeln!(out, "    A price move alone: three longs owe 48,000,000 (96% of the limit), far above their lines; 30 days. Nobody acts: interest charged {}, highest rate {:.1}%. Mallory holds the relay's price 5% under (the quote reserve falls under debt / 0.5), re-pushing every hour, nobody else trading: interest charged {}, highest rate {:.1}%; nothing is covered for the limit; it cost her {}.", quiet.0, quiet.2, pushed.0, pushed.2, -pushed.1).unwrap();
    let lever = |ask: bool| -> (u128, f64, i128) {
        let mut m = mk(&p);
        run(&mut m, Action::TransferShares { acct: LP, to: MAL, shares: 50_000_000 });
        for a in [ALICE, BOB, CAROL] {
            let l = lowest(&m, a, QUOTE, 1_000_000) + 120;
            run(&mut m, Action::Borrow { acct: a, debt: QUOTE, amount: 16_000_000, level: l });
        }
        let w0 = worth(&m, MAL) + equity_share(&m, MAL);
        if ask {
            run(&mut m, Action::RequestRedeem { acct: MAL, shares: 5_000_000 });
        }
        let mut top = 0u128;
        for _ in 0..144 * 30u64 {
            m.apply(&Action::NewBlock { dt: 600 }).unwrap();
            let _ = m.apply(&Action::Poke { acct: LP });
            top = top.max(m.debt[QUOTE].rate);
        }
        (m.debt[QUOTE].cum_charged >> FP, top as f64 / 18446744073709551616.0 * YEAR as f64 * 100.0, worth(&m, MAL) + equity_share(&m, MAL) - w0)
    };
    let (l0, l1) = (lever(false), lever(true));
    writeln!(out, "    The LP's lever: mallory holds half the relay's shares. She does nothing: interest charged in 30 days {}, highest rate {:.1}%, her result (her shares at their part of the reserves and of relay equity's accounts) {:+}. She asks for 5,000,000 shares (5% of the pool): interest charged {}, highest rate {:.1}%, her result {:+}.", l0.0, l0.1, l0.2, l1.0, l1.1, l1.2).unwrap();

    // A large shareholder causing a cover: what relay equity takes from a cover, and her share of it.
    out.push_str("  A LARGE SHAREHOLDER CAUSING A COVER (the penalty, the cover's fee and the no-chase difference all go to relay equity).\n");
    for (name, p) in sets() {
        let mut m = mk(&p);
        run(&mut m, Action::TransferShares { acct: LP, to: MAL, shares: 90_000_000 });
        let la = lowest(&m, ALICE, QUOTE, Q);
        run(&mut m, Action::Borrow { acct: ALICE, debt: QUOTE, amount: Q, level: la });
        let (w0, a0, e0) = (worth(&m, MAL) + equity_share(&m, MAL), worth(&m, ALICE), equity(&m));
        let mut best: Option<(i128, i128, i128, String)> = None;
        let mut worst: Option<(i128, i128, i128, String)> = None;
        for x in [2u64, 5, 8, 12, 16, 20, 25].map(|x| x * 1_000_000) {
            let mut c = m.clone();
            let lb = lowest(&c, MAL, QUOTE, 1_000_000) + 60;
            if !ok(&mut c, Action::Borrow { acct: MAL, debt: QUOTE, amount: x, level: lb }) {
                continue;
            }
            let (cov, _) = covered(&c);
            for (end, wait, arb) in ENDS {
                let mut e = c.clone();
                finish(&mut e, MAL, wait, arb);
                run(&mut e, Action::Repay { acct: MAL, debt: QUOTE, ppm: 1_000_000 });
                let r = (worth(&e, MAL) + equity_share(&e, MAL) - w0, worth(&e, ALICE) - a0, equity(&e) - e0, format!("she holds 90% of the shares and borrows {x}: {cov} of alice's debt covered; {end}"));
                if best.as_ref().map_or(true, |b| r.0 > b.0) {
                    best = Some(r.clone());
                }
                if arb && worst.as_ref().map_or(true, |b: &(i128, i128, i128, String)| r.0 > b.0) {
                    worst = Some(r);
                }
            }
        }
        let b = best.unwrap();
        writeln!(out, "  {}", row("a holder of 90% of relay equity borrows to cover alice: her best end", name, Q, b.0, b.1, b.2, &b.3).trim_start()).unwrap();
        let b = worst.unwrap();
        writeln!(out, "  {}", row("the same, her best with an arbitrageur in every block", name, Q, b.0, b.1, b.2, &b.3).trim_start()).unwrap();
    }
    out.push_str("    Her result counts her shares at their part of the reserves AND of the accounts relay equity keeps outside the curve (fees, penalty, surcharge, interest), though the model pays those accounts to no share yet.\n");
    note(7, out);
}
/// An account's shares' part of relay equity's accounts outside the curve (worth() already counts the reserves).
fn equity_share(m: &Market, a: Acct) -> i128 {
    let out: u128 = (0..2).map(|t| m.fees[t] + m.surcharge[t] + m.penalty[t] + m.equity_interest[t]).sum();
    let shares = (m.eq[a] + m.rq_pending_of(a)) as i128;
    (out >> FP) as i128 * shares / m.eq_total as i128
}
