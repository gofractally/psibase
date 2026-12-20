//! STAGE 2's DEBT, THE FIGURES (`actions-2.md` C3, C4, M2, M3, rule 15 and
//! the weakest index): pure functions of numbers, written here from the
//! text. The steps of an action that use them are `rules/debt.rs`.
//!
//! Every product is exact: the wide integer is the model crate's
//! (`ex_model::wide`), one copy for the model and the service, as the
//! exit queue's is.

use crate::math::{Price, Ratio};
use crate::params::{MarginParams, YEAR};
use ex_model::wide::{w, W};

const PPM: u64 = 1_000_000;

/// `p` times `2^64`: an integer for every grid price.
pub fn scaled(p: Price) -> W {
    w(p.m as u64).shl((p.x as i32 + 64) as u32)
}

/// C4: `(I, icarry)` for `dt` seconds of a debt `sd` at `rate` ppm a
/// year: `SD * rate * min(dt, accrue_max) + icarry` over `YEAR * PPM`;
/// what the division leaves is carried.
pub fn interest(sd: u64, rate: u32, dt: u32, accrue_max: u32, icarry: u64) -> (u64, u64) {
    let num = w(sd).mul(w(rate)).mul(w(dt.min(accrue_max))).add(w(icarry));
    let (i, carry) = num.divrem(w(YEAR as u128 * PPM as u128));
    (i.to_u64().unwrap_or(u64::MAX), carry.to_u64().unwrap_or(0))
}

/// THE DEBT LIMIT'S ONE READING (19 Dec, ruling C (3)): what is lent of a
/// token is measured against WHAT THE POOL CAN SELL of it, its reserve
/// above its floor: `SD[t] * 1,000,000 <= debt_limit_ppm * (R[t] -
/// floor[t])`. This is that `R[t] - floor[t]` (0 at or under the floor).
/// Read alike by 9m's borrow (M4 (d)), the exit slice's cut (C5) and C3's
/// "at its limit".
pub fn sellable(r: u64, floor: u64) -> u64 {
    r.saturating_sub(floor)
}

/// The floor of the pool's reserve of the token at `t` (0: base, `MINX`
/// by the base's precision; 1: quote, `MINY`).
pub fn floor_of(bp: u8, t: usize) -> u64 {
    if t == 0 {
        crate::math::minx(bp)
    } else {
        crate::math::MINY
    }
}

/// C3: one step of the rate. `sd`, `r`: the debt and the pool's reserve
/// of the token; `can_sell`: that reserve above its floor ([`sellable`]).
/// At the debt limit (of what the pool can sell), or under a notice (2e):
/// up by `rate_max_up_ppm`. Else by `rate_gain_ppm * (u - target) /
/// target`, `u = floor(SD * PPM / R)` (the utilisation reads the whole
/// reserve), signed and toward zero, within `[-rate_max_down_ppm,
/// rate_max_up_ppm]`. The result within `[rate_floor_ppm,
/// rate_ceiling_ppm]`.
pub fn rate_step(
    rate: u32,
    sd: u64,
    r: u64,
    can_sell: u64,
    p: &MarginParams,
    noticed: bool,
) -> u32 {
    let at_limit = sd > 0 && sd as u128 * PPM as u128 >= p.debtLimitPpm as u128 * can_sell as u128;
    let dev: i128 = if at_limit || noticed {
        p.rateMaxUpPpm as i128
    } else {
        let u = (sd as u128 * PPM as u128 / r.max(1) as u128) as i128;
        let target = p.utilTargetPpm.max(1) as i128;
        (p.rateGainPpm as i128 * (u - target) / target)
            .clamp(-(p.rateMaxDownPpm as i128), p.rateMaxUpPpm as i128)
    };
    let next = rate as i128 + rate as i128 * dev / PPM as i128;
    next.clamp(p.rateFloorPpm as i128, p.rateCeilingPpm as i128) as u32
}

/// C3: the rate and `stepped` after every whole `rate_period` from
/// `stepped` to `now`, at most `rate_steps_max` of them; had more passed,
/// `stepped = now` after the last. A step's time is the end of its period.
pub fn rate_after(
    mut rate: u32,
    mut stepped: u32,
    now: u32,
    sd: u64,
    r: u64,
    can_sell: u64,
    notice_until: u32,
    p: &MarginParams,
) -> (u32, u32) {
    let period = p.ratePeriod.max(1);
    let passed = now.saturating_sub(stepped) / period;
    for _ in 0..passed.min(p.rateStepsMax) {
        let at = stepped + period;
        rate = rate_step(rate, sd, r, can_sell, p, at < notice_until);
        stepped = at;
    }
    if passed > p.rateStepsMax {
        stepped = now;
    }
    (rate, stepped)
}

