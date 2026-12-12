//! Rules revision 4: S1 to S4 as section 10 restates them, after every
//! action of random runs, for the default and for each r4 switch. A
//! property that must hold (S1, the model's own rules, "a cancel is free
//! or refused") fails the test with a shrunk, replayable sequence; S2 to
//! S4 findings are shrunk, written to findings/ and listed in
//! findings/r4-summary.txt. The default's verdict is asserted.
use exchange_margin_model::gen::*;
use exchange_margin_model::model::*;
use exchange_margin_model::params::*;
use exchange_margin_model::settings::{setting, R4_SETTINGS};
use exchange_margin_model::check::*;
use exchange_margin_model::text;
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::fmt::Write;

fn dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("findings")
}
pub fn is_bad(n: &str) -> bool {
    n.starts_with("S2-") || n.starts_with("S3-") || n == "S4-equity-not-redeemable" || n.starts_with("S4-drain")
}

/// One setting: (summary lines, verdict line, whether a solvency finding was made).
fn search(name: &str, p: &Params, seeds: u64, len: usize, mix: Mix, label: &str) -> (String, String, bool) {
    let mut soft: BTreeMap<&'static str, (u64, u64, usize, String)> = BTreeMap::new();
    let mut runs: BTreeMap<u64, Vec<Action>> = BTreeMap::new();
    let (mut applied, mut batches, mut partial, mut moments, mut lim_ref) = (0u64, 0u64, 0u64, 0u64, 0u64);
    let mut hard: Vec<String> = vec![];
    for seed in 0..seeds {
        let r = random_run_in(p.clone(), seed, len, 0, mix);
        applied += r.applied;
        batches += r.batches;
        partial += r.partial_batches;
        moments += r.moments;
        lim_ref += r.limit_refusals;
        if let Some((what, i)) = r.hard {
            let prefix = what.split(':').next().unwrap().to_string();
            let small = shrink(p, seed, &r.actions[..=i], &prefix, false);
            let w = witness(p, seed, &what, "a property that must hold", &small);
            if name == "default" {
                std::fs::write(dir().join(format!("FAILED--r4--{name}--{prefix}.txt")), &w).unwrap();
                panic!("setting {name}{label}, seed {seed}: {what}\nsmallest sequence found ({} actions):\n{w}", small.len());
            }
            // A switch that is not the default: a broken S1 is its finding, and the run of that seed ends there.
            std::fs::write(dir().join(format!("r4--{name}--S1-{prefix}.txt")), format!("# setting: {name}\n{w}")).unwrap();
            hard.push(format!("{name:<28}{label} S1 VIOLATED (seed {seed}, smallest {} actions): {what}\n", small.len()));
            runs.insert(seed, r.actions);
            continue;
        }
        for (n, detail, i) in r.soft {
            let e = soft.entry(n).or_insert((0, seed, i, detail.clone()));
            e.0 += 1;
            if i < e.2 {
                *e = (e.0, seed, i, detail);
            }
        }
        runs.insert(seed, r.actions);
    }
    let mut summary: String = hard.concat();
    for (n, (count, seed, i, detail)) in &soft {
        if *n == "lender-locked" {
            writeln!(summary, "{name:<28}{label} {n:<34} {count:>7} times (the lock at work: a cancel probed on a copy was refused)").unwrap();
            continue;
        }
        let small = shrink(p, *seed, &runs[seed][..=*i], n, false);
        writeln!(summary, "{name:<28}{label} {n:<34} {count:>7} times; smallest {:>3} actions (seed {seed}): {detail}", small.len()).unwrap();
        std::fs::write(dir().join(format!("r4--{name}{}--{n}.txt", label.replace([' ', ','], "-"))), format!("# setting: {name}{label}\n{}", witness(p, *seed, n, detail, &small))).unwrap();
    }
    if soft.is_empty() && hard.is_empty() {
        writeln!(summary, "{name:<28}{label} nothing found").unwrap();
    }
    let bad: Vec<&&str> = soft.keys().filter(|n| is_bad(n)).collect();
    let verdict = format!(
        "VERDICT, {name}{label}: {} in {} random steps over {seeds} seeds ({applied} applied, {batches} covers of which {partial} by minimum cover, {moments} redemption payouts, {lim_ref} borrows refused at the debt limit); a cancel probed on a copy was refused by the lock {} times.\n",
        if !hard.is_empty() { format!("S1 VIOLATED in {} seed(s); also {bad:?}", hard.len()) } else if bad.is_empty() { "no violation of S1-S4 beyond stated rounding dust found".to_string() } else { format!("VIOLATED: {bad:?}") },
        seeds as usize * len,
        soft.get("lender-locked").map_or(0, |e| e.0)
    );
    (summary, verdict, !bad.is_empty() || !hard.is_empty())
}

