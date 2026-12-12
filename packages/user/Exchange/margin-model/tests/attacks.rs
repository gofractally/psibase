//! The three attack examples of the reviews, under each setting of the two
//! displacement switches that remain. For each: what the attacker and the
//! victim end with, per token, against where they started.
//!
//! Numbers are the reviews' (x = y = 1,000,000), with the taker fee at 0
//! so they compare with the reviews' own, and again at the default fee.
use exchange_margin_model::check::invariants;
use exchange_margin_model::model::*;
use exchange_margin_model::params::{BandEdge, Params, PayRule, TradeSpot};
use std::fmt::Write;

const LP: Acct = 0;
const ALICE: Acct = 1;
const MALLORY: Acct = 2;
const M2: Acct = 3;
const CAROL: Acct = 4;
const BOB: Acct = 5;
const START: u64 = 100_000_000;

fn market(p: Params) -> Market {
    Market::genesis(p, &["lp", "alice", "mallory", "mallory2", "carol", "bob"], &[[START; 2]; 6], LP, 1_000_000, 1_000_000)
}
fn run(m: &mut Market, a: Action) {
    m.apply(&a).unwrap_or_else(|e| panic!("{a} refused: {}", e.0));
    invariants(m).unwrap();
}
/// Net result of an account per token, positions and orders closed.
fn net(m: &Market, a: Acct) -> [i64; 2] {
    assert!(m.debt[0].pos[a].is_none() && m.debt[1].pos[a].is_none());
    [m.wallet[a][0] as i64 - START as i64, m.wallet[a][1] as i64 - START as i64]
}
fn batch(m: &Market) -> Option<Batch> {
    m.events.iter().find_map(|e| if let Event::Batch(b) = e { Some(b.clone()) } else { None })
}

/// First review 2d: a heavy borrow raises the bound and the weakest is covered.
fn attack_2d(p: Params) -> ([i64; 2], [i64; 2], Batch) {
    let mut m = market(p);
    run(&mut m, Action::Borrow { acct: ALICE, debt: QUOTE, amount: 100_000, level: 26 });
    run(&mut m, Action::Borrow { acct: MALLORY, debt: QUOTE, amount: 100_000, level: 60 });
    let b = batch(&m).expect("the borrow displaces alice");
    // She trades back what the cover moved, and repays.
    run(&mut m, Action::Trade { acct: MALLORY, sell: QUOTE, amount: 100_000, min_out: 0 });
    run(&mut m, Action::Repay { acct: MALLORY, debt: QUOTE, ppm: 1_000_000 });
    (net(&m, MALLORY), net(&m, ALICE), b)
}
/// Review r3 B1: borrow while one's own band order keeps the victim alive, then pull it.
fn attack_b1(p: Params) -> ([i64; 2], [i64; 2], Batch) {
    let mut m = market(p);
    run(&mut m, Action::Borrow { acct: ALICE, debt: QUOTE, amount: 100_000, level: 26 });
    run(&mut m, Action::Post { acct: MALLORY, hold: QUOTE, tick: -25, amount: 100_000 });
    run(&mut m, Action::Borrow { acct: MALLORY, debt: QUOTE, amount: 100_000, level: 60 });
    assert!(batch(&m).is_none(), "the band keeps alice alive through the borrow");
    run(&mut m, Action::Cancel { acct: MALLORY, hold: QUOTE, tick: -25 });
    let b = batch(&m).expect("the cancel displaces alice");
    run(&mut m, Action::Trade { acct: MALLORY, sell: QUOTE, amount: 100_000, min_out: 0 });
    run(&mut m, Action::Repay { acct: MALLORY, debt: QUOTE, ppm: 1_000_000 });
    (net(&m, MALLORY), net(&m, ALICE), b)
}
/// Review r3 C3: push the price so a safe position is covered, trade back.
fn attack_c3(p: Params) -> ([i64; 2], [i64; 2], Batch) {
    let mut m = market(p);
    run(&mut m, Action::Borrow { acct: ALICE, debt: QUOTE, amount: 100_000, level: 160 });
    let q0 = m.wallet[MALLORY][QUOTE];
    // Her push states a limit (any price at all), so it may cross alice's level.
    run(&mut m, Action::Trade { acct: MALLORY, sell: BASE, amount: 850_000, min_out: 1 });
    let b = batch(&m).expect("the push covers alice");
    let got = m.wallet[MALLORY][QUOTE] - q0;
    run(&mut m, Action::Trade { acct: MALLORY, sell: QUOTE, amount: got, min_out: 0 });
    run(&mut m, Action::Trade { acct: MALLORY, sell: QUOTE, amount: 100_000, min_out: 0 });
    (net(&m, MALLORY), net(&m, ALICE), b)
}