/// `debt = ceil(ds * SD / DS)`; 0 when `ds = 0`.
pub fn debt_of(ds: u128, sd: u64, total: u128) -> u64 {
    if ds == 0 || total == 0 {
        return 0;
    }
    w(ds)
        .mul(w(sd))
        .div_ceil(w(total))
        .to_u64()
        .unwrap_or(u64::MAX)
}

/// THE WEAKEST INDEX's key of a position owing a token:
/// `min(2^128 - 1, floor(held[c] * 2^96 / ds))`, the collateral a debt
/// share. Interest moves every debt alike, so the key changes only with
/// the position.
pub fn rkey(collateral: u64, ds: u128) -> u128 {
    w(collateral)
        .shl(96)
        .div_floor(w(ds.max(1)))
        .to_u128()
        .unwrap_or(u128::MAX)
}

/// Where a position stands in the weakest index: the place of the token
/// it owes (0 base, 1 quote; 2: it owes nothing) and its key there. (A
/// position owes at most one token, I7.)
pub fn weak_key(held: [u64; 2], ds: [u128; 2]) -> (u8, u128) {
    if ds[0] > 0 {
        (0, rkey(held[1], ds[0]))
    } else if ds[1] > 0 {
        (1, rkey(held[0], ds[1]))
    } else {
        (2, 0)
    }
}

/// 9m step 3: the debt shares of a borrow of `b` atoms: the first debt of
/// a token gets `b * 2^32`; after it `ceil(b * DS / SD)`, worked out
/// BEFORE `SD` is raised. None: beyond 128 bits.
pub fn borrow_shares(b: u64, sd: u64, total: u128) -> Option<u128> {
    if total == 0 {
        Some((b as u128) << 32)
    } else {
        w(b).mul(w(total)).div_ceil(w(sd.max(1))).to_u128()
    }
}

/// M2's figures for a repayment of `r` atoms by `ds` shares that owe
/// `owes`: the shares burnt (all of them when `r` pays the debt, else
/// `floor(ds * r / owes)`), and what `SD` falls by,
/// `floor(burnt * SD / DS)`. `r - drop` goes to the fee pot.
pub fn repay_figures(ds: u128, owes: u64, sd: u64, total: u128, r: u64) -> (u128, u64) {
    let burn = if r >= owes {
        ds
    } else {
        w(ds)
            .mul(w(r))
            .div_floor(w(owes.max(1)))
            .to_u128()
            .unwrap_or(ds)
            .min(ds)
    };
    let drop = w(burn)
        .mul(w(sd))
        .div_floor(w(total.max(1)))
        .to_u64()
        .unwrap_or(sd)
        .min(sd);
    (burn, drop)
}

/// WHAT M3 READS OF A MARKET for a token `t` (0 base, 1 quote): the
/// reference reserve `RR[t]`, `KR = RR[base] * RR[quote]`, `SD[t]`,
/// `FF = maintenance_margin_ppm + fee_ppm + penalty_ppm`, and the floor
/// of the pool's reserve of `t` (19 Dec, ruling C, reading (alpha)).
#[derive(Clone, Copy, Debug)]
pub struct Line {
    pub t: usize,
    pub rr: u64,
    pub kr: W,
    pub sd: u64,
    pub ff: u64,
    pub floor: u64,
}

impl Line {
    /// INSIDE with depth `b` (W's counted levels; 0 where nothing is
    /// lent by orders): `z = RR[t] + B - SD[t] >= floor[t]` (and over 0)
    /// and `C * z^2 * PPM >= D * KR * FF`. Nothing owed: inside.
    /// (19 Dec, ruling C, reading (alpha): what the pool is left of the
    /// token when every debt of it is covered must be something the pool
    /// can stand at, its floor; before: `z > 0`. The price `KR / z^2`
    /// stays the true one.)
    pub fn inside(&self, c: u64, d: u64, b: u128) -> bool {
        if d == 0 {
            return true;
        }
        let have = self.rr as u128 + b;
        if have <= self.sd as u128 || have - (self.sd as u128) < self.floor as u128 {
            return false;
        }
        let z = w(have - self.sd as u128);
        w(c).mul(z).mul(z).mul(w(PPM)) >= w(d).mul(self.kr).mul(w(self.ff))
    }
}

impl Line {
    /// Whether a position with collateral `c` owing `d` REACHES a level
    /// of the lender side of `t` at the price `p` (M3): a bid (t = quote)
    /// when `C * m * 2^x * PPM >= D * FF`, an ask (t = base) when
    /// `C * PPM >= D * m * 2^x * FF`.
    pub fn reaches(&self, c: u64, d: u64, p: Price) -> bool {
        if self.t == 1 {
            w(c).mul(scaled(p)).mul(w(PPM)) >= w(d).mul(w(self.ff)).shl(64)
        } else {
            w(c).mul(w(PPM)).shl(64) >= w(d).mul(scaled(p)).mul(w(self.ff))
        }
    }
}

