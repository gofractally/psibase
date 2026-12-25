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
/// N6: no reserve is ever empty: one atom of each token is the least a pool
/// holds, and no rule keeps more. The pool's last atom of the base is not
/// for sale; a sell is paid under all the quote there is by its own formula.
pub const MIN_RESERVE: u64 = 1;
/// B5: the largest fee a market may have.
pub const MAX_FEE_PPM: u32 = 100_000;
pub const CANCEL_ALL_MAX: usize = 32;
/// Rule 7b: how many of the sender's orders of the market `cancelAll` examines (twice what
/// it may cancel), in the order of their ids. One row more is read to answer `more`.
pub const CANCEL_ALL_EXAMINED: usize = 2 * CANCEL_ALL_MAX;
/// The level limit until it is set (N7, B3) and the most it may be set to.
pub const DEFAULT_MAX_LEVELS: u32 = 32;
pub const MAX_MAX_LEVELS: u32 = 1024;
/// THE LEAST TAKE (point 6, (b)) until it is set (`setMinTake`): atoms of
/// the token a take pays with. The tested model's sweeps run at this
/// number (its `min_trade`); its own comment says the amount is not set,
/// so it is a figure of the configuration here, not a constant of the rules.
pub const DEFAULT_MIN_TAKE: u64 = 10_000;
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

/// A million: the whole of which `fee_ppm` is the part.
pub const PPM: u128 = 1_000_000;

