//! Solvency: S1 to S4 after every action (src/check.rs), searched three
//! ways: a bounded exhaustive search on tiny numbers, random runs under
//! stress (long gaps, the rate at its ceiling, cancel storms, dust, both
//! sides), and gaps of any length. Violations are shrunk (the exhaustive
//! search gives a shortest path by construction) and written replayable to
//! findings/. The verdict is assembled from these files.
use exchange_margin_model::check::*;
use exchange_margin_model::gen::*;
use exchange_margin_model::model::*;
use exchange_margin_model::params::*;
use exchange_margin_model::settings::setting;
use exchange_margin_model::text;
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::fmt::Write;

fn dir() -> std::path::PathBuf {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("findings");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

// ------------------------------------------------------------ exhaustive

fn tiny(p: Params) -> Market {
    let p = Params { min_order: 1, min_borrow: 1, min_equity_lock: 10, ..p };
    Market::genesis(p, &["lp", "a", "b"], &[[100_000; 2]; 3], 0, 1000, 1000)
}
fn moves(m: &Market) -> Vec<Action> {
    let mut v = vec![Action::NewBlock { dt: 60 }, Action::NewBlock { dt: 86_400 * 30 }, Action::NewBlock { dt: 86_400 * 365 * 5 }, Action::Poke { acct: 0 }];
    v.push(Action::RequestRedeem { acct: 0, shares: m.eq[0] / 2 });
    v.push(Action::CancelRedeem { acct: 0 });
    // The daily rule: proceeds are claimed, and a deposit nets the queue.
    v.push(Action::ClaimRedeemed { acct: 0 });
    v.push(Action::AddEquity { acct: 1, shares: 60 });
    let spot = m.spot_tick();
    let st = m.p.ratio_stride;
    for acct in 1..3 {
        for sell in 0..2 {
            // With no limit (stops at a liquidation level) and with one (may cross it).
            for (amount, min_out) in [(30, 0), (300, 0), (300, 1)] {
                v.push(Action::Trade { acct, sell, amount, min_out });
            }
        }
        for off in [1, 12] {
            v.push(Action::Post { acct, hold: QUOTE, tick: spot - off, amount: 100 });
            v.push(Action::Post { acct, hold: BASE, tick: spot + 1 + off, amount: 100 });
        }
        for h in 0..2 {
            for (t, l) in &m.book[h] {
                if l.makers.contains_key(&acct) {
                    v.push(Action::Cancel { acct, hold: h, tick: *t });
                }
            }
        }
        for d in 0..2 {
            if let Some(base) = m.min_creation_level(d) {
                for up in [0, 2, 10] {
                    for amount in [40, 120] {
                        v.push(Action::Borrow { acct, debt: d, amount, level: base + up * st });
                    }
                }
            }
            if let Some(p) = m.debt[d].pos[acct] {
                v.push(Action::Repay { acct, debt: d, ppm: 1_000_000 });
                v.push(Action::SetLevel { acct, debt: d, level: p.level - st });
                v.push(Action::SetLevel { acct, debt: d, level: p.level + st });
            }
            v.push(Action::ClaimInterest { acct, token: d });
        }
    }
    v
}

fn exhaustive(name: &str, budget: u64) -> String {
    let p = setting(name).unwrap();
    let m0 = tiny(p.clone());
    let mut seen: HashSet<u128> = HashSet::new();
    seen.insert(m0.state_key());
    let mut frontier: VecDeque<(Market, Vec<Action>)> = VecDeque::new();
    frontier.push_back((m0.clone(), vec![]));
    let mut found: BTreeMap<&'static str, (u64, Vec<Action>, String)> = BTreeMap::new();
    let (mut tried, mut depth_done, mut cur_depth) = (0u64, 0usize, 0usize);
    'search: while let Some((m, path)) = frontier.pop_front() {
        if path.len() > cur_depth {
            depth_done = cur_depth;
            cur_depth = path.len();
        }
        for a in moves(&m) {
            if tried >= budget {
                break 'search;
            }
            tried += 1;
            let mut next = m.clone();
            let f = apply_checked(&mut next, &a, Depth::Solvency);
            if let Some(h) = f.hard {
                let mut full = path.clone();
                full.push(a);
                panic!("exhaustive search, setting {name}: {h}\n{}", text::print(&full));
            }
            if f.refused.is_some() {
                continue;
            }
            for (n, detail) in f.soft {
                let e = found.entry(n).or_insert_with(|| {
                    let mut full = path.clone();
                    full.push(a.clone());
                    (0, full, detail)
                });
                e.0 += 1;
            }
            next.events.clear();
            if seen.insert(next.state_key()) {
                let mut full = path.clone();
                full.push(a);
                frontier.push_back((next, full));
            }
        }
    }
    if frontier.is_empty() {
        depth_done = cur_depth;
    }
    let mut out = format!("exhaustive, setting {name}: relay 1000/1000, 3 accounts; {} distinct states visited, {tried} actions tried, every sequence up to depth {depth_done} complete (depth {cur_depth} in part)\n", seen.len());
    for (n, (count, path, detail)) in &found {
        writeln!(out, "  {n}: {count} times; shortest {} actions: {detail}", path.len()).unwrap();
        let body = format!("# setting: {name}\n# property: {n}\n# found: {detail}\n# start: tests/solvency.rs tiny(): relay 1000/1000, accounts lp a b with 100,000 of each token, least order and borrow 1, equity lock 10\n{}", text::print(path));
        std::fs::write(dir().join(format!("exhaustive--{name}--{n}.txt")), body).unwrap();
    }
    if found.is_empty() {
        writeln!(out, "  no violation of S1-S4").unwrap();
    }
    out
}

