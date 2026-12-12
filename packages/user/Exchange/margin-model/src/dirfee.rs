//! The directional fee (note section 13): the integer machinery.
//!
//! Fixed-point formats, all exact integers:
//!
//! - A price is the relay's `y / x` (quote per base). Its logarithm is kept
//!   as `log2(price)` in Q32 in an i64 ("lq"): one unit is 2^-32 of a
//!   doubling, about 1.6e-10 of the price. `log2_q32` is the bit-by-bit
//!   squaring algorithm on a Q63 mantissa; its result is within 1 unit of
//!   the true value for each of `y` and `x`, so a price is within 2 units.
//! - The averages (slow, fast, reference) are log2 prices in Q48 in an i64:
//!   one unit is 2^-48 of a doubling. |log2 price| < 2^7 here (amounts are
//!   below 2^40), so 2^55 at most: no overflow in i64, and products with a
//!   Q64 decay factor are below 2^120 in u128.
//! - The decay per second of a window of W seconds is `g = 2^64 - 2^64/W`
//!   in Q64 (W = 1: the average is the price). `g^n` is by squaring,
//!   rounded down at each of at most 128 multiplications: within 2^-57 of
//!   the true power, relative.
//! - The variance is the moving average of the squared change of log2 price
//!   per SAMPLE of `vol_sample` seconds, in Q64 in a u128 (a change is below
//!   2^39 units of Q32, its square below 2^78; every product goes through
//!   the 256-bit `muldiv`). One deviation is
//!   `sqrt(variance * horizon / vol_sample)`, in Q32, never below the floor.
//!   The note's author proposed the change per block. The model showed that
//!   wrong: a pool price bounces between takers and the arbitrageur every
//!   block without going anywhere, and a per-block measure scaled to an
//!   hour counts that bounce as if it were a random walk (one deviation
//!   came out at 3 to 6% with the outside price flat, so a 10% jump was
//!   two deviations and no surcharge to speak of). Sampled every 300
//!   seconds the bounce weighs 300 times less. `vol_sample` = 1 is the
//!   author's measure, kept in the sweep.
//! - `exp2_q32` multiplies a Q62 mantissa by the constants 2^(2^-i), i = 1
//!   to 32, themselves made by 32 integer square roots from 2: rounded down
//!   at each step, within 2^-55 of the true value, relative. It is used for
//!   two things only: where a fee band's edge lies in the relay's reserve,
//!   and how high a band's rate is. Neither feeds back into itself, so the
//!   error is a displacement of an edge by at most 2^-31 of the reserve
//!   (the logarithm's error dominates) and of a rate by less than one part
//!   per million; it does not accumulate.
//!
//! The marginal fee is a STEP function of the relay's price: constant
//! inside a band, bands `1/steps_per_dev` of a deviation wide, a band
//! charged the smooth curve's value at its OUTER edge. The fee of a trade
//! is the sum over the bands its relay part crosses of the band's rate
//! times the input that fell in the band: the integral of the marginal
//! fee, exact, with no approximation inside it.
use crate::wide::*;
use std::sync::OnceLock;

/// log2(v) in Q32 for v >= 1.
pub fn log2_q32(v: u128) -> i64 {
    assert!(v > 0);
    let n = 127 - v.leading_zeros();
    let mut m: u128 = if n >= 63 { v >> (n - 63) } else { v << (63 - n) };
    let mut frac: u64 = 0;
    for i in 0..32 {
        m = (m * m) >> 63;
        if m >= 1 << 64 {
            frac |= 1 << (31 - i);
            m >>= 1;
        }
    }
    ((n as i64) << 32) | frac as i64
}

/// 2^(2^-(i+1)) in Q62, i = 0..31.
fn roots() -> &'static [u128; 32] {
    static R: OnceLock<[u128; 32]> = OnceLock::new();
    R.get_or_init(|| {
        let mut r = [0u128; 32];
        let mut c: u128 = 1 << 63; // 2 in Q62
        for slot in r.iter_mut() {
            c = isqrt(c << 62);
            *slot = c;
        }
        r
    })
}

/// 2^(e / 2^32) as (mantissa in Q62 in [2^62, 2^63), whole exponent).
pub fn exp2_q32(e: i128) -> (u128, i128) {
    let whole = e >> 32;
    let frac = (e & 0xFFFF_FFFF) as u64;
    let mut m: u128 = 1 << 62;
    for (i, c) in roots().iter().enumerate() {
        if frac & (1 << (31 - i)) != 0 {
            m = (m * c) >> 62;
        }
    }
    (m, whole)
}
/// 2^(e / 2^32) as an integer, rounded down, at most `max`.
pub fn exp2_int(e: i128, max: u128) -> u128 {
    let (m, whole) = exp2_q32(e);
    if whole < 0 {
        return 0;
    }
    if whole >= 62 {
        let sh = (whole - 62).min(64) as u32;
        return if sh >= 64 || (m << sh) > max { max } else { m << sh };
    }
    (m >> (62 - whole) as u32).min(max)
}

