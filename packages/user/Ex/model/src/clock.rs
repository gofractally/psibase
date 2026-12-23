//! Stage 2, sub-stage 2b: the logarithm, power and average of
//! actions-2.md section 1, and what C2 and 9b make of them.
//!
//! The first part of this file is a PORT, bit for bit, of the paper model's
//! integer functions: `exchange-model/packages/user/Exchange/margin-model/
//! src/dirfee.rs` lines 50 to 137 (`log2_q32`, `roots`, `exp2_q32`,
//! `exp2_int`, `decay`, `pow_q64`, `ema`) and `src/wide.rs` `isqrt`. Nothing
//! in it is rewritten: every shift, every rounding and every branch is the
//! paper model's. `tests/clock.rs` holds the paper model's own outputs
//! (`tests/data/dirfee-paper.txt`, written by its own source) against it.
//!
//! No dependency: a plugin compiles this in for its previews.

use crate::wide::w;
use std::sync::OnceLock;

/// floor(sqrt(n)) (the paper model's `wide.rs`).
pub fn isqrt(n: u128) -> u128 {
    if n < 2 {
        return n;
    }
    let mut x = 1u128 << ((128 - n.leading_zeros() + 1) / 2);
    loop {
        let y = (x + n / x) / 2;
        if y >= x {
            return x;
        }
        x = y;
    }
}

/// log2(v) in Q32 for v >= 1.
pub fn log2_q32(v: u128) -> i64 {
    assert!(v > 0);
    let n = 127 - v.leading_zeros();
    let mut m: u128 = if n >= 63 {
        v >> (n - 63)
    } else {
        v << (63 - n)
    };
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
        return if sh >= 64 || (m << sh) > max {
            max
        } else {
            m << sh
        };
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
    (to as i128
        + if diff < 0 {
            -(mag as i128)
        } else {
            mag as i128
        }) as i64
}

// ---------------------------------------------------------------------
// The exchange's own use of them (actions-2.md C2, 9b). Not a port.

pub const PPM: u64 = 1_000_000;

/// `lq` of a pool: log2 of its price `Y / X`, Q32 (the paper model's `lq`).
pub fn lq(x: u64, y: u64) -> i64 {
    log2_q32(y as u128) - log2_q32(x as u128)
}

/// C2, at `createMarket`: the average starts at the pool's price. Q48.
pub fn slow_at(x: u64, y: u64) -> i64 {
    lq(x, y) << 16
}

/// THE GRID (part 1 (d); the tested model's `grid_bits` and `grid_ok`, with the numbers of
/// its `Params::r4()`). An order's price has at most [`GRID_BITS`] significant binary
/// digits. Within [`GRID_NEAR_PPM`] of the slow average all of them may be used; one fewer
/// for each doubling of the distance beyond; never under [`GRID_LEAST_BITS`].
pub const GRID_BITS: u32 = 10;
pub const GRID_NEAR_PPM: u64 = 10_000;
pub const GRID_LEAST_BITS: u32 = 4;

/// The slow average as a price with 48 binary places (the tested `ref_price_q48`).
pub fn slow_price_q48(slow: i64) -> u128 {
    let (m, whole) = exp2_q32((slow >> 16) as i128);
    let sh = 14 - whole;
    if sh >= 0 {
        m >> (sh.min(100) as u32)
    } else {
        m << ((-sh).min(60) as u32)
    }
}

/// The significant bits an order's price may have at `price` while the average is `slow`.
pub fn grid_bits(price: crate::math::Price, slow: i64) -> u32 {
    use crate::wide::w;
    // Both with 64 binary places: the price exactly, the average as the tested model reads it.
    let (p, s) = (price.scaled(), w(slow_price_q48(slow).max(1)).shl(16));
    let diff = if p > s { p.sub(s) } else { s.sub(p) };
    let (far, near) = (diff.mul(w(crate::math::PPM)), s.mul(w(GRID_NEAR_PPM)));
    let mut c = 0;
    while c < GRID_BITS && far > near.shl(c) {
        c += 1;
    }
    (GRID_BITS - c).max(GRID_LEAST_BITS)
}

