//! Three additions asked by the note's author (proposals and questions,
//! nothing decided). Written to findings/additions.txt.
//!
//! 1. The "$1 order against a $1,000 position at the edge": which rule
//!    refuses it, and the variant `partial_small_fills` in which it is not
//!    refused.
//! 2. Push-and-trade-back (C3) with an arbitrageur at an outside price,
//!    and with the directional fee on.
//! 3. The reference price as a moving average (`ref_price`): the displaced
//!    pay the average, or a taker stops at a level until the average has
//!    reached it.
use exchange_margin_model::check::{apply_checked, invariants, Depth};
use exchange_margin_model::model::*;
use exchange_margin_model::params::*;
use exchange_margin_model::sim::*;
use exchange_margin_model::wide::muldiv_ceil;
use std::fmt::Write;
use std::sync::Mutex;

const LP: Acct = 0;
const ALICE: Acct = 1;
const BOB: Acct = 2;
const MALLORY: Acct = 3;
const ARB: Acct = 4;
const TAKER: Acct = 5;
const START: u64 = 4_000_000_000;
static OUT: Mutex<Vec<(u32, String)>> = Mutex::new(Vec::new());

fn say(order: u32, text: String) {
    println!("{text}");
    let mut o = OUT.lock().unwrap();
    o.push((order, text));
    o.sort();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("findings");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("additions.txt"), o.iter().map(|(_, t)| format!("{t}\n")).collect::<String>()).unwrap();
}
fn market(p: Params, pool: u64) -> Market {
    Market::genesis(p, &["lp", "alice", "bob", "mallory", "arb", "taker"], &[[START; 2]; 6], LP, pool, pool)
}
/// Apply with S1 to S4 checked; panics on any violation beyond dust.
fn run(m: &mut Market, a: Action) -> Result<(), &'static str> {
    let f = apply_checked(m, &a, Depth::Solvency);
    assert!(f.hard.is_none(), "{a}: {:?}", f.hard);
    for (n, d) in &f.soft {
        assert!(!(n.starts_with("S2-") || n.starts_with("S3-") || *n == "S4-equity-not-redeemable"), "{a}: {n}: {d}");
    }
    match f.refused {
        Some(w) => Err(w),
        None => Ok(()),
    }
}
fn debt_of(m: &Market, a: Acct) -> u64 {
    m.debt[QUOTE].pos[a].map_or(0, |p| ceil_atoms(muldiv_ceil(p.units, m.debt[QUOTE].sd, m.debt[QUOTE].shares)))
}
/// Wallets, and collateral less debt, at 1 quote per base, against the start.
fn worth(m: &Market, a: Acct) -> i64 {
    let mut w = m.wallet[a][0] as i64 + m.wallet[a][1] as i64 - 2 * START as i64;
    if let Some(p) = m.debt[QUOTE].pos[a] {
        w += m.locked_for(p.units, p.level) as i64 - debt_of(m, a) as i64;
    }
    w
}
fn batches(m: &Market) -> Vec<Batch> {
    m.events.iter().filter_map(|e| if let Event::Batch(b) = e { Some(b.clone()) } else { None }).collect()
}

// ------------------------------------------------------------ 1. the $1 order