/// The decay factor per second of a window of `w` seconds, Q64.
pub fn decay(w: u64) -> u128 {
    let one: u128 = 1 << 64;
    one - one / w.max(1) as u128
}
/// g^n in Q64, by squaring, each product rounded down.
pub fn pow_q64(g: u128, mut n: u64) -> u128 {
    let mut out: u128 = 1 << 64;
    let mut b = g;
    let mulq = |a: u128, b: u128| -> u128 {
        if a == 1 << 64 {
            b
        } else if b == 1 << 64 {
            a
        } else {
            (a * b) >> 64
        }
    };
    while n > 0 {
        if n & 1 == 1 {
            out = mulq(out, b);
        }
        b = mulq(b, b);
        n >>= 1;
    }
    out
}
/// An average moved towards `to` for a gap: to + (avg - to) * factor, the
/// difference rounded towards zero.
pub fn ema(avg: i64, to: i64, factor: u128) -> i64 {
    let diff = avg as i128 - to as i128;
    let mag = (diff.unsigned_abs() * factor) >> 64;
    (to as i128 + if diff < 0 { -(mag as i128) } else { mag as i128 }) as i64
}

/// Which fee the relay's part of a trade pays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeeMode {
    /// Today's flat taker fee. The default.
    Flat,
    /// Setting A (ideas 1 + 2): towards the slow average free; away from
    /// it twice the base fee, plus a surcharge beyond `start_steps` that
    /// grows exponentially with the distance in deviations, to the cap.
    A,
    /// Setting B (ideas 2 + 3 + 4): the base fee on both sides; the side
    /// the fast average has run to (against the slow) pays a surcharge
    /// that grows exponentially with the gap between the two averages in
    /// deviations, wherever spot is, and decays as the slow one catches up.
    B,
    /// Rules revision 4: the base fee toward the slow average (no free
    /// leg), the base fee plus the surcharge beyond `start_steps` away
    /// from it; with it the speed limit and the no-chase charge.
    R4,
}

/// The directional fee's parameters. Windows are in seconds (a block is a
/// second of the chain; a gap of n seconds is n quiet blocks).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirFee {
    pub mode: FeeMode,
    pub slow_window: u64,
    pub fast_window: u64,
    pub vol_window: u64,
    /// The price change is sampled at every whole multiple of this many
    /// seconds of chain time (1: every block, the author's proposal).
    pub vol_sample: u64,
    /// One deviation is sqrt(variance per sample * samples in this many seconds).
    pub vol_horizon: u64,
    /// The least deviation, parts per million of the price (natural log).
    pub vol_floor_ppm: u64,
    /// Fee bands per deviation.
    pub steps_per_dev: u32,
    /// The surcharge starts beyond this many bands (steps_per_dev = one deviation).
    pub start_steps: u32,
    /// log2 of the surcharge's growth per deviation, in thousandths (1000: it doubles).
    pub growth_milli: u32,
    /// The surcharge is `unit * (growth^(deviations beyond the start) - 1)`. 0: the base fee.
    pub unit_ppm: u64,
    /// The hard cap on the marginal fee of the relay's part, parts per million.
    pub cap_ppm: u64,
    /// The router compares the relay and a resting order by what the taker
    /// pays AFTER fees, so the relay stops early where its surcharge makes
    /// an order the cheaper fill. False: by price before fees, as today.
    pub route_fee_aware: bool,
}
impl Default for DirFee {
    fn default() -> Self {
        DirFee { mode: FeeMode::Flat, slow_window: 3600, fast_window: 300, vol_window: 3600, vol_sample: 300, vol_horizon: 3600, vol_floor_ppm: 2_500, steps_per_dev: 4, start_steps: 4, growth_milli: 1000, unit_ppm: 0, cap_ppm: 30_000, route_fee_aware: false }
    }
}
/// Q32 units of log2 price per part per million of natural-log price: 2^32 / (10^6 ln 2), rounded down.
pub const LQ_PER_PPM: u64 = 6196;