/// Whether a price that may have `bits` significant bits is on the grid: its ten-bit
/// mantissa ends in `GRID_BITS - bits` zeros.
pub fn on_grid(price: crate::math::Price, bits: u32) -> bool {
    price.m as u32 % (1 << (GRID_BITS - bits.min(GRID_BITS))) == 0
}

/// C2: the average after a gap of `dt` seconds in which the pool stood at
/// `(x, y)`.
pub fn slow_after(slow: i64, x: u64, y: u64, window: u32, dt: u32) -> i64 {
    ema(
        slow,
        lq(x, y) << 16,
        pow_q64(decay(window as u64), dt as u64),
    )
}

/// THE DEVIATION, what the surcharge's bands are measured in: the tested model's
/// `update_averages` with `vol_twap` on (model.rs:853-881) and `sigma_q32`
/// (:912-915), its constants as they stand in `Params::r4()`. Chain time is cut
/// in samples of `SAMPLE` seconds; the stored figures are in these units, which
/// is why they are constants and no row.
pub const SAMPLE: u32 = 300;
/// The variance's window and the deviation's horizon, in seconds.
pub const VARIANCE_WINDOW: u32 = 3_600;
pub const HORIZON: u32 = 3_600;
/// A millionth of the price, as a natural logarithm, in `lq`'s units:
/// 2^32 / (10^6 ln 2), rounded down (the tested model's `LQ_PER_PPM`).
pub const LQ_PER_PPM: u64 = 6_196;

/// floor(a * b / c).
fn muldiv(a: u128, b: u128, c: u128) -> u128 {
    w(a).mul(w(b))
        .div_floor(w(c))
        .to_u128()
        .expect("the deviation's quotient fits 128 bits")
}

/// The three stored figures of the deviation: the variance of the change of
/// `lq` per sample (times 2^64), the last sample (the time-weighted `lq` of the
/// last whole sample), and the running sum of `lq` times the seconds it stood
/// in the sample that is open.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Deviation {
    pub variance: u128,
    pub sample: i64,
    pub sum: i128,
}

impl Deviation {
    /// At `createMarket`, at chain time `now`: no variance, the last sample the
    /// pool's own price. THE COORDINATOR'S RULING OF 20 DEC (not the tested
    /// model's, whose clock starts at 0, and not the owner's words; told to the
    /// owner): the running sum starts as if the pool had stood at its first
    /// price since the sample began. A market made at a whole `SAMPLE` starts at
    /// 0, the tested case.
    pub fn at(x: u64, y: u64, now: u32) -> Deviation {
        let l = lq(x, y);
        Deviation {
            variance: 0,
            sample: l,
            sum: l as i128 * (now % SAMPLE) as i128,
        }
    }

    /// The clock step at `now`, the last one at `then`: the pool stood at
    /// `(x, y)` for the whole gap. The first two sample ends in the gap each
    /// take a sample; every further one only decays the variance.
    pub fn after(mut self, x: u64, y: u64, then: u32, now: u32) -> Deviation {
        let l = lq(x, y);
        let s = SAMPLE as u64;
        let g = decay((VARIANCE_WINDOW / SAMPLE) as u64);
        let one: u128 = 1 << 64;
        let (mut t, now) = (then as u64, now as u64);
        let mut ends = 0;
        loop {
            let end = (t / s + 1) * s;
            if end > now {
                break;
            }
            if ends == 2 {
                self.variance = muldiv(self.variance, pow_q64(g, now / s - t / s), one);
                t = now / s * s;
                break;
            }
            self.sum += l as i128 * (end - t) as i128;
            let twap = (self.sum / s as i128) as i64;
            let r = (twap - self.sample).unsigned_abs() as u128;
            self.variance = muldiv(self.variance, g, one) + muldiv(r * r, one - g, one);
            self.sample = twap;
            self.sum = 0;
            t = end;
            ends += 1;
        }
        self.sum += l as i128 * (now - t) as i128;
        self
    }