#[test]
fn r4_random_sequences() {
    let only = std::env::var("ONLY").ok();
    let seeds_default: u64 = std::env::var("SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(300);
    let started = std::time::Instant::now();
    let (mut summary, mut verdict) = (String::new(), String::new());
    for name in R4_SETTINGS {
        if only.as_ref().map_or(false, |o| o != name) {
            continue;
        }
        let p = setting(name).unwrap();
        let (seeds, len) = if name == "default" { (seeds_default, 4000) } else { (30.min(seeds_default), 4000) };
        let (s, v, bad) = search(name, &p, seeds, len, Mix::Usual, "");
        summary.push_str(&s);
        verdict.push_str(&v);
        if name == "default" {
            assert!(!bad, "the r4 default violated S1-S4:\n{v}{s}");
        }
    }
    let text = format!("{verdict}{summary}in {:?}\n", started.elapsed());
    println!("{text}");
    if only.is_none() {
        std::fs::write(dir().join("r4-summary.txt"), text).unwrap();
    }
}

#[test]
fn r4_random_runs_under_stress() {
    if std::env::var("ONLY").is_ok() {
        return;
    }
    let mut out = String::new();
    let mut any_bad = false;
    for (label, extra, mix) in [(", long gaps", "", Mix::LongGaps), (", cancel storms", "", Mix::CancelStorms), (", dust-sized positions", "dust", Mix::Dust), (", the rate at its ceiling, long gaps", "ceiling", Mix::LongGaps)] {
        let mut p = Params::default();
        if extra == "dust" {
            p.min_order = 1;
            p.min_borrow = 1;
            p.min_trade = 0;
        }
        if extra == "ceiling" {
            p.rate_initial = p.rate_ceiling;
            p.rate_floor = p.rate_ceiling;
        }
        let (s, v, bad) = search("default", &p, 40, 4000, mix, label);
        out.push_str(&v);
        out.push_str(&s);
        any_bad |= bad;
    }
    println!("{out}");
    std::fs::write(dir().join("r4-stress.txt"), &out).unwrap();
    assert!(!any_bad, "the r4 default violated S1-S4 under stress:\n{out}");
}

// ------------------------------------------------------------ exhaustive

fn tiny(p: Params) -> Market {
    let p = Params { min_order: 1, min_borrow: 1, min_trade: 0, min_equity_lock: 10, ..p };
    Market::genesis(p, &["lp", "a", "b"], &[[100_000; 2]; 3], 0, 1000, 1000)
}
fn moves(m: &Market) -> Vec<Action> {
    let mut v = vec![Action::NewBlock { dt: 60 }, Action::NewBlock { dt: 86_400 * 30 }, Action::NewBlock { dt: 86_400 * 365 * 5 }, Action::Poke { acct: 0 }];
    v.push(Action::RequestRedeem { acct: 0, shares: m.eq[0] / 2 });
    v.push(Action::CancelRedeem { acct: 0 });
    v.push(Action::ClaimRedeemed { acct: 0 });
    v.push(Action::AddEquity { acct: 1, shares: 60 });
    let spot = m.spot_tick();
    let st = m.p.ratio_stride;
    for acct in 1..3 {
        for sell in 0..2 {
            for amount in [30, 300] {
                v.push(Action::Trade { acct, sell, amount, min_out: 0 });
            }
        }
        for (i, pct) in [2u128, 12].into_iter().enumerate() {
            // a bid and an ask about `pct` percent from the price, on the grid
            let (mut b, mut a) = (spot, spot + 1);
            while m.tick_ok(b - 1) && m.price(b) * 100 > m.price(spot) * (100 - pct) {
                b -= 1;
            }
            while m.tick_ok(a + 1) && m.price(a) * 100 < m.price(spot) * (100 + pct) {
                a += 1;
            }
            let (b, a) = (m.grid_snap(QUOTE, b), m.grid_snap(BASE, a));
            if i == 0 || acct == 1 {
                v.push(Action::PostLend { acct, hold: QUOTE, tick: b, amount: 100 });
                v.push(Action::PostLend { acct, hold: BASE, tick: a, amount: 100 });
            } else {
                v.push(Action::Post { acct, hold: QUOTE, tick: b, amount: 100 });
                v.push(Action::Post { acct, hold: BASE, tick: a, amount: 100 });
            }
        }
        for h in 0..2 {
            for (t, l) in &m.book[h] {
                if l.makers.contains_key(&acct) {
                    v.push(Action::Cancel { acct, hold: h, tick: *t });
                    let away = m.grid_snap(h, if h == QUOTE { *t - 20 } else { *t + 20 });
                    v.push(Action::Move { acct, hold: h, from: *t, to: away });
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
                v.push(Action::Repay { acct, debt: d, ppm: 400_000 });
                v.push(Action::SetLevel { acct, debt: d, level: p.level - st });
                v.push(Action::SetLevel { acct, debt: d, level: p.level + st });
            }
            v.push(Action::ClaimInterest { acct, token: d });
        }
    }
    v
}
fn exhaustive(name: &str, budget: u64) -> (String, bool) {
    let p = setting(name).unwrap();
    let m0 = tiny(p.clone());
    let mut seen: HashSet<u128> = HashSet::new();
    seen.insert(m0.state_key());
    let mut frontier: VecDeque<(Market, Vec<Action>)> = VecDeque::new();
    frontier.push_back((m0, vec![]));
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
            let mut full = path.clone();
            full.push(a);
            if let Some(h) = f.hard {
                if name == "default" {
                    panic!("exhaustive search, setting {name}: {h}\n{}", text::print(&full));
                }
                let e = found.entry("S1").or_insert((0, full.clone(), h));
                e.0 += 1;
                continue;
            }
            if f.refused.is_some() {
                continue;
            }
            for (n, detail) in f.soft {
                let e = found.entry(n).or_insert_with(|| (0, full.clone(), detail));
                e.0 += 1;
            }
            next.events.clear();
            if seen.insert(next.state_key()) {
                frontier.push_back((next, full));
            }
        }
    }
    if frontier.is_empty() {
        depth_done = cur_depth;
    }
    let mut out = format!("exhaustive, setting {name}: relay 1000/1000, 3 accounts, least order 1; {} distinct states visited, {tried} actions tried, every sequence up to depth {depth_done} complete (depth {cur_depth} in part)\n", seen.len());
    let mut bad = false;
    for (n, (count, path, detail)) in &found {
        bad |= is_bad(n) || *n == "S1";
        writeln!(out, "  {n}: {count} times; shortest {} actions: {detail}", path.len()).unwrap();
        if *n != "lender-locked" {
            std::fs::write(dir().join(format!("r4-exhaustive--{name}--{n}.txt")), format!("# setting: {name}\n# property: {n}\n# found: {detail}\n# start: tests/r4_solvency.rs tiny(): relay 1000/1000, accounts lp a b with 100,000 of each token, least order and borrow 1, equity lock 10\n{}", text::print(path))).unwrap();
        }
    }
    (out, bad)
}

