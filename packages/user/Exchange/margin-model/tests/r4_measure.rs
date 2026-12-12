//! Stage 6, the measured searches of rules r4 section 10: the longest a
//! lender can be locked and what frees it; the cost of the walks, per
//! action kind, in price levels read and written and in aligned pages of
//! 8 and 16 levels; and the oracle test of section 9 (how many yes/no
//! questions locate the distance between the edge and the worst line).
//! Counters only: nothing here changes the model's behaviour.
use exchange_margin_model::check::invariants;
use exchange_margin_model::gen::*;
use exchange_margin_model::model::*;
use exchange_margin_model::params::*;
use exchange_margin_model::sim;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

fn save(name: &str, text: &str) {
    println!("{text}");
    std::fs::write(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("findings").join(name), text).unwrap();
}
fn pct(v: &mut Vec<u64>, p: f64) -> u64 {
    if v.is_empty() {
        return 0;
    }
    v.sort();
    v[((v.len() - 1) as f64 * p) as usize]
}
fn lowest(m: &Market, acct: Acct, d: usize, amount: u64) -> i32 {
    let mut level = m.min_creation_level(d).unwrap();
    while m.clone().apply(&Action::Borrow { acct, debt: d, amount, level }).is_err() {
        level += m.p.ratio_stride;
    }
    level
}

// ------------------------------------------------------------ the longest lock

fn kind_of(a: &Action) -> &'static str {
    match a {
        Action::Post { .. } | Action::PostLend { .. } => "place",
        Action::Cancel { .. } => "cancel",
        Action::Move { .. } => "move",
        Action::Trade { .. } => "taker trade",
        Action::Borrow { .. } => "borrow",
        Action::Repay { .. } => "repay",
        Action::SetLevel { .. } => "collateral",
        _ => "other",
    }
}