    /// One deviation of `lq`: the root of the variance over the horizon, at
    /// least `floor_ppm` millionths of the price, at least 1.
    pub fn one(&self, floor_ppm: u32) -> u64 {
        (isqrt(self.variance * HORIZON as u128 / SAMPLE as u128) as u64)
            .max(floor_ppm as u64 * LQ_PER_PPM)
            .max(1)
    }
}

/// 9b, THE LIMIT, in the tested form (the tested model's `r4_schedule`,
/// r4.rs:334-336 and :346-349): `[base, quote]`, the pool's reserve of the
/// token HANDED IN at which the pool stops: its base reserve for a sell, its
/// quote reserve for a buy. Each is the reserve a pool of the kept product `k`
/// holds where its price stands `speed` millionths, as a natural logarithm,
/// past the slow average: a buy can lift the price to e^(speed / 10^6) times
/// the average, a sell can lower it to e^(-speed / 10^6) times. Both powers
/// round down. An amount is a u64, so that is `exp2_int`'s `max` (the tested
/// model's amounts end at 2^40).
pub fn stops(k: u128, slow: i64, speed: u32) -> [u64; 2] {
    let lk = log2_q32(k) as i128;
    let s = (slow >> 16) as i128;
    let dd = speed as i128 * LQ_PER_PPM as i128;
    let max = u64::MAX as u128;
    [
        exp2_int((lk - s + dd) >> 1, max) as u64,
        exp2_int((lk + s + dd) >> 1, max) as u64,
    ]
}

/// THE SURCHARGE'S BANDS (the tested model's `DirFee`, dirfee.rs:176-216, with the numbers of
/// `Params::r4()`): four bands to one deviation; no surcharge through the fourth band; from
/// the fifth it doubles with every deviation further out.
pub const BANDS_PER_DEVIATION: u64 = 4;
pub const SURCHARGE_FROM: u64 = 4;
pub const GROWTH_MILLI: u64 = 1_000;

/// The surcharge of a band whose outer edge lies `outer` bands from the average, in ppm (the
/// tested `DirFee::surcharge`, its unit the market's fee): `fee * (2^((outer - 4) / 4) - 1)`,
/// the power in Q32 and the product rounded down, at most `cap`.
pub fn surcharge(fee_ppm: u32, outer: u64, cap_ppm: u32) -> u64 {
    if outer <= SURCHARGE_FROM {
        return 0;
    }
    let e = ((GROWTH_MILLI as u128 * (outer - SURCHARGE_FROM) as u128) << 32)
        / (1_000 * BANDS_PER_DEVIATION as u128);
    if e >> 32 >= 24 {
        return cap_ppm as u64;
    }
    let (m, whole) = exp2_q32(e as i128);
    // 2^e in Q32.
    let f = m >> (30 - whole as u32);
    ((fee_ppm as u128 * (f - (1 << 32))) >> 32).min(cap_ppm as u128) as u64
}

/// What a pool leg pays in a band, in ppm of what it hands the pool: the market's fee and
/// the band's surcharge TOGETHER, at most `cap`, at most 500,000 (the tested
/// `DirFee::rate`), AND NEVER LESS THAN THE MARKET'S FEE (the owner, 22 Dec: "a trade never
/// pays less than the market's fee. Wherever the fee is under the cap this is the same as
/// tested."). So: the larger of the market's fee and (fee plus surcharge, held to the cap).
/// Where the fee is at or under the cap that is the tested figure. Where the fee is over
/// the cap, or the cap was set under it (0 is a cap), every band pays the fee and there is
/// no surcharge.
pub fn rate(fee_ppm: u32, outer: u64, cap_ppm: u32) -> u64 {
    rate_over(fee_ppm, outer, cap_ppm, fee_ppm as u64)
}

/// [`rate`] with the least a band pays stated. It is the market's fee: anything else is a
/// planted fault's.
pub(crate) fn rate_over(fee_ppm: u32, outer: u64, cap_ppm: u32, least: u64) -> u64 {
    (fee_ppm as u64 + surcharge(fee_ppm, outer, cap_ppm))
        .min(cap_ppm as u64)
        .min(500_000)
        .max(least)
}

