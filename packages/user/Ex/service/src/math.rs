//! The numbers of the standard (`actions.md` section 1, with Trade's
//! section 1 and Amendment 1 where it says they hold), exact, in integers.
//! No floats, no text.
//!
//! ROUNDING, in one place:
//! - what a taker PAYS is rounded up (`quote_ceil`, the pool's `dy` of a
//!   buy, `fee`); what a taker RECEIVES is rounded down (`quote_floor`,
//!   the pool's `dy` of a sell). The difference stays with the pool (pool
//!   legs) or with the level's makers (level legs).
//! - a maker's shares of a level, its `remaining` and its `earned` are
//!   rounded down; what the floors leave goes to the pool's fee pot when
//!   the generation's last order goes (E5).
//! - entering the pool pays rounded up, leaving it receives rounded down.
//! - a typed limit is rounded BACK, away from the market (N3).

use core::cmp::Ordering;

/// N1: the grid's width, in this one place.
pub const GRID_BITS: u32 = 10;
pub const M_MIN: u16 = 1 << (GRID_BITS - 1);
pub const M_MAX: u16 = (1 << GRID_BITS) - 1;
pub const X_MIN: i8 = -64;
pub const X_MAX: i8 = 64;
/// N6: the quote floor of a pool, and the grid part of the base floor.
pub const MINY: u64 = 1 << (GRID_BITS + 1);
/// B5: the largest fee a market may have.
pub const MAX_FEE_PPM: u32 = 100_000;
pub const CANCEL_ALL_MAX: usize = 32;
/// Rule 7b: how many of the sender's orders of the market `cancelAll` examines (twice what
/// it may cancel), in the order of their ids. One row more is read to answer `more`.
pub const CANCEL_ALL_EXAMINED: usize = 2 * CANCEL_ALL_MAX;
/// The level limit until it is set (N7, B3) and the most it may be set to.
pub const DEFAULT_MAX_LEVELS: u32 = 32;
pub const MAX_MAX_LEVELS: u32 = 1024;
/// A generation with `S > R * SHARE_RATIO` is closed before it is joined.
pub const SHARE_RATIO: u128 = 65536;
/// Shares are below this.
pub const SHARE_LIMIT: u128 = 1 << 127;

pub const BID: u8 = 0;
pub const ASK: u8 = 1;
pub const BUY: u8 = 0;

/// `m * 2^x` quote atoms per base atom.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Price {
    pub m: u16,
    pub x: i8,
}

impl Price {
    pub fn valid(self) -> bool {
        self.m >= M_MIN && self.m <= M_MAX && self.x >= X_MIN && self.x <= X_MAX
    }
    /// A number that orders prices by value: the mantissa is normalized,
    /// so the exponent decides and then the mantissa.
    pub fn rank(self) -> u32 {
        (((self.x as i32 + 64) as u32) << 16) | self.m as u32
    }
    pub fn from_rank(rank: u32) -> Price {
        Price {
            m: rank as u16,
            x: ((rank >> 16) as i32 - 64) as i8,
        }
    }
}

/// N2: any exact price, `quote / base` quote atoms per base atom.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Ratio {
    pub quote: u64,
    pub base: u64,
}

impl Ratio {
    pub fn valid(self) -> bool {
        self.quote >= 1 && self.base >= 1
    }
}