// ----- lend orders (2e): C4's lenders' part, C6, W, L1 -------------------------

/// The place of the token a side's lenders offer, and whose debt they
/// stand behind: a bid offers quote (1), an ask base (0).
pub fn lent_token(side: u8) -> usize {
    if side == crate::math::BID {
        1
    } else {
        0
    }
}

/// The lender side of the token at `t`: bids for quote, asks for base.
pub fn lender_side(t: usize) -> u8 {
    if t == 1 {
        crate::math::BID
    } else {
        crate::math::ASK
    }
}

/// Whether a level of rank `rank` is NOT BEYOND the edge `edge` (0:
/// none): at it, or between it and the market.
pub fn not_beyond(side: u8, rank: u32, edge: u32) -> bool {
    edge != 0
        && if side == crate::math::BID {
            rank >= edge
        } else {
            rank <= edge
        }
}

/// C4: the lenders' part `IL` of an interest `i` charged on a debt that
/// stood at `sd0`: `floor(floor(I * (PPM - equity_cut_ppm) / PPM) *
/// min(LIN, SD) / SD)`; 0 when no lendable atom earns.
pub fn lenders_part(i: u64, equity_cut_ppm: u32, lin: u64, sd0: u64) -> u64 {
    if lin == 0 || sd0 == 0 {
        return 0;
    }
    let rest = w(i)
        .mul(w(PPM - (equity_cut_ppm as u64).min(PPM)))
        .div_floor(w(PPM));
    rest.mul(w(lin.min(sd0)))
        .div_floor(w(sd0))
        .to_u64()
        .unwrap_or(i)
}