/// The owner's first example again (tests/partial.rs has it under the
/// partial switch as built): alice owes 100,000 ($1,000), the price walked
/// to the very edge of her level; then an order of $1, $10, $100 and
/// $1,000 with a limit.
#[test]
fn the_one_dollar_order_which_rule_refuses_it_and_the_variant() {
    let mut text = String::new();
    for (name, small, den, room, stride) in [
        ("partial ON as built; the price at the very edge", false, 100u64, 0u64, 2),
        ("partial ON with partial_small_fills; the price at the very edge", true, 100, 0, 2),
        ("partial ON as built; the price 60 base short of the edge", false, 100, 60, 2),
        ("partial ON with partial_small_fills; the price 60 base short of the edge", true, 100, 60, 2),
        ("partial ON as built, ratio levels every 0.2% (0.1% ticks); at the edge", false, 1000, 0, 2),
        ("partial ON with partial_small_fills, ratio levels every 0.2%; at the edge", true, 1000, 0, 2),
        ("partial ON as built, ratio levels every 0.01% (0.01% ticks); at the edge", false, 10_000, 0, 1),
        ("partial ON with partial_small_fills, ratio levels every 0.01%; at the edge", true, 10_000, 0, 1),
        ("partial ON with partial_small_fills, ratio levels every 0.01%; 60 base short of the edge", true, 10_000, 60, 1),
    ] {
        writeln!(text, "  {name}:").unwrap();
        for size in [100u64, 1_000, 10_000, 100_000] {
            let p = Params { partial_cover: true, partial_small_fills: small, min_order: 1, min_borrow: 1, tick_den: den, ticks: 7 * den as i32, ratio_stride: stride, ..Params::default() };
            let mut m = market(p, 1_000_000);
            let mut level = m.min_creation_level(QUOTE).unwrap();
            while m.clone().apply(&Action::Borrow { acct: ALICE, debt: QUOTE, amount: 100_000, level }).is_err() {
                level += m.p.ratio_stride;
            }
            run(&mut m, Action::Borrow { acct: ALICE, debt: QUOTE, amount: 100_000, level }).unwrap();
            // how far a no-limit order walks before it stops at alice's level
            let mut probe = m.clone();
            probe.apply(&Action::Trade { acct: MALLORY, sell: BASE, amount: 500_000, min_out: 0 }).unwrap();
            let walked = probe.events.iter().find_map(|e| if let Event::Trade { amount, .. } = e { Some(*amount) } else { None }).unwrap();
            run(&mut m, Action::Trade { acct: MALLORY, sell: BASE, amount: walked - room.min(walked / 2), min_out: 0 }).unwrap();
            assert!(batches(&m).is_empty() && debt_of(&m, ALICE) == 100_000);
            let before = worth(&m, ALICE);
            let r = run(&mut m, Action::Trade { acct: BOB, sell: BASE, amount: size, min_out: 1 });
            let b = batches(&m);
            let (covered, sold, paid): (u64, u64, u64) = (b.iter().map(|x| x.bought).sum(), b.iter().map(|x| x.sold).sum(), b.iter().map(|x| x.displacer_paid).sum());
            let tr = m.events.iter().find_map(|e| if let Event::Trade { amount, out, stopped, .. } = e { Some((*amount, *out, *stopped)) } else { None });
            match r {
                Err(why) => writeln!(text, "    an order of {size} base (${}): REFUSED: \"{why}\"", size / 100).unwrap(),
                Ok(()) => {
                    let (amount, out, stopped) = tr.unwrap();
                    writeln!(text, "    an order of {size} base (${}): goes through: {amount} sold for {out} quote, {stopped} of it did not trade; debt covered {covered} of 100,000 ({sold} base of alice's collateral sold, bob paid {paid} for the crossing); alice still owes {}, her worth at 1:1 changed by {:+}", size / 100, debt_of(&m, ALICE), worth(&m, ALICE) - before).unwrap();
                    // the taker's side of the cover (a cascade beyond it is the margin's own)
                    let taker_side: u64 = b.iter().filter(|x| x.cause == "trade").map(|x| x.sold).sum();
                    assert!(taker_side <= size, "the taker's side of the cover is no larger than the order's own volume");
                }
            }
        }
    }
    say(10, format!("1. THE $1 ORDER AT THE EDGE. Pool 1,000,000 a side, fee 0.1%; alice owes 100,000 quote ($1,000 at 100 atoms to the dollar) at the lowest admissible ratio level; a no-limit order has walked the price to the very edge of her level; bob then sells base with a limit:\n{text}"));
}

// ------------------------------------------------------------ 2. C3 with an arbitrageur, and with the fee

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ArbAt {
    Never,
    /// After the push, before the order that crosses (split only).
    BetweenOrders,
    /// After mallory's sale(s), before her trade back.
    BeforeTradeBack,
}
/// The C3 script of tests/attacks.rs: alice owes 100,000 at ratio level
/// 160 (five times her debt); mallory sells 850,000 base, alone or split
/// (a no-limit order to the edge, then 10,000 with a limit), and buys
/// back. Returns (mallory, alice, arbitrageur) at the outside price of 1,
/// and what alice was charged.
fn c3(p: Params, split: bool, arb: ArbAt, next_block: bool) -> (i64, i64, i64, u64) {
    c3_sized(p, split, arb, next_block, 850_000)
}
fn c3_sized(p: Params, split: bool, arb: ArbAt, next_block: bool, push: u64) -> (i64, i64, i64, u64) {
    let mut m = market(p, 1_000_000);
    m.apply(&Action::Borrow { acct: ALICE, debt: QUOTE, amount: 100_000, level: 160 }).unwrap();
    m.apply(&Action::NewBlock { dt: 60 }).unwrap();
    let one: u128 = 1 << 32;
    let mut charged = 0;
    let mut note = |m: &Market| charged += batches(m).iter().map(|b| b.charged).sum::<u64>();
    let arb_now = |m: &mut Market| {
        if next_block {
            m.apply(&Action::NewBlock { dt: 1 }).unwrap();
        }
        // the arbitrageur trades until nothing more gains at the outside price
        for _ in 0..8 {
            if arbitrage(m, ARB, one, 0).is_none() {
                break;
            }
        }
    };
    let q0 = m.wallet[MALLORY][QUOTE];
    if split {
        let _ = m.apply(&Action::Trade { acct: MALLORY, sell: BASE, amount: push, min_out: 0 });
        note(&m);
        if arb == ArbAt::BetweenOrders {
            arb_now(&mut m);
        }
        if m.apply(&Action::Trade { acct: MALLORY, sell: BASE, amount: 10_000, min_out: 1 }).is_ok() {
            note(&m);
        }
    } else if m.apply(&Action::Trade { acct: MALLORY, sell: BASE, amount: push, min_out: 1 }).is_ok() {
        note(&m);
    }
    if arb == ArbAt::BeforeTradeBack {
        arb_now(&mut m);
    }
    let got = m.wallet[MALLORY][QUOTE] - q0;
    let _ = m.apply(&Action::Trade { acct: MALLORY, sell: QUOTE, amount: got, min_out: 0 });
    // and, as in the original script, the quote that alice's cover left in the relay
    if charged > 0 {
        let _ = m.apply(&Action::Trade { acct: MALLORY, sell: QUOTE, amount: 100_000, min_out: 0 });
    }
    invariants(&m).unwrap();
    (worth(&m, MALLORY), worth(&m, ALICE), worth(&m, ARB), charged)
}

