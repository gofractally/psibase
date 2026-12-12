//! A market driven from outside: an OUTSIDE price path, an arbitrageur who
//! trades against the market only when it pays after fees, and a stream of
//! uninformed takers. Exact integers; the outside price is a log2 offset in
//! Q32 turned into a Q32 price by `dirfee::exp2_q32`.
//!
//! Used by tests/dirfee_paths.rs (the measurements) and by the recorder
//! (the page's scenarios). Nothing here is part of the design: it is the
//! world the design is measured in.
use crate::dirfee::*;
use crate::gen::Rng;
use crate::model::*;
use crate::wide::muldiv;

/// log2(1.01) in Q32: one percent of price, as the paths are written.
pub const PCT: i64 = 61_655_541;

/// The outside price paths, as the log2 offset from the opening price at block `t` of `n`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Path {
    /// A triangle wave of +-`amp` percent, `periods` whole periods.
    Oscillate { amp: i64, periods: u64 },
    /// A straight line in log price to `total` percent at the end.
    Trend { total: i64 },
    /// `size` percent at one third of the run, and held.
    JumpHold { size: i64 },
    /// `size` percent at one third, back `hold` blocks later.
    JumpRevert { size: i64, hold: u64 },
    /// A random walk: each block moves by a uniform draw of +-`step` hundredths of a percent.
    Walk { step: i64, seed: u64 },
}
impl Path {
    pub fn name(&self) -> String {
        match *self {
            Path::Oscillate { amp, periods } => format!("oscillate +-{amp}% x{periods}"),
            Path::Trend { total } => format!("trend {total:+}%"),
            Path::JumpHold { size } => format!("jump {size:+}% and hold"),
            Path::JumpRevert { size, hold } => format!("jump {size:+}%, revert after {hold}"),
            Path::Walk { step, seed } => format!("random walk {:.2}%/block (seed {seed})", step as f64 / 100.0),
        }
    }
    /// The whole path: offsets for blocks 0..n.
    pub fn offsets(&self, n: u64) -> Vec<i64> {
        let mut v = Vec::with_capacity(n as usize);
        let mut rng = Rng::new(match *self {
            Path::Walk { seed, .. } => seed,
            _ => 1,
        });
        let mut walk = 0i64;
        for t in 0..n {
            v.push(match *self {
                Path::Oscillate { amp, periods } => {
                    let period = (n / periods).max(4);
                    let q = period / 4;
                    let ph = t % period;
                    let a = amp * PCT;
                    // up to +a at q, down to -a at 3q, back to 0
                    if ph < q {
                        a * ph as i64 / q as i64
                    } else if ph < 3 * q {
                        a - a * (ph - q) as i64 / q as i64
                    } else {
                        -a + a * (ph - 3 * q) as i64 / q as i64
                    }
                }
                Path::Trend { total } => total * PCT * t as i64 / n as i64,
                Path::JumpHold { size } => if t >= n / 3 { size * PCT } else { 0 },
                Path::JumpRevert { size, hold } => if t >= n / 3 && t < n / 3 + hold { size * PCT } else { 0 },
                Path::Walk { step, .. } => {
                    let s = step * PCT / 100;
                    walk += rng.range(-s, s);
                    walk
                }
            });
        }
        v
    }
}