/// What a pool leg pays over the pool's reserve of the token HANDED IN (the tested `Sched`,
/// dirfee.rs:234-270): `bands`, each the reserve at which it begins and its rate in ppm,
/// ascending, the first at 0; `stop`, the reserve at which the pool stops ([`stops`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Schedule {
    pub bands: Vec<(u64, u64)>,
    pub stop: Option<u64>,
}

impl Schedule {
    /// One rate at every reserve and no stop: the protections closed.
    pub fn flat(fee_ppm: u32) -> Schedule {
        Schedule {
            bands: vec![(0, fee_ppm as u64)],
            stop: None,
        }
    }

    /// The rate at the reserve `u`, and where its band ends (a band begins AT its reserve).
    pub fn at(&self, u: u64) -> (u64, Option<u64>) {
        let i = self.bands.partition_point(|b| b.0 <= u) - 1;
        (self.bands[i].1, self.bands.get(i + 1).map(|b| b.0))
    }

    /// The greater of two schedules at every reserve, and `self`'s stop (the tested
    /// `max_with`, dirfee.rs:244-253).
    pub fn max_with(&self, o: &Schedule) -> Schedule {
        let mut points: Vec<u64> = self.bands.iter().chain(&o.bands).map(|b| b.0).collect();
        points.sort();
        points.dedup();
        let mut out = Schedule {
            bands: vec![(0, self.at(0).0.max(o.at(0).0))],
            stop: self.stop,
        };
        for p in points.into_iter().skip(1) {
            out.push(p, self.at(p).0.max(o.at(p).0));
        }
        out
    }

    fn push(&mut self, start: u64, rate: u64) {
        let last = self.bands.last_mut().unwrap();
        if rate == last.1 {
            return;
        }
        if start <= last.0 {
            // A band of no width.
            last.1 = rate;
        } else {
            self.bands.push((start, rate));
        }
    }
}

/// THE SCHEDULE of a pool of kept product `k` for the token handed in (`base_in`: a sell hands
/// in base, a buy quote), the tested model's `r4_schedule` (r4.rs:329-349): toward the average
/// and up to it the market's fee; band `j` beyond it begins where the reserve is
/// `exp2_int((e0 + j * one / 4) >> 1)` and pays `rate(fee, j + 1, cap)`, `one` being one
/// deviation ([`Deviation::one`]); the list ends with the first band at the cap. `speed` over
/// 0: the stop of [`stops`]. No band pays less than the market's fee ([`rate`]): with a fee
/// over the cap the list is the fee alone.
pub fn schedule(
    k: u128,
    slow: i64,
    one: u64,
    (fee_ppm, cap_ppm, speed): (u32, u32, u32),
    base_in: bool,
) -> Schedule {
    let fees = (fee_ppm, cap_ppm, speed);
    schedule_over(k, slow, one, fees, base_in, fee_ppm as u64)
}

/// [`schedule`] with the least a band pays stated ([`rate_over`]).
pub(crate) fn schedule_over(
    k: u128,
    slow: i64,
    one: u64,
    (fee_ppm, cap_ppm, speed): (u32, u32, u32),
    base_in: bool,
    least: u64,
) -> Schedule {
    let lk = log2_q32(k) as i128;
    let s = (slow >> 16) as i128;
    let e0 = if base_in { lk - s } else { lk + s };
    let max = u64::MAX as u128;
    let mut sc = Schedule::flat(fee_ppm);
    for j in 0..4096i128 {
        let r = rate_over(fee_ppm, j as u64 + 1, cap_ppm, least);
        let u = exp2_int(
            (e0 + j * one as i128 / BANDS_PER_DEVIATION as i128) >> 1,
            max,
        ) as u64;
        sc.push(u, r);
        if r >= (cap_ppm as u64).min(500_000) || u == u64::MAX {
            break;
        }
    }
    if speed > 0 {
        let dd = speed as i128 * LQ_PER_PPM as i128;
        sc.stop = Some(exp2_int((e0 + dd) >> 1, max) as u64);
    }
    sc
}

