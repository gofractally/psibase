//! The owner's decision of note section 0a item 6: a minimum order size
//! and a fixed per-action cost standing for fuel. Neither amount is set.
//! Both are parameters (`min_order`, `min_borrow`, `min_trade` set to one
//! number; `fuel`), swept here, and five findings re-judged against them:
//! D9, the $1 order at the edge, repeated tiny covers by interest, the
//! rounding-dust shortfalls, and order splitting under the directional
//! fee. Written to findings/min-order.txt.
use exchange_margin_model::check::{apply_checked, invariants, Depth};
use exchange_margin_model::gen::{random_run_in, Mix};
use exchange_margin_model::model::*;
use exchange_margin_model::params::*;
use exchange_margin_model::wide::muldiv_ceil;
use std::fmt::Write;
use std::sync::Mutex;

const LP: Acct = 0;
const ALICE: Acct = 1;
const MALLORY: Acct = 2;
const M2: Acct = 3;
const CAROL: Acct = 4;
const BOB: Acct = 5;
static OUT: Mutex<Vec<(u32, String)>> = Mutex::new(Vec::new());

fn say(order: u32, text: String) {
    println!("{text}");
    let mut o = OUT.lock().unwrap();
    o.push((order, text));
    o.sort();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("findings");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("min-order.txt"), o.iter().map(|(_, t)| format!("{t}\n")).collect::<String>()).unwrap();
}
fn with_min(min: u64, fuel: u64) -> Params {
    Params { min_order: min, min_borrow: min, min_trade: min, fuel, ..Params::default() }
}
fn market(p: Params, pool: u64) -> Market {
    let start = pool.saturating_mul(100).min(1 << 39);
    Market::genesis(p, &["lp", "alice", "mallory", "mallory2", "carol", "bob"], &[[start; 2]; 6], LP, pool, pool)
}
fn run(m: &mut Market, a: Action) {
    m.apply(&a).unwrap_or_else(|e| panic!("{a} refused: {}", e.0));
    invariants(m).unwrap();
}
fn debt_of(m: &Market, d: usize, a: Acct) -> u64 {
    m.debt[d].pos[a].map_or(0, |p| ceil_atoms(muldiv_ceil(p.units, m.debt[d].sd, m.debt[d].shares)))
}
/// Everything an account has, both tokens one for one (fuel paid is gone from the wallet).
fn worth(m: &Market, a: Acct) -> i128 {
    let mut w = m.wallet[a][0] as i128 + m.wallet[a][1] as i128;
    for h in 0..2 {
        for t in m.book[h].keys() {
            w += m.order_size(a, h, *t).unwrap_or(0) as i128;
        }
        w += (m.claims[a][h] >> FP) as i128;
        if let Some(p) = m.debt[h].pos[a] {
            w += m.locked_for(p.units, p.level) as i128 - debt_of(m, h, a) as i128;
        }
    }
    w
}
fn try_lowest(m: &Market, acct: Acct, amount: u64) -> Option<i32> {
    let mut level = m.min_creation_level(QUOTE)?;
    while m.clone().apply(&Action::Borrow { acct, debt: QUOTE, amount, level }).is_err() {
        level += m.p.ratio_stride;
        if level > m.p.ticks {
            return None;
        }
    }
    Some(level)
}
fn lowest(m: &Market, acct: Acct, amount: u64) -> i32 {
    try_lowest(m, acct, amount).expect("the borrow is admitted at some level")
}
const MINS: [u64; 5] = [1, 100, 10_000, 100_000, 1_000_000];
const FUELS: [u64; 3] = [0, 10, 1_000];