#[test]
fn three_attacks_under_each_switch() {
    let mut out = String::new();
    let attacks: [(&str, fn(Params) -> ([i64; 2], [i64; 2], Batch)); 3] =
        [("2d borrow raises the bound", attack_2d), ("B1 borrow then cancel own band order", attack_b1), ("C3 push the price and trade back", attack_c3)];
    for fee in [0u64, Params::default().taker_fee_ppm] {
        writeln!(out, "taker fee {} ppm; relay 1,000,000 / 1,000,000; alice owes 100,000 quote; she keeps the 100,000 she borrowed", fee).unwrap();
        writeln!(out, "trades column: displacement for trades ON with the displaced charged the spot when the trade reaches their LEVEL (default), ON with the spot at the trade's START, or OFF").unwrap();
        writeln!(out, "{:<38} {:>9} {:>7} | {:>9} {:>9} | {:>9} {:>9} | {:>8} {:>8} {:>8}", "attack", "withdraw/", "trades", "mallory", "mallory", "alice", "alice", "cover", "alice", "mallory").unwrap();
        writeln!(out, "{:<38} {:>9} {:>7} | {:>9} {:>9} | {:>9} {:>9} | {:>8} {:>8} {:>8}", "", "cancel", "", "base", "quote", "base", "quote", "cost", "charged", "paid").unwrap();
        for (name, f) in attacks {
            for dp in [true, false] {
                for (dpt, spot, trades) in [(true, TradeSpot::AtLevel, "level"), (true, TradeSpot::AtStart, "start"), (false, TradeSpot::AtLevel, "OFF")] {
                    let p = Params { taker_fee_ppm: fee, min_order: 1, min_borrow: 1, displacer_pays: dp, displacer_pays_trades: dpt, trade_spot: spot, ..Params::default() };
                    let (mal, alice, b) = f(p);
                    let on = |v: bool| if v { "ON" } else { "OFF" };
                    // S5: valued at the opening spot (1 quote per base), with no position or order left open.
                    let gain = mal[0] + mal[1];
                    writeln!(out, "{:<38} {:>9} {:>7} | {:>9} {:>9} | {:>9} {:>9} | {:>8} {:>8} {:>8} | mallory {:>+7} alice {:>+7} at opening spot{}", name, on(dp), trades, mal[0], mal[1], alice[0], alice[1], b.sold, b.charged, b.displacer_paid, gain, alice[0] + alice[1], if gain > 0 { "  <-- GAIN WITHOUT PRICE RISK" } else { "" }).unwrap();
                    // Alice never pays more than the cover cost; under displacement, spot.
                    assert!(b.charged <= b.sold + 1);
                    // The negative tests: with displacement off the attack still pays.
                    if fee == 0 && ((name.starts_with("B1") && !dp) || (name.starts_with("C3") && !dpt)) {
                        assert_eq!(gain, 11_112, "{name} must still show its gain with displacement off");
                    }
                    if b.displacer.is_some() && fee == 0 && (spot == TradeSpot::AtStart || !name.starts_with("C3")) {
                        assert_eq!(b.charged, 100_000, "displaced: charged spot, one base per quote");
                        // Forcing the cover and trading back gains nothing.
                        assert!(mal[0] <= 0 || mal[1] < 0 && (mal[0] as i128) <= -(mal[1] as i128), "{name}: {mal:?}");
                    }
                }
            }
        }
        writeln!(out).unwrap();
    }
    println!("{out}");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("findings");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("attacks.txt"), &out).unwrap();
}