#[test]
fn exhaustive_search_on_tiny_numbers() {
    let mut out = String::new();
    for (name, budget) in [("r3-default", 1_200_000), ("redeem-fifo", 400_000), ("redeem-slice-60", 300_000), ("redemption-daily-moment", 1_200_000), ("partial", 1_200_000), ("partial-curve-price", 400_000), ("note-as-written", 600_000), ("fee-outside-bounds", 300_000), ("no-fee", 300_000), ("catch-up-at-break-even", 300_000), ("dir-fee-a", 600_000), ("dir-fee-b", 600_000), ("redemption-24h-notice", 600_000), ("no-debt-limit", 300_000), ("limit-cover", 400_000), ("limit-cover-trade-displaces", 300_000), ("limit-cuts-redemption", 300_000), ("redeem-cutoff-24h", 300_000), ("redeem-no-cancel", 300_000), ("redeem-missed-all", 300_000)] {
        out.push_str(&exhaustive(name, budget));
    }
    println!("{out}");
    std::fs::write(dir().join("solvency-exhaustive.txt"), &out).unwrap();
}

// ------------------------------------------------------------ stress

#[test]
fn random_runs_under_stress() {
    let mut out = String::new();
    let mut steps = 0;
    for name in ["r3-default", "redeem-fifo", "redemption-daily-moment", "partial", "note-as-written", "dir-fee-a", "dir-fee-b", "redemption-24h-notice", "limit-cover", "limit-cuts-redemption", "redeem-missed-all"] {
        for (label, extra, mix) in [
            ("long gaps", "", Mix::LongGaps),
            ("cancel storms", "", Mix::CancelStorms),
            ("dust-sized positions", "dust", Mix::Dust),
            ("the rate at its ceiling, long gaps", "ceiling", Mix::LongGaps),
        ] {
            let mut p = setting(name).unwrap();
            if extra == "dust" {
                p.min_order = 1;
                p.min_borrow = 1;
            }
            if extra == "ceiling" {
                p.rate_initial = p.rate_ceiling;
                p.rate_floor = p.rate_ceiling;
            }
            let mut found: BTreeMap<&'static str, (u64, u64, usize, String)> = BTreeMap::new();
            let mut runs = BTreeMap::new();
            for seed in 0..12u64 {
                let r = random_run_in(p.clone(), seed, 4000, 0, mix);
                steps += r.actions.len();
                if let Some((h, i)) = r.hard {
                    let prefix = h.split(':').next().unwrap().to_string();
                    let small = shrink(&p, seed, &r.actions[..=i], &prefix, false);
                    panic!("{name}, {label}, seed {seed}: {h}\n{}", witness(&p, seed, &h, label, &small));
                }
                for (n, detail, i) in r.soft {
                    let e = found.entry(n).or_insert((0, seed, i, detail.clone()));
                    e.0 += 1;
                    if i < e.2 {
                        *e = (e.0, seed, i, detail);
                    }
                }
                runs.insert(seed, r.actions);
            }
            writeln!(out, "{name}, {label}: 12 seeds of 4000 actions").unwrap();
            for (n, (count, seed, i, detail)) in &found {
                let small = shrink(&p, *seed, &runs[seed][..=*i], n, false);
                writeln!(out, "  {n}: {count} times; smallest {} actions (seed {seed}): {detail}", small.len()).unwrap();
                let file = format!("stress--{name}--{}--{n}.txt", label.replace([' ', ','], "-"));
                std::fs::write(dir().join(file), format!("# setting: {name} with {label}\n{}", witness(&p, *seed, n, detail, &small))).unwrap();
            }
            if found.is_empty() {
                writeln!(out, "  no violation of S1-S4").unwrap();
            }
            let bad = found.keys().any(|n| n.starts_with("S2-") || n.starts_with("S3-") || *n == "S4-equity-not-redeemable" || n.starts_with("S4-drain"));
            if name == "redemption-daily-moment" || name == "r3-default" {
                assert!(!bad, "{name}, {label}: a violation of S1-S4; see findings/");
            }
        }
    }
    println!("{steps} actions\n{out}");
    std::fs::write(dir().join("solvency-stress.txt"), format!("{steps} actions\n{out}")).unwrap();
}