/// D9: a position at the bound moves the band's edge, and so who is paid.
/// The position must now be at least the minimum; it pays interest on
/// that, and its two actions pay fuel.
#[test]
fn d9_the_dust_position_against_the_minimum() {
    let mut text = String::new();
    for pool in [1_000_000u64, 1_000_000_000] {
        let k = pool / 1_000_000;
        writeln!(text, "  pool {pool} a side (bob owes {}, carol's far bid {}, mallory's near bid {}); mallory's gain over 30 days from adding the least position the minimum allows, at the lowest admissible level:", 100_000 * k, 200_000 * k, 200_000 * k).unwrap();
        for fuel in FUELS {
            let mut row = format!("    fuel {fuel:>5}:");
            for min in MINS {
                let run_it = |dust: bool| -> Option<(i128, u64)> {
                    let mut m = market(with_min(min, fuel), pool);
                    m.apply(&Action::Borrow { acct: BOB, debt: QUOTE, amount: 100_000 * k, level: 100 }).ok()?;
                    m.apply(&Action::Post { acct: CAROL, hold: QUOTE, tick: -60, amount: 200_000 * k }).ok()?;
                    m.apply(&Action::Post { acct: MALLORY, hold: QUOTE, tick: -5, amount: 200_000 * k }).ok()?;
                    let w0 = worth(&m, MALLORY) + worth(&m, M2);
                    if dust {
                        let level = try_lowest(&m, M2, min)?;
                        m.apply(&Action::Borrow { acct: M2, debt: QUOTE, amount: min, level }).ok()?;
                    }
                    run(&mut m, Action::NewBlock { dt: 86_400 * 30 });
                    run(&mut m, Action::Poke { acct: LP });
                    Some((worth(&m, MALLORY) + worth(&m, M2) - w0, m.band(QUOTE).0))
                };
                let Some(plain) = run_it(false) else {
                    write!(row, "  min {min}: (bob's own 100,000 is below it)").unwrap();
                    continue;
                };
                match run_it(true) {
                    Some(d) => write!(row, "  min {min}: {:+}{}", d.0 - plain.0, if d.0 > plain.0 { " PAYS" } else { "" }).unwrap(),
                    None => write!(row, "  min {min}: refused").unwrap(),
                }
            }
            writeln!(text, "{row}").unwrap();
        }
    }
    say(10, format!("D9: A POSITION AT THE BOUND HALVES THE BAND (default switches; the gain is the extra interest mallory's bid earns because carol's far bid falls outside the band, less the interest on mallory's own position and the fuel of her one extra action).\n{text}"));
}