/// C6: the pool's part at a level of price `p`: `max(0, RR[t] -
/// vlim(t, P))`, `vlim(quote, P) = ceil(sqrt(KR * P))`, `vlim(base, P) =
/// ceil(sqrt(KR / P))`, exact: `vlim` is the least `v` whose square is
/// not under the product. At most 64 trials.
pub fn pool_part(t: usize, rr: u64, kr: W, p: Price) -> u64 {
    let one = w(1u64).shl(64);
    let ok = |v: u64| {
        let sq = w(v).mul(w(v));
        if t == 1 {
            sq.mul(one) >= kr.mul(scaled(p))
        } else {
            sq.mul(scaled(p)) >= kr.mul(one)
        }
    };
    if !ok(rr) {
        return 0;
    }
    let (mut lo, mut hi) = (0u64, rr);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if ok(mid) {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    rr - lo
}

/// A generation's size for `shares` of its `S`: `floor(shares * R / S)`
/// (W's counted size with `SL`; the earning size with `SL - SN`).
pub fn size_of(shares: u128, r: u64, s: u128) -> u64 {
    if s == 0 {
        return 0;
    }
    w(shares)
        .mul(w(r))
        .div_floor(w(s))
        .to_u64()
        .unwrap_or(u64::MAX)
}

/// L2 and rule 16b: what ONE order of `sl` shares counts in `B`,
/// rounded up: `ceil(sl * R / S)`.
pub fn size_up(sl: u128, r: u64, s: u128) -> u128 {
    w(sl)
        .mul(w(r))
        .div_ceil(w(s.max(1)))
        .to_u128()
        .unwrap_or(u128::MAX)
}

/// L1: what a generation's `gacc` gains when it is settled: with `sf`
/// the shares that gave no notice, `floor((A - snapA) * floor(sf * R /
/// S) / sf)`; nothing while `sf = 0`, `S = 0` or `A` has not moved.
pub fn l1_gain(a: u128, snap_a: u128, sf: u128, r: u64, s: u128) -> u128 {
    if sf == 0 || s == 0 || a <= snap_a {
        return 0;
    }
    w(a - snap_a)
        .mul(w(sf).mul(w(r)).div_floor(w(s)))
        .div_floor(w(sf))
        .to_u128()
        .unwrap_or(u128::MAX)
}

/// An order's interest since `gacc0`: `floor(sl * (gacc - gacc0) / 2^64)`.
pub fn earned_q64(sl: u128, gacc: u128, gacc0: u128) -> u128 {
    w(sl)
        .mul(w(gacc.saturating_sub(gacc0)))
        .shr(64)
        .to_u128()
        .unwrap_or(u128::MAX)
}

/// M4 (a): collateral worth `creation_margin_ppm` of the debt at the
/// pool's price: `C * R[t] * PPM >= D * R[c] * creation_margin_ppm`.
pub fn worth_creation(c: u64, d: u64, r_t: u64, r_c: u64, creation_margin_ppm: u32) -> bool {
    w(c).mul(w(r_t)).mul(w(PPM)) >= w(d).mul(w(r_c)).mul(w(creation_margin_ppm))
}

/// Rule 15: "A REPAYMENT NEVER WEAKENS THE POSITION". The position's own
/// figures when its `payBack`'s sale begins, taken ONCE: collateral `C`
/// and debt `D` in atoms, its debt shares, the market's `SD[t]` and
/// `DS[t]`, the fee's rate.
#[derive(Clone, Copy, Debug)]
pub struct Own {
    pub c: u64,
    pub d: u64,
    pub ds: u128,
    pub sd: u64,
    pub total: u128,
    pub fee_ppm: u32,
}

impl Own {
    /// Break-even with the fee counted, as two products:
    /// `D * (PPM + fee_ppm)` and `C * PPM`.
    fn sides(&self) -> (W, W) {
        (
            w(self.d).mul(w(PPM + self.fee_ppm as u64)),
            w(self.c).mul(w(PPM)),
        )
    }

    /// A level at `p` is not under break-even: a long sells into bids at
    /// `P * C * PPM >= D * (PPM + fee_ppm)`; a short buys from asks at
    /// `P * D * (PPM + fee_ppm) <= C * PPM`.
    pub fn level(&self, sell: bool, p: Price) -> bool {
        let (d, c) = self.sides();
        if sell {
            scaled(p).mul(c) >= d.shl(64)
        } else {
            scaled(p).mul(d) <= c.shl(64)
        }
    }

    /// The pool's price AFTER a leg, reserves `(x, y)`, is not under break-even.
    pub fn pool(&self, sell: bool, x: W, y: W) -> bool {
        let (d, c) = self.sides();
        if sell {
            y.mul(c) >= x.mul(d)
        } else {
            y.mul(d) <= x.mul(c)
        }
    }

    /// THE EXACT TEST, after a leg: with `gone` of the collateral given
    /// so far (fees with it) and `raised` of the token owed,
    /// `C' * D >= C * D'`: `C' = C - gone`, `D'` what M2's repayment of
    /// `min(raised, D)` leaves owing, by M2's own arithmetic. (A repayment
    /// that lowers `SD` by nothing is M2's own refusal.)
    pub fn holds(&self, gone: u64, raised: u64) -> bool {
        if raised >= self.d {
            return true;
        }
        let (burn, drop) = repay_figures(self.ds, self.d, self.sd, self.total, raised);
        if drop == 0 {
            return true;
        }
        let after = debt_of(self.ds - burn, self.sd - drop, self.total - burn);
        w(self.c.saturating_sub(gone)).mul(w(self.d)) >= w(self.c).mul(w(after))
    }
}

/// A limit `quote / base` against a pool `(x, y)`: whether the pool's
/// price is better than it for a seller (`sell`), or cheaper for a buyer.
pub fn pool_beats_limit(sell: bool, x: u64, y: u64, l: Ratio) -> bool {
    let (yb, xq) = (w(y).mul(w(l.base)), w(x).mul(w(l.quote)));
    if sell {
        yb > xq
    } else {
        yb < xq
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ex_model::debt as model;
    use ex_model::params::MarginParams as ModelParams;

    /// A spread of amounts: small, round, awkward, and near the ends.
    const AMOUNTS: [u64; 9] = [
        0,
        1,
        7,
        10_000,
        999_983,
        123_456_789_012,
        1 << 40,
        (1 << 62) + 12_345,
        u64::MAX,
    ];

    fn model_params(p: &MarginParams) -> ModelParams {
        let mut m = ModelParams::default();
        m.debt_limit_ppm = p.debtLimitPpm;
        m.util_target_ppm = p.utilTargetPpm;
        m.rate_period = p.ratePeriod;
        m.rate_gain_ppm = p.rateGainPpm;
        m.rate_max_up_ppm = p.rateMaxUpPpm;
        m.rate_max_down_ppm = p.rateMaxDownPpm;
        m.rate_floor_ppm = p.rateFloorPpm;
        m.rate_ceiling_ppm = p.rateCeilingPpm;
        m.rate_steps_max = p.rateStepsMax;
        m
    }

    /// C4, against the model's own function over a grid, and by hand.
    #[test]
    fn interest_is_the_models_to_the_atom_and_carries_what_it_leaves() {
        // 1,000,000,000 at 5% a year for an hour: 5,707.76..: 5,707 and the rest carried.
        let (i, carry) = interest(1_000_000_000, 50_000, 3_600, 3_600, 0);
        assert_eq!(i, 5_707);
        assert_eq!(
            carry as u128,
            1_000_000_000u128 * 50_000 * 3_600 - 5_707 * 31_536_000u128 * 1_000_000
        );
        // No more than `accrue_max` seconds are charged.
        assert_eq!(
            interest(1_000_000_000, 50_000, 86_400, 3_600, 0),
            (i, carry)
        );
        for sd in AMOUNTS {
            for rate in [0u32, 1, 5_000, 50_000, 5_000_000, 100_000_000] {
                for dt in [0u32, 1, 599, 3_600, 86_400] {
                    for icarry in [0u64, 1, 31_535_999_999_999] {
                        assert_eq!(
                            interest(sd, rate, dt, 3_600, icarry),
                            model::interest(sd, rate, dt, 3_600, icarry),
                            "interest({sd}, {rate}, {dt}, 3600, {icarry})"
                        );
                    }
                }
            }
        }
    }

    /// C3, against the model's own functions over a grid.
    #[test]
    fn the_rate_steps_as_the_models_does() {
        let p = MarginParams::DEFAULTS;
        let m = model_params(&p);
        for rate in [5_000u32, 50_000, 777_777, 5_000_000] {
            for sd in [0u64, 1, 50_000, 105_573, 499_999, 500_000, 900_000] {
                for r in [1u64, 1_000_000, 999_983] {
                    // What the pool can sell: all of the reserve (no floor),
                    // the reserve above a floor, nothing.
                    for can in [r, sellable(r, 10_000), sellable(r, 800_000), 0] {
                        for noticed in [false, true] {
                            assert_eq!(
                                rate_step(rate, sd, r, can, &p, noticed),
                                model::rate_step(rate, sd, r, can, &m, noticed),
                                "rate_step({rate}, {sd}, {r}, {can}, {noticed})"
                            );
                        }
                        for (stepped, now) in [
                            (1_000u32, 1_000u32),
                            (1_000, 4_599),
                            (1_000, 4_600),
                            (1_000, 90_000),
                            (0, 4_000_000),
                            (5_000, 1_000),
                        ] {
                            assert_eq!(
                                rate_after(rate, stepped, now, sd, r, can, 0, &p),
                                model::rate_after(rate, stepped, now, sd, r, can, 0, &m),
                                "rate_after({rate}, {stepped}, {now}, {sd}, {r}, {can})"
                            );
                        }
                    }
                }
            }
        }
        // By hand: an unused pool at the defaults falls 5% a period, to the floor at last.
        assert_eq!(
            rate_step(50_000, 0, 1_000_000, 1_000_000, &p, false),
            47_500
        );
        assert_eq!(
            rate_after(50_000, 0, 7_200, 0, 1_000_000, 1_000_000, 0, &p),
            (45_125, 7_200)
        );
        assert_eq!(
            rate_after(50_000, 0, 7_199, 0, 1_000_000, 1_000_000, 0, &p),
            (47_500, 3_600)
        );
        // AT THE DEBT LIMIT it rises `rate_max_up_ppm` a period WHATEVER THE
        // GAIN SAYS. (At the defaults the gain says the same there, so the
        // defaults cannot tell.) A gain of 1%: an atom under the limit the
        // formula gives 10,000 * (499,999 - 105,573) / 105,573 = 37,360 ppm.
        let mut g = MarginParams::DEFAULTS;
        g.rateGainPpm = 10_000;
        assert_eq!(
            rate_step(50_000, 499_999, 1_000_000, 1_000_000, &g, false),
            51_868
        );
        assert_eq!(
            rate_step(50_000, 500_000, 1_000_000, 1_000_000, &g, false),
            52_500
        );
        // 19 Dec, ruling C (3): THE LIMIT IS OF WHAT THE POOL CAN SELL, the
        // reserve above its floor. With a floor of 10,000 the pool can sell
        // 990,000 and is at its limit from 495,000 lent; an atom under it
        // the formula still reads the WHOLE reserve: 10,000 * (494,999 -
        // 105,573) / 105,573 = 36,886 ppm.
        let can = sellable(1_000_000, 10_000);
        assert_eq!(can, 990_000);
        assert_eq!(sellable(10_000, 10_000), 0);
        assert_eq!(sellable(9_999, 10_000), 0);
        assert_eq!(
            rate_step(50_000, 494_999, 1_000_000, can, &g, false),
            51_844
        );
        assert_eq!(
            rate_step(50_000, 495_000, 1_000_000, can, &g, false),
            52_500
        );
        // The floors are the model's, for every precision a token may have.
        for bp in 0..=18u8 {
            for t in 0..2 {
                assert_eq!(
                    floor_of(bp, t),
                    model::floor_of(bp, t),
                    "floor_of({bp}, {t})"
                );
            }
        }
        assert_eq!((floor_of(6, 0), floor_of(6, 1)), (1_000_000, 2_048));
        assert_eq!(floor_of(2, 0), 2_048);
        // THE BOUND OF A CATCH-UP, on a rate that still moves (no floor, no
        // ceiling reached): two steps allowed, three periods passed: two
        // steps are made and `stepped` is the clock step's time; with two
        // periods passed, the same two steps and `stepped` is their end.
        let mut b = MarginParams::DEFAULTS;
        b.rateStepsMax = 2;
        assert_eq!(
            rate_after(50_000, 0, 10_801, 0, 1_000_000, 1_000_000, 0, &b),
            (45_125, 10_801)
        );
        assert_eq!(
            rate_after(50_000, 0, 7_201, 0, 1_000_000, 1_000_000, 0, &b),
            (45_125, 7_200)
        );
        // Both, against the model's functions, on rates and debts that
        // reach no clamp within the steps.
        for q in [g, b] {
            let m = model_params(&q);
            for rate in [20_000u32, 50_000, 777_777] {
                for sd in [0u64, 50_000, 105_573, 300_000, 499_999, 500_000, 900_000] {
                    for can in [1_000_000u64, 990_000] {
                        assert_eq!(
                            rate_step(rate, sd, 1_000_000, can, &q, false),
                            model::rate_step(rate, sd, 1_000_000, can, &m, false),
                            "rate_step({rate}, {sd}, {can}) under {q:?}"
                        );
                        for now in [7_200u32, 10_800, 10_801, 40_000] {
                            assert_eq!(
                                rate_after(rate, 0, now, sd, 1_000_000, can, 0, &q),
                                model::rate_after(rate, 0, now, sd, 1_000_000, can, 0, &m),
                                "rate_after({rate}, 0, {now}, {sd}, {can}) under {q:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    /// The shares and the keys, against the model's functions and by hand.
    #[test]
    fn shares_debts_and_keys_are_the_models() {
        for ds in [0u128, 1, 1 << 32, (7 << 32) + 3, 1 << 100, u128::MAX] {
            for sd in AMOUNTS {
                for total in [0u128, 1, 1 << 32, (9 << 32) + 1, 1 << 101, u128::MAX] {
                    if ds <= total {
                        assert_eq!(debt_of(ds, sd, total), model::debt_of(ds, sd, total));
                    }
                }
            }
            for c in AMOUNTS {
                assert_eq!(rkey(c, ds), model::rkey(c, ds), "rkey({c}, {ds})");
            }
        }
        // A debt is rounded UP: one share of three owes 4 of 10.
        assert_eq!(debt_of(1, 10, 3), 4);
        assert_eq!(debt_of(3, 10, 3), 10);
        // The first borrow of a token gets 2^32 shares an atom; a later one
        // `ceil(b * DS / SD)` at the debt as it stood.
        assert_eq!(borrow_shares(5, 0, 0), Some(5 << 32));
        assert_eq!(borrow_shares(5, 10, 3), Some(2));
        assert_eq!(borrow_shares(u64::MAX, 1, u128::MAX), None);
        // M2: a part repayment burns floor(ds * r / owes) shares and SD
        // falls by floor(burnt * SD / DS); the whole debt burns every share.
        assert_eq!(repay_figures(7, 10, 100, 70, 3), (2, 2));
        assert_eq!(repay_figures(7, 10, 100, 70, 10), (7, 10));
        assert_eq!(repay_figures(7, 10, 100, 70, 11), (7, 10));
        // The key: collateral a share, in 2^-96; nothing held is the weakest.
        assert_eq!(rkey(0, 5), 0);
        assert_eq!(rkey(3, 2), (3u128 << 96) / 2);
        assert_eq!(rkey(u64::MAX, 1), u128::MAX);
    }

    /// M3's test, against the model's `Line` over a grid, and by hand at its edge.
    #[test]
    fn the_line_is_the_models_and_has_its_edge_where_the_text_says() {
        let mine = |rr: u64, kr: W, sd: u64, ff: u64, floor: u64| Line {
            t: 1,
            rr,
            kr,
            sd,
            ff,
            floor,
        };
        let theirs = |rr: u64, kr: W, sd: u64, ff: u64, floor: u64| model::Line {
            t: 1,
            rr,
            kr,
            sd,
            ff,
            floor,
            narrow: false,
        };
        for rr in [1u64, 1_000_000, 99_614_567_332, u64::MAX] {
            for other in [1u64, 1_003_869_240, u64::MAX] {
                let kr = w(rr).mul(w(other));
                for sd in [0u64, 1, 554_299_106, rr - 1, rr] {
                    for c in AMOUNTS {
                        for d in AMOUNTS {
                            for b in [0u128, 1, 1 << 70] {
                                for floor in [0u64, 1, 2_048, 1_000_000] {
                                    assert_eq!(
                                        mine(rr, kr, sd, 1_057_000, floor).inside(c, d, b),
                                        theirs(rr, kr, sd, 1_057_000, floor).inside(c, d, b),
                                        "inside({c}, {d}, {b}) at rr {rr} other {other} sd {sd} floor {floor}"
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
        // By hand: RR 1,000 of each, nothing lent, FF 1,100,000: a debt of
        // 1,000 needs 1,100 of collateral, and 1,099 is outside.
        let l = mine(1_000, w(1_000_000u64), 0, 1_100_000, 0);
        assert!(l.inside(1_100, 1_000, 0));
        assert!(!l.inside(1_099, 1_000, 0));
        // With half the reserve lent the same debt needs four times as much.
        let l = mine(1_000, w(1_000_000u64), 500, 1_100_000, 0);
        assert!(l.inside(4_400, 1_000, 0));
        assert!(!l.inside(4_399, 1_000, 0));
        // Everything lent: nobody who owes is inside; nothing owed always is.
        let l = mine(1_000, w(1_000_000u64), 1_000, 1_100_000, 0);
        assert!(!l.inside(u64::MAX, 1, 0));
        assert!(l.inside(0, 0, 0));
    }

    /// 2e's figures (C4's lenders' part, C6's pool part, the edge, M3's
    /// reach, L1, an order's interest), against the model's own functions
    /// over a grid, and by hand.
    #[test]
    fn the_lend_figures_are_the_models() {
        use crate::math::{ASK, BID};
        use ex_model::lend as lend_model;
        // A grid price is its rank: `(x + 64) << 16 | m`.
        let rank = |m: u32, x: i32| ((x + 64) as u32) << 16 | m;
        let ranks = [
            rank(792, -3),
            rank(800, -3),
            rank(808, -3),
            rank(512, 0),
            rank(1023, 20),
            rank(600, -40),
        ];
        for side in [BID, ASK] {
            assert_eq!(lent_token(side), lend_model::lent_token(side));
            assert_eq!(lender_side(lent_token(side)), side);
            for r in ranks {
                for edge in [0, r - 1, r, r + 1, u32::MAX] {
                    assert_eq!(
                        not_beyond(side, r, edge),
                        lend_model::not_beyond(side, r, edge),
                        "not_beyond({side}, {r}, {edge})"
                    );
                }
            }
        }
        // A bid at the edge or nearer the market (a higher price) earns; no edge, nobody.
        assert!(not_beyond(BID, 10, 10) && not_beyond(BID, 11, 10) && !not_beyond(BID, 9, 10));
        assert!(not_beyond(ASK, 10, 10) && not_beyond(ASK, 9, 10) && !not_beyond(ASK, 11, 10));
        assert!(!not_beyond(BID, 10, 0) && !not_beyond(ASK, 10, 0));

        for i in AMOUNTS {
            for cut in [0u32, 1, 100_000, 999_999, 1_000_000] {
                for lin in AMOUNTS {
                    for sd in AMOUNTS {
                        assert_eq!(
                            lenders_part(i, cut, lin, sd),
                            model::lenders_part(i, cut, lin, sd),
                            "lenders_part({i}, {cut}, {lin}, {sd})"
                        );
                    }
                }
            }
        }
        // By hand: of 1,000 a tenth is the pool's; a quarter of the debt
        // is backed by lenders who earn: 225. All of it backed: 900.
        assert_eq!(lenders_part(1_000, 100_000, 500, 2_000), 225);
        assert_eq!(lenders_part(1_000, 100_000, 5_000, 2_000), 900);
        assert_eq!(lenders_part(1_000, 100_000, 0, 2_000), 0);
        // Both divisions round down: 7 less a tenth is 6, a quarter of it 1.
        assert_eq!(lenders_part(7, 100_000, 1, 4), 1);

        for t in 0..2 {
            for rr in [1u64, 1_000, 100_000, 99_614_567_332, u64::MAX] {
                for other in [1u64, 1_000, 1_003_869_240, u64::MAX] {
                    let kr = w(rr).mul(w(other));
                    for r in ranks {
                        assert_eq!(
                            pool_part(t, rr, kr, Price::from_rank(r)),
                            lend_model::pool_part(t, rr, kr, ex_model::Price::from_rank(r)),
                            "pool_part({t}, {rr}, {rr} * {other}, rank {r})"
                        );
                    }
                }
            }
            for ff in [1_000_000u64, 1_057_000, 1_100_000] {
                let (mine, theirs) = (
                    Line {
                        t,
                        rr: 1,
                        kr: w(1u64),
                        sd: 0,
                        ff,
                        floor: 0,
                    },
                    model::Line {
                        t,
                        rr: 1,
                        kr: w(1u64),
                        sd: 0,
                        ff,
                        floor: 0,
                        narrow: false,
                    },
                );
                for c in AMOUNTS {
                    for d in AMOUNTS {
                        for r in ranks {
                            assert_eq!(
                                mine.reaches(c, d, Price::from_rank(r)),
                                theirs.reaches(c, d, ex_model::Price::from_rank(r)),
                                "reaches({c}, {d}, rank {r}), token {t}, FF {ff}"
                            );
                        }
                    }
                }
            }
        }
        // By hand, a pool of 1,000 base and 100,000 quote (price 100). The
        // pool's part of quote at a bid of 99: 100,000 - ceil(sqrt(10^8 *
        // 99)) = 100,000 - 99,499; at the pool's price: none. Of base at an
        // ask of 101: 1,000 - ceil(sqrt(10^8 / 101)) = 1,000 - 996.
        let kr = w(100_000_000u64);
        assert_eq!(
            pool_part(1, 100_000, kr, Price::from_rank(rank(792, -3))),
            501
        );
        assert_eq!(
            pool_part(1, 100_000, kr, Price::from_rank(rank(800, -3))),
            0
        );
        assert_eq!(pool_part(0, 1_000, kr, Price::from_rank(rank(808, -3))), 4);
        // M3's reach, FF 1,100,000. A long with 100 base reaches a bid at
        // 99 while it owes at most 100 * 99 / 1.1 = 9,000 quote; a short
        // owing 1,000 base reaches an ask at 99 with 1,000 * 99 * 1.1 quote.
        let line = |t: usize| Line {
            t,
            rr: 1,
            kr: w(1u64),
            sd: 0,
            ff: 1_100_000,
            floor: 0,
        };
        let at99 = Price::from_rank(rank(792, -3));
        assert!(line(1).reaches(100, 9_000, at99) && !line(1).reaches(100, 9_001, at99));
        assert!(line(0).reaches(108_900, 1_000, at99) && !line(0).reaches(108_899, 1_000, at99));

        // W's counted size rounds down, what one order counts in `B` up.
        assert_eq!(
            (size_of(10, 7, 20), size_of(1, 7, 20), size_of(1, 7, 0)),
            (3, 0, 0)
        );
        assert_eq!((size_up(10, 7, 20), size_up(1, 7, 20)), (4, 1));
        // L1: `A` rose by 2 (Q64) an earning atom; 10 shares stand for
        // floor(10 * 7 / 20) = 3 atoms: `gacc` gains floor(2 * 2^64 * 3 / 10)
        // a share. Nothing where no share earns, or `A` has not moved.
        let (a, snap) = (3u128 << 64, 1u128 << 64);
        let gain = 11_068_046_444_225_730_969u128;
        assert_eq!(l1_gain(a, snap, 10, 7, 20), gain);
        assert_eq!(l1_gain(a, snap, 0, 7, 20), 0);
        assert_eq!(l1_gain(a, snap, 10, 7, 0), 0);
        assert_eq!(l1_gain(snap, a, 10, 7, 20), 0);
        // An order of those 10 shares earned floor(10 * gain / 2^64) = 5
        // (the 6 the three atoms earned, less the rounding).
        assert_eq!(earned_q64(10, gain, 0), 5);
        for sl in [0u128, 1, 10, 4_950_000_000, 1 << 100, u128::MAX] {
            for gacc in [0u128, 1, gain, 1 << 64, 1 << 127, u128::MAX] {
                for gacc0 in [0u128, 1, gain, u128::MAX] {
                    assert_eq!(
                        earned_q64(sl, gacc, gacc0),
                        lend_model::earned_q64(sl, gacc, gacc0),
                        "earned_q64({sl}, {gacc}, {gacc0})"
                    );
                }
            }
        }
    }

    /// Rule 15's break-even, by hand: a long holding 100 base and owing
    /// 5,000 quote, fee 1%.
    #[test]
    fn a_repayment_is_held_to_the_positions_own_break_even() {
        let own = Own {
            c: 100,
            d: 5_000,
            ds: 5_000 << 32,
            sd: 5_000,
            total: 5_000 << 32,
            fee_ppm: 10_000,
        };
        // Break-even with the fee: 50.5 quote a base. A bid at 51 (816 * 2^-4) is
        // not under it; one at 50 (800 * 2^-4) is.
        assert!(own.level(true, Price { m: 816, x: -4 }));
        assert!(!own.level(true, Price { m: 800, x: -4 }));
        // The pool after a leg: 1,000 base against 50,500 quote stands ON it.
        assert!(own.pool(true, w(1_000u64), w(50_500u64)));
        assert!(!own.pool(true, w(1_000u64), w(50_499u64)));
        // A short owing 100 base and holding 5,000 quote buys at 49.5 or under.
        let short = Own {
            c: 5_000,
            d: 100,
            ds: 100 << 32,
            sd: 100,
            total: 100 << 32,
            fee_ppm: 10_000,
        };
        assert!(short.level(false, Price { m: 784, x: -4 }));
        assert!(!short.level(false, Price { m: 800, x: -4 }));
        // The exact test: giving 10 base (fee with it) for 500 quote leaves
        // 90 against 4,500: as strong; for 499 it leaves 90 against 4,501: weaker.
        assert!(own.holds(10, 500));
        assert!(!own.holds(10, 499));
        // What pays the whole debt always holds.
        assert!(own.holds(100, 5_000));
    }
}