// ------------------------------------------------------------ gaps

/// A random market with debt, nothing under notice, the time step done.
fn settled(p: &Params, seed: u64) -> Option<Market> {
    let mut m = start(p.clone(), seed);
    let mut r = Rng::new(seed);
    for _ in 0..300 {
        for a in next_actions(&m, &mut r) {
            let _ = m.apply(&a);
        }
    }
    m.pending.clear();
    // The pending pool too: its shares go back, its units are dropped.
    m.rq.shares = 0;
    m.rq.units = 0;
    m.rq.fifo.clear();
    m.rq.carry = 0;
    for a in m.rq.acct.iter_mut() {
        *a = QPos { units: 0, gen: m.rq.gen, ck: m.rq.idx };
    }
    let back: u64 = m.eq_total - m.eq.iter().sum::<u64>() - m.eq_locked;
    m.eq[0] += back;
    let _ = m.apply(&Action::Poke { acct: 0 });
    if m.debt[0].shares + m.debt[1].shares == 0 || !m.maintenance_ok() {
        return None;
    }
    Some(m)
}
fn losses(m: &Market) -> (u64, u64) {
    let (mut short, mut debt) = (0, 0);
    for e in &m.events {
        if let Event::Batch(b) = e {
            // beyond the batch's stated rounding dust
            let s = b.levels.iter().map(|l| l.shortfall).sum::<u64>();
            short += if s <= b.dust_allowance { 0 } else { s } + b.written_off;
            debt += b.bought + b.written_off;
        }
    }
    (short, debt)
}