/// Everything an account has in the market and outside it, per token:
/// wallet, resting orders, unpaid interest, collateral less debt.
fn worth(m: &Market, a: Acct) -> [i64; 2] {
    let mut w = [m.wallet[a][0] as i64 - START as i64, m.wallet[a][1] as i64 - START as i64];
    for h in 0..2 {
        for (t, _) in &m.book[h] {
            w[h] += m.order_size(a, h, *t).unwrap_or(0) as i64;
        }
        w[h] += (m.claims[a][h] >> FP) as i64;
        if let Some(p) = m.debt[h].pos[a] {
            w[1 - h] += m.locked_for(p.units, p.level) as i64;
            w[h] -= ceil_atoms(exchange_margin_model::wide::muldiv_ceil(p.units, m.debt[h].sd, m.debt[h].shares)) as i64;
        }
    }
    w
}

/// S5 for the review's A1, D9 and D10: what the attacker ends with,
/// valued at the opening spot, against the same run without the attack.
#[test]
fn band_and_own_order_attacks() {
    let mut out = String::new();
    let month = 86_400 * 30;
    // A1: borrowed funds resting in one's own bid count as "no debt", so no
    // collateral is needed, and the bid then fills. The model's debt is
    // gross (the accepted repair): the borrow needs its collateral whatever
    // the funds then do.
    {
        let mut m = market(Params::default());
        let floor = m.min_creation_level(QUOTE).unwrap();
        let thin = m.clone().apply(&Action::Borrow { acct: MALLORY, debt: QUOTE, amount: 100_000, level: -m.p.ticks });
        let below = m.clone().apply(&Action::Borrow { acct: MALLORY, debt: QUOTE, amount: 100_000, level: floor - m.p.ratio_stride });
        assert!(thin.is_err() && below.is_err());
        let mut level = floor;
        while m.clone().apply(&Action::Borrow { acct: MALLORY, debt: QUOTE, amount: 100_000, level }).is_err() {
            level += m.p.ratio_stride;
        }
        run(&mut m, Action::Borrow { acct: MALLORY, debt: QUOTE, amount: 100_000, level });
        let ratio = m.locked_for(m.debt[QUOTE].pos[MALLORY].map_or(0, |p| p.units), level) as f64 / 100_000.0;
        run(&mut m, Action::Post { acct: MALLORY, hold: QUOTE, tick: -1, amount: 100_000 });
        run(&mut m, Action::Trade { acct: M2, sell: BASE, amount: 101_500, min_out: 0 });
        let w = [worth(&m, MALLORY), worth(&m, M2)];
        writeln!(out, "A1 borrowed funds resting in a bid, then filled: a borrow with no collateral is REFUSED (below the creation bound); with collateral at the bound (ratio {ratio:.3} base per quote, locked whatever the borrowed funds do) the fill leaves mallory {:?} and her second account {:?} per token: together {:+} at the opening spot (the fee and the second account's own slippage). Not possible as an attack in the model.", w[0], w[1], w[0][0] + w[0][1] + w[1][0] + w[1][1]).unwrap();
        assert!(w[0][0] + w[0][1] + w[1][0] + w[1][1] <= 0);
    }
    // D9: a dust position at the creation bound moves the band's edge, and so who is paid.
    for (label, edge, pay, part) in [("default (edge at the worst ratio, pay by size)", BandEdge::RMin, PayRule::BySize, false), ("the same with minimum cover ON", BandEdge::RMin, PayRule::BySize, true), ("edge at the relay-only cover price", BandEdge::RelayCover, PayRule::BySize, false), ("pay nearest first", BandEdge::RMin, PayRule::NearestFirst, false)] {
        let run_it = |dust: bool| -> ([i64; 2], [i64; 2], u64) {
            let mut m = market(Params { band_edge: edge, pay_rule: pay, partial_cover: part, ..Params::default() });
            run(&mut m, Action::Borrow { acct: BOB, debt: QUOTE, amount: 100_000, level: 100 });
            run(&mut m, Action::Post { acct: CAROL, hold: QUOTE, tick: -60, amount: 200_000 });
            run(&mut m, Action::Post { acct: MALLORY, hold: QUOTE, tick: -5, amount: 200_000 });
            if dust {
                let mut level = m.min_creation_level(QUOTE).unwrap();
                while m.clone().apply(&Action::Borrow { acct: M2, debt: QUOTE, amount: 100, level }).is_err() {
                    level += m.p.ratio_stride;
                }
                run(&mut m, Action::Borrow { acct: M2, debt: QUOTE, amount: 100, level });
            }
            run(&mut m, Action::NewBlock { dt: month });
            run(&mut m, Action::Poke { acct: LP });
            let (wm, w2, wc) = (worth(&m, MALLORY), worth(&m, M2), worth(&m, CAROL));
            ([wm[0] + w2[0], wm[1] + w2[1]], wc, m.band(QUOTE).0)
        };
        let (plain, carol0, band0) = run_it(false);
        let (dust, carol1, band1) = run_it(true);
        let gain = dust[0] + dust[1] - plain[0] - plain[1];
        writeln!(out, "D9 a dust position moves the band's edge, {label}: over 30 days mallory's bid earns {} quote without the dust position (band {band0}) and {} with it (band {band1}); carol's far bid earns {} and then {}. Mallory's gain from 100 atoms of debt: {gain:+} at the opening spot{}", plain[1], dust[0] + dust[1], carol0[1], carol1[1], if gain > 0 { "  <-- GAIN WITHOUT PRICE RISK" } else { "" }).unwrap();
    }
    // D10: borrow, and earn the lenders' part of everybody's interest on a band order.
    for (label, same) in [("the order under the borrower's own account", true), ("the order under a second account", false)] {
        let run_it = |attack: bool| -> ([i64; 2], [i64; 2]) {
            let mut m = market(Params::default());
            run(&mut m, Action::Borrow { acct: BOB, debt: QUOTE, amount: 100_000, level: 60 });
            if attack {
                run(&mut m, Action::Borrow { acct: MALLORY, debt: QUOTE, amount: 100_000, level: 60 });
                run(&mut m, Action::Post { acct: if same { MALLORY } else { M2 }, hold: QUOTE, tick: -20, amount: 250_000 });
            }
            run(&mut m, Action::NewBlock { dt: month });
            run(&mut m, Action::Poke { acct: LP });
            let (wm, w2) = (worth(&m, MALLORY), worth(&m, M2));
            ([wm[0] + w2[0], wm[1] + w2[1]], worth(&m, BOB))
        };
        let (plain, bob0) = run_it(false);
        let (att, bob1) = run_it(true);
        let gain = att[0] + att[1] - plain[0] - plain[1];
        writeln!(out, "D10 borrow and earn on a band order, {label}: over 30 days mallory pays interest on 100,000 and her band order is paid the lenders' part of all interest: net {gain:+} at the opening spot{}; bob's interest for the month is {} without her and {} with her (one gap, so the rate has not yet stepped)", if gain > 0 { "  <-- GAIN WITHOUT PRICE RISK" } else { "" }, -bob0[1], -bob1[1]).unwrap();
    }
    println!("{out}");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("findings");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("attacks-more.txt"), &out).unwrap();
}