/// The $1 order at the edge under partial liquidation: the smallest order
/// that is not refused, by level size. A minimum order at or above it
/// means no admissible order is refused for being smaller than its cover.
#[test]
fn the_smallest_order_that_goes_through_at_the_edge() {
    let mut text = String::new();
    for pool in [1_000_000u64, 1_000_000_000] {
        for debt_pct in [1u64, 5, 10] {
            let debt = pool / 100 * debt_pct;
            let edge = |small: bool| -> Market {
                let p = Params { partial_cover: true, partial_small_fills: small, min_order: 1, min_borrow: 1, ..Params::default() };
                let mut m = market(p, pool);
                let level = lowest(&m, ALICE, debt);
                run(&mut m, Action::Borrow { acct: ALICE, debt: QUOTE, amount: debt, level });
                run(&mut m, Action::Trade { acct: MALLORY, sell: BASE, amount: pool / 2, min_out: 0 });
                assert!(m.debt[QUOTE].pos[ALICE].is_some());
                m
            };
            let m = edge(false);
            let goes = |size: u64| m.clone().apply(&Action::Trade { acct: BOB, sell: BASE, amount: size, min_out: 1 }).is_ok();
            let (mut lo, mut hi) = (1u64, pool / 2);
            assert!(goes(hi) && !goes(lo));
            while lo + 1 < hi {
                let mid = lo + (hi - lo) / 2;
                if goes(mid) {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            // what that smallest order covers
            let mut t = m.clone();
            t.apply(&Action::Trade { acct: BOB, sell: BASE, amount: hi, min_out: 1 }).unwrap();
            let covered: u64 = t.events.iter().map(|e| if let Event::Batch(b) = e { b.bought } else { 0 }).sum();
            writeln!(text, "  pool {pool}, the level owes {debt} ({debt_pct}% of the pool): the smallest order that goes through is {hi} base ({:.2}% of the level's debt, {:.3}% of the pool); it covers {covered} ({:.1}% of the level). Every smaller order is refused.", hi as f64 / debt as f64 * 100.0, hi as f64 / pool as f64 * 100.0, covered as f64 / debt as f64 * 100.0).unwrap();
        }
    }
    say(20, format!("THE $1 ORDER AT THE EDGE (partial liquidation ON; a level at the lowest admissible ratio, the price walked to its very edge; ratio levels every 2%):\n{text}  A minimum order does not make a small order go through; it only names the size below which nobody may send one. It removes the refusal when it is at least the size above, which is a share of the LEVEL, not a number of atoms."));
}

/// Interest at the bound with partial liquidation: a cover every few
/// blocks. A cover is now at least the minimum order (else the whole level).
#[test]
fn repeated_tiny_covers_by_interest() {
    let mut text = String::new();
    let d = Params::default();
    for min in [0u64, 100, 10_000, 100_000, 1_000_000] {
        let p = Params { partial_cover: true, rate_initial: d.rate_ceiling, rate_floor: d.rate_ceiling, min_order: 1, min_borrow: 1, min_trade: min, ..d.clone() };
        let mut m = market(p, 1_000_000);
        let level = lowest(&m, ALICE, 100_000);
        run(&mut m, Action::Borrow { acct: ALICE, debt: QUOTE, amount: 100_000, level });
        let a0 = worth(&m, ALICE);
        let (mut n, mut covered, mut smallest, mut whole) = (0, 0u64, u64::MAX, 0);
        for _ in 0..4320 {
            let f = apply_checked(&mut m, &Action::NewBlock { dt: 600 }, Depth::Plain);
            assert!(f.hard.is_none());
            let f = apply_checked(&mut m, &Action::Poke { acct: LP }, Depth::Solvency);
            assert!(f.hard.is_none(), "{:?}", f.hard);
            for e in &m.events {
                if let Event::Batch(b) = e {
                    n += 1;
                    covered += b.bought;
                    smallest = smallest.min(b.bought);
                    whole += u64::from(b.partial_ppm == 0);
                }
            }
        }
        writeln!(text, "  least cover {min}: {n} covers in 30 days ({whole} of them of the whole level), {covered} of debt covered, the smallest {}; alice still owes {}; her worth changed by {:+}", if smallest == u64::MAX { 0 } else { smallest }, debt_of(&m, QUOTE, ALICE), worth(&m, ALICE) - a0).unwrap();
    }
    say(30, format!("REPEATED COVERS BY INTEREST (partial liquidation ON; pool 1,000,000; alice owes 100,000 at the lowest level; the rate held at 500% a year; a block every 600 s for 30 days; nothing trades). The time step's covers have no sender, so fuel does not touch them; the minimum is applied as the least debt a partial cover takes:\n{text}"));
}

/// The rounding-dust findings of the random search, by minimum.
#[test]
fn rounding_dust_against_the_minimum() {
    let mut text = String::new();
    for min in [1u64, 100, 10_000, 1_000_000] {
        for (label, mix) in [("usual sizes", Mix::Usual), ("orders of 1 to 300 atoms mixed in", Mix::Dust)] {
            let (mut dust, mut s4, mut applied, mut batches) = (0u64, 0u64, 0u64, 0u64);
            let mut worst_rel = 0f64;
            for seed in 0..6u64 {
                let r = random_run_in(with_min(min, 0), seed, 3000, 0, mix);
                assert!(r.hard.is_none(), "min {min} seed {seed}: {:?}", r.hard);
                applied += r.applied;
                batches += r.batches;
                for (n, detail, _) in &r.soft {
                    assert!(!(n.starts_with("S2-") || *n == "S4-equity-not-redeemable"), "min {min}: {n}: {detail}");
                    if *n == "dust-shortfall" {
                        dust += 1;
                        // "<k> atom(s) short on a <cause> cover of <n> <token> ..."
                        let w: Vec<&str> = detail.split_whitespace().collect();
                        let short: f64 = w[0].parse().unwrap();
                        let of: f64 = w.iter().position(|x| *x == "of").and_then(|i| w[i + 1].parse().ok()).unwrap_or(1.0);
                        worst_rel = worst_rel.max(short / of);
                    }
                    if *n == "S4-short-by-rounding-dust-only" {
                        s4 += 1;
                    }
                }
            }
            writeln!(text, "  minimum {min}, {label}: {applied} actions applied, {batches} covers; a cover short by rounding dust {dust} times, at worst {:.5}% of the cover; relay equity short by dust alone {s4} times", worst_rel * 100.0).unwrap();
        }
    }
    say(40, format!("ROUNDING DUST (6 seeds of 3000 random actions, pools of 10^6 to 5*10^7; S1 to S4 after every action; fuel does not enter: it goes to a sink outside the market, not to relay equity):\n{text}  The dust is a few atoms a cover whatever the size, so no minimum removes it; a minimum bounds it relative to the smallest cover."));
}

/// Order splitting under the directional fee, with fuel and a minimum.
#[test]
fn splitting_under_the_directional_fee_with_fuel() {
    let mut text = String::new();
    let pool = 1_000_000_000u64;
    let amount = pool / 12;
    for fuel in FUELS {
        for min in [1u64, 1_000_000, 10_000_000] {
            let p = Params { dir: DirFee { mode: FeeMode::A, ..DirFee::default() }, ..with_min(min, fuel) };
            let mut m0 = market(p, pool);
            run(&mut m0, Action::NewBlock { dt: 1 });
            run(&mut m0, Action::Poke { acct: LP });
            let buy = |m: &mut Market, pieces: u64, gap: u64| -> Option<i128> {
                let w0 = worth(m, BOB);
                for i in 0..pieces {
                    let part = if i + 1 == pieces { amount - (amount / pieces) * (pieces - 1) } else { amount / pieces };
                    m.apply(&Action::Trade { acct: BOB, sell: QUOTE, amount: part, min_out: 0 }).ok()?;
                    if gap > 0 && i + 1 < pieces {
                        m.apply(&Action::NewBlock { dt: gap }).unwrap();
                    }
                }
                invariants(m).unwrap();
                Some(worth(m, BOB) - w0)
            };
            let whole = buy(&mut m0.clone(), 1, 0).unwrap();
            let mut row = format!("  fuel {fuel:>5}, minimum {min:>8}: one order {whole:+}");
            for pieces in [10u64, 100] {
                match buy(&mut m0.clone(), pieces, 0) {
                    Some(w) => write!(row, "; {pieces} pieces in one block {:+} against it", w - whole).unwrap(),
                    None => write!(row, "; {pieces} pieces: refused (below the minimum)").unwrap(),
                }
            }
            match buy(&mut m0.clone(), 16, 300) {
                Some(w) => write!(row, "; 16 pieces 300 s apart (nobody else trading) {:+} against it{}", w - whole, if w > whole { " PAYS" } else { "" }).unwrap(),
                None => write!(row, "; 16 pieces over time: refused").unwrap(),
            }
            writeln!(text, "{row}").unwrap();
        }
    }
    say(50, format!("ORDER SPLITTING UNDER THE DIRECTIONAL FEE (setting A, pool 10^9; a buy of {amount} quote, 8.3% of the pool; bob's worth at 1:1, fuel included):\n{text}  In one block splitting never gains (the named test) and each piece pays fuel. Spread over time it is not splitting but patience: the averages and the deviation follow, and the surcharge is what the fee asks of those who will not wait."));
}