/// What bounds a pool leg: nothing, a level's price, or the typed limit.
#[derive(Clone, Copy, Debug)]
pub enum Bound {
    None,
    Grid(Price),
    Exact(Ratio),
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

/// `a * b` against `c * d`, exact (TS A3: a comparison never overflows).
pub fn cmp_mul(a: u128, b: u128, c: u128, d: u128) -> Ordering {
    mul_wide(a, b).cmp(&mul_wide(c, d))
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

/// `ceil(a * b / d)` over the whole 256-bit product; nothing when it does
/// not fit 128 bits (or `d` is 0).
pub fn mul_div_ceil(a: u128, b: u128, d: u128) -> Option<u128> {
    let (hi, lo) = mul_wide(a, b);
    let q = div_wide(hi, lo, d)?;
    // Exact when the quotient times the divisor is the product again.
    if mul_wide(q, d) == (hi, lo) {
        Some(q)
    } else {
        q.checked_add(1)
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

pub fn narrow(v: u128) -> Option<u64> {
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

/// `ceil(d * L.quote / L.base)`.
pub fn ratio_ceil(d: u64, l: Ratio) -> u128 {
    mul_div_ceil64(d, l.quote, l.base)
}

/// N4: `ceil(a * fee_ppm / 1000000)`, the market's own fee.
pub fn fee(a: u64, fee_ppm: u32) -> u64 {
    ((a as u128 * fee_ppm as u128 + 999_999) / 1_000_000) as u64
}

/// N5: the smallest order at `p`, base atoms: `max(1, ceil(10^bp / m))`.
pub fn minb(bp: u8, p: Price) -> u64 {
    let unit = 10u64.pow(bp as u32);
    unit.div_ceil(p.m as u64).max(1)
}

/// N5: whether an order of `b` base atoms at `p` is too small.
pub fn too_small(b: u64, p: Price, bp: u8) -> bool {
    b < minb(bp, p) || quote_floor_wide(b, p) == 0
}

/// List 14: a pool's price `Y / X` taken DOWN to a `Px`: the `x` for
/// which `floor(Y / (X * 2^x))` is in `[2^31, 2^32)`, and that floor. The
/// ONE function of the model, the service and the plugin
/// (`ex_model::math::Px::floor`); `X` and `Y` are not 0 (N6). The test
/// below holds it to figures worked by hand.
pub fn px_of_pool(x: u64, y: u64) -> crate::Px {
    let p = ex_model::math::Px::of_pool(x, y);
    crate::Px { m: p.m, x: p.x }
}

/// List 14: a grid price as a `Px`, exactly.
pub fn px_of_grid(p: Price) -> crate::Px {
    let shift = 32 - GRID_BITS;
    crate::Px {
        m: (p.m as u32) << shift,
        x: p.x - shift as i8,
    }
}

/// N6: the base floor of a pool: `max(2^(GRID_BITS+1), 10^bp)`.
pub fn minx(bp: u8) -> u64 {
    MINY.max(10u64.pow(bp as u32))
}

/// N2: whether the price `p` is within the limit `l` of a buy (`p <= l`)
/// or of a sell (`p >= l`), by cross-multiplication.
pub fn within(buy: bool, p: Price, l: Ratio) -> bool {
    // m * 2^x * l.base against l.quote; for x < 0 the quote side is
    // scaled instead, so neither side leaves 128 bits... but for x > 0
    // the left side can: both are compared in 256 bits.
    let left = p.m as u128 * l.base as u128;
    let order = if p.x >= 0 {
        cmp_mul(left, 1u128 << p.x as u32, l.quote as u128, 1)
    } else {
        cmp_mul(left, 1, l.quote as u128, 1u128 << (-(p.x as i32)) as u32)
    };
    if buy {
        order != Ordering::Greater
    } else {
        order != Ordering::Less
    }
}

/// `floor(q / (b * 2^x))`.
fn scaled_floor(l: Ratio, x: i32) -> u128 {
    if x >= 0 {
        l.quote as u128 / ((l.base as u128) << x as u32)
    } else {
        ((l.quote as u128) << (-x) as u32) / l.base as u128
    }
}

/// `ceil(q / (b * 2^x))`.
fn scaled_ceil(l: Ratio, x: i32) -> u128 {
    let (n, d) = if x >= 0 {
        (l.quote as u128, (l.base as u128) << x as u32)
    } else {
        ((l.quote as u128) << (-x) as u32, l.base as u128)
    };
    n / d + (n % d != 0) as u128
}

/// N3: the limit rounded BACK onto the grid: for a buy the largest price
/// whose value is at most `l`, for a sell the smallest whose value is at
/// least `l`. Nothing when no such price exists (`bad price`).
pub fn back(buy: bool, l: Ratio) -> Option<Price> {
    if buy {
        let mut x = X_MAX as i32;
        while x >= X_MIN as i32 {
            let f = scaled_floor(l, x);
            if f >= M_MIN as u128 {
                return Some(Price {
                    m: f.min(M_MAX as u128) as u16,
                    x: x as i8,
                });
            }
            x -= 1;
        }
        None
    } else {
        let mut x = X_MIN as i32;
        while x <= X_MAX as i32 {
            let c = scaled_ceil(l, x);
            if c <= M_MAX as u128 {
                return Some(Price {
                    m: c.max(M_MIN as u128) as u16,
                    x: x as i8,
                });
            }
            x += 1;
        }
        None
    }
}

/// `floor(r / price)`: the most base `r` quote atoms buy at `p`, held to `u64`.
pub fn max_base(r: u64, p: Price) -> u64 {
    let v = if p.x >= 0 {
        r as u128 / ((p.m as u128) << p.x as u32)
    } else {
        ((r as u128) << (-(p.x as i32)) as u32) / p.m as u128
    };
    narrow(v).unwrap_or(u64::MAX)
}

/// Whether a bid level with `r` left can buy (TS G1): what it buys,
/// `floor(r / price)` atoms, is paid at least one atom of quote.
pub fn can_buy(r: u64, p: Price) -> bool {
    quote_floor_wide(max_base(r, p), p) >= 1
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

/// The largest `v` in `0..=hi` with `fits(v)`, `fits` never turning true
/// again once false as `v` grows; 0 when there is none. By halving: the
/// answer is exact and the work is 64 evaluations at most.
pub fn largest(hi: u64, fits: impl Fn(u64) -> bool) -> u64 {
    if hi == 0 || fits(hi) {
        return hi;
    }
    let (mut lo, mut hi) = (0u64, hi);
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if fits(mid) {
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

/// Whether, after a buy of `dx`, the pool is not dearer than `bound`.
pub fn buy_fits(x: u64, y: u64, dx: u64, bound: Bound) -> bool {
    let after = y as u128 + buy_cost(x, y, dx);
    match bound {
        Bound::None => true,
        Bound::Grid(p) => quote_floor_wide(x - dx, p) >= after,
        Bound::Exact(l) => {
            cmp_mul(after, l.base as u128, (x - dx) as u128, l.quote as u128) != Ordering::Greater
        }
    }
}

/// The pool leg of a buy: the largest `dx <= left`, `dx <= x - minx`,
/// after which the pool is not dearer than `bound`.
pub fn buy_pool_leg(x: u64, y: u64, left: u64, bound: Bound, minx: u64) -> u64 {
    let hi = left.min(x.saturating_sub(minx));
    largest(hi, |dx| buy_fits(x, y, dx, bound))
}

/// A sell of `dx` into the pool `(x, y)` pays `floor(y * dx / (x + dx))`.
pub fn sell_proceeds(x: u64, y: u64, dx: u64) -> u64 {
    (y as u128 * dx as u128 / (x as u128 + dx as u128)) as u64
}

/// Whether a sell of `dx` leaves `y >= MINY` and the pool not cheaper
/// than `bound`.
pub fn sell_fits(x: u64, y: u64, dx: u64, bound: Bound) -> bool {
    let rest = y - sell_proceeds(x, y, dx);
    if rest < MINY {
        return false;
    }
    let xn = x as u128 + dx as u128;
    if xn > u64::MAX as u128 {
        return false;
    }
    match bound {
        Bound::None => true,
        Bound::Grid(p) => quote_ceil_wide(xn as u64, p) <= rest as u128,
        Bound::Exact(l) => {
            cmp_mul(rest as u128, l.base as u128, xn, l.quote as u128) != Ordering::Less
        }
    }
}

/// Whether, after a sell of `dx`, the pool is not cheaper than the level
/// price `p`: `quote_ceil(X + dx, P) <= Y - dy`. THE PRICE ALONE: not the
/// floor `MINY` ([`sell_fits`] asks both). `x + dx` fits a u64.
pub fn sell_within(x: u64, y: u64, dx: u64, p: Price) -> bool {
    let rest = y - sell_proceeds(x, y, dx);
    quote_ceil_wide(x + dx, p) <= rest as u128
}

/// The pool leg of a sell: the largest `dx <= left` that leaves
/// `y >= MINY` and the pool not cheaper than `bound`.
pub fn sell_pool_leg(x: u64, y: u64, left: u64, bound: Bound) -> u64 {
    let hi = left.min(u64::MAX - x);
    largest(hi, |dx| sell_fits(x, y, dx, bound))
}

/// K4's sale (and rule 15's): the pool leg of a SELL that is to raise
/// quote: the largest `dx <= cap` that leaves `y >= MINY`, the pool not
/// cheaper than every bound, and `more(dx, dy)`.
pub fn sale_sell_leg(
    x: u64,
    y: u64,
    cap: u64,
    bounds: &[Bound],
    more: impl Fn(u64, u64) -> bool,
) -> u64 {
    let hi = cap.min(u64::MAX - x);
    largest(hi, |dx| {
        sell_fits(x, y, dx, Bound::None)
            && bounds.iter().all(|b| sell_fits(x, y, dx, *b))
            && more(dx, sell_proceeds(x, y, dx))
    })
}

/// The pool leg of a BUY of at most `cap` base: the largest `dx <= cap`,
/// `dx <= x - minx`, after which the pool is not dearer than every bound
/// and `more(dx, dy)` holds.
pub fn sale_buy_leg(
    x: u64,
    y: u64,
    cap: u64,
    minx: u64,
    bounds: &[Bound],
    more: impl Fn(u64, u128) -> bool,
) -> u64 {
    let hi = cap.min(x.saturating_sub(minx));
    largest(hi, |dx| {
        bounds.iter().all(|b| buy_fits(x, y, dx, *b)) && more(dx, buy_cost(x, y, dx))
    })
}

/// TS: the pool is CHEAPER than a level's price when `quote_floor(X, P) > Y`.
pub fn pool_cheaper_than(x: u64, y: u64, p: Price) -> bool {
    quote_floor_wide(x, p) > y as u128
}

/// TS: the pool is BETTER (for a seller) than a level's price when
/// `quote_ceil(X, P) < Y`.
pub fn pool_better_than(x: u64, y: u64, p: Price) -> bool {
    quote_ceil_wide(x, p) < y as u128
}

/// Rule 9: the same two tests against the typed limit, exact (N2).
pub fn pool_cheaper_than_limit(x: u64, y: u64, l: Ratio) -> bool {
    cmp_mul(y as u128, l.base as u128, x as u128, l.quote as u128) == Ordering::Less
}

pub fn pool_better_than_limit(x: u64, y: u64, l: Ratio) -> bool {
    cmp_mul(y as u128, l.base as u128, x as u128, l.quote as u128) == Ordering::Greater
}

/// TS A2: a bid at `p` crosses the pool when a buy of one atom bounded by
/// `p` is possible.
pub fn bid_crosses_pool(x: u64, y: u64, p: Price, minx: u64) -> bool {
    x > minx && buy_fits(x, y, 1, Bound::Grid(p))
}

/// An ask at `p` crosses the pool when a sell of one atom bounded by `p`
/// is possible.
pub fn ask_crosses_pool(x: u64, y: u64, p: Price) -> bool {
    x < u64::MAX && sell_fits(x, y, 1, Bound::Grid(p))
}

// ---------------------------------------------------------------------
// STAGE 2 (`actions-2.md` C2, 9b): the clock's average and the band.
//
// The logarithm, the power and the average themselves (`log2_q32`,
// `exp2_int`, `decay`, `pow_q64`, `ema`) are the model's: a port, bit for
// bit, of the paper model's integer functions, held to the paper model's
// own outputs by the model's tests (`vectors/stage2/clock-functions.txt`).
// ONE copy for the model, the service and the plugin, like `px_of_pool`.
// What C2 and 9b make of them is written here, from the text.

use ex_model::clock;

pub const PPM: u128 = 1_000_000;

/// `lq` of a pool: log2 of its price `Y / X`, Q32. Neither is 0 (N6).
pub fn lq(x: u64, y: u64) -> i64 {
    clock::log2_q32(y as u128) - clock::log2_q32(x as u128)
}

/// C2 at `createMarket`: the average starts at the pool's price. Q48.
pub fn slow_at(x: u64, y: u64) -> i64 {
    lq(x, y) << 16
}

/// C2: the average after `dt` seconds in which the pool stood at `(x, y)`:
/// `ema(slow, lq << 16, pow_q64(decay(slow_window), dt))`.
pub fn slow_after(slow: i64, x: u64, y: u64, slow_window: u32, dt: u32) -> i64 {
    clock::ema(
        slow,
        lq(x, y) << 16,
        clock::pow_q64(clock::decay(slow_window as u64), dt as u64),
    )
}

/// C2, THE REFERENCE RESERVES `(base, quote)` of a pool `(x, y)` whose
/// average is `slow`: what a pool of the same product would hold at the
/// reference price. `lk = log2_q32(X * Y)`, `s = slow >> 16`,
/// `RR[base] = exp2_int((lk - s) >> 1)`, `RR[quote] = exp2_int((lk + s) >> 1)`,
/// each at most `2^64 - 1` (an amount is a u64). Not stored: read from the
/// pool as it stands.
pub fn ref_reserves(x: u64, y: u64, slow: i64) -> (u64, u64) {
    let lk = clock::log2_q32(x as u128 * y as u128) as i128;
    let s = (slow >> 16) as i128;
    let max = u64::MAX as u128;
    (
        clock::exp2_int((lk - s) >> 1, max) as u64,
        clock::exp2_int((lk + s) >> 1, max) as u64,
    )
}

/// 9b, THE BAND: one more bound on a pool leg, beside rule 9's own. The
/// reference reserves are read from the pool as it stands BEFORE the leg.
/// `None`: no price bound (the part BAND is closed, or `speed_ppm` is 0).
/// 9b's SECOND BOUND (I8): `sd`, what the pool has lent of base and of
/// quote; a pool leg never pays a token out below it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Band {
    rr: Option<(u64, u64)>,
    speed: u32,
    sd: (u64, u64),
}

impl Band {
    pub const NONE: Band = Band {
        rr: None,
        speed: 0,
        sd: (0, 0),
    };

    /// The band of a pool standing at `(x, y)` with the average `slow`.
    pub fn of(x: u64, y: u64, slow: i64, speed_ppm: u32) -> Band {
        Band {
            rr: Some(ref_reserves(x, y, slow)),
            speed: speed_ppm,
            sd: (0, 0),
        }
    }

    /// The same band over a pool that has lent `sd` (base, quote).
    pub fn lent(self, sd: (u64, u64)) -> Band {
        Band { sd, ..self }
    }

    /// Whether it can cut a leg at all.
    pub fn bounds(&self) -> bool {
        self.rr.is_some() || self.sd != (0, 0)
    }

    /// After a BUY of `dx` (`dx < x`) the pool is not dearer than the
    /// band's upper edge:
    /// `(Y + dy) * RR[base] * PPM <= (X - dx) * RR[quote] * (PPM + speed)`.
    pub fn buy_fits(&self, x: u64, y: u64, dx: u64) -> bool {
        // What is left of the base is what the pool has lent, or more.
        if x - dx < self.sd.0 {
            return false;
        }
        let Some((rb, rq)) = self.rr else { return true };
        let after = y as u128 + buy_cost(x, y, dx);
        cmp_mul(
            after,
            rb as u128 * PPM,
            (x - dx) as u128,
            rq as u128 * (PPM + self.speed as u128),
        ) != Ordering::Greater
    }

    /// After a SELL of `dx` the pool is not cheaper than the band's lower
    /// edge: `(Y - dy) * RR[base] * PPM >= (X + dx) * RR[quote] * (PPM - speed)`
    /// (a speed of the whole price or more: no lower edge).
    pub fn sell_fits(&self, x: u64, y: u64, dx: u64) -> bool {
        // What is left of the quote is what the pool has lent, or more.
        if y - sell_proceeds(x, y, dx) < self.sd.1 {
            return false;
        }
        let Some((rb, rq)) = self.rr else { return true };
        let rest = (y - sell_proceeds(x, y, dx)) as u128;
        cmp_mul(
            rest,
            rb as u128 * PPM,
            x as u128 + dx as u128,
            rq as u128 * PPM.saturating_sub(self.speed as u128),
        ) != Ordering::Less
    }

    /// The most of a buy leg of `hi` the band lets through: `dx` is the
    /// largest value meeting all bounds, and a pool already past its
    /// bound on that side trades nothing.
    pub fn buy_leg(&self, x: u64, y: u64, hi: u64) -> u64 {
        if self.bounds() {
            largest(hi, |dx| self.buy_fits(x, y, dx))
        } else {
            hi
        }
    }

    pub fn sell_leg(&self, x: u64, y: u64, hi: u64) -> u64 {
        if self.bounds() {
            largest(hi, |dx| self.sell_fits(x, y, dx))
        } else {
            hi
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// List 14, by hand: a pool's price taken down to `m * 2^x` with
    /// `2^31 <= m < 2^32`, and a grid price exactly.
    #[test]
    fn a_price_reached_in_its_one_form() {
        let px = |m: u32, x: i8| crate::Px { m, x };
        // 1 = 2^31 * 2^-31.
        assert_eq!(px_of_pool(1, 1), px(1 << 31, -31));
        // 1/3 = 2863311530.67 * 2^-33; 22/7 = 3374617161.14 * 2^-30: down.
        assert_eq!(px_of_pool(3, 1), px(2_863_311_530, -33));
        assert_eq!(px_of_pool(7, 22), px(3_374_617_161, -30));
        // 2^32 - 1 over 1 is itself; 2^32 is 2^31 * 2^1.
        assert_eq!(px_of_pool(1, u32::MAX as u64), px(u32::MAX, 0));
        assert_eq!(px_of_pool(1, 1 << 32), px(1 << 31, 1));
        // The ends for precision 0 (the pool's floors are 2^11): a quote
        // reserve of 2^64 - 1 over 2^11 is just under 2^53, and the other
        // way round just over 2^-53 (a shift of 95 bits).
        assert_eq!(px_of_pool(2048, u64::MAX), px(u32::MAX, 21));
        assert_eq!(px_of_pool(u64::MAX, 2048), px(1 << 31, -84));
        // Precision 8 (the base floor is 10^8): (2^64 - 1) / 10^8 =
        // 2882303761.51 * 2^6, and 2^11 / (2^64 - 1) as above.
        assert_eq!(px_of_pool(100_000_000, u64::MAX), px(2_882_303_761, 6));
        // Both reserves near 2^64.
        assert_eq!(px_of_pool(u64::MAX, u64::MAX), px(1 << 31, -31));
        assert_eq!(px_of_pool(u64::MAX, u64::MAX - 1), px(u32::MAX, -32));
        // The grid, exactly: m * 2^22 with the exponent 22 lower. Its ends
        // are 2^-55 (512 * 2^-64) and 1023 * 2^64, a ratio of 74 bits.
        assert_eq!(px_of_grid(Price { m: 801, x: -3 }), px(801 << 22, -25));
        assert_eq!(px_of_grid(Price { m: M_MIN, x: X_MIN }), px(1 << 31, -86));
        assert_eq!(px_of_grid(Price { m: M_MAX, x: X_MAX }), px(1023 << 22, 42));
        // A pool at a grid price says that price.
        assert_eq!(px_of_pool(8, 801), px_of_grid(Price { m: 801, x: -3 }));
    }

    /// `ceil(a * b / d)` where the product needs more than 128 bits, by
    /// hand: exact divisions stay, anything over goes up by one, and a
    /// quotient beyond 128 bits is nothing.
    #[test]
    fn a_wide_product_divided_and_rounded_up() {
        assert_eq!(mul_div_ceil(6, 7, 3), Some(14));
        assert_eq!(mul_div_ceil(6, 7, 4), Some(11));
        assert_eq!(mul_div_ceil(1, 1, u128::MAX), Some(1));
        assert_eq!(mul_div_ceil(0, 5, 9), Some(0));
        // (2^127 * 6) / 4 = 3 * 2^126, exact, though the product is 2^129.6.
        assert_eq!(mul_div_ceil(1 << 127, 6, 4), Some(3 << 126));
        // 2^127 * 6 / 5 = 204169420152563078078024764459060926873.6.
        assert_eq!(
            mul_div_ceil(1 << 127, 6, 5),
            Some(204_169_420_152_563_078_078_024_764_459_060_926_874)
        );
        // (2^64 - 1)^2 by itself, exact; by 2^64 it is 2^64 - 2 and 1 over.
        let m = u64::MAX as u128;
        assert_eq!(mul_div_ceil(m, m, m), Some(m));
        assert_eq!(mul_div_ceil(m, m, m + 1), Some(m));
        // Beyond 128 bits; and no division by nothing.
        assert_eq!(mul_div_ceil(u128::MAX, 2, 1), None);
        assert_eq!(mul_div_ceil(u128::MAX, u128::MAX, u128::MAX - 1), None);
        assert_eq!(mul_div_ceil(5, 5, 0), None);
        // The quotient 2^128 - 1, exact; and with something over, where one
        // more does not fit: (2^128 - 2) * (2^127 + 1) is (2^128 - 1) * 2^127
        // and 2^127 - 2.
        assert_eq!(mul_div_ceil(u128::MAX, 3, 3), Some(u128::MAX));
        assert_eq!(mul_div_ceil(u128::MAX - 1, 4, 4), Some(u128::MAX - 1));
        assert_eq!(mul_div_ceil(u128::MAX - 1, (1 << 127) + 1, 1 << 127), None);
    }

    #[test]
    fn the_pinned_pool_leg() {
        let (x, y) = (1_000_000_000u64, 100_000_000_000u64);
        let l = Ratio {
            quote: 801,
            base: 8,
        };
        let dx = buy_pool_leg(x, y, 1_000_000, Bound::Exact(l), minx(4));
        assert_eq!(dx, 624_414);
        let dy = buy_cost(x, y, dx) as u64;
        assert_eq!(dy, 62_480_414);
        assert_eq!(fee(dy, 1000), 62_481);
        assert_eq!(
            buy_pool_leg(
                x,
                y,
                1_000_000,
                Bound::Grid(Price { m: 801, x: -3 }),
                minx(4)
            ),
            624_414
        );
    }

    #[test]
    fn rounding_back() {
        // 100.2 lies between (801, -3) = 100.125 and (802, -3) = 100.25.
        let l = Ratio {
            quote: 1002,
            base: 10,
        };
        assert_eq!(back(true, l), Some(Price { m: 801, x: -3 }));
        assert_eq!(back(false, l), Some(Price { m: 802, x: -3 }));
        // On a grid price exactly.
        let on = Ratio {
            quote: 801,
            base: 8,
        };
        assert_eq!(back(true, on), Some(Price { m: 801, x: -3 }));
        assert_eq!(back(false, on), Some(Price { m: 801, x: -3 }));
        // Just under a power of two a sell rounds up into the next exponent.
        let under = Ratio {
            quote: 2047,
            base: 2,
        };
        assert_eq!(back(false, under), Some(Price { m: 512, x: 1 }));
        assert_eq!(back(true, under), Some(Price { m: 1023, x: 0 }));
        // Out of range.
        assert_eq!(
            back(
                true,
                Ratio {
                    quote: 1,
                    base: u64::MAX
                }
            ),
            None
        );
        assert_eq!(
            back(
                false,
                Ratio {
                    quote: 1,
                    base: u64::MAX
                }
            ),
            Some(Price { m: 512, x: -64 })
        );
        assert_eq!(
            back(
                false,
                Ratio {
                    quote: u64::MAX,
                    base: 1
                }
            )
            .map(|p| p.x),
            Some(55)
        );
        for (buy, l) in [(true, l), (false, l), (true, under), (false, under)] {
            let p = back(buy, l).unwrap();
            assert!(p.valid() && within(buy, p, l));
        }
    }

    #[test]
    fn the_minimum_order() {
        assert_eq!(minb(4, Price { m: 801, x: -3 }), 13);
        assert_eq!(minb(0, Price { m: 801, x: -3 }), 1);
        assert!(too_small(12, Price { m: 801, x: -3 }, 4));
        assert!(!too_small(13, Price { m: 801, x: -3 }, 4));
        // One base atom is worth less than one quote atom here.
        assert!(too_small(1, Price { m: 512, x: -10 }, 0));
        assert_eq!(minx(4), 10_000);
        assert_eq!(minx(0), 2048);
    }
}
