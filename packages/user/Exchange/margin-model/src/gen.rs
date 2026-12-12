//! Random action sequences from a seed, and the shrinking of a failing one.
use crate::check::{apply_checked, Depth, Found};
use crate::model::*;
use crate::params::Params;

pub struct Rng(pub u64);
impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E3779B97F4A7C15) | 1)
    }
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    /// 0 .. max-1
    pub fn n(&mut self, max: u64) -> u64 {
        self.next() % max.max(1)
    }
    pub fn range(&mut self, lo: i64, hi: i64) -> i64 {
        lo + self.n((hi - lo + 1) as u64) as i64
    }
    pub fn chance(&mut self, pct: u64) -> bool {
        self.n(100) < pct
    }
}

pub const NAMES: [&str; 6] = ["lp", "alice", "bob", "carol", "mallory", "mallory2"];
pub const MALLORY: Acct = 4;
pub const MALLORY2: Acct = 5;

/// The market every random run starts from: reserves drawn from the seed.
pub fn start(p: Params, seed: u64) -> Market {
    let mut r = Rng::new(seed ^ 0xABCD);
    let x = 1_000_000 * (1 + r.n(50));
    let y = 1_000_000 * (1 + r.n(50));
    Market::genesis(p, &NAMES, &[[1_000_000_000; 2]; 6], 0, x, y)
}

fn part(r: &mut Rng, of: u64, lo_ppm: u64, hi_ppm: u64) -> u64 {
    let ppm = lo_ppm + r.n(hi_ppm - lo_ppm + 1);
    ((of as u128 * ppm as u128) / 1_000_000) as u64
}
fn stride(m: &Market, level: i32) -> i32 {
    level.div_euclid(m.p.ratio_stride) * m.p.ratio_stride
}

/// The next one or more actions, drawn against the live state so that most
/// of them are admissible. Accounts 4 and 5 are one adversary.
pub fn next_actions(m: &Market, r: &mut Rng) -> Vec<Action> {
    next_actions_in(m, r, Mix::Usual)
}

/// What a run leans towards.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mix {
    Usual,
    /// Gaps of days to years between blocks.
    LongGaps,
    /// Every order cancelled in a row, often.
    CancelStorms,
    /// Amounts of a few atoms.
    Dust,
}

pub fn next_actions_in(m: &Market, r: &mut Rng, mix: Mix) -> Vec<Action> {
    if mix == Mix::CancelStorms && r.chance(4) {
        let mut v = vec![];
        for h in 0..2 {
            for (t, l) in &m.book[h] {
                for a in l.makers.keys() {
                    v.push(Action::Cancel { acct: *a, hold: h, tick: *t });
                }
            }
        }
        if !v.is_empty() {
            return v;
        }
    }
    if mix == Mix::LongGaps && r.chance(8) {
        return vec![Action::NewBlock { dt: 86_400 * (1 + r.n(3650)) }];
    }
    let mut v = next_actions_raw(m, r);
    if m.r4() {
        v = r4_adapt(m, r, v);
    }
    if mix == Mix::Dust && r.chance(60) {
        for a in v.iter_mut() {
            match a {
                Action::Trade { amount, .. } | Action::Post { amount, .. } | Action::PostLend { amount, .. } | Action::Borrow { amount, .. } => *amount = 1 + r.n(300),
                _ => {}
            }
        }
    }
    v
}

/// Rules r4: most orders lend, prices are on the grid, and some cancels are moves.
fn r4_adapt(m: &Market, r: &mut Rng, v: Vec<Action>) -> Vec<Action> {
    let mut out = vec![];
    // Where this script's own orders were put, so that its cancel finds them.
    let mut put: Vec<(Acct, usize, i32)> = vec![];
    for a in v {
        out.push(match a {
            Action::Post { acct, hold, amount, .. } => {
                // By distance from the price, whatever the grid: 0.05% to 30%, most of them near.
                let ppm = match r.n(10) {
                    0..=5 => 500 + r.n(20_000),
                    6..=8 => 20_000 + r.n(80_000),
                    _ => 100_000 + r.n(200_000),
                };
                let tick = m.tick_at(hold, ppm);
                put.push((acct, hold, tick));
                if r.chance(70) { Action::PostLend { acct, hold, tick, amount } } else { Action::Post { acct, hold, tick, amount } }
            }
            Action::Cancel { acct, hold, tick } => {
                let tick = if m.order_size(acct, hold, tick).is_some() { tick } else { put.iter().find(|p| p.0 == acct && p.1 == hold).map_or(tick, |p| p.2) };
                if r.chance(30) {
                    let by = r.range(1, 8) as i32 * if r.chance(50) { 1 } else { -1 };
                    let to = if (hold == QUOTE) == (by < 0) { m.grid_snap(hold, tick + by) } else { tick + by };
                    Action::Move { acct, hold, from: tick, to }
                } else {
                    Action::Cancel { acct, hold, tick }
                }
            }
            other => other,
        });
    }
    out
}