#[test]
fn c3_with_an_arbitrageur_and_with_the_directional_fee() {
    let mut text = String::new();
    let base = |fee: u64| Params { taker_fee_ppm: fee, min_order: 1, min_borrow: 1, ..Params::default() };
    writeln!(text, "  (a) an arbitrageur at an outside price of 1 (the opening price), no cost of its own, who trades until nothing more gains; flat fee. Mallory, alice and the arbitrageur at 1 quote per base; 'charged' = base taken from alice for her 100,000 of debt.").unwrap();
    for fee in [0u64, 1_000] {
        for (split, name) in [(false, "one order with a limit"), (true, "split: no limit to the edge, then 10,000 with a limit")] {
            for (arb, when) in [(ArbAt::Never, "no arbitrageur, or all of mallory's legs in one transaction"), (ArbAt::BetweenOrders, "the arbitrageur between her two orders"), (ArbAt::BeforeTradeBack, "the arbitrageur after her sale, before her trade back")] {
                if arb == ArbAt::BetweenOrders && !split {
                    continue;
                }
                for next in [false, true] {
                    if arb == ArbAt::Never && next {
                        continue;
                    }
                    let (mal, alice, a, charged) = c3(base(fee), split, arb, next);
                    writeln!(text, "    fee {}%, {name}; {when}{}: mallory {mal:+}, alice {alice:+}, arbitrageur {a:+}; alice charged {charged}{}", fee as f64 / 10_000.0, if arb == ArbAt::Never { "" } else if next { " (in the next block)" } else { " (in the same block)" }, if mal > 0 { "  <-- PAYS" } else { "" }).unwrap();
                }
            }
        }
    }
    writeln!(text, "  (b) the directional fee on (base fee 0.1%, the fee's defaults), no arbitrageur. Mallory's push is away from the slow average and surcharged; her trade back is towards it.").unwrap();
    for (name, mode) in [("flat", FeeMode::Flat), ("setting A", FeeMode::A), ("setting B", FeeMode::B)] {
        for cap in [30_000u64, 100_000, 300_000] {
            if mode == FeeMode::Flat && cap != 30_000 {
                continue;
            }
            for split in [false, true] {
                let p = Params { dir: DirFee { mode, cap_ppm: cap, ..DirFee::default() }, ..base(1_000) };
                // she sizes the push herself: the best of a few sizes
                let (mut best, mut best_push) = (c3(p.clone(), split, ArbAt::Never, false), 850_000u64);
                for push in [900_000u64, 1_000_000, 1_150_000, 1_300_000, 1_600_000, 2_000_000] {
                    let r = c3_sized(p.clone(), split, ArbAt::Never, false, push);
                    if r.0 > best.0 {
                        best = r;
                        best_push = push;
                    }
                }
                let (mal, alice, _, charged) = best;
                writeln!(text, "    {name}{}, {}: her best push is {best_push} base: mallory {mal:+}, alice {alice:+}; alice charged {charged}{}", if mode == FeeMode::Flat { String::new() } else { format!(", cap {}%", cap / 10_000) }, if split { "split" } else { "one order" }, if mal > 0 { "  <-- PAYS" } else { "" }).unwrap();
            }
        }
    }
    say(20, format!("2. PUSH AND TRADE BACK (C3) WITH AN OUTSIDE PRICE. Pool 1,000,000 a side; alice owes 100,000 quote at ratio level 160 (five times her debt); mallory sells 850,000 base and buys back.\n{text}"));
}