#[test]
fn the_longest_lock_and_what_frees_it() {
    let mut out = String::from("THE LENDER LOCK: HOW LONG, AND WHAT FREES IT (rules r4 default). After every action of random runs, a cancel of every lendable order is tried on a copy. A SPELL is the time one order's cancel stays refused. Times are the generator's (most blocks seconds apart, some hours or days), so the count of actions is given too.\n");
    for (label, mix, seeds) in [("usual mix, 60 seeds x 4000 actions", Mix::Usual, 60u64), ("cancel storms, 30 seeds x 4000", Mix::CancelStorms, 30), ("long gaps (days to years between blocks), 30 seeds x 4000", Mix::LongGaps, 30)] {
        let (mut samples, mut locked_samples) = (0u64, 0u64);
        let (mut secs, mut acts): (Vec<u64>, Vec<u64>) = (vec![], vec![]);
        let mut why: BTreeMap<&'static str, (u64, u64)> = BTreeMap::new();
        let (mut open_n, mut open_secs, mut open_acts) = (0u64, 0u64, 0u64);
        let mut refused_cancels = 0u64;
        for seed in 0..seeds {
            let mut m = start(Params::default(), seed);
            let mut r = Rng::new(seed);
            let mut spells: BTreeMap<(Acct, usize, i32), (u64, u64)> = BTreeMap::new();
            let mut i = 0u64;
            let mut first = false;
            while i < 4000 {
                for a in next_actions_in(&m, &mut r, mix) {
                    i += 1;
                    if let Action::NewBlock { .. } = a {
                        m.apply(&a).unwrap();
                        first = true;
                        continue;
                    }
                    let res = m.apply(&a);
                    if let Err(e) = &res {
                        refused_cancels += u64::from(e.0 == LOCKED || e.0 == LOCKED_MOVE);
                        continue;
                    }
                    let was_first = std::mem::take(&mut first);
                    let batch = m.events.iter().find_map(|e| if let Event::Batch(b) = e { Some(b.cause) } else { None });
                    let mut live = BTreeSet::new();
                    for h in 0..2 {
                        for (t, l) in &m.book[h] {
                            for acct in &l.lend {
                                samples += 1;
                                let key = (*acct, h, *t);
                                live.insert(key);
                                let locked = m.r4_locked(*acct, h, *t);
                                locked_samples += u64::from(locked);
                                if locked {
                                    spells.entry(key).or_insert((m.now, i));
                                } else if let Some((t0, i0)) = spells.remove(&key) {
                                    secs.push(m.now - t0);
                                    acts.push(i - i0);
                                    let reason = match (&a, batch) {
                                        (Action::Repay { .. }, _) => "a borrower repaid",
                                        (Action::SetLevel { .. }, _) => "a borrower added collateral",
                                        (Action::PostLend { .. }, _) | (Action::Move { .. }, _) => "other lendable depth arrived",
                                        (_, Some(_)) => "the level it backed was covered (interest, a price move, thinning or a trade)",
                                        (Action::AddEquity { .. }, _) => "relay equity was added",
                                        _ if was_first => "time alone (the average moved)",
                                        _ => "another action",
                                    };
                                    let e = why.entry(reason).or_insert((0, 0));
                                    e.0 += 1;
                                    e.1 = e.1.max(m.now - t0);
                                }
                            }
                        }
                    }
                    // Orders that are gone while locked: filled (by a taker or by a cover), or moved toward the market.
                    let gone: Vec<_> = spells.keys().filter(|k| !live.contains(k)).copied().collect();
                    for k in gone {
                        let (t0, i0) = spells.remove(&k).unwrap();
                        secs.push(m.now - t0);
                        acts.push(i - i0);
                        let reason = if matches!(a, Action::Move { .. }) { "its maker moved it toward the market" } else { "the order was filled (it bought the collateral at its own price)" };
                        let e = why.entry(reason).or_insert((0, 0));
                        e.0 += 1;
                        e.1 = e.1.max(m.now - t0);
                    }
                }
            }
            for (_, (t0, i0)) in spells {
                open_n += 1;
                open_secs = open_secs.max(m.now - t0);
                open_acts = open_acts.max(i - i0);
            }
        }
        let n = secs.len();
        let days = |s: u64| s as f64 / 86_400.0;
        writeln!(out, "\n{label}: {samples} order-states probed, {locked_samples} locked ({:.1}%); cancels and moves the runs themselves had refused by the lock: {refused_cancels}.\n  {n} spells ended. Length in days: median {:.3}, 90th percentile {:.2}, 99th {:.1}, longest {:.1}. In actions of the whole market: median {}, 90th {}, 99th {}, longest {}. Still locked at the end of a run: {open_n} (longest so far {:.1} days, {open_acts} actions).\n  | what ended the spell | spells | longest (days) |\n  |---|---|---|", locked_samples as f64 * 100.0 / samples.max(1) as f64, days(pct(&mut secs, 0.5)), days(pct(&mut secs, 0.9)), days(pct(&mut secs, 0.99)), days(pct(&mut secs, 1.0)), pct(&mut acts, 0.5), pct(&mut acts, 0.9), pct(&mut acts, 0.99), pct(&mut acts, 1.0), days(open_secs)).unwrap();
        let mut rows: Vec<_> = why.into_iter().collect();
        rows.sort_by_key(|r| std::cmp::Reverse(r.1 .0));
        for (reason, (count, longest)) in rows {
            writeln!(out, "  | {reason} | {count} | {:.1} |", days(longest)).unwrap();
        }
    }

    // A quiet market: nobody acts but time. How long until the lender may leave?
    out.push_str("\nA QUIET MARKET: alice owes A at the lowest level she is admitted at, bob 0.75 A far above, dave's lendable bid of 2 A rests 2% under the price and alice stands on it. Nobody acts for three years (one block a day). When is dave's cancel first accepted?\n  | A | debt / relay | rate after 30 days | dave free after | what freed him | alice's debt covered by then | dave's bid left |\n  |---|---|---|---|---|---|---|\n");
    for a in [1_000_000u64, 2_000_000, 5_000_000, 10_000_000, 20_000_000] {
        let mut m = Market::genesis(Params::default(), &["lp", "alice", "bob", "dave"], &[[100_000_000_000; 2]; 4], 0, 100_000_000, 100_000_000);
        let la = lowest(&m, 1, QUOTE, a);
        m.apply(&Action::Borrow { acct: 1, debt: QUOTE, amount: a, level: la }).unwrap();
        let t = m.tick_at(QUOTE, 20_000);
        m.apply(&Action::PostLend { acct: 3, hold: QUOTE, tick: t, amount: 2 * a }).unwrap();
        let lb = lowest(&m, 2, QUOTE, 1_000_000.min(a)) + 60;
        m.apply(&Action::Borrow { acct: 2, debt: QUOTE, amount: a * 3 / 4, level: lb }).unwrap();
        let locked0 = m.r4_locked(3, QUOTE, t);
        let (mut free, mut covered, mut rate30) = (None, 0u64, 0f64);
        for day in 1..=1095u64 {
            m.apply(&Action::NewBlock { dt: 86_400 }).unwrap();
            m.apply(&Action::Poke { acct: 0 }).unwrap();
            invariants(&m).unwrap();
            covered += m.events.iter().map(|e| if let Event::Batch(b) = e { b.bought } else { 0 }).sum::<u64>();
            if day == 30 {
                rate30 = m.debt[QUOTE].rate as f64 / 18446744073709551616.0 * YEAR as f64 * 100.0;
            }
            if free.is_none() && (m.order_size(3, QUOTE, t).is_none() || !m.r4_locked(3, QUOTE, t)) {
                free = Some(day);
                break;
            }
        }
        let left = m.order_size(3, QUOTE, t).unwrap_or(0);
        writeln!(out, "  | {a} | {:.1}% | {rate30:.1}% | {} | {} | {covered} | {left} |", a as f64 * 1.75 / 1e6, if !locked0 { "never locked".into() } else { free.map_or("not in 3 years".into(), |d| format!("{d} days")) }, if free.is_none() { "nothing" } else if left == 0 { "his bid was filled by alice's covers" } else { "interest carried alice to the edge and her covers shrank her" }).unwrap();
    }
    out.push_str("  The lock has NO bound of its own. What frees a lender: the borrowers it backs repaying or adding collateral; their being covered (by a price move, by interest, by the relay thinning); other lendable depth arriving inside their lines; its order being filled; or moving it toward the market until it is filled. Where borrowing is under the rate's target (10.6% of the relay) the rate FALLS to its floor and nothing but the borrower ends the lock; above the target the rate climbs to its ceiling and interest carries the weakest level into the edge; minimum cover then shrinks it only as fast as interest grows, into the lender's order at the lender's price: 62 days in one case above, 1,086 in another.\n");
    save("r4-lock.txt", &out);
}

