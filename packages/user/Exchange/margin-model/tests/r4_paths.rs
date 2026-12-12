//! Stage 6: relay equity over the four outside price paths under the
//! relay's discipline of rules r4, against the flat-fee market and against
//! the earlier fee setting A; the lag behind the outside price; the volume
//! lost where takers have another venue; and the discipline's numbers
//! swept. Same world as tests/dirfee_paths.rs (src/sim.rs): pool 10^9 a
//! side, 7200 one-second blocks, an arbitrageur who trades only when it
//! gains at the outside price, one uninformed taker in half the blocks.
//! Written to findings/r4-paths.txt.
use exchange_margin_model::check::invariants;
use exchange_margin_model::model::*;
use exchange_margin_model::params::*;
use exchange_margin_model::sim::*;
use std::fmt::Write;

const LP: Acct = 0;
const ARB: Acct = 1;
const TAKER: Acct = 2;
const POOL: u64 = 1_000_000_000;
const N: u64 = 7200;

fn market(p: Params) -> Market {
    Market::genesis(p, &["lp", "arb", "taker", "alice", "bob", "carol"], &[[1 << 39; 2]; 6], LP, POOL, POOL)
}
fn bp(v: i128, of: i128) -> f64 {
    v as f64 / of as f64 * 10_000.0
}
fn takers(cost: Option<u64>) -> Takers {
    Takers { chance_pct: 50, lo_ppm: 100, hi_ppm: 1000, outside_cost_ppm: cost, seed: 11 }
}
fn r4(f: &dyn Fn(&mut Params)) -> Params {
    let mut p = Params::default();
    f(&mut p);
    p
}
fn settings() -> Vec<(String, Params)> {
    let a = Params { dir: DirFee { mode: FeeMode::A, ..DirFee::default() }, ..Params::daily() };
    vec![
        ("flat 0.1% (r3)".into(), Params::daily()),
        ("setting A (r3)".into(), a),
        ("r4 default (5%, 600 s)".into(), Params::default()),
        ("r4 2%, 3600 s".into(), r4(&|p| { p.speed_ppm = 20_000; p.maint_margin_ppm = 20_000; p.dir.slow_window = 3_600; p.nochase_window = 3_600; })),
        ("r4 2%, 600 s".into(), r4(&|p| { p.speed_ppm = 20_000; p.maint_margin_ppm = 20_000; })),
        ("r4 3%, 600 s".into(), r4(&|p| { p.speed_ppm = 30_000; p.maint_margin_ppm = 30_000; })),
        ("r4 5%, 300 s".into(), r4(&|p| { p.dir.slow_window = 300; p.nochase_window = 300; })),
        ("r4 5%, 3600 s".into(), r4(&|p| { p.dir.slow_window = 3_600; p.nochase_window = 3_600; })),
        ("r4 10%, 600 s".into(), r4(&|p| { p.speed_ppm = 100_000; p.maint_margin_ppm = 100_000; })),
        ("r4 cap 0.5%".into(), r4(&|p| p.dir.cap_ppm = 5_000)),
        ("r4 cap 1%".into(), r4(&|p| p.dir.cap_ppm = 10_000)),
        ("r4 cap 10%".into(), r4(&|p| p.dir.cap_ppm = 100_000)),
        ("r4 no surcharge".into(), r4(&|p| p.dir.cap_ppm = p.taker_fee_ppm)),
        ("r4 start 2 dev".into(), r4(&|p| p.dir.start_steps = 8)),
        ("r4 floor 1%".into(), r4(&|p| p.dir.vol_floor_ppm = 10_000)),
        ("r4 no chase".into(), r4(&|p| p.nochase_window = 0)),
    ]
}
fn paths() -> Vec<Path> {
    vec![Path::Oscillate { amp: 3, periods: 6 }, Path::Trend { total: 30 }, Path::JumpHold { size: 10 }, Path::JumpRevert { size: 10, hold: 600 }]
}