/// NO CHASE as bands (the tested `nc_sched`, r4.rs:306-325). After a forced cover that
/// bought from the pool, a trade back hands the pool the token the cover bought; `standing`
/// is the price it is held to now (as [`lq`]), `reserve` the pool's reserve of that token.
/// `ua` is the reserve the pool would hold at the standing price. Between `reserve` and `ua`
/// there are [`CHASE_BANDS`] bands of equal width; a band that begins at `b` pays the fee and
/// `1 - b^2 / ua^2` on top (what brings the pool's price at `b` to the standing one), at most
/// `cap_ppm` in all (the tested 900,000: [`CHASE_CAP_PPM`]); from `ua` on, the fee. None: the
/// pool stands within 16 atoms of `ua`, or beyond it.
pub fn chase_schedule(
    k: u128,
    standing: i64,
    reserve: u64,
    (fee_ppm, cap_ppm): (u32, u64),
    base_in: bool,
) -> Option<Schedule> {
    let (lk, a) = (log2_q32(k) as i128, standing as i128);
    let e = if base_in { lk - a } else { lk + a };
    let ua = exp2_int(e >> 1, u64::MAX as u128) as u64;
    if ua <= reserve.saturating_add(16) {
        return None;
    }
    let fee = fee_ppm as u64;
    let mut sc = Schedule::flat(fee_ppm);
    for i in 0..CHASE_BANDS {
        let b = reserve + ((ua - reserve) as u128 * i as u128 / CHASE_BANDS as u128) as u64;
        let keep = w(b as u128 * b as u128)
            .mul(w(1_000_000u128))
            .div_floor(w(ua as u128 * ua as u128))
            .to_u128()
            .unwrap_or(u128::MAX)
            .min(1_000_000) as u64;
        sc.push(b, (fee + (1_000_000 - keep)).min(cap_ppm));
    }
    sc.push(ua, fee);
    Some(sc)
}
/// The bands of [`chase_schedule`], and the most one of them pays, ppm.
pub const CHASE_BANDS: u64 = 16;
pub const CHASE_CAP_PPM: u64 = 900_000;

/// 9b: what bounds a pool leg beside rule 9's own bounds: `stop`, the two
/// reserves of [`stops`] (none: the bit BAND is closed, or `speed_ppm` is 0).
/// A pool leg never takes the reserve of the token handed in past its stop;
/// with the reserve at or past it the pool trades nothing that way.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Band {
    pub stop: Option<[u64; 2]>,
}

impl Band {
    pub const NONE: Band = Band { stop: None };

    /// Whether it can cut a leg at all.
    pub fn bounds(&self) -> bool {
        self.stop.is_some()
    }

    /// After a BUY leg that pays `dy` quote into a pool holding `y`: the
    /// quote reserve is at most its stop.
    pub fn buy(&self, y: u64, dy: u128) -> bool {
        self.stop.is_none_or(|s| y as u128 + dy <= s[1] as u128)
    }

    /// After a SELL leg of `dx` base for `dy` quote into a pool `(x, y)`: the
    /// base reserve is at most its stop.
    pub fn sell(&self, x: u64, y: u64, dx: u64, dy: u64) -> bool {
        dy <= y
            && self
                .stop
                .is_none_or(|s| x as u128 + dx as u128 <= s[0] as u128)
    }

    /// Whether a grid price `m * 2^x` (times 2^64) lies beyond the price the
    /// pool of product `k` has at its stop, on the side a buy (an ask level)
    /// or a sell (a bid level) trades toward. Used only by a planted fault:
    /// level legs are NOT bounded by 9b.
    pub fn beyond(&self, buy: bool, scaled: crate::wide::W, k: u128) -> bool {
        let Some([sb, sq]) = self.stop else {
            return false;
        };
        if buy {
            // The price at the quote stop is stop^2 / k.
            scaled.mul(w(k)) > w(sq).mul(w(sq)).shl(64)
        } else {
            // The price at the base stop is k / stop^2.
            scaled.mul(w(sb)).mul(w(sb)) < w(k).shl(64)
        }
    }
}