// ------------------------------------------------------------ the walks, in levels and in pages

#[derive(Default, Clone)]
struct Stat {
    n: u64,
    reads: Vec<u64>,
    writes: Vec<u64>,
    r8: Vec<u64>,
    r16: Vec<u64>,
    w8: Vec<u64>,
    w16: Vec<u64>,
    created: u64,
    emptied: u64,
    changed: u64,
}
#[derive(Default)]
struct Rec {
    by: BTreeMap<&'static str, Stat>,
    /// Actions checked for the spot rule, and what broke it.
    spot_checked: u64,
    spot_bad: Vec<String>,
}

/// SPOT AND MARGIN (rules r4, fourth dated section). In the model an
/// account's SPOT sub-account is its wallet, its resting orders, its
/// relay shares (free and pending) and what it may claim (interest,
/// redemption proceeds); its MARGIN sub-account is its locked collateral
/// and its debt. The invariant, for every applied action and every account
/// A that is NOT the sender:
///  1. no wallet balance of A falls;
///  2. no order of A grows or moves; an order that shrank was FILLED, and
///     A's wallet of the other token rose by at least the order's own
///     price times what was filled (less one atom per order and fill);
///  3. a wallet of A rises by no more than those fills pay plus what A's
///     own margin position released in the same action (the surplus of
///     its cover: in the contract that stays in the margin sub-account);
///  4. A's relay shares do not change, and what A may claim never falls.
/// So nothing a cover, a penalty, an interest charge or another account's
/// action does can take from spot. Returns what broke it.
fn spot_rule(before: &Market, after: &Market, a: &Action) -> Option<String> {
    let sender = Market::actor(a);
    for acct in 0..before.wallet.len() {
        if Some(acct) == sender {
            continue;
        }
        let mut fill = [0u128; 2]; // what the fills of A's own orders pay, per token received
        for h in 0..2 {
            for (t, l) in &before.book[h] {
                let Some(sh) = l.makers.get(&acct) else { continue };
                let was = l.size_of(*sh);
                let now = after.order_size(acct, h, *t).unwrap_or(0);
                if now > was + 1 {
                    return Some(format!("{a}: account {acct}'s order at tick {t} grew"));
                }
                fill[1 - h] += before.lvl_in(h, *t, was.saturating_sub(now)) as u128;
            }
            for (t, l) in &after.book[h] {
                if l.makers.contains_key(&acct) && before.order_size(acct, h, *t).is_none() {
                    return Some(format!("{a}: an order of account {acct} appeared at tick {t}"));
                }
            }
        }
        for t in 0..2 {
            let (w0, w1) = (before.wallet[acct][t] as i128, after.wallet[acct][t] as i128);
            if w1 < w0 {
                return Some(format!("{a}: account {acct}'s {} wallet fell by {}", tok(t), w0 - w1));
            }
            // collateral of token t is locked for debt side 1 - t
            let locked = |m: &Market| m.debt[1 - t].pos[acct].map_or(0, |p| m.locked_at(1 - t, p.units, p.level)) as i128;
            let released = (locked(before) - locked(after)).max(0);
            // rounding: an order may be filled in several pieces in one action (a cover, then the trade, band by band), an atom or two each
            // (an atom of one token is worth up to the price in atoms of the other)
            let dear = 2 + (before.res[0] / before.res[1].max(1)).max(before.res[1] / before.res[0].max(1)) as i128 * 2;
            let orders = 8 * dear * (before.book[1 - t].values().filter(|l| l.makers.contains_key(&acct)).count() + 2) as i128;
            if w1 - w0 > fill[t] as i128 + released + orders + fill[t] as i128 / 10_000 {
                return Some(format!("{a}: account {acct}'s {} wallet rose by {} with fills worth {} and {} released by its own position", tok(t), w1 - w0, fill[t], released));
            }
            if (fill[t] as i128) > w1 - w0 + 2 * orders {
                return Some(format!("{a}: account {acct}'s orders were filled for {} {} at their own prices but only {} came", fill[t], tok(t), w1 - w0));
            }
            if after.claims[acct][t] < before.claims[acct][t] || after.rq_view(acct).1[t] < before.rq_view(acct).1[t] {
                return Some(format!("{a}: what account {acct} may claim fell"));
            }
        }
        if after.eq[acct] != before.eq[acct] && !matches!(a, Action::TransferShares { to, .. } if *to == acct) {
            return Some(format!("{a}: account {acct}'s relay shares changed"));
        }
    }
    None
}
impl Rec {
    /// Apply an action and count the price levels it read and wrote.
    ///
    /// WRITTEN: the levels whose record differs after the action; CREATED
    /// and EMPTIED among them. READ: the written levels; the best level of
    /// each side a trade or a cover took from (to know where it stops); and,
    /// for every action that must test the edge (all but a placement), the
    /// levels of each debt side from the market out to the edge (the walk
    /// `r4_edge` makes). A contract that keeps cumulative depth beside each
    /// level reads no more than this; one that does not reads the same.
    fn apply(&mut self, m: &mut Market, a: &Action) -> bool {
        if let Action::NewBlock { .. } = a {
            return m.apply(a).is_ok();
        }
        let before = m.clone();
        if m.apply(a).is_err() {
            return false;
        }
        self.spot_checked += 1;
        if let Some(e) = spot_rule(&before, m, a) {
            self.spot_bad.push(e);
        }
        let kind = if before.step_due { "the block's first action (time step, covers, redemption slice)" } else { kind_of(a) };
        let mut written: BTreeSet<(usize, i32)> = BTreeSet::new();
        let s = self.by.entry(kind).or_default();
        for h in 0..2 {
            let ticks: BTreeSet<i32> = before.book[h].keys().chain(m.book[h].keys()).copied().collect();
            for t in ticks {
                match (before.book[h].get(&t), m.book[h].get(&t)) {
                    (None, Some(_)) => {
                        s.created += 1;
                        written.insert((h, t));
                    }
                    (Some(_), None) => {
                        s.emptied += 1;
                        written.insert((h, t));
                    }
                    (Some(x), Some(y)) if x != y => {
                        s.changed += 1;
                        written.insert((h, t));
                    }
                    _ => {}
                }
            }
        }
        let mut read = written.clone();
        let traded = m.events.iter().any(|e| matches!(e, Event::Trade { .. } | Event::Batch(_)));
        for h in 0..2 {
            if traded {
                let best = if h == QUOTE { m.book[h].keys().next_back() } else { m.book[h].keys().next() };
                if let Some(t) = best {
                    read.insert((h, *t));
                }
            }
            if !matches!(a, Action::Post { .. } | Action::PostLend { .. }) || before.step_due {
                for state in [&before, &*m] {
                    if state.debt[h].shares == 0 {
                        continue;
                    }
                    let walked = state.r4_edge(h).walked;
                    let ticks: Vec<i32> = if h == QUOTE { state.book[h].keys().rev().copied().collect() } else { state.book[h].keys().copied().collect() };
                    for t in ticks.into_iter().take(walked) {
                        read.insert((h, t));
                    }
                }
            }
        }
        let groups = |set: &BTreeSet<(usize, i32)>, by: i32| set.iter().map(|(h, t)| (*h, t.div_euclid(by))).collect::<BTreeSet<_>>().len() as u64;
        s.n += 1;
        s.reads.push(read.len() as u64);
        s.writes.push(written.len() as u64);
        s.r8.push(groups(&read, 8));
        s.r16.push(groups(&read, 16));
        s.w8.push(groups(&written, 8));
        s.w16.push(groups(&written, 16));
        true
    }
    fn merge(&mut self, o: &Rec) {
        self.spot_checked += o.spot_checked;
        self.spot_bad.extend(o.spot_bad.iter().cloned());
        for (k, s) in &o.by {
            let e = self.by.entry(k).or_default();
            e.n += s.n;
            e.created += s.created;
            e.emptied += s.emptied;
            e.changed += s.changed;
            for (a, b) in [(&mut e.reads, &s.reads), (&mut e.writes, &s.writes), (&mut e.r8, &s.r8), (&mut e.r16, &s.r16), (&mut e.w8, &s.w8), (&mut e.w16, &s.w16)] {
                a.extend(b);
            }
        }
    }
    fn table(&self, title: &str) -> String {
        let hist = |v: &Vec<u64>| -> String {
            let n = v.len().max(1) as f64;
            let c = |lo: u64, hi: u64| v.iter().filter(|x| **x >= lo && **x <= hi).count() as f64 * 100.0 / n;
            format!("{:.0} / {:.0} / {:.0} / {:.0} / {:.0} / {:.0} / {:.1}", c(0, 0), c(1, 1), c(2, 2), c(3, 4), c(5, 8), c(9, 16), c(17, u64::MAX))
        };
        let mpw = |v: &Vec<u64>| -> String {
            let mut v = v.clone();
            format!("{} / {} / {}", pct(&mut v, 0.5), pct(&mut v, 0.99), pct(&mut v, 1.0))
        };
        let mut out = format!("\n{title}\n  | action | count | levels READ: % of actions with 0 / 1 / 2 / 3-4 / 5-8 / 9-16 / more | levels WRITTEN: the same | read: levels, pages of 8, pages of 16 (median / 99th / worst) | written: levels, pages of 8, pages of 16 | level rows created / emptied / changed |\n  |---|---|---|---|---|---|---|\n");
        for (k, s) in &self.by {
            writeln!(out, "  | {k} | {} | {} | {} | {}; {}; {} | {}; {}; {} | {} / {} / {} |", s.n, hist(&s.reads), hist(&s.writes), mpw(&s.reads), mpw(&s.r8), mpw(&s.r16), mpw(&s.writes), mpw(&s.w8), mpw(&s.w16), s.created, s.emptied, s.changed).unwrap();
        }
        out
    }
}

