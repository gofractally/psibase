//! The numbers of the standard (section 1 and Amendment 1), exact, in
//! integers. No floats, no formatting, no allocation.
//!
//! ROUNDING, in one place:
//! - what a taker PAYS is rounded up (`quote_ceil`, the pool's `dy` of a
//!   buy, `fee`); what a taker RECEIVES is rounded down (`quote_floor`,
//!   the pool's `dy` of a sell). The difference stays with the pool
//!   (pool legs) or with the level's makers (level legs).
//! - a maker's shares of a level, its `remaining` and its `earned` are
//!   rounded down. What the floors leave (less than one atom per order
//!   and per fill) is in the service and assigned to nobody ("dust").
//! - `join` pays rounded up, `leave` receives rounded down: the pool's
//!   other shares keep the remainder.

pub const FEE_PPM: u64 = 1000;
pub const MIN_ORDER: u64 = 10_000;
pub const MIN_POOL: u64 = 1_000_000;
pub const MAX_LEGS: u32 = 32;
/// A generation with `S > R * SHARE_RATIO` is closed before it is joined.
pub const SHARE_RATIO: u128 = 65536;
/// Shares are below this.
pub const SHARE_LIMIT: u128 = 1 << 127;

pub const BID: u8 = 0;
pub const ASK: u8 = 1;

/// `m * 2^x` quote atoms per base atom.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Price {
    pub m: u16,
    pub x: i8,
}

impl Price {
    pub fn valid(self) -> bool {
        self.m >= 512 && self.m <= 1023 && self.x >= -64 && self.x <= 64
    }
    /// A number that orders prices by value: the mantissa is normalized,
    /// so the exponent decides and then the mantissa.
    pub fn rank(self) -> u32 {
        (((self.x as i32 + 64) as u32) << 16) | self.m as u32
    }
    pub fn from_rank(rank: u32) -> Price {
        Price { m: rank as u16, x: ((rank >> 16) as i32 - 64) as i8 }
    }
}

/// `floor(d * m * 2^x)`, exact; `u128::MAX` stands for anything that does
/// not fit 128 bits (every value it is compared with is far below).
pub fn quote_floor_wide(d: u64, p: Price) -> u128 {
    let v = d as u128 * p.m as u128;
    if p.x >= 0 {
        let x = p.x as u32;
        if x > 0 && (v >> (128 - x)) != 0 {
            u128::MAX
        } else {
            v << x
        }
    } else {
        v >> (-(p.x as i32)) as u32
    }
}

/// `ceil(d * m * 2^x)`, as [`quote_floor_wide`].
pub fn quote_ceil_wide(d: u64, p: Price) -> u128 {
    if p.x >= 0 {
        quote_floor_wide(d, p)
    } else {
        let v = d as u128 * p.m as u128;
        let s = (-(p.x as i32)) as u32;
        (v >> s) + ((v & ((1u128 << s) - 1)) != 0) as u128
    }
}

fn narrow(v: u128) -> Option<u64> {
    if v > u64::MAX as u128 {
        None
    } else {
        Some(v as u64)
    }
}

/// As an amount: nothing when it does not fit `u64` (`overflow`).
pub fn quote_floor(d: u64, p: Price) -> Option<u64> {
    narrow(quote_floor_wide(d, p))
}

pub fn quote_ceil(d: u64, p: Price) -> Option<u64> {
    narrow(quote_ceil_wide(d, p))
}

/// `ceil(a * FEE_PPM / 1000000)`.
pub fn fee(a: u64) -> u64 {
    ((a as u128 * FEE_PPM as u128 + 999_999) / 1_000_000) as u64
}

/// `floor(r / price)`: the most base `r` quote atoms buy at `p`, held to `u64`.
pub fn max_base(r: u64, p: Price) -> u64 {
    let v = if p.x >= 0 {
        r as u128 / ((p.m as u128) << p.x as u32)
    } else {
        ((r as u128) << (-(p.x as i32)) as u32) / p.m as u128
    };
    if v > u64::MAX as u128 {
        u64::MAX
    } else {
        v as u64
    }
}

/// `a * b` in 256 bits: (high, low).
pub fn mul_wide(a: u128, b: u128) -> (u128, u128) {
    const M: u128 = u64::MAX as u128;
    let (a1, a0) = (a >> 64, a & M);
    let (b1, b0) = (b >> 64, b & M);
    let ll = a0 * b0;
    let lh = a0 * b1;
    let hl = a1 * b0;
    let hh = a1 * b1;
    let mid = (ll >> 64) + (lh & M) + (hl & M);
    let lo = (ll & M) | (mid << 64);
    let hi = hh + (lh >> 64) + (hl >> 64) + (mid >> 64);
    (hi, lo)
}

/// `floor((hi, lo) / d)`; nothing when it does not fit 128 bits.
pub fn div_wide(hi: u128, lo: u128, d: u128) -> Option<u128> {
    if hi >= d {
        return None;
    }
    let mut rem = hi;
    let mut q = 0u128;
    let mut i = 128;
    while i > 0 {
        i -= 1;
        let carry = rem >> 127;
        rem = (rem << 1) | ((lo >> i) & 1);
        q <<= 1;
        if carry != 0 || rem >= d {
            rem = rem.wrapping_sub(d);
            q |= 1;
        }
    }
    Some(q)
}

/// `floor(a * b / d)`, `d > 0`; nothing when it does not fit 128 bits.
pub fn mul_div(a: u128, b: u128, d: u128) -> Option<u128> {
    match a.checked_mul(b) {
        Some(p) => Some(p / d),
        None => {
            let (hi, lo) = mul_wide(a, b);
            div_wide(hi, lo, d)
        }
    }
}