fn next_actions_raw(m: &Market, r: &mut Rng) -> Vec<Action> {
    let acct = r.n(6) as Acct;
    let d = r.n(2) as usize;
    let spot = m.spot_tick();
    let st = m.p.ratio_stride;
    let roll = r.n(100);
    let near_level = |r: &mut Rng, d: usize| -> i32 {
        let base = m.min_creation_level(d).unwrap_or(0);
        let up = if r.chance(40) { r.range(0, 2) } else { r.range(0, 30) };
        stride(m, base) + up as i32 * st
    };
    match roll {
        0..=11 => {
            let dt = match r.n(100) {
                0..=59 => 1 + r.n(60),
                60..=89 => 600 + r.n(7200),
                90..=97 => 3600 * (1 + r.n(30)),
                _ => 86_400 * (1 + r.n(40)),
            };
            vec![Action::NewBlock { dt }]
        }
        12..=31 => {
            let sell = r.n(2) as usize;
            let amount = if r.chance(8) { part(r, m.res[sell], 100_000, 600_000) } else { part(r, m.res[sell], 100, 50_000) };
            vec![Action::Trade { acct, sell, amount: amount.max(2), min_out: r.n(2) }]
        }
        32..=45 => {
            let hold = r.n(2) as usize;
            let off = if r.chance(70) { r.range(1, 12) } else { r.range(1, 60) } as i32;
            let tick = if hold == QUOTE { spot - off + 1 } else { spot + off };
            vec![Action::Post { acct, hold, tick, amount: part(r, m.res[hold], 1_000, 150_000) }]
        }
        46..=53 => {
            let hold = r.n(2) as usize;
            let orders: Vec<(i32, Acct)> = m.book[hold].iter().flat_map(|(t, l)| l.makers.keys().map(move |a| (*t, *a))).collect();
            if orders.is_empty() {
                return vec![Action::Poke { acct }];
            }
            let (tick, who) = orders[r.n(orders.len() as u64) as usize];
            vec![Action::Cancel { acct: who, hold, tick }]
        }
        54..=67 => {
            let level = near_level(r, d);
            vec![Action::Borrow { acct, debt: d, amount: part(r, m.res[d], 1_000, 60_000), level }]
        }
        68..=72 => vec![Action::Repay { acct, debt: d, ppm: if r.chance(40) { 1_000_000 } else { 100_000 + r.n(900_000) as u32 } }],
        73..=79 => match m.debt[d].pos[acct] {
            Some(p) => vec![Action::SetLevel { acct, debt: d, level: p.level + st * r.range(-4, 6) as i32 }],
            None => vec![Action::Poke { acct }],
        },
        80..=82 => vec![Action::AddEquity { acct, shares: part(r, m.eq_total, 1_000, 200_000) }],
        83..=85 => vec![Action::RequestRedeem { acct, shares: part(r, m.eq[acct], 50_000, 1_000_000) }],
        // Under the daily rule an account with nothing pending takes its proceeds instead (no draw is added).
        86 if m.p.redeem_rule != crate::params::RedeemRule::Notice24h && m.rq_pending_of(acct) == 0 => vec![Action::ClaimRedeemed { acct }],
        86 => vec![Action::CancelRedeem { acct }],
        87 => vec![Action::TransferShares { acct, to: r.n(6) as Acct, shares: part(r, m.eq[acct], 10_000, 500_000) }],
        88..=89 => vec![Action::ClaimInterest { acct, token: d }],
        90 => vec![Action::Poke { acct }],
        // ---- the adversary ----
        91..=92 => {
            // Self-funding: rest an order inside the band and borrow the same amount.
            let amount = part(r, m.res[d], 5_000, 80_000);
            let tick = if d == QUOTE { spot - r.range(0, 6) as i32 } else { spot + 1 + r.range(0, 6) as i32 };
            vec![Action::Post { acct: MALLORY, hold: d, tick, amount }, Action::Borrow { acct: MALLORY, debt: d, amount, level: near_level(r, d) }]
        }
        93 => {
            // A wash through the second account.
            let hold = r.n(2) as usize;
            let tick = if hold == QUOTE { spot } else { spot + 1 };
            let amount = part(r, m.res[hold], 1_000, 30_000);
            vec![Action::Post { acct: MALLORY, hold, tick, amount }, Action::Trade { acct: MALLORY2, sell: 1 - hold, amount: amount * 2, min_out: 0 }]
        }
        94..=95 => {
            // A band order posted and pulled.
            let amount = part(r, m.res[d], 20_000, 300_000);
            let tick = if d == QUOTE { spot - r.range(0, 20) as i32 } else { spot + 1 + r.range(0, 20) as i32 };
            vec![Action::Post { acct: MALLORY, hold: d, tick, amount }, Action::NewBlock { dt: 1 + r.n(5) }, Action::Cancel { acct: MALLORY, hold: d, tick }]
        }
        96 => {
            // Borrow against one's own band order, then pull it (review r3 B1).
            let amount = part(r, m.res[d], 30_000, 150_000);
            let tick = if d == QUOTE { spot - r.range(5, 30) as i32 } else { spot + 1 + r.range(5, 30) as i32 };
            vec![
                Action::Post { acct: MALLORY2, hold: d, tick, amount },
                Action::Borrow { acct: MALLORY, debt: d, amount, level: near_level(r, d) + 10 * st },
                Action::Cancel { acct: MALLORY2, hold: d, tick },
            ]
        }
        97 => {
            // Push the price and trade back (review r3 C3).
            let sell = r.n(2) as usize;
            let amount = part(r, m.res[sell], 200_000, 900_000);
            vec![Action::Trade { acct: MALLORY, sell, amount, min_out: 1 }, Action::Trade { acct: MALLORY, sell: 1 - sell, amount: part(r, m.res[1 - sell], 100_000, 500_000), min_out: 1 }]
        }
        98 => {
            // Notice of redemption as a signal, withdrawn later.
            if m.eq[MALLORY] == 0 {
                vec![Action::AddEquity { acct: MALLORY, shares: part(r, m.eq_total, 100_000, 900_000) }]
            } else if r.chance(50) {
                vec![Action::RequestRedeem { acct: MALLORY, shares: part(r, m.eq[MALLORY], 300_000, 1_000_000) }]
            } else {
                vec![Action::CancelRedeem { acct: MALLORY }]
            }
        }
        _ => {
            // Redemption by the main holder: the bound will move.
            vec![Action::RequestRedeem { acct: 0, shares: part(r, m.eq[0], 50_000, 600_000) }]
        }
    }
}