/// After a gap of any length and no other change, every level that was
/// at or above its bound before the gap pays its full cover.
#[test]
fn no_shortfall_after_any_gap() {
    let mut text = String::new();
    for name in ["r3-default", "redeem-fifo", "redemption-daily-moment", "partial", "note-as-written", "fee-outside-bounds", "catch-up-at-break-even", "no-fee", "catch-up-joined-cover", "catch-up-off", "dir-fee-a", "dir-fee-b", "redemption-24h-notice", "no-debt-limit", "limit-cover", "limit-rate-no-ceiling"] {
        let p = setting(name).unwrap();
        let (mut runs, mut with_short, mut worst, mut worst_rel, mut covered, mut most_loops) = (0, 0, 0u64, 0f64, 0, 0);
        let (mut s1, mut s1_first) = (0, String::new());
        let mut r = Rng::new(99);
        for seed in 0..400 {
            let gap = match seed % 4 {
                0 => 3600 * (1 + r.n(48)),
                1 => 86_400 * (1 + r.n(365)),
                2 => 86_400 * 365 * (1 + r.n(20)),
                _ => 86_400 * 365 * 1000,
            };
            let Some(mut m) = settled(&p, seed) else { continue };
            m.apply(&Action::NewBlock { dt: gap }).unwrap();
            m.apply(&Action::Poke { acct: 0 }).unwrap();
            if let Err(e) = invariants(&m) {
                s1 += 1;
                if s1_first.is_empty() {
                    s1_first = format!("seed {seed}, gap {gap} s: {e}");
                }
            }
            let (short, debt) = losses(&m);
            runs += 1;
            covered += u64::from(debt > 0);
            most_loops = most_loops.max(m.events.iter().filter(|e| matches!(e, Event::VirtualLiquidation { .. })).count());
            if short > 0 {
                with_short += 1;
                worst = worst.max(short);
                worst_rel = worst_rel.max(short as f64 / debt as f64);
            }
        }
        // The default must be clean; each negative test must still show its shortfall.
        if name == "redemption-daily-moment" || name == "r3-default" || name == "no-fee" || name == "redemption-24h-notice" {
            assert_eq!(with_short, 0, "{name}: a shortfall beyond rounding dust after a gap");
        } else if name == "partial" || name == "redeem-fifo" || name.starts_with("dir-fee") || name.starts_with("limit-") || name == "no-debt-limit" {
            // not decided, so measured and not asserted
        } else {
            assert!(with_short > 0, "{name} no longer shows a shortfall");
        }
        writeln!(text, "{name:<26} {runs} gaps (an hour to 1000 years): {covered} with covers, {with_short} with a shortfall beyond rounding dust; worst {worst} atoms, {:.4}% of the debt covered; most virtual-time liquidations in one catch-up: {most_loops}{}", worst_rel * 100.0, if s1 > 0 { format!("; S1 VIOLATED in {s1} (first: {s1_first})") } else { String::new() }).unwrap();
    }
    println!("{text}");
    std::fs::write(dir().join("gaps-shortfall.txt"), &text).unwrap();
}

/// ONE long gap against the same gap cut into 50 steps by actions that do
/// nothing. How far apart the two end, and why.
#[test]
fn one_gap_against_many_steps() {
    let mut text = String::new();
    let d = Params::daily();
    for (label, p) in [
        ("default (trigger at break-even)", d.clone()),
        ("default, rate frozen", Params { rate_gain_ppm: 0, ..d.clone() }),
        ("trigger at maintenance", Params { catch_up_trigger: CatchUpTrigger::Maintenance, ..d.clone() }),
        ("trigger at maintenance, rate frozen", Params { catch_up_trigger: CatchUpTrigger::Maintenance, rate_gain_ppm: 0, ..d.clone() }),
        ("no debt limit", Params { debt_limit_ppm: 0, ..d.clone() }),
        ("debt limit f = 0.1 (often at the limit)", Params { debt_limit_ppm: 100_000, ..d.clone() }),
        ("debt limit f = 0.1, no rate ceiling at it", Params { debt_limit_ppm: 100_000, limit_rate_no_ceiling: true, ..d.clone() }),
    ] {
        for (span, lo, hi) in [("under one rate period", 60u64, 3_500u64), ("an hour to a month", 3_600, 86_400 * 30), ("a month to ten years", 86_400 * 30, 86_400 * 3650)] {
            let mut r = Rng::new(5);
            let (mut runs, mut worst_debt, mut sets_differ, mut worst_seed, mut worst_gap) = (0, 0f64, 0, 0, 0);
            for seed in 0..150 {
                let gap = lo + r.n(hi - lo);
                let Some(m) = settled(&p, seed) else { continue };
                let mut one = m.clone();
                one.apply(&Action::NewBlock { dt: gap }).unwrap();
                one.apply(&Action::Poke { acct: 0 }).unwrap();
                let mut many = m.clone();
                let n = 50.min(gap);
                let mut used = 0;
                for i in 0..n {
                    let dt = if i + 1 == n { gap - used } else { gap / n };
                    used += dt;
                    many.apply(&Action::NewBlock { dt }).unwrap();
                    many.apply(&Action::Poke { acct: 0 }).unwrap();
                }
                runs += 1;
                let mut differ = false;
                for side in 0..2 {
                    let (a, b) = (one.debt[side].sd as f64, many.debt[side].sd as f64);
                    let levels_a: Vec<&i32> = one.debt[side].levels.keys().collect();
                    let levels_b: Vec<&i32> = many.debt[side].levels.keys().collect();
                    if levels_a != levels_b {
                        differ = true;
                    } else if a.max(b) > 0.0 {
                        let rel = (a - b).abs() / a.max(b);
                        if rel > worst_debt {
                            worst_debt = rel;
                            worst_seed = seed;
                            worst_gap = gap;
                        }
                    }
                }
                sets_differ += u64::from(differ);
            }
            writeln!(text, "{label:<38} gaps {span:<22} {runs} runs: a different set of levels survives in {sets_differ}; where the same levels survive, total debt differs by at most {:.4}% (seed {worst_seed}, gap {worst_gap} s)", worst_debt * 100.0).unwrap();
        }
    }
    println!("{text}");
    std::fs::write(dir().join("gaps-one-against-many.txt"), &text).unwrap();
}

