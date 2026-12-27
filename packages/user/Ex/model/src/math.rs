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
/// THE LEAST TAKE (point 6, (b)): the configuration's figure as a fresh
/// service has it, in atoms of the token a take pays with. The tested
/// model's sweeps run at this number (its `min_trade`); its own comment
/// says the amount is not set, so here it is a figure of the
/// configuration (`setMinTake`), not a constant of the rules.
pub const MIN_TAKE_DEFAULT: u64 = 10_000;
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

/// A million: the whole of which `fee_ppm` is the part.
pub const PPM: u128 = 1_000_000;

/// N4: the fee of a part of a take of which `a` atoms reach the pool or
/// the makers: `ceil(a * fee_ppm / (1000000 - fee_ppm))`. It is the part
/// `fee_ppm` of what the taker HANDS OVER for that part, fee included
/// (the tested model's `split`), not of `a`. `fee_ppm` is under a million
/// (`bad fee` holds it to 100,000), so the answer is under `a`.
pub fn fee(a: u64, ppm: u32, f: Faults) -> u64 {
    if f.has(Fault::FeeOnTop) {
        // PLANTED: the part of the net amount, on top.
        return ((a as u128 * ppm as u128 + PPM - 1) / PPM) as u64;
    }
    let rest = PPM - ppm as u128;
    ((a as u128 * ppm as u128 + rest - 1) / rest) as u64
}

/// `10^bp`; saturating far above any amount.
pub fn pow10(bp: u8) -> u128 {
    10u128.checked_pow(bp as u32).unwrap_or(u128::MAX)
}

