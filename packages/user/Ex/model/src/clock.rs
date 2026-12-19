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

/// C2: THE REFERENCE RESERVES `[base, quote]` of a pool `(x, y)` whose
/// average is `slow`: the reserves a pool of the same product would hold at
/// the reference price (`r4.rs` `ref_reserve`). An amount is a u64, so that
/// is `exp2_int`'s `max` (the paper model's amounts ended at 2^40).
pub fn ref_reserves(x: u64, y: u64, slow: i64) -> [u64; 2] {
    let lk = log2_q32(x as u128 * y as u128) as i128;
    let s = (slow >> 16) as i128;
    let max = u64::MAX as u128;
    [
        exp2_int((lk - s) >> 1, max) as u64,
        exp2_int((lk + s) >> 1, max) as u64,
    ]
}

/// 9b: what bounds a pool leg beside rule 9's own bounds. `rr`: the
/// reference reserves, read from the pool as it stands before the leg
/// (none: the bit BAND is closed, or `speed_ppm` is 0). `sd`: what the pool
/// has lent of base and of quote; a leg never pays out below it (I8).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Band {
    pub rr: Option<[u64; 2]>,
    pub speed: u32,
    pub sd: [u64; 2],
}

impl Band {
    pub const NONE: Band = Band {
        rr: None,
        speed: 0,
        sd: [0, 0],
    };

    /// Whether it can cut a leg at all.
    pub fn bounds(&self) -> bool {
        self.rr.is_some() || self.sd != [0, 0]
    }

    /// After a BUY leg of `dx` base for `dy` quote:
    /// `(Y + dy) * RR[base] * PPM <= (X - dx) * RR[quote] * (PPM + speed)`,
    /// and `X - dx >= SD[base]`.
    pub fn buy(&self, x: u64, y: u64, dx: u64, dy: u128) -> bool {
        if x - dx < self.sd[0] {
            return false;
        }
        let Some([rb, rq]) = self.rr else { return true };
        w(y as u128 + dy).mul(w(rb)).mul(w(PPM))
            <= w(x - dx).mul(w(rq)).mul(w(PPM + self.speed as u64))
    }

    /// After a SELL leg of `dx` base for `dy` quote:
    /// `(Y - dy) * RR[base] * PPM >= (X + dx) * RR[quote] * (PPM - speed)`,
    /// and `Y - dy >= SD[quote]`.
    pub fn sell(&self, x: u64, y: u64, dx: u64, dy: u64) -> bool {
        if dy > y || y - dy < self.sd[1] {
            return false;
        }
        let Some([rb, rq]) = self.rr else { return true };
        w(y - dy).mul(w(rb)).mul(w(PPM))
            >= w(x as u128 + dx as u128)
                .mul(w(rq))
                .mul(w(PPM.saturating_sub(self.speed as u64)))
    }

    /// Whether a grid price `m * 2^x` lies beyond the band on the side a
    /// buy (an ask level) or a sell (a bid level) trades toward. Used only
    /// by a planted fault: level legs are NOT bounded by 9b.
    pub fn beyond(&self, buy: bool, scaled: crate::wide::W) -> bool {
        let Some([rb, rq]) = self.rr else {
            return false;
        };
        let price = scaled.mul(w(rb)).mul(w(PPM));
        if buy {
            price > w(rq).shl(64).mul(w(PPM + self.speed as u64))
        } else {
            price < w(rq).shl(64).mul(w(PPM.saturating_sub(self.speed as u64)))
        }
    }
}