/// An order with no limit has priced no crossing in: it fills up to the
/// liquidation level and stops there. Mallory's push covers nobody.
#[test]
fn c3_a_push_with_no_limit_stops_at_the_level() {
    let mut m = market(Params { taker_fee_ppm: 0, min_order: 1, min_borrow: 1, ..Params::default() });
    run(&mut m, Action::Borrow { acct: ALICE, debt: QUOTE, amount: 100_000, level: 160 });
    run(&mut m, Action::Trade { acct: MALLORY, sell: BASE, amount: 850_000, min_out: 0 });
    assert!(batch(&m).is_none() && m.debt[QUOTE].pos[ALICE].is_some());
    let stopped = m.events.iter().find_map(|e| if let Event::Trade { stopped, amount, .. } = e { Some((*stopped, *amount)) } else { None }).unwrap();
    assert!(stopped.0 > 0 && stopped.0 + stopped.1 == 850_000, "{stopped:?}");
    // One more atom would put alice under: the order stopped exactly there.
    let mut next = m.clone();
    next.p.displacer_pays_trades = false;
    next.apply(&Action::Trade { acct: MALLORY, sell: BASE, amount: 2_000, min_out: 0 }).unwrap();
    assert!(batch(&next).is_some());
    // A limit that does not cover the crossing stops at the same place.
    let mut m2 = market(Params { taker_fee_ppm: 0, min_order: 1, min_borrow: 1, ..Params::default() });
    run(&mut m2, Action::Borrow { acct: ALICE, debt: QUOTE, amount: 100_000, level: 160 });
    run(&mut m2, Action::Trade { acct: MALLORY, sell: BASE, amount: 850_000, min_out: 440_000 });
    assert!(batch(&m2).is_none() && m2.res == m.res);
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("findings");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("attacks-no-limit.txt"), format!("C3 with an order that gives no limit (or one that does not cover the crossing): of 850,000 base, {} trade and {} do not; the relay stops at {} / {}; alice keeps her position; nobody is covered.\n", stopped.1, stopped.0, m.res[0], m.res[1])).unwrap();
}

