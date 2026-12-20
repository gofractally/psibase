//! The numbers of actions.md section 1, exact, in integers.
//!
//! ROUNDING, in one place (TS 1, 9; actions.md N3 to N5, rules 4, 5):
//! - what a taker PAYS is rounded up (`quote_ceil`, the pool's `dy` of a
//!   buy, `fee`); what a taker RECEIVES is rounded down (`quote_floor`,
//!   the pool's `dy` of a sell);
//! - a maker's shares of a level, its `remaining` and its `earned` are
//!   rounded down;
//! - entering the pool pays rounded up, leaving it receives rounded down;
//! - a resting price is rounded BACK, away from the market: a buy down,
//!   a sell up (N3).
//!
//! `lo(...)` marks the places a planted fault may bend (crate::fault).

use crate::fault::{Fault, Faults};
use crate::wide::{w, W};

pub const GRID_BITS: u32 = 10;
pub const M_MIN: u16 = 1 << (GRID_BITS - 1);
pub const M_MAX: u16 = (1 << GRID_BITS) - 1;
pub const X_MIN: i8 = -64;
pub const X_MAX: i8 = 64;
/// N6: no reserve is ever empty: one atom of each token is the least a pool
/// holds. No policy is in it. The last atom of the base has no price (a buy
/// of `dx` costs `Y * dx / (X - dx)`), a sell's proceeds are under `Y` by
/// their own formula, and leaving is refused where it would empty a reserve.
pub const MIN_RESERVE: u64 = 1;
pub const CANCEL_ALL_MAX: usize = 32;
/// Rule 7b: how many of the sender's orders of the market `cancelAll` examines (twice what
/// it may cancel), in the order of their ids. One row more is read to answer `more`.
pub const CANCEL_ALL_EXAMINED: usize = 2 * CANCEL_ALL_MAX;
pub const MAX_FEE_PPM: u32 = 100_000;
pub const MAX_LEVELS_DEFAULT: u32 = 32;
pub const MAX_LEVELS_MOST: u32 = 1024;
/// TS A4: a generation with `S > R * SHARE_RATIO` is closed before it is joined.
pub const SHARE_RATIO: u128 = 65536;
/// TS A4: shares are below this.
pub const SHARE_LIMIT: u128 = 1 << 127;

pub const BUY: u8 = 0;
pub const SELL: u8 = 1;
pub const BID: u8 = 0;
pub const ASK: u8 = 1;

/// `m * 2^x` quote atoms per base atom (N1).
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub struct Price {
    pub m: u16,
    pub x: i8,
}

const PER_X: u32 = (M_MAX - M_MIN) as u32 + 1;
/// How many prices the grid has.
pub const PRICES: u32 = PER_X * (X_MAX as i32 - X_MIN as i32 + 1) as u32;

impl Price {
    pub fn valid(self) -> bool {
        self.m >= M_MIN && self.m <= M_MAX && self.x >= X_MIN && self.x <= X_MAX
    }
    /// Orders prices by value (N1).
    pub fn rank(self) -> u32 {
        (((self.x as i32 + 64) as u32) << 16) | self.m as u32
    }
    pub fn from_rank(rank: u32) -> Price {
        Price {
            m: rank as u16,
            x: ((rank >> 16) as i32 - 64) as i8,
        }
    }
    /// The price's place on the grid, 0 the smallest.
    pub fn index(self) -> u32 {
        (self.x as i32 - X_MIN as i32) as u32 * PER_X + (self.m - M_MIN) as u32
    }
    pub fn at(index: u32) -> Price {
        Price {
            m: M_MIN + (index % PER_X) as u16,
            x: ((index / PER_X) as i32 + X_MIN as i32) as i8,
        }
    }
    /// The value times `2^64`: an integer for every price.
    pub fn scaled(self) -> W {
        w(self.m as u64).shl((self.x as i32 + 64) as u32)
    }
}

/// An exact price `quote / base` (N2).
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

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Pair {
    pub base: u64,
    pub quote: u64,
}

/// A bound on the pool's price after a leg.
#[derive(Clone, Copy, Debug)]
pub enum Bound {
    Price(Price),
    Ratio(Ratio),
}

/// `value(p) <=> l`, exact (N2).
pub fn cmp_price_ratio(p: Price, l: Ratio, _f: Faults) -> core::cmp::Ordering {
    p.scaled().mul(w(l.base)).cmp(&w(l.quote).shl(64))
}