impl DirFee {
    /// The surcharge of a band whose outer edge is `outer` bands out, ppm.
    pub fn surcharge(&self, base_ppm: u64, outer: u64) -> u64 {
        if outer <= self.start_steps as u64 {
            return 0;
        }
        let unit = if self.unit_ppm == 0 { base_ppm } else { self.unit_ppm } as u128;
        let e = ((self.growth_milli as u128 * (outer - self.start_steps as u64) as u128) << 32) / (1000 * self.steps_per_dev.max(1) as u128);
        if e >> 32 >= 24 {
            return self.cap_ppm;
        }
        let (m, whole) = exp2_q32(e as i128);
        // 2^e in Q32
        let f = m >> (30 - whole as u32);
        ((unit * (f - (1 << 32))) >> 32).min(self.cap_ppm as u128) as u64
    }
    /// The marginal rate of a band: `mult` times the base fee plus the surcharge, capped.
    pub fn rate(&self, base_ppm: u64, mult: u64, outer: u64) -> u64 {
        (mult * base_ppm + self.surcharge(base_ppm, outer)).min(self.cap_ppm).min(500_000)
    }
}

/// The averages, kept only when a setting that uses them is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Averages {
    pub on: bool,
    /// log2 price, Q48.
    pub slow: i64,
    pub fast: i64,
    /// The reference-price average (the moving-average reference switch).
    pub reference: i64,
    /// Variance of the change of log2 price per sample, Q64.
    pub var: u128,
    /// The price at the last sample boundary, log2 Q32.
    pub last: i64,
}

/// The marginal fee over the relay's input reserve, for one direction:
/// (the reserve at which the band starts, its rate), ascending, first at 0.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sched {
    pub bands: Vec<(u64, u64)>,
    /// The input reserve at which the relay stops trading (the speed limit).
    pub stop: Option<u64>,
}
impl Sched {
    /// The greater of two schedules at every reserve; `self`'s stop.
    pub fn max_with(&self, o: &Sched) -> Sched {
        let mut pts: Vec<u64> = self.bands.iter().chain(&o.bands).map(|b| b.0).collect();
        pts.sort();
        pts.dedup();
        let mut out = Sched { bands: vec![(0, self.at(0).0.max(o.at(0).0))], stop: self.stop };
        for p in pts.into_iter().skip(1) {
            out.push(p, self.at(p).0.max(o.at(p).0));
        }
        out
    }
    /// The rate at input reserve `u`, and where its band ends.
    pub fn at(&self, u: u64) -> (u64, Option<u64>) {
        let i = self.bands.partition_point(|b| b.0 <= u) - 1;
        (self.bands[i].1, self.bands.get(i + 1).map(|b| b.0))
    }
    pub fn push(&mut self, start: u64, rate: u64) {
        let last = self.bands.last_mut().unwrap();
        if rate == last.1 {
            return;
        }
        if start <= last.0 {
            last.1 = rate; // a band of no width
        } else {
            self.bands.push((start, rate));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn logs_and_powers_against_floats() {
        let mut s = 0x9e3779b97f4a7c15u64;
        for _ in 0..20_000 {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            let v = (s >> (s % 60)) as u128 + 1;
            let l = log2_q32(v) as f64 / 4294967296.0;
            assert!((l - (v as f64).log2()).abs() < 3e-10, "{v}: {l}");
            let e = (s % (40u64 << 32)) as i128 - (8i128 << 32);
            let (m, w) = exp2_q32(e);
            let got = m as f64 / (1u128 << 62) as f64 * 2f64.powi(w as i32);
            let want = 2f64.powf(e as f64 / 4294967296.0);
            assert!((got / want - 1.0).abs() < 1e-12, "{e}");
        }
        // exact at whole powers, and the logarithm inverts the power to 2 units
        for n in 0..100u32 {
            assert_eq!(log2_q32(1u128 << n), (n as i64) << 32);
            assert_eq!(exp2_int((n as i128) << 32, u128::MAX), 1u128 << n);
        }
        for w in [1u64, 2, 60, 3600, 86_400, 1 << 40] {
            let g = decay(w);
            for n in [0u64, 1, 2, 7, 1000, 123_456] {
                let got = pow_q64(g, n) as f64 / 18446744073709551616.0;
                let want = if w == 1 { if n == 0 { 1.0 } else { 0.0 } } else { (n as f64 * (-1.0 / w as f64).ln_1p()).exp() };
                assert!((got - want).abs() < 1e-12, "w {w} n {n}: {got} {want}");
            }
        }
    }
    #[test]
    fn the_surcharge_curve() {
        let d = DirFee::default();
        // nothing up to one deviation; then unit * (2^(d-1) - 1) at the outer edge
        assert_eq!(d.surcharge(1000, 4), 0);
        assert_eq!(d.surcharge(1000, 8), 1000);
        assert_eq!(d.surcharge(1000, 12), 3000);
        let mut last = 0;
        for o in 0..200 {
            let r = d.rate(1000, 2, o);
            assert!(r >= last && r <= d.cap_ppm);
            last = r;
        }
        assert_eq!(last, d.cap_ppm);
    }
}