/// `ceil(a * b / d)` of three amounts.
pub fn mul_div_ceil64(a: u64, b: u64, d: u64) -> u128 {
    let p = a as u128 * b as u128;
    let d = d as u128;
    p / d + (p % d != 0) as u128
}

pub fn mul_div_floor64(a: u64, b: u64, d: u64) -> u128 {
    a as u128 * b as u128 / d as u128
}

/// The shares an order of `amount` gets in a generation `(r, s)`, `r > 0`.
pub fn shares_for(amount: u64, r: u64, s: u128) -> Option<u128> {
    mul_div(amount as u128, s, r as u128)
}

/// `floor(s * r / S)`: at most `r`.
pub fn remaining(s: u128, r: u64, total: u128) -> u64 {
    if total == 0 {
        return 0;
    }
    mul_div(s, r as u128, total).unwrap_or(0) as u64
}

/// `floor(s * (acc - acc0) / 2^64)`; nothing when it does not fit `u64`.
pub fn earned(s: u128, acc: u128, acc0: u128) -> Option<u64> {
    let d = acc - acc0;
    match s.checked_mul(d) {
        Some(p) => narrow(p >> 64),
        None => {
            let (hi, lo) = mul_wide(s, d);
            if hi >> 64 != 0 {
                return None;
            }
            narrow((hi << 64) | (lo >> 64))
        }
    }
}

/// What a fill of `paid` adds to a level's `acc`: `floor(paid * 2^64 / S)`.
pub fn acc_step(paid: u64, total: u128) -> u128 {
    ((paid as u128) << 64) / total
}

/// The largest `v` in `0..=hi` for which `ok(v)` holds, `ok` being true up
/// to some point and false after it; 0 when it holds nowhere (`ok(0)` is
/// not asked).
fn largest(hi: u64, ok: impl Fn(u64) -> bool) -> u64 {
    if hi == 0 || ok(hi) {
        return hi;
    }
    // ok(lo) holds or lo = 0; ok(hi) does not.
    let (mut lo, mut hi) = (0u64, hi);
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if ok(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

/// A buy of `dx` from the pool `(x, y)` costs `ceil(y * dx / (x - dx))`.
pub fn buy_cost(x: u64, y: u64, dx: u64) -> u128 {
    mul_div_ceil64(y, dx, x - dx)
}

/// Whether a buy of `dx >= 1` leaves the pool not dearer than `bound`.
fn buy_ok(x: u64, y: u64, dx: u64, bound: Price) -> bool {
    quote_floor_wide(x - dx, bound) >= y as u128 + buy_cost(x, y, dx)
}

/// The pool leg of a buy: the largest `dx <= left`, `dx <= x - MIN_POOL`,
/// after which the pool is not dearer than `bound` (none: no bound).
pub fn buy_pool_leg(x: u64, y: u64, left: u64, bound: Option<Price>) -> u64 {
    let hi = left.min(x.saturating_sub(MIN_POOL));
    match bound {
        None => hi,
        Some(b) => largest(hi, |dx| buy_ok(x, y, dx, b)),
    }
}

/// A sell of `dx` into the pool `(x, y)` pays `floor(y * dx / (x + dx))`.
pub fn sell_proceeds(x: u64, y: u64, dx: u64) -> u64 {
    (y as u128 * dx as u128 / (x as u128 + dx as u128)) as u64
}

fn sell_ok(x: u64, y: u64, dx: u64, bound: Option<Price>) -> bool {
    let rest = y - sell_proceeds(x, y, dx);
    if rest < MIN_POOL {
        return false;
    }
    match bound {
        None => true,
        Some(b) => {
            let xn = x as u128 + dx as u128;
            if xn > u64::MAX as u128 {
                return false;
            }
            quote_ceil_wide(xn as u64, b) <= rest as u128
        }
    }
}

/// The pool leg of a sell: the largest `dx <= left` that leaves
/// `y >= MIN_POOL` and the pool not cheaper than `bound`.
pub fn sell_pool_leg(x: u64, y: u64, left: u64, bound: Option<Price>) -> u64 {
    // The reserve cannot pass `u64`.
    let hi = left.min(u64::MAX - x);
    largest(hi, |dx| sell_ok(x, y, dx, bound))
}

/// Amendment 1, A2: a bid at `p` crosses the pool when a buy of one atom
/// bounded by `p` is possible.
pub fn bid_crosses_pool(x: u64, y: u64, p: Price) -> bool {
    x - 1 >= MIN_POOL && buy_ok(x, y, 1, p)
}

/// An ask at `p` crosses the pool when a sell of one atom bounded by `p`
/// is possible.
pub fn ask_crosses_pool(x: u64, y: u64, p: Price) -> bool {
    x < u64::MAX && sell_ok(x, y, 1, Some(p))
}

/// A 128-bit number as decimal digits, written at the end of `out`;
/// returns where they start.
pub fn digits(mut v: u128, out: &mut [u8; 39]) -> usize {
    let mut at = 39;
    loop {
        // Nineteen digits at a time: one wide division, then narrow ones.
        let (mut low, more) = if v > u64::MAX as u128 {
            let q = v / 10_000_000_000_000_000_000;
            ((v - q * 10_000_000_000_000_000_000) as u64, q)
        } else {
            (v as u64, 0)
        };
        let mut n = 0;
        while low != 0 || (more != 0 && n < 19) {
            at -= 1;
            out[at] = b'0' + (low % 10) as u8;
            low /= 10;
            n += 1;
        }
        v = more;
        if v == 0 {
            break;
        }
    }
    if at == 39 {
        at = 38;
        out[38] = b'0';
    }
    at
}

pub fn digits_string(v: u128) -> String {
    let mut out = [0u8; 39];
    let at = digits(v, &mut out);
    // Digits are ASCII.
    String::from_utf8_lossy(&out[at..]).into_owned()
}