/// N4: the fee of a part of a take of which `a` atoms reach the pool or
/// the makers: `ceil(a * fee_ppm / (1000000 - fee_ppm))`. It is the part
/// `fee_ppm` of what the taker HANDS OVER for that part, fee included (the
/// tested model's `split`), not of `a`. `fee_ppm` is under a million (B5,
/// `bad fee`, holds it to [`MAX_FEE_PPM`]), so the answer is under `a`.
pub fn fee(a: u64, fee_ppm: u32) -> u64 {
    let rest = PPM - fee_ppm as u128;
    ((a as u128 * fee_ppm as u128 + rest - 1) / rest) as u64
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

/// The least a take may hand over, in atoms of the token it pays with and
/// of that token's `precision`: `max(1, figure)` atoms, held to ONE WHOLE
/// TOKEN, so that a coarse token is not held to 10,000 whole tokens (a
/// token with no decimals: one atom, which every take that trades hands
/// over).
pub fn least_take(figure: u64, precision: u8) -> u64 {
    let whole = 10u128.checked_pow(precision as u32).unwrap_or(u128::MAX);
    (figure.max(1) as u128).min(whole) as u64
}

/// `ceil(r / price)`: the base that buys ALL of `r` quote atoms at `p`.
/// Nothing when it does not fit a `u64` (nobody can hand that much over).
pub fn all_base(r: u64, p: Price) -> Option<u64> {
    let (n, d) = if p.x >= 0 {
        (r as u128, (p.m as u128) << p.x as u32)
    } else {
        ((r as u128) << (-(p.x as i32)) as u32, p.m as u128)
    };
    narrow(n / d + (n % d != 0) as u128)
}

/// A SELL'S LEG AT A BID: what a seller with `left` base trades with a
/// generation holding `r` quote atoms at `p`, as `(base he hands over,
/// quote the level's row delivers)`.
///
/// THE BID TAKEN WHOLE (point 6, (a); the tested model's `route`): a seller
/// who has the base that buys all of `r` ([`all_base`]: `r / p` rounded UP)
/// hands that over and gets all of `r`. The makers are paid the base their
/// WHOLE locked quote buys, and nothing is left in the row. A seller with
/// less hands over all he has left and gets its price rounded down, which
/// is under `r` (so it fits).
pub fn bid_leg(r: u64, p: Price, left: u64) -> (u64, u64) {
    match all_base(r, p) {
        Some(all) if left >= all => (all, r),
        _ => (left, quote_floor_wide(left, p) as u64),
    }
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

/// `floor(sqrt(v))`.
pub fn isqrt(v: u128) -> u64 {
    if v == 0 {
        return 0;
    }
    // Newton from above: the first guess is at least the root.
    let mut r = 1u128 << (128 - v.leading_zeros()).div_ceil(2);
    loop {
        let next = (r + v / r) / 2;
        if next >= r {
            return r as u64;
        }
        r = next;
    }
}

/// `ceil(k / d)`, `d > 0`.
fn ceil_div(k: u128, d: u128) -> u128 {
    k / d + (k % d != 0) as u128
}

/// THE KEPT PRODUCT (point 6, 2; the tested model's `k`). A pool is priced
/// from `k`, the product of its reserves when it was made and after each
/// entry and exit (`PoolRow.k`). A trade does not change it. After a leg
/// the reserve that was computed is `ceil(k / the other)`: rounded up, the
/// pool's favour, and because `k` is kept the atom one leg rounds is given
/// back by the next. So `x * y >= k` always.
///
/// A buy of `dx` from the pool `(x, y)` costs `ceil(k / (x - dx)) - y`,
/// `dx < x`, AND AT LEAST ONE ATOM: where the pool holds more than `k`
/// asks (an earlier leg's rounding), a small buy would cost nothing by the
/// formula; the least anybody hands over is one atom.
pub fn buy_cost(x: u64, y: u64, k: u128, dx: u64) -> u128 {
    if dx == 0 {
        return 0;
    }
    ceil_div(k, (x - dx) as u128)
        .saturating_sub(y as u128)
        .max(1)
}

/// A sell of `dx` into the pool `(x, y)` pays `y - min(ceil(k / (x + dx)), y)`:
/// under `y` whatever `dx` is, so a sell never empties the quote (N6).
pub fn sell_proceeds(x: u64, y: u64, k: u128, dx: u64) -> u64 {
    let after = ceil_div(k, x as u128 + dx as u128);
    y - after.min(y as u128) as u64
}

/// THE HAND-OVER (point 6, 4; the tested model's `v_lim`). The pool's base
/// reserve at and under which the pool is dearer than an ASK at `p`:
/// `isqrt(floor(k / p)) + 1`. A buy's pool leg before that ask ends where
/// the base reserve would reach it; with the reserve not above it the ask
/// is taken first. Nothing: over every reserve there can be.
pub fn base_limit(k: u128, p: Price) -> Option<u128> {
    let q = if p.x >= 0 {
        k / ((p.m as u128) << p.x as u32)
    } else {
        let (hi, lo) = mul_wide(k, 1u128 << (-(p.x as i32)) as u32);
        div_wide(hi, lo, p.m as u128)?
    };
    Some(isqrt(q) as u128 + 1)
}

/// The pool's quote reserve at and under which the pool is dearer than a
/// BID at `p`: `isqrt(floor(k * p)) + 1`.
pub fn quote_limit(k: u128, p: Price) -> Option<u128> {
    let q = if p.x >= 0 {
        let (hi, lo) = mul_wide(k, (p.m as u128) << p.x as u32);
        if hi != 0 {
            return None;
        }
        lo
    } else {
        let s = (-(p.x as i32)) as u32;
        let (hi, lo) = mul_wide(k, p.m as u128);
        if hi >> s != 0 {
            return None;
        }
        // `s` is 1 to 64: the high word's low bits come down.
        (hi << (128 - s)) | (lo >> s)
    };
    Some(isqrt(q) as u128 + 1)
}

/// The most base a buy's pool leg may take before an ask at `p`.
pub fn buy_room(x: u64, k: u128, p: Price) -> u64 {
    let Some(limit) = base_limit(k, p) else {
        return 0;
    };
    (x as u128).saturating_sub(limit) as u64
}

/// The most base a sell's pool leg may hand in before a bid at `p`: up to
/// the base reserve `ceil(k / limit)`, and nothing unless the quote
/// reserve is above the limit.
pub fn sell_room(x: u64, y: u64, k: u128, p: Price) -> u64 {
    let Some(limit) = quote_limit(k, p) else {
        return 0;
    };
    if y as u128 <= limit {
        return 0;
    }
    ceil_div(k, limit)
        .saturating_sub(x as u128)
        .min(u64::MAX as u128) as u64
}

/// WITH NO BID AHEAD the limit is the pool's last quote atom (the tested
/// model's `v_lim` of 1 where no order rests): a sell's pool leg hands in
/// base up to the reserve `k`, where the pool is down to that atom, and
/// nothing when it already is. Base past it would be paid nothing more.
/// (The same for a buy is N6: the pool's last base atom is not for sale.)
pub fn sell_last_room(x: u64, y: u64, k: u128) -> u64 {
    if y <= MIN_RESERVE {
        return 0;
    }
    k.saturating_sub(x as u128).min(u64::MAX as u128) as u64
}

/// THE TAKE'S OWN BOUND, one writing for a limit that is a Ratio and for a
/// price of the grid. After a buy of `dx` the pool, AS ITS RESERVES THEN
/// STAND, is not dearer than `quote / base`: `(Y + dy) * base <= (X - dx) *
/// quote`, `dy` what the leg costs ([`buy_cost`]). Exact (N2).
fn buy_leaves_within(x: u64, y: u64, k: u128, dx: u64, (quote, base): (u128, u128)) -> bool {
    let after = y as u128 + buy_cost(x, y, k, dx);
    cmp_mul(after, base, (x - dx) as u128, quote) != Ordering::Greater
}

/// The same for a sell: after it the pool is not cheaper than `quote /
/// base`: `(Y - dy) * base >= (X + dx) * quote`, `dy` what the leg is paid
/// ([`sell_proceeds`]).
fn sell_leaves_within(x: u64, y: u64, k: u128, dx: u64, (quote, base): (u128, u128)) -> bool {
    let rest = y - sell_proceeds(x, y, k, dx);
    let xn = x as u128 + dx as u128;
    cmp_mul(rest as u128, base, xn, quote) != Ordering::Less
}

/// A price of the grid as the two sides of that comparison, `(quote,
/// base)`: `m * 2^x` over 1, or `m` over `2^-x`.
fn price_sides(p: Price) -> (u128, u128) {
    if p.x >= 0 {
        ((p.m as u128) << p.x as u32, 1)
    } else {
        (p.m as u128, 1u128 << (-(p.x as i32)) as u32)
    }
}

/// After a buy of `dx` the pool, as its reserves then stand, is not dearer
/// than the taker's own worst price (rule 9, exact, N2).
pub fn buy_within(x: u64, y: u64, k: u128, dx: u64, l: Ratio) -> bool {
    buy_leaves_within(x, y, k, dx, (l.quote as u128, l.base as u128))
}

/// After a sell of `dx` the pool is not cheaper than the taker's worst price.
pub fn sell_within(x: u64, y: u64, k: u128, dx: u64, l: Ratio) -> bool {
    sell_leaves_within(x, y, k, dx, (l.quote as u128, l.base as u128))
}

/// WOULD THE TAKE MAKE A POOL LEG WITHIN `p`? (TS A2: "a buy of ONE base atom
/// from the pool bounded by `P` would be possible".) On the reserves as they
/// stand, the least a buy takes is one base atom: it is not the pool's last
/// (N6), and after it the pool is not dearer than the grid price `p`. This
/// is the take's own bound ([`buy_within`]) at that price, so a take that the
/// order's own limit ended in the pool leaves it untrue at every price
/// scale. Post only asks it alone; rule 6 asks it of a REMAINDER beside the
/// hand-over's test ([`bid_crosses_pool`]).
pub fn buy_leg_within(x: u64, y: u64, k: u128, p: Price) -> bool {
    x > MIN_RESERVE && buy_leaves_within(x, y, k, 1, price_sides(p))
}

/// The fewest base atoms a sell is paid anything for: those that take the
/// base reserve to `ceil(k / (Y - 1))`, where the pool gives its first quote
/// atom, and one where it holds more than `k` asks. Nothing where the pool
/// is at its last quote atom, or the reserve would pass a `u64`. (Where a
/// base atom is worth less than a quote atom this is many atoms: a leg of
/// fewer would be paid nothing and is not made, H2.)
pub fn least_paid_sale(x: u64, y: u64, k: u128) -> Option<u64> {
    if y <= MIN_RESERVE {
        return None;
    }
    let to = ceil_div(k, (y - 1) as u128);
    let dx = to.saturating_sub(x as u128).max(1);
    (dx <= (u64::MAX - x) as u128).then_some(dx as u64)
}

/// The same for a sell ("a sell of one base atom bounded by `P` would be
/// possible", and the take makes no leg that is paid nothing): after the
/// least sale the pool pays for ([`least_paid_sale`]) it is not cheaper than
/// `p`. A larger sale leaves it cheaper still, so where this is untrue the
/// take makes no pool leg within `p`, and where it is true it makes one.
pub fn sell_leg_within(x: u64, y: u64, k: u128, p: Price) -> bool {
    least_paid_sale(x, y, k).is_some_and(|dx| sell_leaves_within(x, y, k, dx, price_sides(p)))
}

/// The pool leg of a take's buy: the largest `dx <= left`, `dx <= x - 1`
/// (N6: the pool's last atom is not for sale), that ends before the level
/// ahead (the hand-over) and leaves the pool within the worst price `l`.
pub fn buy_pool_leg(x: u64, y: u64, k: u128, left: u64, level: Option<Price>, l: Ratio) -> u64 {
    let mut hi = left.min(x.saturating_sub(MIN_RESERVE));
    if let Some(p) = level {
        hi = hi.min(buy_room(x, k, p));
    }
    largest(hi, |dx| buy_within(x, y, k, dx, l))
}

/// The pool leg of a take's sell: the largest `dx <= left` that ends before
/// the level ahead, or with no level before the pool's last quote atom
/// ([`sell_last_room`]), and leaves the pool within the worst price `l`.
pub fn sell_pool_leg(x: u64, y: u64, k: u128, left: u64, level: Option<Price>, l: Ratio) -> u64 {
    let mut hi = left.min(u64::MAX - x).min(sell_last_room(x, y, k));
    if let Some(p) = level {
        hi = hi.min(sell_room(x, y, k, p));
    }
    largest(hi, |dx| sell_within(x, y, k, dx, l))
}

/// Rule 9: the pool, as its reserves stand, against the typed limit, exact
/// (N2).
pub fn pool_cheaper_than_limit(x: u64, y: u64, l: Ratio) -> bool {
    cmp_mul(y as u128, l.base as u128, x as u128, l.quote as u128) == Ordering::Less
}

pub fn pool_better_than_limit(x: u64, y: u64, l: Ratio) -> bool {
    cmp_mul(y as u128, l.base as u128, x as u128, l.quote as u128) == Ordering::Greater
}

/// THE HAND-OVER'S ROOM for one atom: a buy's pool leg of one atom before an
/// ask at `p` is possible (the same test as the hand-over). Rule 6 asks it
/// of a REMAINDER, as the first half of its test ([`buy_leg_within`] is the
/// second). Post only asked it alone until 2026-12-21 and asks only the
/// second now.
pub fn bid_crosses_pool(x: u64, k: u128, p: Price) -> bool {
    x > MIN_RESERVE && buy_room(x, k, p) > 0
}

/// The same for an ask: a sell's pool leg of one atom before a bid at `p` is
/// possible. The first half of a remainder's test ([`sell_leg_within`] is
/// the second).
pub fn ask_crosses_pool(x: u64, y: u64, k: u128, p: Price) -> bool {
    x < u64::MAX && sell_room(x, y, k, p) > 0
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

    /// Point 6, (b): `max(1, figure)` atoms, held to one whole token of
    /// the token paid with.
    #[test]
    fn the_least_take_is_the_figure_held_to_one_whole_token() {
        assert_eq!(DEFAULT_MIN_TAKE, 10_000);
        assert_eq!(least_take(10_000, 6), 10_000);
        assert_eq!(least_take(10_000, 4), 10_000);
        assert_eq!(least_take(10_000, 2), 100);
        assert_eq!(least_take(10_000, 0), 1);
        assert_eq!(least_take(0, 6), 1);
        assert_eq!(least_take(1, 6), 1);
        assert_eq!(least_take(250, 6), 250);
        assert_eq!(least_take(20_000_000, 6), 1_000_000);
        assert_eq!(least_take(u64::MAX, 18), 1_000_000_000_000_000_000);
        // (A whole token of 20 decimals and more is past a u64: the figure stands.)
        assert_eq!(least_take(u64::MAX, 20), u64::MAX);
        assert_eq!(least_take(u64::MAX, 255), u64::MAX);
    }

    /// POINT 6, (a), by hand: a sell's leg at a bid. The seller who has
    /// the base that buys ALL the bid's quote (its quote over the price,
    /// rounded UP) hands that over and gets all of it; with one atom less
    /// he gets his base's price rounded DOWN.
    #[test]
    fn a_bid_is_taken_whole_or_in_part() {
        // The tested model's own case: a bid for 300,011 at 149.75 locked
        // 44,926,648 quote (44,926,647.25 rounded up), which 300,012 base
        // buy (300,011.005 rounded up).
        let p = Price { m: 599, x: -2 };
        let r = 44_926_648;
        assert_eq!(all_base(r, p), Some(300_012));
        assert_eq!(bid_leg(r, p, 1_150_000), (300_012, r));
        assert_eq!(bid_leg(r, p, 300_012), (300_012, r));
        // One atom under: 300,011 * 149.75 = 44,926,647.25, rounded down.
        assert_eq!(bid_leg(r, p, 300_011), (300_011, 44_926_647));
        assert_eq!(bid_leg(r, p, 1), (1, 149));
        // A quote that divides: 15,000 at 150 is 100 base either way.
        let even = Price { m: 600, x: -2 };
        assert_eq!(all_base(15_000, even), Some(100));
        assert_eq!(bid_leg(15_000, even, 100), (100, 15_000));
        assert_eq!(bid_leg(15_000, even, 99), (99, 14_850));
        // A price of whole quote atoms (600 * 2^3 = 4,800): 4,801 quote take 2 base.
        let high = Price { m: 600, x: 3 };
        assert_eq!(all_base(4_801, high), Some(2));
        assert_eq!(bid_leg(4_801, high, 2), (2, 4_801));
        assert_eq!(bid_leg(4_801, high, 1), (1, 4_800));
        // One quote atom at 149.75 would go for one base atom: such a level
        // is never offered (it cannot buy an atom: TS G1 closes it).
        assert_eq!(bid_leg(1, p, 1), (1, 1));
        assert!(!can_buy(1, p) && !can_buy(149, p) && can_buy(150, p));
        // The grid's bottom, 2^-55 quote a base atom: 511 quote atoms are
        // 511 * 2^55 base, 512 are 2^64, which nobody can hand over: such
        // a bid is only ever taken in part.
        let low = Price { m: M_MIN, x: X_MIN };
        assert_eq!((M_MIN, X_MIN), (512, -64));
        assert_eq!(all_base(511, low), Some(511 << 55));
        assert_eq!(all_base(512, low), None);
        assert_eq!(bid_leg(u64::MAX, low, u64::MAX), (u64::MAX, 511));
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

    /// N4: the fee is the part of what is handed over, inside it:
    /// `ceil(a * f / (10^6 - f))`, rounded up.
    #[test]
    fn the_fee_is_inside_what_is_handed_over() {
        assert_eq!(fee(62_480_414, 1000), 62_543);
        assert_eq!(fee(1_000_000, 1000), 1002);
        assert_eq!(fee(999_000, 1000), 1000);
        assert_eq!(fee(999_001, 1000), 1001);
        assert_eq!(fee(1, 1000), 1);
        assert_eq!(fee(1, 0), 0);
        assert_eq!(fee(0, MAX_FEE_PPM), 0);
        assert_eq!(fee(9, MAX_FEE_PPM), 1);
        assert_eq!(fee(10, MAX_FEE_PPM), 2);
        assert_eq!(fee(u64::MAX, MAX_FEE_PPM), 2_049_638_230_412_172_402);
        // The tested model's own first buy (vectors/tested): it costs
        // 150,150,151 at 0.1%.
        assert_eq!(fee(150_150_151, 1000), 150_301);
        // What is handed over, fee included, pays the fee's part of ITSELF.
        for (a, ppm) in [
            (1u64, 1u32),
            (999, 3000),
            (123_456_789, 2500),
            (1 << 62, 100_000),
        ] {
            let fe = fee(a, ppm) as u128;
            let handed = a as u128 + fe;
            assert!(fe * PPM >= handed * ppm as u128, "{a} {ppm}");
            assert!((fe - 1) * PPM < (handed - 1) * ppm as u128, "{a} {ppm}");
        }
    }

    /// The pool's two legs, priced from the product it keeps (point 6, 2):
    /// a buyer pays `ceil(k / (X - dx)) - Y`, a seller receives
    /// `Y - min(ceil(k / (X + dx)), Y)`.
    #[test]
    fn the_pool_is_priced_from_its_kept_product() {
        // The tested model's own first takes (vectors/tested): 1,000,000
        // base bought from and sold to 1,000,000,000 : 150,000,000,000.
        let (x, y) = (1_000_000_000u64, 150_000_000_000u64);
        let k = x as u128 * y as u128;
        assert_eq!(buy_cost(x, y, k, 1_000_000), 150_150_151);
        assert_eq!(sell_proceeds(x, y, k, 1_000_000), 149_850_149);
        // By hand: 3 : 10, k = 30. One bought: ceil(30 / 2) - 10 = 5; one
        // sold: 10 - ceil(30 / 4) = 2.
        assert_eq!(buy_cost(3, 10, 30, 1), 5);
        assert_eq!(buy_cost(3, 10, 30, 2), 20);
        assert_eq!(sell_proceeds(3, 10, 30, 1), 2);
        // THE ATOM A LEG ROUNDS IS GIVEN BACK BY THE NEXT. 3 : 10 after one
        // was sold stands at 4 : 8. Priced from the reserves as they stand
        // the next atom sold would be paid floor(8 / 5) = 1 and one bought
        // would cost ceil(8 / 3) = 3; from the kept product they are
        // 8 - ceil(30 / 5) = 2 and ceil(30 / 3) - 8 = 2.
        assert_eq!(sell_proceeds(4, 8, 30, 1), 2);
        assert_eq!(buy_cost(4, 8, 30, 1), 2);
        // A walk there and back ends where it started, to the atom.
        let (mut wx, mut wy) = (x, y);
        for (buy, dx) in [
            (true, 777_777u64),
            (false, 123_456),
            (true, 5),
            (false, 999_999),
            (true, 345_673),
        ] {
            if buy {
                wy += buy_cost(wx, wy, k, dx) as u64;
                wx -= dx;
            } else {
                wy -= sell_proceeds(wx, wy, k, dx);
                wx += dx;
            }
            assert_eq!(wy as u128, k.div_ceil(wx as u128));
        }
        assert_eq!((wx, wy), (x, y));
        // 1,000 : 1 after one atom was sold for nothing stands at 1,001 : 1
        // and holds more than k asks. By the formula the next atom bought
        // would cost ceil(1000 / 1000) - 1 = 0: a buy costs at least one
        // atom, whatever it buys.
        assert_eq!(sell_proceeds(1000, 1, 1000, 1), 0);
        assert_eq!(buy_cost(1001, 1, 1000, 1), 1);
        assert_eq!(buy_cost(1001, 1, 1000, 0), 0);
        assert_eq!(buy_cost(1001, 1, 1000, 501), 1);
        assert_eq!(buy_cost(1001, 1, 1000, 502), 2);
        // Larger than any u64 quote: the cost is still exact.
        let top = u64::MAX as u128 * u64::MAX as u128;
        assert_eq!(
            buy_cost(u64::MAX, u64::MAX, top, u64::MAX - 1),
            top - u64::MAX as u128
        );
        assert_eq!(
            sell_proceeds(u64::MAX, u64::MAX, top, u64::MAX),
            u64::MAX / 2
        );
        // The worst price a taker typed bounds a leg by the reserves as
        // they then stand: 624,414 of 1,000,000 within 100.125.
        let (x, y) = (1_000_000_000u64, 100_000_000_000u64);
        let k = x as u128 * y as u128;
        let l = Ratio {
            quote: 801,
            base: 8,
        };
        let dx = buy_pool_leg(x, y, k, 1_000_000, None, l);
        assert_eq!(dx, 624_414);
        assert_eq!(buy_cost(x, y, k, dx), 62_480_414);
    }

    /// N6: one atom of each token is the least a pool holds, and no rule
    /// keeps more: the last atom of the base is not for sale, and a sell is
    /// paid under all the quote there is, whatever is sold.
    #[test]
    fn the_least_pool() {
        let any_buy = Ratio {
            quote: u64::MAX,
            base: 1,
        };
        let any_sell = Ratio {
            quote: 1,
            base: u64::MAX,
        };
        for (x, y) in [
            (2u64, 1u64),
            (5, 7),
            (2048, 2048),
            (10_000, 3),
            (1 << 40, 5),
        ] {
            let k = x as u128 * y as u128;
            assert_eq!(
                buy_pool_leg(x, y, k, u64::MAX, None, any_buy),
                x - 1,
                "a buy of all of {x} : {y}"
            );
            // That leg leaves the whole product in the quote: k : 1.
            assert_eq!(y as u128 + buy_cost(x, y, k, x - 1), k, "{x} : {y}");
        }
        assert_eq!(
            buy_pool_leg(1, 1 << 40, 1 << 40, u64::MAX, None, any_buy),
            0
        );
        let top = Price { m: M_MAX, x: X_MAX };
        assert!(!bid_crosses_pool(1, 1, top));
        // Two atoms at 2 : 1, k = 2: the limit of a bid at 2 is
        // isqrt(floor(2 / 2)) + 1 = 2 and the reserve is not above it: it
        // rests. A bid at 4 has the limit isqrt(0) + 1 = 1: it crosses.
        assert!(!bid_crosses_pool(2, 2, Price { m: 512, x: -8 }));
        assert!(bid_crosses_pool(2, 2, Price { m: 512, x: -7 }));
        // A sell's pool leg ends where the pool is down to its last quote
        // atom: the base reserve goes up to k and no further, for all the
        // quote but one atom. One base atom less leaves a second quote
        // atom; one more would buy nothing more.
        for (x, y) in [(1u64, 2u64), (5, 7), (3, 2048), (2048, 1 << 40)] {
            let k = x as u128 * y as u128;
            let dx = sell_pool_leg(x, y, k, u64::MAX, None, any_sell);
            assert_eq!(dx as u128, k - x as u128, "all {x} : {y} pays for");
            assert_eq!(sell_proceeds(x, y, k, dx), y - 1, "{x} : {y}");
            assert_eq!(sell_proceeds(x, y, k, dx - 1), y - 2, "{x} : {y}");
            assert_eq!(sell_proceeds(x, y, k, dx + 1), y - 1, "{x} : {y}");
        }
        // A pool at its last quote atom buys nothing: there is no leg.
        assert_eq!(sell_pool_leg(1, 1, 1, u64::MAX, None, any_sell), 0);
        assert_eq!(sell_last_room(4096, 1, 4096), 0);
        // 500 : 3 that keeps 1,000 holds more than its product asks: the
        // room is still up to the reserve k, and 3 - ceil(1000 / 1000) = 2
        // is paid.
        assert_eq!(sell_last_room(500, 3, 1000), 500);
        assert_eq!(sell_proceeds(500, 3, 1000, 500), 2);
        // A product past any amount there is: the amount is the bound.
        assert_eq!(sell_last_room(1, u64::MAX, u64::MAX as u128), u64::MAX - 1);
        assert_eq!(sell_last_room(7, u64::MAX, 7 * u64::MAX as u128), u64::MAX);
    }

    /// The hand-over (point 6, 4): where a pool leg ends before an order,
    /// on the kept product. The figures are the tested model's own (its
    /// `v_lim`; vectors/tested): the first pool, an ask at 150.25 and a bid
    /// at 149.75.
    #[test]
    fn the_hand_over() {
        assert_eq!(
            [
                0u128,
                1,
                2,
                3,
                4,
                15,
                16,
                17,
                (1 << 64) - 1,
                1 << 64,
                u128::MAX
            ]
            .map(isqrt),
            [0, 1, 1, 1, 2, 3, 4, 4, u32::MAX as u64, 1 << 32, u64::MAX]
        );
        for v in [
            99u128,
            100,
            101,
            (1 << 100) - 1,
            1 << 100,
            3 << 101,
            149_999_999_999_999_999_999,
        ] {
            let r = isqrt(v) as u128;
            assert!(r * r <= v && (r + 1) * (r + 1) > v, "isqrt({v})");
        }
        let (x, y) = (1_000_000_000u64, 150_000_000_000u64);
        let k = x as u128 * y as u128;
        let ask = Price { m: 601, x: -2 };
        let bid = Price { m: 599, x: -2 };
        let (any_buy, any_sell) = (
            Ratio {
                quote: u64::MAX,
                base: 1,
            },
            Ratio {
                quote: 1,
                base: u64::MAX,
            },
        );
        // An ask at 150.25: the base reserve's limit is
        // isqrt(floor(k / 150.25)) + 1.
        assert_eq!(base_limit(k, ask), Some(999_167_707));
        assert_eq!(buy_room(x, k, ask), 832_293);
        // A bid at 149.75: the quote reserve's limit is
        // isqrt(floor(k * 149.75)) + 1, and the leg hands in base up to the
        // reserve ceil(k / limit).
        assert_eq!(quote_limit(k, bid), Some(149_874_947_874));
        assert_eq!(sell_room(x, y, k, bid), 834_377);
        assert_eq!(buy_pool_leg(x, y, k, u64::MAX, Some(ask), any_buy), 832_293);
        assert_eq!(buy_cost(x, y, k, 832_293), 124_947_944);
        assert_eq!(
            sell_pool_leg(x, y, k, u64::MAX, Some(bid), any_sell),
            834_377
        );
        assert_eq!(sell_proceeds(x, y, k, 834_377), 125_052_209);
        // At the hand-over the level comes first: no further leg, either
        // way, and an order at that price no longer crosses the pool.
        let bx = x - 832_293;
        assert_eq!(buy_room(bx, k, ask), 0);
        assert!(!bid_crosses_pool(bx, k, ask));
        assert!(bid_crosses_pool(bx + 1, k, ask));
        let (sx, sy) = (x + 834_377, y - 125_052_209);
        assert_eq!(sell_room(sx, sy, k, bid), 0);
        assert!(!ask_crosses_pool(sx, sy, k, bid));
        assert!(ask_crosses_pool(x, y, k, bid));
        // A leg the order's own size ends is not the hand-over's business.
        assert_eq!(buy_pool_leg(x, y, k, 5, Some(ask), any_buy), 5);
        assert_eq!(sell_pool_leg(x, y, k, 7, None, any_sell), 7);
        // Prices with a whole exponent, and the widest products: a limit
        // over every reserve there can be is no leg.
        assert_eq!(base_limit(1 << 20, Price { m: 512, x: 1 }), Some(33));
        assert_eq!(quote_limit(1 << 20, Price { m: 512, x: 1 }), Some(32_769));
        let far = Price { m: M_MIN, x: X_MIN };
        assert_eq!(base_limit(u128::MAX, far), None);
        assert_eq!(buy_room(u64::MAX, u128::MAX, far), 0);
        let top = Price { m: M_MAX, x: X_MAX };
        assert_eq!(quote_limit(u128::MAX, top), None);
        assert_eq!(sell_room(1, u64::MAX, u128::MAX, top), 0);
        // (2^64 - 1)^2 at the lowest price: floor(k * 2^-55) is under 2^73.
        let m = u64::MAX as u128;
        assert_eq!(
            quote_limit(m * m, far),
            Some(isqrt((m * m) >> 55) as u128 + 1)
        );
        assert_eq!(
            base_limit(m * m, Price { m: 512, x: -9 }),
            Some(isqrt(m * m) as u128 + 1)
        );
    }

    /// Rule 6's question of a REMAINDER (TS A2's words): on the reserves as
    /// they stand, would the take make a pool leg within the price. The
    /// model's own figures (its `tests/math.rs`, the three pools of
    /// vectors/rest-pool-at-limit where each take ended), typed.
    #[test]
    fn a_pool_leg_within_a_price() {
        let k = 100_000_000_000_000_000_000u128;
        // 1,000,000,000 : 100,000,000,000 after a sell of 2,509,414 down to
        // 99.5: one atom more is paid 99 and leaves 99.4999998. No leg; one
        // atom earlier there was. The hand-over's room is still one atom.
        let ask = Price { m: 796, x: -3 };
        let (x, y) = (1_002_509_414u64, 99_749_686_740u64);
        assert_eq!(sell_proceeds(x, y, k, 1), 99);
        assert_eq!(least_paid_sale(x, y, k), Some(1));
        assert!(!sell_leg_within(x, y, k, ask));
        assert!(sell_leg_within(x - 1, y + 100, k, ask));
        assert_eq!(sell_room(x, y, k, ask), 1);
        // 100,000,000,000 : 1,000,000,000 after a buy of 352,135,126 up to
        // 660 / 65,536: one atom more costs a quote atom and leaves the
        // pool over the limit. One quote atom earlier there was a leg. The
        // hand-over's room is 21 atoms.
        let bid = Price { m: 660, x: -16 };
        let (x, y) = (99_647_864_874u64, 1_003_533_795u64);
        assert!(!buy_leg_within(x, y, k, bid));
        assert!(buy_leg_within(99_647_864_975, 1_003_533_794, k, bid));
        assert_eq!(buy_room(x, k, bid), 21);
        // 65,536,000 : 660,002, a hair above 660 / 65,536: 99 atoms are
        // within it and paid nothing; the 100 that are paid the first quote
        // atom leave 65,536,100 : 660,001, under it. No leg. With one quote
        // atom more in the pool the 100 atoms are within.
        let (x, y) = (65_536_000u64, 660_002u64);
        let k = x as u128 * y as u128;
        assert_eq!(sell_proceeds(x, y, k, 99), 0);
        assert_eq!(least_paid_sale(x, y, k), Some(100));
        assert!(!sell_leg_within(x, y, k, bid));
        assert_eq!(sell_room(x, y, k, bid), 100);
        assert!(sell_leg_within(x, y + 1, k + x as u128, bid));
        // A pool that holds more than its product asks pays for the first
        // atom: 500 : 3 that keeps 1,000 stands at 2 / 501 after it, under
        // 524 / 131,072.
        assert_eq!(least_paid_sale(500, 3, 1000), Some(1));
        assert!(!sell_leg_within(500, 3, 1000, Price { m: 524, x: -17 }));
        // Nothing is paid from the last quote atom; no reserve passes a u64.
        assert_eq!(least_paid_sale(4096, 1, 4096), None);
        assert_eq!(least_paid_sale(u64::MAX, 2, u64::MAX as u128 * 2), None);
        // 2 : 1 that keeps 2, a bid at 2: one atom costs 1 and leaves 1 : 2,
        // exactly 2. Within; the pool's last base atom is not for sale.
        assert!(buy_leg_within(2, 1, 2, Price { m: 512, x: -8 }));
        let top = Price { m: M_MAX, x: X_MAX };
        assert!(!buy_leg_within(1, 1, 1, top));
        // A price with a whole exponent: 3 : 2,000 that keeps 6,000, an ask
        // at 512 * 2 = 1,024. One atom is paid 2,000 - 1,500 and leaves
        // 4 : 1,500 = 375, under it; at 3 : 4,200 that keeps 12,600 it
        // leaves 4 : 3,150 = 787.5, under it too; at 3 : 6,000 that keeps
        // 18,000 it leaves 4 : 4,500 = 1,125: within.
        let whole = Price { m: 512, x: 1 };
        assert!(!sell_leg_within(3, 2000, 6000, whole));
        assert!(!sell_leg_within(3, 4200, 12_600, whole));
        assert!(sell_leg_within(3, 6000, 18_000, whole));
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
    }
}