/// The push split in two: an order with no limit walks the price to the
/// edge of alice's level for nothing (it stops there), then a small order
/// with a limit crosses. "The spot at the trade's start" is then the edge.
#[test]
fn c3_split_in_two_orders() {
    let mut out = String::new();
    for (name, spot) in [("spot when the trade reaches the level", TradeSpot::AtLevel), ("spot at the trade's start", TradeSpot::AtStart)] {
        let mut m = market(Params { taker_fee_ppm: 0, min_order: 1, min_borrow: 1, trade_spot: spot, ..Params::default() });
        run(&mut m, Action::Borrow { acct: ALICE, debt: QUOTE, amount: 100_000, level: 160 });
        let q0 = m.wallet[MALLORY][QUOTE];
        run(&mut m, Action::Trade { acct: MALLORY, sell: BASE, amount: 850_000, min_out: 0 });
        assert!(batch(&m).is_none());
        run(&mut m, Action::Trade { acct: MALLORY, sell: BASE, amount: 10_000, min_out: 1 });
        let b = batch(&m).expect("the second order crosses");
        let got = m.wallet[MALLORY][QUOTE] - q0;
        run(&mut m, Action::Trade { acct: MALLORY, sell: QUOTE, amount: got, min_out: 0 });
        run(&mut m, Action::Trade { acct: MALLORY, sell: QUOTE, amount: 100_000, min_out: 0 });
        let (mal, alice) = (net(&m, MALLORY), net(&m, ALICE));
        writeln!(out, "C3 split in two orders (no limit to the edge, then 10,000 with a limit), fee 0, the displaced charged the {name}: mallory {:+}, alice {:+} at the opening spot; alice was charged {} base for 100,000 of debt{}", mal[0] + mal[1], alice[0] + alice[1], b.charged, if mal[0] + mal[1] > 0 { "  <-- GAIN WITHOUT PRICE RISK" } else { "" }).unwrap();
    }
    println!("{out}");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("findings");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("attacks-c3-split.txt"), &out).unwrap();
}