/// A price as Q32 from the opening price (Q32) and a log2 offset.
pub fn price_q32(open_q32: u128, offset: i64) -> u128 {
    let (m, whole) = exp2_q32(offset as i128);
    // m is Q62 in [1, 2)
    let p = muldiv(open_q32, m, 1 << 62);
    if whole >= 0 {
        p << whole as u32
    } else {
        p >> (-whole) as u32
    }
}
/// The uninformed takers.
#[derive(Clone, Copy, Debug)]
pub struct Takers {
    /// Chance in percent that a taker arrives in a block.
    pub chance_pct: u64,
    /// Its size, uniform between these, in parts per million of the relay's reserve of what it sells.
    pub lo_ppm: u64,
    pub hi_ppm: u64,
    /// An outside venue at the outside price plus this cost (parts per
    /// million): a taker who would do better there leaves. None: every
    /// taker trades here whatever it costs.
    pub outside_cost_ppm: Option<u64>,
    pub seed: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Outcome {
    pub blocks: u64,
    /// Everything in quote atoms at the outside price at the end.
    pub equity_end: i128,
    pub hold: i128,
    pub reserves_end: i128,
    pub fees: i128,
    pub surcharge: i128,
    /// Volume, in quote at the outside price when traded.
    pub arb_volume: i128,
    pub taker_volume: i128,
    pub taker_lost_volume: i128,
    pub takers: u64,
    pub takers_left: u64,
    pub arb_trades: u64,
    pub arb_profit: i128,
    /// What the takers paid above the outside price (fees and slippage), quote.
    pub taker_cost: i128,
    /// |pool price - outside price| after the arbitrageur, in hundredths of a percent (log).
    pub lag_max_bp: i64,
    pub lag_sum_bp: i128,
    pub lag_over_50bp: u64,
    pub lag_over_100bp: u64,
    /// After the path's one jump: blocks until the pool was within 30 bp of outside.
    pub blocks_to_close: Option<u64>,
    /// The pool's log2 price and the outside one per block (Q32), for drawing.
    pub trace: Vec<(i64, i64)>,
    /// (block, batch) of every liquidation.
    pub batches: Vec<(u64, Batch)>,
    /// (block, token, amount) of every loss event.
    pub losses: Vec<(u64, usize, u64)>,
}

/// Value in quote atoms of `base` and `quote` at a Q32 price.
pub fn value(base: i128, quote: i128, p_q32: u128) -> i128 {
    quote + ((base * p_q32 as i128) >> 32)
}

/// What account `acct` would gain, in quote at the outside price, by
/// selling `amount` of token `s` now (a limit that covers any crossing).
/// The amount in fact used can be less (the order may stop at a level).
pub fn gain_of(m: &Market, acct: Acct, s: usize, amount: u64, p_q32: u128) -> Option<(i128, Market)> {
    let mut t = m.clone();
    let w0 = t.wallet[acct];
    t.apply(&Action::Trade { acct, sell: s, amount, min_out: 1 }).ok()?;
    let w1 = t.wallet[acct];
    Some((value(w1[0] as i128 - w0[0] as i128, w1[1] as i128 - w0[1] as i128, p_q32), t))
}

/// The arbitrageur: the trade against the market that gains the most at
/// the outside price, if any gains more than `min_gain`: in each direction
/// the best amount of a doubling grid, then a ternary search around it.
pub fn arbitrage(m: &mut Market, acct: Acct, p_q32: u128, min_gain: i128) -> Option<(usize, u64, i128)> {
    let (s, a, gain, t) = best_arbitrage(m, acct, p_q32, min_gain)?;
    *m = t;
    Some((s, a, gain))
}
/// The same, not applied: (token sold, amount, gain, the market after it).
pub fn best_arbitrage(m: &Market, acct: Acct, p_q32: u128, min_gain: i128) -> Option<(usize, u64, i128, Market)> {
    let mut best: Option<(i128, usize, u64, Market)> = None;
    for s in 0..2 {
        let probe = (m.res[s] / 200_000).max(2).max(m.p.min_trade);
        match gain_of(m, acct, s, probe, p_q32) {
            Some((g, _)) if g > 0 => {}
            _ => continue,
        }
        let limit = m.res[s].min(m.wallet[acct][s]);
        let g = |a: u64| gain_of(m, acct, s, a, p_q32).map_or(i128::MIN, |x| x.0);
        // The best of a doubling grid over the whole range (crossing a
        // liquidation level costs first and gains later, so the gain can
        // dip and rise again), then narrowed around it.
        let mut a = probe;
        let mut ga = g(a);
        let mut b = probe;
        while b < limit {
            b = (b * 2).min(limit);
            let gb = g(b);
            if gb > ga {
                a = b;
                ga = gb;
            }
        }
        let (mut lo, mut hi) = ((a / 2).max(1), (a * 2).min(limit));
        while hi - lo > 2 {
            let a = lo + (hi - lo) / 3;
            let b = hi - (hi - lo) / 3;
            if g(a) < g(b) {
                lo = a + 1;
            } else {
                hi = b - 1;
            }
        }
        for a in [lo, (lo + hi) / 2, hi] {
            if let Some((gain, t)) = gain_of(m, acct, s, a, p_q32) {
                if gain > min_gain && best.as_ref().map_or(true, |b| gain > b.0) {
                    best = Some((gain, s, a, t));
                }
            }
        }
    }
    let (gain, s, a, t) = best?;
    Some((s, a, gain, t))
}

fn bp(log_q32: i64) -> i64 {
    // hundredths of a percent, from log2 Q32
    (log_q32 as i128 * 100 / PCT as i128) as i64
}

/// Relay equity in quote at a price: the curve's reserves and the balances
/// kept outside it, less the losses it carries.
pub fn equity(m: &Market, p_q32: u128) -> (i128, i128, i128, i128) {
    let at = |v: [u128; 2]| value((v[0] >> FP) as i128, (v[1] >> FP) as i128, p_q32);
    let reserves = value(m.res[0] as i128, m.res[1] as i128, p_q32);
    let fees = at(m.fees);
    let sur = at(m.surcharge);
    (reserves + fees + sur + at(m.equity_interest) - at(m.loss), reserves, fees, sur)
}

/// Run `m` for `n` blocks of `dt` seconds under an outside path. Each
/// block: the outside price moves; the arbitrageur acts first; then the
/// block's taker, if one comes. `each` is called at the end of every block.
pub fn drive(m: &mut Market, path: Path, n: u64, dt: u64, arb: Option<Acct>, taker_acct: Acct, takers: Option<Takers>, each: &mut dyn FnMut(&Market, u64, u128)) -> Outcome {
    let open = ((m.res[1] as u128) << 32) / m.res[0] as u128;
    let l0 = m.lq();
    let hold0 = [m.res[0] as i128, m.res[1] as i128];
    let offs = path.offsets(n);
    let mut o = Outcome { blocks: n, ..Outcome::default() };
    let mut rng = Rng::new(takers.map_or(1, |t| t.seed));
    let jump_at = match path {
        Path::JumpHold { .. } | Path::JumpRevert { .. } => Some(n / 3),
        _ => None,
    };
    let note = |m: &Market, t: u64, o: &mut Outcome| {
        for e in &m.events {
            match e {
                Event::Batch(b) => o.batches.push((t, b.clone())),
                Event::Loss { token, amount, .. } => o.losses.push((t, *token, *amount)),
                _ => {}
            }
        }
    };
    for t in 0..n {
        let p = price_q32(open, offs[t as usize]);
        m.apply(&Action::NewBlock { dt }).unwrap();
        if let Some(a) = arb {
            if let Some((s, _, gain)) = arbitrage(m, a, p, 0) {
                note(m, t, &mut o);
                let used = m.events.iter().find_map(|e| if let Event::Trade { amount, .. } = e { Some(*amount) } else { None }).unwrap_or(0);
                o.arb_volume += if s == BASE { value(used as i128, 0, p) } else { used as i128 };
                o.arb_trades += 1;
                o.arb_profit += gain;
            }
        }
        let gap = (m.lq() - l0 - offs[t as usize]).abs();
        let g = bp(gap);
        o.lag_max_bp = o.lag_max_bp.max(g);
        o.lag_sum_bp += g as i128;
        o.lag_over_50bp += u64::from(g > 50);
        o.lag_over_100bp += u64::from(g > 100);
        if let Some(j) = jump_at {
            if t >= j && o.blocks_to_close.is_none() && g <= 30 {
                o.blocks_to_close = Some(t - j);
            }
        }
        o.trace.push((m.lq() - l0, offs[t as usize]));
        if let Some(tk) = takers {
            if rng.chance(tk.chance_pct) {
                let s = rng.n(2) as usize;
                let amount = ((m.res[s] as u128 * (tk.lo_ppm + rng.n(tk.hi_ppm - tk.lo_ppm + 1)) as u128) / 1_000_000) as u64;
                let vol = if s == BASE { value(amount as i128, 0, p) } else { amount as i128 };
                o.takers += 1;
                // min_out 0: a taker prices no crossing in and stops at a level.
                let mut trial = m.clone();
                let w0 = trial.wallet[taker_acct];
                let ok = amount >= 2 && trial.apply(&Action::Trade { acct: taker_acct, sell: s, amount, min_out: 0 }).is_ok();
                let w1 = trial.wallet[taker_acct];
                // what it cost above the outside price (negative gain)
                let cost = -value(w1[0] as i128 - w0[0] as i128, w1[1] as i128 - w0[1] as i128, p);
                let stays = ok
                    && match tk.outside_cost_ppm {
                        None => true,
                        Some(c) => cost <= vol * c as i128 / 1_000_000,
                    };
                if stays {
                    *m = trial;
                    note(m, t, &mut o);
                    // Rules r4: an order may fill in part (the relay at its speed limit); the rest is volume lost.
                    let part = if m.r4() { m.events.iter().find_map(|e| if let Event::Trade { amount: used, stopped, .. } = e { Some((*used, *stopped)) } else { None }) } else { None };
                    if let Some((used, stopped)) = part {
                        let lost = vol * stopped as i128 / (used + stopped).max(1) as i128;
                        o.taker_volume += vol - lost;
                        o.taker_lost_volume += lost;
                    } else {
                        o.taker_volume += vol;
                    }
                    o.taker_cost += cost;
                } else {
                    o.takers_left += 1;
                    o.taker_lost_volume += vol;
                }
            }
        }
        each(m, t, p);
    }
    let p_end = price_q32(open, *offs.last().unwrap());
    let (eq, res, fees, sur) = equity(m, p_end);
    o.equity_end = eq;
    o.reserves_end = res;
    o.fees = fees;
    o.surcharge = sur;
    o.hold = value(hold0[0], hold0[1], p_end);
    o
}
