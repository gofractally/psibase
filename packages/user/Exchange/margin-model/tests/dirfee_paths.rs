//! The directional fee measured against today's flat fee over outside
//! price paths (src/sim.rs): relay equity against holding, lag behind the
//! outside price, when liquidations happen, and the volume that leaves.
//! Written to findings/dfee-paths.txt, dfee-lag.txt, dfee-volume.txt.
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

fn dir() -> std::path::PathBuf {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("findings");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
fn with(mode: FeeMode, f: &dyn Fn(&mut DirFee)) -> Params {
    let mut d = DirFee { mode, ..DirFee::default() };
    f(&mut d);
    Params { dir: d, ..Params::default() }
}
pub fn settings() -> Vec<(String, Params)> {
    let mut v: Vec<(String, Params)> = vec![("flat 0.1%".into(), Params::default())];
    for (mode, tag) in [(FeeMode::A, "A"), (FeeMode::B, "B")] {
        v.push((format!("{tag} default"), with(mode, &|_| {})));
        for cap in [5_000u64, 10_000, 100_000] {
            v.push((format!("{tag} cap {}%", cap as f64 / 10_000.0), with(mode, &|d| d.cap_ppm = cap)));
        }
        for slow in [600u64, 14_400] {
            v.push((format!("{tag} slow {slow}s"), with(mode, &|d| {
                d.slow_window = slow;
                d.vol_window = slow;
                d.vol_horizon = slow;
            })));
        }
        for (g, name) in [(585u32, "x1.5"), (2000, "x4")] {
            v.push((format!("{tag} growth {name}/dev"), with(mode, &|d| d.growth_milli = g)));
        }
        for floor in [1_000u64, 10_000] {
            v.push((format!("{tag} floor {}%", floor as f64 / 10_000.0), with(mode, &|d| d.vol_floor_ppm = floor)));
        }
    }
    for (mode, tag) in [(FeeMode::A, "A"), (FeeMode::B, "B")] {
        v.push((format!("{tag} vol per block"), with(mode, &|d| d.vol_sample = 1)));
    }
    for fast in [60u64, 900] {
        v.push((format!("B fast {fast}s"), with(FeeMode::B, &|d| d.fast_window = fast)));
    }
    v.push(("B start 0 dev".into(), with(FeeMode::B, &|d| d.start_steps = 0)));
    v
}
pub fn paths() -> Vec<Path> {
    vec![Path::Oscillate { amp: 3, periods: 6 }, Path::Trend { total: 30 }, Path::JumpHold { size: 10 }, Path::JumpRevert { size: 10, hold: 600 }, Path::Walk { step: 5, seed: 7 }]
}
fn takers(cost: Option<u64>) -> Takers {
    Takers { chance_pct: 50, lo_ppm: 100, hi_ppm: 1000, outside_cost_ppm: cost, seed: 11 }
}
fn market(p: Params) -> Market {
    Market::genesis(p, &["lp", "arb", "taker", "alice", "bob", "carol"], &[[1 << 39; 2]; 6], LP, POOL, POOL)
}
fn bp(v: i128, of: i128) -> f64 {
    v as f64 / of as f64 * 10_000.0
}

/// 1. Relay equity against the flat fee and against holding.
#[test]
fn relay_equity_over_outside_paths() {
    let mut out = String::from(
        "RELAY EQUITY OVER OUTSIDE PRICE PATHS. Pool 10^9 base and 10^9 quote, 7200 one-second blocks. Each block the outside price moves; an arbitrageur trades against the relay only when it gains at the outside price after fees (no cost of its own); then, in half the blocks, one uninformed taker sells a random side, 0.01% to 0.1% of the relay's reserve of it (mean 0.0275% of the pool a block, about 2 pools' worth over the run), whatever it costs. No resting orders, no debt.\nAll values at the outside price at the end, in hundredths of a percent (bp) of what holding the two opening reserves is then worth. 'equity' = reserves + fees + surcharge against holding; 'reserves' = the curve alone against holding (the impermanent loss); 'vs flat' = equity against the flat fee's equity. Volume in pools (the opening pool's value in quote). Lag = |pool price - outside price| after the arbitrageur, in bp of price: worst, mean, blocks over 50 bp; 'close' = blocks after the jump until the pool is within 30 bp.\n\n",
    );
    for path in paths() {
        writeln!(out, "{}", path.name()).unwrap();
        writeln!(out, "  {:<18} {:>8} {:>9} {:>7} {:>9} {:>8} {:>8} {:>8} {:>7} {:>7} {:>7} {:>6}", "setting", "equity", "reserves", "fees", "surcharge", "vs flat", "arb vol", "tkr vol", "lag max", "mean", ">50bp", "close").unwrap();
        let mut flat = 0i128;
        for (name, p) in settings() {
            let mut m = market(p);
            let o = drive(&mut m, path, N, 1, Some(ARB), TAKER, Some(takers(None)), &mut |_, _, _| {});
            invariants(&m).unwrap();
            let h = o.hold;
            if name.starts_with("flat") {
                flat = o.equity_end;
            }
            let pool = 2 * POOL as i128;
            writeln!(
                out,
                "  {:<18} {:>+8.1} {:>+9.1} {:>7.1} {:>9.1} {:>+8.1} {:>8.2} {:>8.2} {:>7} {:>7.1} {:>7} {:>6}",
                name,
                bp(o.equity_end - h, h),
                bp(o.reserves_end - h, h),
                bp(o.fees, h),
                bp(o.surcharge, h),
                bp(o.equity_end - flat, h),
                o.arb_volume as f64 / pool as f64,
                o.taker_volume as f64 / pool as f64,
                o.lag_max_bp,
                o.lag_sum_bp as f64 / o.blocks as f64,
                o.lag_over_50bp,
                o.blocks_to_close.map_or("-".into(), |b| b.to_string())
            )
            .unwrap();
        }
        writeln!(out).unwrap();
    }
    println!("{out}");
    std::fs::write(dir().join("dfee-paths.txt"), &out).unwrap();
}

/// 5. Takers with an outside venue: the share of uninformed flow that leaves.
#[test]
fn volume_lost_to_an_outside_venue() {
    let mut out = String::from(
        "VOLUME LOST. The same runs, but each uninformed taker has an outside venue at the outside price plus a cost: it trades here only if what it loses here against the outside price (fee and slippage) is no more than that cost on its size. 'left' = share of the uninformed volume that went outside; equity as before (bp of holding), net of the lost volume.\n\n",
    );
    let caps = [5_000u64, 10_000, 30_000, 100_000];
    let mut sets: Vec<(String, Params)> = vec![("flat 0.1%".into(), Params::default())];
    for (mode, tag) in [(FeeMode::A, "A"), (FeeMode::B, "B")] {
        for cap in caps {
            sets.push((format!("{tag} cap {}%", cap as f64 / 10_000.0), with(mode, &|d| d.cap_ppm = cap)));
        }
    }
    for cost in [1_500u64, 3_000, 10_000] {
        writeln!(out, "outside venue costs {}%", cost as f64 / 10_000.0).unwrap();
        for path in [Path::Oscillate { amp: 3, periods: 6 }, Path::Trend { total: 30 }, Path::JumpRevert { size: 10, hold: 600 }, Path::Walk { step: 5, seed: 7 }] {
            writeln!(out, "  {}", path.name()).unwrap();
            writeln!(out, "    {:<14} {:>7} {:>8} {:>8} {:>9} {:>8}", "setting", "left", "equity", "vs flat", "surcharge", "tkr vol").unwrap();
            let mut flat = 0i128;
            for (name, p) in &sets {
                let mut m = market(p.clone());
                let o = drive(&mut m, path, N, 1, Some(ARB), TAKER, Some(takers(Some(cost))), &mut |_, _, _| {});
                let h = o.hold;
                if name.starts_with("flat") {
                    flat = o.equity_end;
                }
                writeln!(out, "    {:<14} {:>6.1}% {:>+8.1} {:>+8.1} {:>9.1} {:>8.2}", name, o.taker_lost_volume as f64 / (o.taker_lost_volume + o.taker_volume).max(1) as f64 * 100.0, bp(o.equity_end - h, h), bp(o.equity_end - flat, h), bp(o.surcharge, h), o.taker_volume as f64 / (2 * POOL) as f64).unwrap();
            }
        }
        writeln!(out).unwrap();
    }
    println!("{out}");
    std::fs::write(dir().join("dfee-volume.txt"), &out).unwrap();
}

/// Longs at three ratio levels, none displacing another.
fn with_longs(p: Params) -> Market {
    let mut m = market(p);
    let st = m.p.ratio_stride;
    let who = [(3usize, 30_000_000u64, 0i32), (4, 30_000_000, 4), (5, 30_000_000, 9)];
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

/// 2. Lag and liquidations: the outside price falls; when is each level
/// covered, at what pool price against the outside one, and is anyone short.
#[test]
fn lag_and_when_liquidations_happen() {
    let mut out = String::from(
        "LAG AND LIQUIDATIONS. Pool 10^9 a side; three longs owe 30,000,000 quote each (9% of the pool's quote in all) at the lowest ratio levels that admit them and 4 and 9 grid steps above. The outside price falls; the arbitrageur (a limit on every order, so it may cross a liquidation level and pay the crossing) and the takers (no limit: they stop at a level) as before; interest runs.\nPer liquidation: the block, the pool price and the outside price then (against the opening price), what the cover paid per unit of base against the outside price, and the level's collateral less its debt valued at the OUTSIDE price just before (negative: under water in the real market while the pool still counted it solvent). 'short' = a loss event in the model (collateral did not pay the cover).\n\n",
    );
    let sets: Vec<(String, Params)> = settings().into_iter().filter(|(n, _)| n.starts_with("flat") || n.ends_with("default") || n.contains("cap 10%") || n.contains("cap 0.5%")).collect();
    for path in [Path::Trend { total: -25 }, Path::JumpHold { size: -15 }, Path::JumpHold { size: -30 }, Path::JumpRevert { size: -15, hold: 600 }, Path::Oscillate { amp: 10, periods: 3 }] {
        writeln!(out, "{}", path.name()).unwrap();
        for (name, p) in &sets {
            let mut m = with_longs(p.clone());
            let open = ((m.res[1] as u128) << 32) / m.res[0] as u128;
            let offs = path.offsets(N);
            let o = drive(&mut m, path, N, 1, Some(ARB), TAKER, Some(takers(None)), &mut |_, _, _| {});
            invariants(&m).unwrap();
            let h = o.hold;
            let short: u64 = o.losses.iter().map(|l| l.2).sum();
            writeln!(out, "  {:<14} equity {:+.1} bp of holding; lag worst {} bp, mean {:.1}, over 100 bp in {} blocks; {} liquidation batch(es); short {} atoms in {} loss event(s)", name, bp(o.equity_end - h, h), o.lag_max_bp, o.lag_sum_bp as f64 / N as f64, o.lag_over_100bp, o.batches.len(), short, o.losses.len()).unwrap();
            for (t, b) in &o.batches {
                let p_out = price_q32(open, offs[*t as usize]) as f64 / 4294967296.0;
                let pool = 2f64.powf(o.trace[*t as usize].0 as f64 / 4294967296.0);
                let debt: u64 = b.levels.iter().map(|l| l.debt).sum();
                let coll: u64 = b.levels.iter().map(|l| l.collateral).sum();
                let px = b.bought as f64 / b.sold as f64;
                writeln!(out, "      block {t:>5} ({}): pool {:.4}, outside {:.4} (pool {:+.2}% above); {} level(s), debt {debt}, bought at {:.4} quote per base ({:+.2}% against outside); collateral less debt at the outside price {:+.0} ({:+.2}% of the debt); causer paid {}", b.cause, pool, p_out, (pool / p_out - 1.0) * 100.0, b.levels.len(), px, (px / p_out - 1.0) * 100.0, coll as f64 * p_out - debt as f64, (coll as f64 * p_out - debt as f64) / debt as f64 * 100.0, b.displacer_paid).unwrap();
            }
        }
        writeln!(out).unwrap();
    }
    println!("{out}");
    std::fs::write(dir().join("dfee-lag.txt"), &out).unwrap();
}