/// A maker's ladder: lendable bids and asks at 14 distances from 0.2% to 15% of the price, replacing its old ones.
fn ladder(rec: &mut Rec, m: &mut Market, who: Acct, size: u64) {
    for h in 0..2 {
        let old: Vec<i32> = m.book[h].iter().filter(|(_, l)| l.makers.contains_key(&who)).map(|(t, _)| *t).collect();
        for t in old {
            rec.apply(m, &Action::Cancel { acct: who, hold: h, tick: t });
        }
        for ppm in [2_000u64, 4_000, 7_000, 10_000, 15_000, 20_000, 30_000, 40_000, 55_000, 70_000, 90_000, 110_000, 130_000, 150_000] {
            let t = m.tick_at(h, ppm);
            rec.apply(m, &Action::PostLend { acct: who, hold: h, tick: t, amount: size });
        }
    }
}

#[test]
fn the_cost_of_the_walks_in_levels_and_pages() {
    let p = Params::default();
    let mut out = format!("THE COST OF THE WALKS: price levels read and written per action, and the aligned pages of 8 and 16 levels they fall in (rules r4 default; the price grid of stage 5: N = {} bits, D0 = {}%, K_MIN = {}). A page = the levels with the same exponent and the same mantissa once its low 3 (or 4) bits are dropped, per side of the book. WRITTEN: a level whose record changed. READ: the written levels, the best level a trade or cover stopped at, and the levels the edge walk reads for the lock and the trigger (none for a placement). Counters only; the model's behaviour is untouched.\n", p.grid_n, p.grid_d0_ppm as f64 / 1e4, p.grid_kmin);
    let mut all = Rec::default();

    // 1. Random streams.
    let mut random = Rec::default();
    for seed in 0..40u64 {
        let mut m = start(p.clone(), seed);
        let mut r = Rng::new(seed);
        for _ in 0..3000 {
            for a in next_actions(&m, &mut r) {
                random.apply(&mut m, &a);
            }
        }
    }
    out.push_str(&random.table("1. RANDOM STREAMS (40 seeds x 3000 draws; a thin book: 3 to 4 occupied levels a side on average)."));
    all.merge(&random);
    let mut busy = Rec::default();
    for seed in 0..20u64 {
        let mut m = start(p.clone(), seed);
        let mut r = Rng::new(seed);
        for i in 0..3000 {
            if i % 150 == 0 {
                let size = m.res[0].min(m.res[1]) / 100;
                ladder(&mut busy, &mut m, 3, size.max(20_000));
            }
            for a in next_actions(&m, &mut r) {
                busy.apply(&mut m, &a);
            }
        }
    }
    out.push_str(&busy.table("2. RANDOM STREAMS WITH A MAKER'S LADDER (20 seeds x 3000 draws; one account keeps 14 lendable levels a side from 0.2% to 15% of the price, each 1% of the relay, replaced every 150 draws)."));
    all.merge(&busy);

    // 3. Price paths: an arbitrageur and a taker every block, the ladder replaced every 300 blocks, three borrowers.
    for (path, label) in [(sim::Path::Oscillate { amp: 3, periods: 6 }, "oscillate +-3%"), (sim::Path::Trend { total: 30 }, "trend +30%"), (sim::Path::JumpHold { size: 10 }, "jump +10% and hold"), (sim::Path::JumpRevert { size: 10, hold: 600 }, "jump +10% and revert"), (sim::Path::JumpHold { size: -30 }, "crash: jump -30% and hold")] {
        let mut rec = Rec::default();
        let mut m = Market::genesis(p.clone(), &["lp", "arb", "taker", "maker", "alice", "bob"], &[[1 << 39; 2]; 6], 0, 1_000_000_000, 1_000_000_000);
        for (a, up) in [(4usize, 0), (5, 20)] {
            let l = lowest(&m, a, QUOTE, 30_000_000) + up;
            rec.apply(&mut m, &Action::Borrow { acct: a, debt: QUOTE, amount: 30_000_000, level: l });
        }
        let offs = path.offsets(3600);
        let mut rng = Rng::new(11);
        for t in 0..3600u64 {
            let px = sim::price_q32(1 << 32, offs[t as usize]);
            if t % 300 == 0 {
                ladder(&mut rec, &mut m, 3, 10_000_000);
            }
            m.apply(&Action::NewBlock { dt: 1 }).unwrap();
            if let Some((s, amount, _, _)) = sim::best_arbitrage(&m, 1, px, 0) {
                rec.apply(&mut m, &Action::Trade { acct: 1, sell: s, amount, min_out: 1 });
            }
            if rng.chance(50) {
                let s = rng.n(2) as usize;
                let amount = (m.res[s] as u128 * (100 + rng.n(901)) as u128 / 1_000_000) as u64;
                rec.apply(&mut m, &Action::Trade { acct: 2, sell: s, amount, min_out: 0 });
            }
        }
        invariants(&m).unwrap();
        out.push_str(&rec.table(&format!("3. PRICE PATH, {label} (pool 10^9, 3600 one-second blocks; an arbitrageur each block it gains, a taker of 0.01% to 0.1% of the pool in half the blocks; a maker's ladder of 14 lendable levels a side, 1% of the pool each, replaced every 300 blocks; two longs of 3% of the pool).")));
        all.merge(&rec);
    }

    // 4. Attack streams.
    let mut attack = Rec::default();
    {
        // push the price down block after block against a ladder, then trade back
        let mut m = Market::genesis(p.clone(), &["lp", "alice", "mallory", "maker", "arb"], &[[1 << 39; 2]; 5], 0, 100_000_000, 100_000_000);
        let l = lowest(&m, 1, QUOTE, 20_000_000);
        attack.apply(&mut m, &Action::Borrow { acct: 1, debt: QUOTE, amount: 20_000_000, level: l });
        ladder(&mut attack, &mut m, 3, 1_000_000);
        for _ in 0..30 {
            m.apply(&Action::NewBlock { dt: 60 }).unwrap();
            attack.apply(&mut m, &Action::Trade { acct: 2, sell: BASE, amount: 30_000_000, min_out: 0 });
        }
        for _ in 0..30 {
            m.apply(&Action::NewBlock { dt: 60 }).unwrap();
            if let Some((s, amount, _, _)) = sim::best_arbitrage(&m, 2, 1 << 32, 0) {
                attack.apply(&mut m, &Action::Trade { acct: 2, sell: s, amount, min_out: 1 });
            }
        }
        // a borrow above the weakest, and the lender selling into its own ladder
        let mut m = Market::genesis(p.clone(), &["lp", "alice", "mallory", "maker", "arb"], &[[1 << 39; 2]; 5], 0, 100_000_000, 100_000_000);
        let l = lowest(&m, 1, QUOTE, 20_000_000);
        attack.apply(&mut m, &Action::Borrow { acct: 1, debt: QUOTE, amount: 20_000_000, level: l });
        ladder(&mut attack, &mut m, 3, 2_000_000);
        let lb = lowest(&m, 2, QUOTE, 1_000_000) + 60;
        attack.apply(&mut m, &Action::Borrow { acct: 2, debt: QUOTE, amount: 16_000_000, level: lb });
        attack.apply(&mut m, &Action::Trade { acct: 2, sell: BASE, amount: 40_000_000, min_out: 0 });
        attack.apply(&mut m, &Action::Repay { acct: 2, debt: QUOTE, ppm: 1_000_000 });
        for h in 0..2 {
            let mine: Vec<i32> = m.book[h].iter().filter(|(_, l)| l.makers.contains_key(&3)).map(|(t, _)| *t).collect();
            for t in mine {
                attack.apply(&mut m, &Action::Cancel { acct: 3, hold: h, tick: t });
            }
        }
        // the relay thinning beside debt on a ladder: 20 days of payouts and covers
        let mut m = Market::genesis(p.clone(), &["lp", "alice", "mallory", "maker", "arb"], &[[1 << 39; 2]; 5], 0, 100_000_000, 100_000_000);
        ladder(&mut attack, &mut m, 3, 3_000_000);
        let l = lowest(&m, 2, QUOTE, 40_000_000);
        attack.apply(&mut m, &Action::Borrow { acct: 2, debt: QUOTE, amount: 40_000_000, level: l });
        let all_shares = m.eq[0];
        attack.apply(&mut m, &Action::RequestRedeem { acct: 0, shares: all_shares });
        for _ in 0..20 * 144 {
            m.apply(&Action::NewBlock { dt: 600 }).unwrap();
            match sim::best_arbitrage(&m, 4, 1 << 32, 0) {
                Some((s, amount, _, _)) => attack.apply(&mut m, &Action::Trade { acct: 4, sell: s, amount, min_out: 1 }),
                None => attack.apply(&mut m, &Action::Poke { acct: 0 }),
            };
        }
    }
    out.push_str(&attack.table("4. ATTACK STREAMS (the walked-down push and trade back against a ladder; a borrow above the weakest, the sale into the ladder and the ladder's cancels; 20 days of the relay thinning beside debt on a ladder, an arbitrageur every block)."));
    all.merge(&attack);

    // The plain reading.
    let mut every = Stat::default();
    for s in all.by.values() {
        every.n += s.n;
        every.created += s.created;
        every.emptied += s.emptied;
        every.changed += s.changed;
        every.reads.extend(&s.reads);
        every.writes.extend(&s.writes);
        every.r8.extend(&s.r8);
        every.r16.extend(&s.r16);
        every.w8.extend(&s.w8);
        every.w16.extend(&s.w16);
    }
    let three = |v: &Vec<u64>| {
        let mut v = v.clone();
        (pct(&mut v, 0.5), pct(&mut v, 0.99), pct(&mut v, 1.0), v.iter().sum::<u64>() as f64 / v.len().max(1) as f64)
    };
    let (r1, r8, r16, w1, w8, w16) = (three(&every.reads), three(&every.r8), three(&every.r16), three(&every.writes), three(&every.w8), three(&every.w16));
    // A level record in the model: what it holds (8 bytes), its share total (16), the lendable part (8) and the key's price (8): 40 bytes; makers are rows of their own.
    const LEVEL: f64 = 40.0;
    let touched = every.created + every.emptied + every.changed;
    writeln!(out, "\nTHE PLAIN READING, all streams together ({} actions; {} level writes: {:.1}% created a level row, {:.1}% emptied one, the rest changed one):\n  | rows per action | read: median / 99th / worst / mean | written: median / 99th / worst / mean | bytes rewritten per action, mean |\n  |---|---|---|---|\n  | one row per level | {} / {} / {} / {:.2} | {} / {} / {} / {:.2} | {:.0} |\n  | pages of 8 levels | {} / {} / {} / {:.2} | {} / {} / {} / {:.2} | {:.0} |\n  | pages of 16 levels | {} / {} / {} / {:.2} | {} / {} / {} / {:.2} | {:.0} |\n  A level record is taken as 40 bytes (what it holds, its share total, its lendable part, its price); a page rewrites all its slots, 320 or 640 bytes, when one level in it changes. With one row per level a created or emptied level is a row insert or delete; in a page it is a slot written in place (a page is inserted or deleted only when its first level comes or its last goes).", every.n, touched, every.created as f64 * 100.0 / touched.max(1) as f64, every.emptied as f64 * 100.0 / touched.max(1) as f64, r1.0, r1.1, r1.2, r1.3, w1.0, w1.1, w1.2, w1.3, w1.3 * LEVEL, r8.0, r8.1, r8.2, r8.3, w8.0, w8.1, w8.2, w8.3, w8.3 * LEVEL * 8.0, r16.0, r16.1, r16.2, r16.3, w16.0, w16.1, w16.2, w16.3, w16.3 * LEVEL * 16.0).unwrap();
    out.push_str(&all.table("ALL STREAMS BY ACTION KIND."));
    save("r4-walks.txt", &out);

    // SPOT AND MARGIN: the same streams, and the stress mixes, under the spot rule.
    let mut stress = Rec::default();
    for (mix, extra) in [(Mix::LongGaps, ""), (Mix::CancelStorms, ""), (Mix::Dust, "dust"), (Mix::LongGaps, "ceiling")] {
        let mut q = p.clone();
        if extra == "dust" {
            q.min_order = 1;
            q.min_borrow = 1;
            q.min_trade = 0;
        }
        if extra == "ceiling" {
            q.rate_initial = q.rate_ceiling;
            q.rate_floor = q.rate_ceiling;
        }
        for seed in 0..12u64 {
            let mut m = start(q.clone(), seed);
            let mut r = Rng::new(seed);
            for _ in 0..3000 {
                for a in next_actions_in(&m, &mut r, mix) {
                    stress.apply(&mut m, &a);
                }
            }
        }
    }
    let text = format!("SPOT AND MARGIN CANNOT BE MIXED (rules r4, fourth dated section): the invariant of tests/r4_measure.rs `spot_rule`, checked after every applied action for every account that did not send it.\n  In the model an account's SPOT side is its wallet, its resting orders, its relay shares and what it may claim; its MARGIN side is its locked collateral and its debt. Checked: (1) no wallet of a non-sender falls; (2) none of its orders grows or moves, and one that shrank was filled at its own price (the proceeds came, to an atom or two of rounding per piece filled); (3) its wallet rises by no more than those fills and what its OWN margin position released in the same action (a cover's surplus); (4) its shares do not change and what it may claim never falls.\n  Streams: the random streams, the ladder streams, the five price paths and the attack streams of findings/r4-walks.txt: {} actions, {} violations. The four stress mixes (long gaps, cancel storms, dust, the rate at its ceiling), 12 seeds x 3000 draws each: {} actions, {} violations.\n{}", all.spot_checked, all.spot_bad.len(), stress.spot_checked, stress.spot_bad.len(), all.spot_bad.iter().chain(&stress.spot_bad).take(8).map(|e| format!("  VIOLATION: {e}\n")).collect::<String>());
    save("r4-spot-margin.txt", &text);
    assert!(all.spot_bad.is_empty() && stress.spot_bad.is_empty(), "the spot rule was broken:\n{text}");
}