/// Without the catch-up: the smallest quiet gap that leaves a level unable
/// to pay, for one borrower at the creation bound at 10% utilisation.
#[test]
fn without_the_catch_up_the_smallest_gap_with_a_shortfall() {
    let run = |trigger: CatchUpTrigger, rate: u128, gap: u64| -> u64 {
        let p = Params { catch_up_trigger: trigger, taker_fee_ppm: 0, rate_initial: rate, ..Params::daily() };
        let mut m = Market::genesis(p, &["lp", "alice"], &[[100_000_000; 2]; 2], 0, 1_000_000, 1_000_000);
        let mut level = m.min_creation_level(QUOTE).unwrap();
        while m.clone().apply(&Action::Borrow { acct: 1, debt: QUOTE, amount: 100_000, level }).is_err() {
            level += m.p.ratio_stride;
        }
        m.apply(&Action::Borrow { acct: 1, debt: QUOTE, amount: 100_000, level }).unwrap();
        m.apply(&Action::NewBlock { dt: gap }).unwrap();
        m.apply(&Action::Poke { acct: 0 }).unwrap();
        m.events.iter().map(|e| if let Event::Loss { amount, .. } = e { *amount } else { 0 }).sum()
    };
    let mut text = String::new();
    for (label, rate) in [("the opening rate, 5% a year", Params::daily().rate_initial), ("the ceiling rate, 500% a year", Params::daily().rate_ceiling)] {
        let (mut lo, mut hi) = (0u64, 86_400 * 365 * 200);
        assert!(run(CatchUpTrigger::Off, rate, hi) > 0);
        while lo + 1 < hi {
            let mid = (lo + hi) / 2;
            if run(CatchUpTrigger::Off, rate, mid) > 0 {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        writeln!(
            text,
            "no catch-up, at {label}: the smallest quiet gap with a shortfall is {hi} s ({:.1} days); the loss there is {} atoms on 100,000 borrowed, and {} atoms after 200 years. With the catch-up the same gaps leave {} (break-even) and {} (maintenance).",
            hi as f64 / 86_400.0,
            run(CatchUpTrigger::Off, rate, hi),
            run(CatchUpTrigger::Off, rate, 86_400 * 365 * 200),
            run(CatchUpTrigger::BreakEven, rate, hi) + run(CatchUpTrigger::BreakEven, rate, 86_400 * 365 * 200),
            run(CatchUpTrigger::Maintenance, rate, hi) + run(CatchUpTrigger::Maintenance, rate, 86_400 * 365 * 200)
        )
        .unwrap();
    }
    println!("{text}");
    std::fs::write(dir().join("gaps-no-catch-up.txt"), &text).unwrap();
}