// ------------------------------------------------------------ 3. the reference price as a moving average

/// Mallory holds the price at the edge of alice's level for `hold`
/// one-second blocks (a no-limit order each block, last in the block),
/// with or without an arbitrageur who acts first in every block; then
/// crosses with 10,000 and a limit, and trades back.
fn hold_and_cross(p: Params, hold: u64, arb: bool) -> (i64, i64, i64, u64, bool, &'static str) {
    let mut m = market(p, 1_000_000);
    m.apply(&Action::Borrow { acct: ALICE, debt: QUOTE, amount: 100_000, level: 160 }).unwrap();
    let one: u128 = 1 << 32;
    let q0 = m.wallet[MALLORY][QUOTE];
    let b0 = m.wallet[MALLORY][BASE];
    m.apply(&Action::NewBlock { dt: 60 }).unwrap();
    let _ = m.apply(&Action::Trade { acct: MALLORY, sell: BASE, amount: 850_000, min_out: 0 });
    for _ in 0..hold {
        m.apply(&Action::NewBlock { dt: 1 }).unwrap();
        if arb {
            for _ in 0..8 {
                if arbitrage(&mut m, ARB, one, 0).is_none() {
                    break;
                }
            }
        }
        let _ = m.apply(&Action::Trade { acct: MALLORY, sell: BASE, amount: 850_000, min_out: 0 });
    }
    m.apply(&Action::NewBlock { dt: 1 }).unwrap();
    let mut charged = 0;
    // was alice covered while the price was held (by the time step's interest)?
    let by_interest = m.debt[QUOTE].pos[ALICE].is_none();
    let crossed = m.apply(&Action::Trade { acct: MALLORY, sell: BASE, amount: 10_000, min_out: 1 }).is_ok() && {
        charged = batches(&m).iter().map(|b| b.charged).sum::<u64>();
        charged > 0
    };
    let how = if crossed { "her order crossed" } else if by_interest { "alice was covered by INTEREST while the price was held (no trade crossed; nobody is the displacer)" } else { "alice was not covered" };
    // she buys back all the base she sold, as far as her quote goes
    let sold = b0 - m.wallet[MALLORY][BASE];
    let got = m.wallet[MALLORY][QUOTE].saturating_sub(q0);
    let _ = m.apply(&Action::Trade { acct: MALLORY, sell: QUOTE, amount: got, min_out: 0 });
    if crossed {
        let _ = m.apply(&Action::Trade { acct: MALLORY, sell: QUOTE, amount: 100_000, min_out: 0 });
    }
    let _ = sold;
    invariants(&m).unwrap();
    (worth(&m, MALLORY), worth(&m, ALICE), worth(&m, ARB), charged, crossed, how)
}

#[test]
fn the_reference_price_as_a_moving_average() {
    let mut text = String::new();
    let base = |r: RefPrice| Params { taker_fee_ppm: 0, min_order: 1, min_borrow: 1, ref_price: r, ..Params::default() };
    let refs = [("spot at the level (default)", RefPrice::Spot), ("(i) the displaced pay the average", RefPrice::AveragePays), ("(ii) the order stops until the average is there", RefPrice::AverageStops)];
    writeln!(text, "  C3 within one block (fee 0; the average's window is 600 s and it stands at the opening price):").unwrap();
    for (name, r) in refs {
        for split in [false, true] {
            let (mal, alice, _, charged) = c3(base(r), split, ArbAt::Never, false);
            writeln!(text, "    {name}, {}: mallory {mal:+}, alice {alice:+}; alice charged {charged}{}", if split { "split" } else { "one order" }, if mal > 0 { "  <-- PAYS" } else { "" }).unwrap();
        }
    }
    writeln!(text, "  C3 held over blocks: mallory pushes to the edge of alice's level and keeps the price there (a no-limit order at the end of every one-second block), then crosses with 10,000 and a limit and trades back. With an arbitrageur (outside price 1, acting first in every block) she has to push again every block:").unwrap();
    for (label, interest) in [("interest running (the default rate)", true), ("interest OFF (rate 0), to see the rule alone", false)] {
        writeln!(text, "   {label}:").unwrap();
        for (name, r) in refs {
            for arb in [false, true] {
                for hold in [0u64, 1, 150, 600, 1800, 6000] {
                    if arb && hold > 150 {
                        continue;
                    }
                    let mut p = base(r);
                    if !interest {
                        p.rate_initial = 0;
                        p.rate_floor = 0;
                    }
                    let (mal, alice, a, charged, _, how) = hold_and_cross(p, hold, arb);
                    writeln!(text, "    {name}; held {hold} blocks, {}: {how}; mallory {mal:+}, alice {alice:+}, arbitrageur {a:+}; alice charged {charged} by a trade{}", if arb { "arbitrageur every block" } else { "no arbitrageur" }, if mal > 0 { "  <-- PAYS" } else { "" }).unwrap();
                }
            }
        }
    }
    say(30, format!("3. THE REFERENCE PRICE AS A MOVING AVERAGE (switch ref_price, off by default; window 600 s; 'reached' = within 1% of the price at the level).\n{text}"));
}