/// The least a take may hand over, in atoms of the token it pays with
/// and of that token's `precision`: `max(1, figure)` atoms, held to ONE
/// WHOLE TOKEN, so that a coarse token is not held to 10,000 whole
/// tokens (a token with no decimals: one atom, which every take that
/// trades hands over).
pub fn least_take(figure: u64, precision: u8, f: Faults) -> u64 {
    if f.has(Fault::LeastTakeNoTokenBound) {
        // PLANTED: the figure as it is.
        return figure.max(1);
    }
    (figure.max(1) as u128).min(pow10(precision)) as u64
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

/// `ceil(r / price)`: the base that buys ALL of `r` quote atoms at `p`.
/// Nothing when it does not fit a `u64` (nobody can hand that much over).
pub fn all_base(r: u64, p: Price) -> Option<u64> {
    w(r).shl(64).div_ceil(p.scaled()).to_u64()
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
/// is under `r`.
pub fn bid_leg(r: u64, p: Price, left: u64) -> (u64, u64) {
    match all_base(r, p) {
        Some(all) if left >= all => (all, r),
        _ => (left, quote_floor(left, p).expect("under r")),
    }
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
/// entry and exit. A trade does not change it. After a leg the reserve that
/// was computed is `ceil(k / the other)`: rounded up, the pool's favour, and
/// because `k` is kept the atom one leg rounds is given back by the next.
/// So `x * y >= k` always, and `y = ceil(k / x)` after any leg.
///
/// A buy of `dx` from the pool `(x, y)` costs `ceil(k / (x - dx)) - y`,
/// `dx < x`, AND AT LEAST ONE ATOM. Where the pool holds more than `k`
/// asks (an earlier leg's rounding), a small buy would cost nothing by the
/// formula: the least anybody can hand over is one atom (the tested model
/// has no trade that hands nothing), and it buys `dx`, not more.
pub fn buy_cost(x: u64, y: u64, k: u128, dx: u64, f: Faults) -> u128 {
    if dx == 0 {
        return 0;
    }
    if f.has(Fault::LegFromReserves) {
        // PLANTED: priced from the reserves as they stand.
        return ceil_div(y as u128 * dx as u128, (x - dx) as u128);
    }
    let d = (x - dx) as u128;
    let after = if f.has(Fault::PoolBuyRoundsDown) {
        k / d
    } else {
        ceil_div(k, d)
    };
    if f.has(Fault::FreeLeg) {
        // PLANTED: a leg inside the pool's rounding costs nothing.
        return after.saturating_sub(y as u128);
    }
    after.saturating_sub(y as u128).max(1)
}

/// A sell of `dx` into the pool `(x, y)` pays `y - min(ceil(k / (x + dx)), y)`:
/// under `y` whatever `dx` is, so a sell never empties the quote (N6).
pub fn sell_proceeds(x: u64, y: u64, k: u128, dx: u64, f: Faults) -> u64 {
    let d = x as u128 + dx as u128;
    if d == 0 {
        // Nothing sold into a base reserve that only a planted fault empties.
        return 0;
    }
    if f.has(Fault::LegFromReserves) {
        // PLANTED: priced from the reserves as they stand.
        return (y as u128 * dx as u128 / d) as u64;
    }
    let after = if f.has(Fault::PoolSellRoundsUp) {
        k / d
    } else {
        ceil_div(k, d)
    };
    y - after.min(y as u128) as u64
}

/// THE HAND-OVER (point 6, 4; the tested model's `v_lim`). The pool's base
/// reserve at and under which the pool is dearer than an ASK at `p`:
/// `isqrt(floor(k / p)) + 1`. A buy's pool leg before that ask ends where
/// the base reserve would reach it; with the reserve not above it the ask
/// is taken first. Nothing: over every reserve there can be.
pub fn base_limit(k: u128, p: Price) -> Option<u128> {
    let q = w(k).shl(64).div_floor(p.scaled()).to_u128()?;
    Some(isqrt(q) as u128 + 1)
}

/// The pool's quote reserve at and under which the pool is dearer than a
/// BID at `p`: `isqrt(floor(k * p)) + 1`.
pub fn quote_limit(k: u128, p: Price) -> Option<u128> {
    let q = w(k).mul(p.scaled()).shr(64).to_u128()?;
    Some(isqrt(q) as u128 + 1)
}

/// The most base a buy's pool leg may take before an ask at `p`.
pub fn buy_room(x: u64, k: u128, p: Price, f: Faults) -> u64 {
    let Some(limit) = base_limit(k, p) else {
        return 0;
    };
    let off = f.has(Fault::HandOverOff) as u128;
    (x as u128).saturating_sub(limit - off) as u64
}

/// The most base a sell's pool leg may hand in before a bid at `p`: up to
/// the base reserve `ceil(k / limit)`, and nothing unless the quote
/// reserve is above the limit.
pub fn sell_room(x: u64, y: u64, k: u128, p: Price, f: Faults) -> u64 {
    let Some(limit) = quote_limit(k, p) else {
        return 0;
    };
    if y as u128 <= limit {
        return 0;
    }
    let off = f.has(Fault::HandOverOff) as u128;
    let target = ceil_div(k, limit) + off;
    target.saturating_sub(x as u128).min(u64::MAX as u128) as u64
}

/// WITH NO BID AHEAD the limit is the pool's last quote atom (the tested
/// model's `v_lim` of 1 where no order rests): a sell's pool leg hands in
/// base up to the reserve `k`, where the pool is down to that atom, and
/// nothing when it already is. Base past it would be paid nothing more.
/// (The same for a buy is N6: the pool's last base atom is not for sale.)
pub fn sell_last_room(x: u64, y: u64, k: u128, f: Faults) -> u64 {
    if f.has(Fault::SellPastLastAtom) {
        // PLANTED: all the base offered goes in.
        return u64::MAX;
    }
    if y <= MIN_RESERVE {
        return 0;
    }
    k.saturating_sub(x as u128).min(u64::MAX as u128) as u64
}

/// THE TAKE'S OWN BOUND, one writing for a limit that is a Ratio and for a
/// price of the grid. After a buy of `dx` the pool, AS ITS RESERVES THEN
/// STAND, is not dearer than `quote / base`: `(Y + dy) * base <= (X - dx) *
/// quote`, `dy` what the leg costs ([`buy_cost`]).
fn buy_leaves_within(x: u64, y: u64, k: u128, dx: u64, (quote, base): (W, W), f: Faults) -> bool {
    let after_y = w(y as u128 + buy_cost(x, y, k, dx, f));
    let after_x = w(x - dx);
    after_y.mul(base) <= after_x.mul(quote)
}

/// The same for a sell: after it the pool is not cheaper than `quote /
/// base`: `(Y - dy) * base >= (X + dx) * quote`, `dy` what the leg is paid
/// ([`sell_proceeds`]).
fn sell_leaves_within(x: u64, y: u64, k: u128, dx: u64, (quote, base): (W, W), f: Faults) -> bool {
    let after_y = w(y - sell_proceeds(x, y, k, dx, f));
    let after_x = w(x as u128 + dx as u128);
    after_y.mul(base) >= after_x.mul(quote)
}

/// A price of the grid as the two sides of that comparison: its value times
/// `2^64`, over `2^64`.
fn price_sides(p: Price) -> (W, W) {
    (p.scaled(), w(1u64).shl(64))
}

/// After a buy of `dx` the pool, as its reserves then stand, is not dearer
/// than the taker's own worst price (rule 9; ours: the tested model has no
/// such bound).
pub fn buy_within(x: u64, y: u64, k: u128, dx: u64, l: Ratio, f: Faults) -> bool {
    if f.has(Fault::BoundByDivision) {
        // PLANTED: two divisions instead of the cross-multiplication.
        let after_y = w(y as u128 + buy_cost(x, y, k, dx, f));
        return after_y.div_floor(w(x - dx)) <= w(l.quote / l.base);
    }
    buy_leaves_within(x, y, k, dx, (w(l.quote), w(l.base)), f)
}

/// After a sell of `dx` the pool is not cheaper than the taker's worst price.
pub fn sell_within(x: u64, y: u64, k: u128, dx: u64, l: Ratio, f: Faults) -> bool {
    sell_leaves_within(x, y, k, dx, (w(l.quote), w(l.base)), f)
}

/// WOULD THE TAKE MAKE A POOL LEG WITHIN `p`? (TS A2: "a buy of ONE base atom
/// from the pool bounded by `P` would be possible".) On the reserves as they
/// stand, the least a buy takes is one base atom: it is not the pool's last
/// (N6), and after it the pool is not dearer than the grid price `p`. This
/// is the take's own bound ([`buy_within`]) at that price, so a take that the
/// order's own limit ended in the pool leaves it untrue at every price
/// scale. Post only asks it alone; rule 6 asks it of a REMAINDER beside the
/// hand-over's test ([`bid_crosses_pool`]).
pub fn buy_leg_within(x: u64, y: u64, k: u128, p: Price, f: Faults) -> bool {
    if f.has(Fault::LegWithinNever) {
        // PLANTED: no leg is ever within a price.
        return false;
    }
    if x <= MIN_RESERVE {
        // PLANTED (LegWithinLastAtom): the pool's last base atom counts.
        return f.has(Fault::LegWithinLastAtom);
    }
    // PLANTED (LegWithinByPriceNow): judged with no atom at all, by the pool as it stands.
    let dx = !f.has(Fault::LegWithinByPriceNow) as u64;
    buy_leaves_within(x, y, k, dx, price_sides(p), f)
}

/// The fewest base atoms a sell is paid anything for: those that take the
/// base reserve to `ceil(k / (Y - 1))`, where the pool gives its first quote
/// atom, and one where it holds more than `k` asks. Nothing where the pool
/// is at its last quote atom, or the reserve would pass a `u64`. (Where a
/// base atom is worth less than a quote atom this is many atoms: a leg of
/// fewer would be paid nothing and is not made, H2.)
pub fn least_paid_sale(x: u64, y: u64, k: u128, f: Faults) -> Option<u64> {
    if f.has(Fault::SellLegWithinOneAtom) {
        // PLANTED: one base atom, whether or not the pool pays for it.
        return Some(1);
    }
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
pub fn sell_leg_within(x: u64, y: u64, k: u128, p: Price, f: Faults) -> bool {
    if f.has(Fault::LegWithinNever) {
        return false;
    }
    let dx = if f.has(Fault::LegWithinByPriceNow) {
        0
    } else {
        match least_paid_sale(x, y, k, f) {
            Some(dx) => dx,
            None => return false,
        }
    };
    sell_leaves_within(x, y, k, dx, price_sides(p), f)
}

/// The pool leg of a buy: the largest `dx <= cap`, `dx <= x - 1` (N6: the
/// pool's last atom is not for sale), that ends before the level (a
/// `Bound::Price`, the hand-over) and leaves the pool within the taker's
/// worst price (a `Bound::Ratio`), and for which `more(dx, dy)` holds.
pub fn buy_pool_leg(
    x: u64,
    y: u64,
    k: u128,
    cap: u64,
    bounds: &[Bound],
    f: Faults,
    more: impl Fn(u64, u128) -> bool,
) -> u64 {
    let mut room = x.saturating_sub(MIN_RESERVE).min(cap);
    for b in bounds {
        if let Bound::Price(p) = b {
            room = room.min(buy_room(x, k, *p, f));
        }
    }
    largest(room, |dx| {
        bounds.iter().all(|b| match b {
            Bound::Ratio(l) => buy_within(x, y, k, dx, *l, f),
            Bound::Price(_) => true,
        }) && more(dx, buy_cost(x, y, k, dx, f))
    })
}

/// The pool leg of a sell: the largest `dx <= cap` that ends before the
/// level, or with no level before the pool's last quote atom
/// ([`sell_last_room`]), and leaves the pool within the taker's worst
/// price, and `more(dx, dy)`.
pub fn sell_pool_leg(
    x: u64,
    y: u64,
    k: u128,
    cap: u64,
    bounds: &[Bound],
    f: Faults,
    more: impl Fn(u64, u64) -> bool,
) -> u64 {
    let mut room = cap.min(u64::MAX - x).min(sell_last_room(x, y, k, f));
    for b in bounds {
        if let Bound::Price(p) = b {
            room = room.min(sell_room(x, y, k, *p, f));
        }
    }
    largest(room, |dx| {
        bounds.iter().all(|b| match b {
            Bound::Ratio(l) => sell_within(x, y, k, dx, *l, f),
            Bound::Price(_) => true,
        }) && more(dx, sell_proceeds(x, y, k, dx, f))
    })
}

/// THE HAND-OVER'S ROOM for one atom: a buy's pool leg of one atom before an
/// ask at `p` is possible (the same test as the hand-over). Rule 6 asks it
/// of a REMAINDER, as the first half of its test ([`buy_leg_within`] is the
/// second). Post only asked it alone until 2026-12-21 and asks only the
/// second now.
pub fn bid_crosses_pool(x: u64, k: u128, p: Price, f: Faults) -> bool {
    x > MIN_RESERVE && buy_room(x, k, p, f) > 0
}

/// The same for an ask: a sell's pool leg of one atom before a bid at `p` is
/// possible. The first half of a remainder's test ([`sell_leg_within`] is
/// the second).
pub fn ask_crosses_pool(x: u64, y: u64, k: u128, p: Price, f: Faults) -> bool {
    if x == u64::MAX {
        return false;
    }
    sell_room(x, y, k, p, f) > 0
}

/// `ceil(a * b / d)`, three amounts.
pub fn mul_div_ceil(a: u64, b: u64, d: u64) -> u128 {
    let p = a as u128 * b as u128;
    p / d as u128 + (p % d as u128 != 0) as u128
}

pub fn mul_div_floor(a: u64, b: u64, d: u64) -> u128 {
    a as u128 * b as u128 / d as u128
}