/// What a run found.
pub struct Report {
    pub actions: Vec<Action>,
    pub applied: u64,
    pub refused: u64,
    pub batches: u64,
    /// (property, detail, index of the action in `actions`)
    pub hard: Option<(String, usize)>,
    pub soft: Vec<(&'static str, String, usize)>,
    /// Interest segments charged, and the virtual-time liquidations among
    /// them: (seconds into the gap, the gap).
    pub accruals: u64,
    pub partial_batches: u64,
    pub virtual_liq: Vec<(u64, u64)>,
    /// The daily rule and the debt limit: moments that paid shares, levels
    /// covered because of the limit alone and their debt, all debt covered,
    /// borrows refused at the limit, applied actions that ended with a side at or above its limit.
    pub moments: u64,
    pub limit_covers: u64,
    pub limit_cover_debt: u64,
    pub covered_debt: u64,
    pub limit_refusals: u64,
    pub at_limit: u64,
}

/// A random run of `steps` actions with every check. Stops at the first
/// property that must hold and does not.
pub fn random_run(p: Params, seed: u64, steps: usize, claims_every: usize) -> Report {
    random_run_in(p, seed, steps, claims_every, Mix::Usual)
}
pub fn random_run_in(p: Params, seed: u64, steps: usize, claims_every: usize, mix: Mix) -> Report {
    let mut m = start(p, seed);
    let mut r = Rng::new(seed);
    let mut rep = Report { actions: vec![], applied: 0, refused: 0, batches: 0, hard: None, soft: vec![], accruals: 0, partial_batches: 0, virtual_liq: vec![], moments: 0, limit_covers: 0, limit_cover_debt: 0, covered_debt: 0, limit_refusals: 0, at_limit: 0 };
    while rep.actions.len() < steps {
        for a in next_actions_in(&m, &mut r, mix) {
            let i = rep.actions.len();
            let depth = if claims_every > 0 && i % claims_every == 0 { Depth::Claims } else { Depth::Solvency };
            let f = apply_checked(&mut m, &a, depth);
            rep.actions.push(a);
            if let Some(why) = f.refused {
                rep.refused += 1;
                rep.limit_refusals += u64::from(why == "borrow: above the debt limit");
            } else {
                rep.applied += 1;
                rep.at_limit += u64::from(m.at_limit(0) || m.at_limit(1));
            }
            for e in &m.events {
                match e {
                    Event::Batch(b) => {
                        rep.batches += 1;
                        rep.partial_batches += u64::from(b.partial_ppm > 0);
                        rep.covered_debt += b.bought;
                    }
                    Event::RedeemMoment { left, .. } => rep.moments += u64::from(*left > 0),
                    Event::LimitCover { debt, .. } => {
                        rep.limit_covers += 1;
                        rep.limit_cover_debt += debt;
                    }
                    Event::Interest { .. } => rep.accruals += 1,
                    Event::VirtualLiquidation { at, gap, .. } => rep.virtual_liq.push((*at, *gap)),
                    _ => {}
                }
            }
            for (n, d) in f.soft {
                rep.soft.push((n, d, i));
            }
            if let Some(h) = f.hard {
                rep.hard = Some((h, i));
                return rep;
            }
        }
    }
    rep
}

/// Replay a list from the seed's starting market; the first finding whose
/// name starts with `prefix` (hard findings are named before the colon).
pub fn replay_finds(p: &Params, seed: u64, actions: &[Action], prefix: &str, deep: bool) -> Option<String> {
    replay_finds_from(start(p.clone(), seed), actions, prefix, deep)
}
pub fn replay_finds_from(mut m: Market, actions: &[Action], prefix: &str, deep: bool) -> Option<String> {
    for (i, a) in actions.iter().enumerate() {
        // The simulations run on the last action only: that is where the
        // finding was made. Losses in real batches are seen at any action.
        let last = i + 1 == actions.len();
        let depth = if !last { Depth::Plain } else if deep { Depth::Claims } else { Depth::Solvency };
        let f: Found = apply_checked(&mut m, a, depth);
        if let Some(h) = f.hard {
            if h.starts_with(prefix) {
                return Some(h);
            }
            return None;
        }
        for (n, d) in f.soft {
            if n.starts_with(prefix) {
                return Some(format!("{n}: {d}"));
            }
        }
    }
    None
}

/// Delta debugging over the action list: drop chunks, halving the chunk
/// size, while the same property still fails.
pub fn shrink(p: &Params, seed: u64, actions: &[Action], prefix: &str, deep: bool) -> Vec<Action> {
    shrink_from(&start(p.clone(), seed), actions, prefix, deep)
}
pub fn shrink_from(m0: &Market, actions: &[Action], prefix: &str, deep: bool) -> Vec<Action> {
    let mut cur = actions.to_vec();
    let mut chunk = (cur.len() / 2).max(1);
    // The budget is in actions replayed, so a long sequence gets fewer tries.
    let mut budget: i64 = 5_000_000;
    loop {
        let mut i = 0;
        let mut changed = false;
        while i < cur.len() && budget > 0 {
            let end = (i + chunk).min(cur.len());
            let mut cand = cur[..i].to_vec();
            cand.extend_from_slice(&cur[end..]);
            budget -= cand.len() as i64 + 1;
            if replay_finds_from(m0.clone(), &cand, prefix, deep).is_some() {
                cur = cand;
                changed = true;
            } else {
                i = end;
            }
        }
        if budget <= 0 || (chunk == 1 && !changed) {
            return cur;
        }
        if !changed {
            chunk = (chunk / 2).max(1);
        }
    }
}

/// A finding as text that `replay` reads back.
pub fn witness(p: &Params, seed: u64, name: &str, detail: &str, actions: &[Action]) -> String {
    let mut s = format!("# property: {name}\n# found: {detail}\n# start: gen::start(params, seed {seed})\n# params: {p:?}\n# replay: cargo run --release --bin replay -- <this file>\nseed {seed}\n");
    for a in actions {
        s.push_str(&format!("{a}\n"));
    }
    s
}