/// Longs at three ratio levels, none displacing another (as tests/dirfee_paths.rs).
fn with_longs(p: Params) -> Market {
    let mut m = Market::genesis(p, &["lp", "alice", "bob", "mallory", "arb", "taker"], &[[1 << 39; 2]; 6], LP, 1_000_000_000, 1_000_000_000);
    let st = m.p.ratio_stride;
    let who = [(ALICE, 30_000_000u64, 0i32), (BOB, 30_000_000, 4), (MALLORY, 30_000_000, 9)];
    let mut level = m.min_creation_level(QUOTE).unwrap();
    loop {
        let mut t = m.clone();
        if who.iter().all(|(a, amount, _)| t.apply(&Action::Borrow { acct: *a, debt: QUOTE, amount: *amount, level }).is_ok() && !t.events.iter().any(|e| matches!(e, Event::Batch(_)))) {
            break;
        }
        level += st;
    }
    for (a, amount, extra) in who.iter().rev() {
        m.apply(&Action::Borrow { acct: *a, debt: QUOTE, amount: *amount, level: level + extra * st }).unwrap();
    }
    m
}

/// What the two variants do to WHEN positions are covered when the
/// outside price really falls, and whether anyone ends short.
#[test]
fn the_reference_average_under_a_real_fall() {
    let mut text = String::new();
    let n = 7200;
    for path in [Path::JumpHold { size: -15 }, Path::Trend { total: -25 }] {
        writeln!(text, "  {}", path.name()).unwrap();
        for (name, r) in [("spot (default)", RefPrice::Spot), ("(i) average pays", RefPrice::AveragePays), ("(ii) average stops", RefPrice::AverageStops)] {
            let mut m = with_longs(Params { ref_price: r, ..Params::default() });
            let open = ((m.res[1] as u128) << 32) / m.res[0] as u128;
            let offs = path.offsets(n);
            let tk = Takers { chance_pct: 50, lo_ppm: 100, hi_ppm: 1000, outside_cost_ppm: None, seed: 11 };
            let o = drive(&mut m, path, n, 1, Some(ARB), TAKER, Some(tk), &mut |_, _, _| {});
            invariants(&m).unwrap();
            let short: u64 = o.losses.iter().map(|l| l.2).sum();
            writeln!(text, "    {name}: relay equity {:+.1} bp of holding; lag worst {} bp, over 100 bp in {} blocks; {} liquidation batch(es); short {short} atoms in {} loss event(s); the arbitrageur made {}", (o.equity_end - o.hold) as f64 / o.hold as f64 * 1e4, o.lag_max_bp, o.lag_over_100bp, o.batches.len(), o.losses.len(), o.arb_profit).unwrap();
            for (t, b) in &o.batches {
                let p_out = price_q32(open, offs[*t as usize]) as f64 / 4294967296.0;
                let pool = 2f64.powf(o.trace[*t as usize].0 as f64 / 4294967296.0);
                let debt: u64 = b.levels.iter().map(|l| l.debt).sum();
                let coll: u64 = b.levels.iter().map(|l| l.collateral).sum();
                writeln!(text, "        block {t:>5} ({}): pool {:.4}, outside {:.4}; debt {debt}; the covered were charged {} base, the causer paid {}; collateral less debt at the outside price {:+.2}% of the debt", b.cause, pool, p_out, b.charged, b.displacer_paid, (coll as f64 * p_out - debt as f64) / debt as f64 * 100.0).unwrap();
            }
        }
    }
    say(40, format!("3b. THE REFERENCE AVERAGE WHEN THE OUTSIDE PRICE REALLY FALLS. Pool 10^9 a side, three longs of 30,000,000 quote each, the arbitrageur and takers of tests/dirfee_paths.rs, flat fee 0.1%, 7200 one-second blocks:\n{text}"));
}
