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