#[test]
fn relay_equity_on_the_four_paths() {
    let mut out = String::from("RELAY EQUITY ON THE FOUR PRICE PATHS, RULES r4 AGAINST THE FLAT FEE AND SETTING A. Pool 10^9 a side, 7200 one-second blocks; an arbitrageur trades when it gains at the outside price after fees; in half the blocks one uninformed taker sells 0.01% to 0.1% of the pool, either side, whatever it costs. 'equity', 'vs flat': relay equity against holding the opening reserves, and against the flat fee's, in hundredths of a percent (bp) of the holding. 'lag': |pool price - outside price| after the arbitrageur, bp. 'unfilled': taker volume the relay refused at its speed limit. 'close': blocks after the jump until the pool is within 30 bp of outside.\n\n");
    let mut flat = vec![];
    for path in paths() {
        writeln!(out, "{}", path.name()).unwrap();
        writeln!(out, "  | setting | equity | vs flat | fees | surcharge and no-chase | arb volume (pools) | taker volume | unfilled | lag max | lag mean | blocks >50bp | close |\n  |---|---|---|---|---|---|---|---|---|---|---|---|").unwrap();
        for (name, p) in settings() {
            let mut m = market(p);
            let o = drive(&mut m, path, N, 1, Some(ARB), TAKER, Some(takers(None)), &mut |_, _, _| {});
            invariants(&m).unwrap();
            let h = o.hold;
            if name.starts_with("flat") {
                flat.push(o.equity_end);
            }
            let f = *flat.last().unwrap();
            let pool = 2 * POOL as i128;
            writeln!(out, "  | {name} | {:+.1} | {:+.1} | {:.1} | {:.1} | {:.2} | {:.2} | {:.2} | {} | {:.1} | {} | {} |", bp(o.equity_end - h, h), bp(o.equity_end - f, h), bp(o.fees, h), bp(o.surcharge, h), o.arb_volume as f64 / pool as f64, o.taker_volume as f64 / pool as f64, o.taker_lost_volume as f64 / pool as f64, o.lag_max_bp, o.lag_sum_bp as f64 / o.blocks as f64, o.lag_over_50bp, o.blocks_to_close.map_or("-".into(), |b| b.to_string())).unwrap();
        }
        writeln!(out).unwrap();
    }
    out.push_str("VOLUME LOST WHERE TAKERS HAVE ANOTHER VENUE at the outside price plus a cost. Share of the uninformed volume that leaves or is not filled, and relay equity against the flat fee's with the same venue (bp).\n  | path | setting | venue 0.3%: lost | equity vs flat | venue 1%: lost | equity vs flat |\n  |---|---|---|---|---|---|\n");
    for path in paths() {
        let mut base = [0i128; 2];
        for (name, p) in settings().into_iter().filter(|s| ["flat 0.1% (r3)", "setting A (r3)", "r4 default (5%, 600 s)", "r4 2%, 3600 s", "r4 cap 1%", "r4 no surcharge", "r4 10%, 600 s"].contains(&s.0.as_str())) {
            let mut cells = String::new();
            for (i, cost) in [3_000u64, 10_000].into_iter().enumerate() {
                let mut m = market(p.clone());
                let o = drive(&mut m, path, N, 1, Some(ARB), TAKER, Some(takers(Some(cost))), &mut |_, _, _| {});
                if name.starts_with("flat") {
                    base[i] = o.equity_end;
                }
                let all = o.taker_volume + o.taker_lost_volume;
                write!(cells, " {:.1}% | {:+.1} |", o.taker_lost_volume as f64 * 100.0 / all.max(1) as f64, bp(o.equity_end - base[i], o.hold)).unwrap();
            }
            writeln!(out, "  | {} | {name} |{cells}", path.name()).unwrap();
        }
    }
    println!("{out}");
    std::fs::write(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("findings").join("r4-paths.txt"), &out).unwrap();
}

/// A crash with borrowers: when they are covered, at what price, and whether anything is short.
#[test]
fn a_crash_with_borrowers_under_the_discipline() {
    let mut out = String::from("A CRASH WITH BORROWERS. Pool 10^9 a side; three longs owe 3% of the pool each at the lowest level admitted and 6 and 20 ratio levels above; the outside price falls. Blocks of 1 s, 7200 of them; the arbitrageur trades every block it gains.\n  | path | setting | first cover at block | last cover at block | covers | debt covered of 90,000,000 | pool above outside at the first cover | at the last | worst lag | losses | relay equity vs holding (bp) |\n  |---|---|---|---|---|---|---|---|---|---|---|\n");
    for (path, label) in [(Path::JumpHold { size: -15 }, "jump -15% and hold"), (Path::JumpHold { size: -30 }, "jump -30% and hold"), (Path::Trend { total: -25 }, "trend -25%"), (Path::JumpRevert { size: -15, hold: 600 }, "jump -15%, back after 600 s")] {
        for (name, p) in settings().into_iter().filter(|s| ["flat 0.1% (r3)", "setting A (r3)", "r4 default (5%, 600 s)", "r4 2%, 3600 s", "r4 2%, 600 s", "r4 5%, 300 s", "r4 10%, 600 s"].contains(&s.0.as_str())) {
            let mut m = market(p);
            let st = m.p.ratio_stride;
            let mut level = m.min_creation_level(QUOTE).unwrap();
            loop {
                let mut t = m.clone();
                if [(5usize, 20), (4, 6), (3, 0)].iter().all(|(a, up)| t.apply(&Action::Borrow { acct: *a, debt: QUOTE, amount: 30_000_000, level: level + up * st }).is_ok() && !t.events.iter().any(|e| matches!(e, Event::Batch(_)))) {
                    m = t;
                    break;
                }
                level += st;
            }
            let o = drive(&mut m, path, N, 1, Some(ARB), TAKER, None, &mut |_, _, _| {});
            invariants(&m).unwrap();
            let gap = |t: u64| o.trace[t as usize].0 - o.trace[t as usize].1;
            let pct = |g: i64| g as f64 / PCT as f64;
            let covered: u64 = o.batches.iter().map(|b| b.1.bought).sum();
            let loss: u64 = o.losses.iter().map(|l| l.2).sum();
            writeln!(out, "  | {label} | {name} | {} | {} | {} | {covered} | {} | {} | {} bp | {loss} | {:+.1} |", o.batches.first().map_or("-".into(), |b| b.0.to_string()), o.batches.last().map_or("-".into(), |b| b.0.to_string()), o.batches.len(), o.batches.first().map_or("-".into(), |b| format!("{:+.1}%", pct(gap(b.0)))), o.batches.last().map_or("-".into(), |b| format!("{:+.1}%", pct(gap(b.0)))), o.lag_max_bp, bp(o.equity_end - o.hold, o.hold)).unwrap();
        }
    }
    println!("{out}");
    std::fs::write(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("findings").join("r4-paths-crash.txt"), &out).unwrap();
}