// ------------------------------------------------------------ the oracle test

/// Section 9: the query "would my cancel of size x be accepted" answers
/// yes exactly while x is no more than the SLACK: the committed depth that
/// can leave before the worst line is past the edge. Asked for many x it
/// locates the slack by bisection.
#[test]
fn the_oracle_test() {
    let p = Params::default();
    let mut out = String::from("THE ORACLE TEST (rules r4 section 9). An account with a lendable order asks 'would a cancel of x of it be accepted?'. The answer is yes exactly while x is at most the SLACK: the committed depth that can leave before the weakest line is past the edge. That number is what section 9 withholds. Bisection from [0, the order's size] until the slack is known to 1% of itself.\n");
    let mut asked: Vec<u64> = vec![];
    let (mut cases, mut trivial, mut none) = (0u64, 0u64, 0u64);
    let mut rounded: BTreeMap<&'static str, (Vec<u64>, Vec<u64>)> = BTreeMap::new();
    for seed in 0..400u64 {
        // Alice owes A at her lowest level; the asker's lendable order of S rests 0.5% to 6.5% under the price; bob then borrows B far above, so alice stands on the order. All three drawn from the seed.
        let mut r = Rng::new(seed);
        let mut m = Market::genesis(p.clone(), &["lp", "alice", "bob", "x", "y", "asker"], &[[100_000_000_000; 2]; 6], 0, 100_000_000, 100_000_000);
        let h = QUOTE;
        let a = 5_000_000 + r.n(20_000_000);
        let la = lowest(&m, 1, QUOTE, a);
        m.apply(&Action::Borrow { acct: 1, debt: QUOTE, amount: a, level: la }).unwrap();
        let t = m.tick_at(h, 5_000 + r.n(60_000));
        if m.apply(&Action::PostLend { acct: 5, hold: h, tick: t, amount: 10_000_000 + r.n(40_000_000) }).is_err() {
            continue;
        }
        let lb = lowest(&m, 2, QUOTE, 1_000_000) + 60;
        if m.apply(&Action::Borrow { acct: 2, debt: QUOTE, amount: 100_000 + r.n(a), level: lb }).is_err() || m.events.iter().any(|e| matches!(e, Event::Batch(_))) {
            continue;
        }
        let Some(mine) = m.order_size(5, h, t) else { continue };
        cases += 1;
        // The question, on a copy: her order shrunk by x.
        let ok = |x: u64| -> bool {
            let mut c = m.clone();
            if x >= mine {
                c.book[h].remove(&t);
            } else {
                c.book[h].get_mut(&t).unwrap().out = mine - x;
            }
            c.maintenance_ok()
        };
        if ok(mine) {
            trivial += 1; // one question: the whole order may leave; the slack is at least its size
            continue;
        }
        // The true slack, to the atom.
        let (mut lo, mut hi) = (0u64, mine);
        while lo + 1 < hi {
            let mid = lo + (hi - lo) / 2;
            if ok(mid) { lo = mid } else { hi = mid }
        }
        let slack = lo;
        if slack == 0 {
            none += 1;
            continue;
        }
        let debt = ceil_atoms(m.debt[h].sd);
        // Without rounding: bisection until the bracket is 1% of the slack.
        for (label, grid) in [("exact answers", 1u64), ("threshold rounded down to 1% of the side's debt", debt / 100), ("to 5% of the debt", debt / 20), ("to 25% of the debt", debt / 4)] {
            let grid = grid.max(1);
            let shown = slack / grid * grid;
            let answer = |x: u64| x <= shown;
            let (mut lo, mut hi, mut q) = (0u64, mine, 1u64); // the first question was the whole order
            while hi - lo > (slack / 100).max(1) && hi - lo > 1 {
                let mid = lo + (hi - lo) / 2;
                q += 1;
                if answer(mid) { lo = mid } else { hi = mid }
            }
            if grid == 1 {
                asked.push(q);
            }
            let e = rounded.entry(label).or_default();
            e.0.push(q);
            // what she still does not know: the true slack lies in [lo, lo + grid)
            e.1.push((slack - lo.min(slack)) * 10_000 / slack);
        }
    }
    writeln!(out, "  400 markets drawn from seeds (relay 100,000,000 a side; alice owes 5 to 25 million at her lowest level; the asker's lendable bid of 10 to 50 million rests 0.5% to 6.5% under the price; bob then borrows up to alice's size far above her): {cases} usable. In {trivial} the whole order may leave (ONE question says so: the slack is at least the order). In {none} nothing may leave (one question). In the other {} the slack is inside the order:", asked.len()).unwrap();
    writeln!(out, "  | the service answers with | questions to bracket the slack: median / 90th / most | what stays unknown, % of the true slack: median / worst |\n  |---|---|---|").unwrap();
    for (label, (mut q, mut err)) in rounded {
        writeln!(out, "  | {label} | {} / {} / {} | {:.2} / {:.2} |", pct(&mut q, 0.5), pct(&mut q, 0.9), pct(&mut q, 1.0), pct(&mut err, 0.5) as f64 / 100.0, pct(&mut err, 1.0) as f64 / 100.0).unwrap();
    }
    out.push_str("  BY PAID ACTIONS instead of questions (no query service at all): a cancel is refused or accepted, so each probe is an order of the size to test and a cancel of it: two actions a probe, about twice the questions above. Placing and cancelling carry no fee; the cost is the fuel of the actions and nothing else. The same bisection can be run with borrows (a borrow that covers somebody shows on the price).\n  One limit of the oracle: an order placed a moment ago tells nothing (taking away what was just added is always accepted). It speaks only once others stand on it.\n  THE NUMBER: about 10 questions, or 20 free actions, locate the distance between the edge and the worst line to 1%. Rounding the threshold hides only the rounding step and costs honest lenders the same step of their own answer. Throttling to one question a block delays it by ten blocks. Section 9 should read 'assume it is known'.\n");
    println!("non-trivial: {}", asked.len());
    let mut a = asked.clone();
    assert!(pct(&mut a, 1.0) <= 40);
    save("r4-oracle.txt", &out);
}