/// N2: a price is within a buy limit when it is at most the limit, within a
/// sell limit when at least.
pub fn within(side: u8, p: Price, l: Ratio, f: Faults) -> bool {
    let c = cmp_price_ratio(p, l, f);
    if side == BUY {
        c.is_le()
    } else {
        c.is_ge()
    }
}

/// N3: the largest price at most a buy limit, the smallest at least a sell
/// limit; none: `bad price`.
pub fn back(side: u8, l: Ratio, f: Faults) -> Option<Price> {
    let exact = back_exact(side, l, f);
    if f.has(Fault::BackNearest) {
        return nearest(l, f).or(exact);
    }
    exact
}

fn back_exact(side: u8, l: Ratio, f: Faults) -> Option<Price> {
    // The number of prices at most (buy) or below (sell) the limit.
    let (mut lo, mut hi) = (0u32, PRICES);
    while lo < hi {
        let mid = (lo + hi) / 2;
        let c = cmp_price_ratio(Price::at(mid), l, f);
        let under = if side == BUY { c.is_le() } else { c.is_lt() };
        if under {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    if side == BUY {
        lo.checked_sub(1).map(Price::at)
    } else if lo < PRICES {
        Some(Price::at(lo))
    } else {
        None
    }
}

/// The grid price nearest a limit, whichever side it is on (what N3 is NOT;
/// used only by planted faults).
pub fn nearest(l: Ratio, f: Faults) -> Option<Price> {
    let none = f.without(Fault::BackNearest);
    match (back_exact(BUY, l, none), back_exact(SELL, l, none)) {
        (Some(a), Some(b)) => {
            // b - l < l - a, that is a + b < 2 l.
            let sum = a.scaled().add(b.scaled()).mul(w(l.base));
            Some(if sum < w(l.quote).shl(65) { b } else { a })
        }
        (a, b) => a.or(b),
    }
}

/// `floor(d * m * 2^x)`, exact.
pub fn quote_floor_wide(d: u64, p: Price) -> W {
    w(d).mul(p.scaled()).shr(64)
}

/// `ceil(d * m * 2^x)`, exact.
pub fn quote_ceil_wide(d: u64, p: Price) -> W {
    w(d).mul(p.scaled()).add(w(u64::MAX)).shr(64)
}

/// As an amount: nothing when it does not fit `u64` (`overflow`).
pub fn quote_floor(d: u64, p: Price) -> Option<u64> {
    quote_floor_wide(d, p).to_u64()
}

pub fn quote_ceil(d: u64, p: Price) -> Option<u64> {
    quote_ceil_wide(d, p).to_u64()
}

/// `ceil(d * L.quote / L.base)`: what `d` base costs at most at a limit.
pub fn ratio_ceil(d: u64, l: Ratio) -> u128 {
    let p = d as u128 * l.quote as u128;
    p / l.base as u128 + (p % l.base as u128 != 0) as u128
}

/// N4: `ceil(a * fee_ppm / 1000000)`.
pub fn fee(a: u64, ppm: u32) -> u64 {
    ((a as u128 * ppm as u128 + 999_999) / 1_000_000) as u64
}

/// `10^bp`; saturating far above any amount.
pub fn pow10(bp: u8) -> u128 {
    10u128.checked_pow(bp as u32).unwrap_or(u128::MAX)
}

/// N5: the smallest order at a price, base atoms.
pub fn min_base(p: Price, bp: u8) -> u128 {
    let unit = pow10(bp);
    (unit / p.m as u128 + (unit % p.m as u128 != 0) as u128).max(1)
}

/// N5: whether `b` base atoms at `p` is too small an order.
pub fn too_small(b: u64, p: Price, bp: u8, f: Faults) -> bool {
    if f.has(Fault::MinInAtoms) {
        // PLANTED: Trade's constant, in atoms of the base.
        return b < 10_000;
    }
    (b as u128) < min_base(p, bp) || quote_floor_wide(b, p).is_zero()
}

/// A printed price (lists 13, 14): `m * 2^x` quote atoms per base atom,
/// NORMALISED: `2^31 <= m < 2^32`. Two prices compare by `x`, then `m`, and
/// equal prices are equal bytes. A grid price is exact in it; a pool's
/// price `Y / X` is taken DOWN to it (`of_pool`), so it is under the pool's
/// by less than one part in `2^31`.
///
/// The exponent: a grid price `(m, x)` has `x - 22`, from -86 to 42; a pool
/// of u64 reserves lies from `2^-64` to under `2^64`, so its `x` is from
/// -95 to 32. An i8 holds both.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Px {
    pub m: u32,
    pub x: i8,
}

impl PartialOrd for Px {
    fn partial_cmp(&self, o: &Px) -> Option<core::cmp::Ordering> {
        Some(self.cmp(o))
    }
}

impl Ord for Px {
    fn cmp(&self, o: &Px) -> core::cmp::Ordering {
        (self.x, self.m).cmp(&(o.x, o.m))
    }
}

impl Px {
    /// The largest `Px` not above `quote / base`. `None` when either is 0.
    /// The one function for the model, the service and the plugin.
    pub fn floor(quote: u64, base: u64) -> Option<Px> {
        if quote == 0 || base == 0 {
            return None;
        }
        let bits = |v: u64| 64 - v.leading_zeros() as i32;
        // 2^(e-1) < quote / base < 2^(e+1): the top bit of the answer is
        // bit `e` or bit `e - 1`.
        let e = bits(quote) - bits(base);
        let at = |e: i32| -> u128 {
            // floor(quote / base / 2^(e - 31)), exactly.
            let k = 31 - e;
            if k >= 0 {
                ((quote as u128) << k) / base as u128
            } else {
                ((quote >> -k) / base) as u128
            }
        };
        let (m, e) = if at(e) >= 1 << 31 {
            (at(e), e)
        } else {
            (at(e - 1), e - 1)
        };
        debug_assert!(m >= 1 << 31 && m < 1 << 32);
        Some(Px {
            m: m as u32,
            x: (e - 31) as i8,
        })
    }
    /// A pool's price, reserves `x` of the base and `y` of the quote, taken
    /// down. Both are at least 1 in every pool there is (N6).
    pub fn of_pool(x: u64, y: u64) -> Px {
        Px::floor(y, x).unwrap_or(Px { m: 0, x: 0 })
    }
    /// A grid price, exact: its 10-bit mantissa shifted up.
    pub fn of_grid(p: Price) -> Px {
        let up = 32 - GRID_BITS;
        Px {
            m: (p.m as u32) << up,
            x: (p.x as i32 - up as i32) as i8,
        }
    }
}

/// `floor(r / price)`: the most base `r` quote atoms buy at `p`, held to `u64`.
pub fn max_base(r: u64, p: Price) -> u64 {
    w(r).shl(64)
        .div_floor(p.scaled())
        .to_u64()
        .unwrap_or(u64::MAX)
}

/// TS G1: a bid level can buy when what it buys is paid at least one atom.
pub fn can_buy(r: u64, p: Price) -> bool {
    !quote_floor_wide(max_base(r, p), p).is_zero()
}

/// The shares an order of `amount` gets in a generation `(r, s)`, `r > 0`.
pub fn shares_for(amount: u64, r: u64, s: u128, f: Faults) -> Option<u128> {
    if f.has(Fault::Product128) {
        // PLANTED: the product kept to 128 bits.
        return Some((amount as u128).wrapping_mul(s) / r as u128);
    }
    if f.has(Fault::JoinRoundsUp) {
        // PLANTED: ceil.
        return w(amount).mul(w(s)).div_ceil(w(r)).to_u128();
    }
    w(amount).mul(w(s)).div_floor(w(r)).to_u128()
}

/// `floor(s * r / total)`: at most `r`.
pub fn remaining(s: u128, r: u64, total: u128) -> u64 {
    if total == 0 {
        return 0;
    }
    w(s).mul(w(r))
        .div_floor(w(total))
        .to_u64()
        .expect("remaining is at most r")
}

/// `floor(s * (acc - acc0) / 2^64)`; nothing when it does not fit `u64`.
pub fn earned(s: u128, acc: u128, acc0: u128) -> Option<u64> {
    w(s).mul(w(acc - acc0)).shr(64).to_u64()
}

/// What a fill of `paid` adds to a level's `acc`: `floor(paid * 2^64 / S)`.
pub fn acc_step(paid: u64, total: u128) -> u128 {
    ((paid as u128) << 64) / total
}

/// The largest `v` in `0..=hi` with `ok(v)`, where `ok` never turns true
/// again once false; 0 when `ok(0)` is false.
pub fn largest(hi: u64, ok: impl Fn(u64) -> bool) -> u64 {
    if hi == 0 || ok(hi) {
        return hi;
    }
    if !ok(0) {
        return 0;
    }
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

/// A buy of `dx` from the pool `(x, y)` costs `ceil(y * dx / (x - dx))`, `dx < x`.
pub fn buy_cost(x: u64, y: u64, dx: u64, f: Faults) -> u128 {
    let p = y as u128 * dx as u128;
    let d = (x - dx) as u128;
    if f.has(Fault::PoolBuyRoundsDown) {
        return p / d;
    }
    p / d + (p % d != 0) as u128
}

/// A sell of `dx` into the pool `(x, y)` pays `floor(y * dx / (x + dx))`:
/// under `y` whatever `dx` is, so a sell never empties the quote (N6).
pub fn sell_proceeds(x: u64, y: u64, dx: u64, f: Faults) -> u64 {
    let p = y as u128 * dx as u128;
    let d = x as u128 + dx as u128;
    if d == 0 {
        // Nothing sold into a base reserve that only a planted fault empties.
        return 0;
    }
    if f.has(Fault::PoolSellRoundsUp) {
        return (p / d + (p % d != 0) as u128) as u64;
    }
    (p / d) as u64
}

/// After a buy of `dx` the pool is not dearer than the bound (TS 9, rule 9).
pub fn buy_within(x: u64, y: u64, dx: u64, b: Bound, f: Faults) -> bool {
    let after_y = w(y as u128 + buy_cost(x, y, dx, f));
    let after_x = w(x - dx);
    match b {
        // quote_floor(X - dx, B) >= Y + dy
        Bound::Price(p) => after_x.mul(p.scaled()) >= after_y.shl(64),
        Bound::Ratio(l) => {
            if f.has(Fault::BoundByDivision) {
                // PLANTED: two divisions instead of the cross-multiplication.
                return after_y.div_floor(after_x) <= w(l.quote / l.base);
            }
            after_y.mul(w(l.base)) <= after_x.mul(w(l.quote))
        }
    }
}

/// After a sell of `dx` the pool is not cheaper than the bound.
pub fn sell_within(x: u64, y: u64, dx: u64, b: Bound, f: Faults) -> bool {
    let after_y = w(y - sell_proceeds(x, y, dx, f));
    let after_x = w(x as u128 + dx as u128);
    match b {
        // quote_ceil(X + dx, B) <= Y - dy
        Bound::Price(p) => after_x.mul(p.scaled()) <= after_y.shl(64),
        Bound::Ratio(l) => after_y.mul(w(l.base)) >= after_x.mul(w(l.quote)),
    }
}

/// The pool leg of a buy: the largest `dx <= cap`, `dx <= x - 1` (N6: the
/// pool's last atom is not for sale), after which the pool is within every
/// bound and `more(dx, dy)` holds.
pub fn buy_pool_leg(
    x: u64,
    y: u64,
    cap: u64,
    bounds: &[Bound],
    f: Faults,
    more: impl Fn(u64, u128) -> bool,
) -> u64 {
    let room = x.saturating_sub(MIN_RESERVE).min(cap);
    largest(room, |dx| {
        bounds.iter().all(|b| buy_within(x, y, dx, *b, f)) && more(dx, buy_cost(x, y, dx, f))
    })
}

/// The pool leg of a sell: the largest `dx <= cap` that leaves the pool
/// within every bound, and `more(dx, dy)`. N6 asks nothing of it: what a
/// sell is paid is under `y`.
pub fn sell_pool_leg(
    x: u64,
    y: u64,
    cap: u64,
    bounds: &[Bound],
    f: Faults,
    more: impl Fn(u64, u64) -> bool,
) -> u64 {
    let room = cap.min(u64::MAX - x);
    largest(room, |dx| {
        bounds.iter().all(|b| sell_within(x, y, dx, *b, f)) && more(dx, sell_proceeds(x, y, dx, f))
    })
}

/// TS A2: a bid at `p` crosses the pool when a buy of one atom bounded by
/// `p` is possible.
pub fn bid_crosses_pool(x: u64, y: u64, p: Price, f: Faults) -> bool {
    x > MIN_RESERVE && buy_within(x, y, 1, Bound::Price(p), f)
}

/// TS A2: an ask at `p` crosses the pool when a sell of one atom bounded by
/// `p` is possible.
pub fn ask_crosses_pool(x: u64, y: u64, p: Price, f: Faults) -> bool {
    if x == u64::MAX {
        return false;
    }
    sell_within(x, y, 1, Bound::Price(p), f)
}

/// `ceil(a * b / d)`, three amounts.
pub fn mul_div_ceil(a: u64, b: u64, d: u64) -> u128 {
    let p = a as u128 * b as u128;
    p / d as u128 + (p % d as u128 != 0) as u128
}

pub fn mul_div_floor(a: u64, b: u64, d: u64) -> u128 {
    a as u128 * b as u128 / d as u128
}