#[test]
fn r4_exhaustive_search_on_tiny_numbers() {
    if std::env::var("ONLY").is_ok() {
        return;
    }
    let mut out = String::new();
    for (name, budget) in [("default", 1_500_000), ("r4-whole-level", 400_000), ("r4-trigger-average", 600_000), ("r4-no-margin", 400_000), ("r4-no-speed-limit", 400_000), ("r4-grid-other", 400_000)] {
        let (s, bad) = exhaustive(name, budget);
        out.push_str(&s);
        if name == "default" {
            assert!(!bad, "the r4 default violated S1-S4 in the exhaustive search:\n{s}");
        }
    }
    println!("{out}");
    std::fs::write(dir().join("r4-exhaustive.txt"), &out).unwrap();
}

// ------------------------------------------------------------ gaps

fn settled(p: &Params, seed: u64) -> Option<Market> {
    let mut m = start(p.clone(), seed);
    let mut r = Rng::new(seed);
    for _ in 0..300 {
        for a in next_actions(&m, &mut r) {
            let _ = m.apply(&a);
        }
    }
    let _ = m.apply(&Action::Poke { acct: 0 });
    if m.debt[0].shares + m.debt[1].shares == 0 || !m.maintenance_ok() {
        return None;
    }
    Some(m)
}

/// After a gap of any length and no other change, every level pays its cover.
#[test]
fn r4_no_shortfall_after_any_gap() {
    if std::env::var("ONLY").is_ok() {
        return;
    }
    let mut text = String::new();
    for name in ["default", "r4-whole-level", "r4-trigger-average", "r4-trigger-worse-of-spot", "r4-no-margin", "r4-no-speed-limit", "r4-no-chase"] {
        let p = setting(name).unwrap();
        let (mut runs, mut with_short, mut worst, mut worst_rel, mut covered, mut most, mut s1) = (0, 0, 0u64, 0f64, 0, 0usize, 0);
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
            s1 += u64::from(invariants(&m).is_err());
            let (mut short, mut debt, mut n) = (0u64, 0u64, 0usize);
            for e in &m.events {
                if let Event::Batch(b) = e {
                    let s = b.levels.iter().map(|l| l.shortfall).sum::<u64>();
                    short += if s <= b.dust_allowance { 0 } else { s } + b.written_off;
                    debt += b.bought + b.written_off;
                    n += 1;
                }
            }
            runs += 1;
            covered += u64::from(debt > 0);
            most = most.max(n);
            if short > 0 {
                with_short += 1;
                worst = worst.max(short);
                worst_rel = worst_rel.max(short as f64 / debt as f64);
            }
        }
        if name == "default" {
            assert_eq!((with_short, s1), (0, 0), "the r4 default: a shortfall beyond rounding dust after a gap");
        }
        // The negatives must still show: the trigger at the average as the specification writes it, and no speed limit.
        if name == "r4-trigger-average" || name == "r4-no-speed-limit" {
            assert!(with_short > 0, "{name} no longer shows a shortfall after a gap");
        }
        writeln!(text, "{name:<26} {runs} gaps (an hour to 1000 years): {covered} with covers, {with_short} with a shortfall beyond rounding dust; worst {worst} atoms, {:.4}% of the debt covered; most covers in one catch-up: {most}{}", worst_rel * 100.0, if s1 > 0 { format!("; S1 VIOLATED in {s1}") } else { String::new() }).unwrap();
    }
    println!("{text}");
    std::fs::write(dir().join("r4-gaps.txt"), &text).unwrap();
}
