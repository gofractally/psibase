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

/// C3: one step of the rate. `sd`, `r`: the debt and the pool's reserve
/// of the token. At the debt limit, or under a notice (2e): up by
/// `rate_max_up_ppm`. Else by `rate_gain_ppm * (u - target) / target`,
/// `u = floor(SD * PPM / R)`, signed and toward zero, within
/// `[-rate_max_down_ppm, rate_max_up_ppm]`. The result within
/// `[rate_floor_ppm, rate_ceiling_ppm]`.
pub fn rate_step(rate: u32, sd: u64, r: u64, p: &MarginParams, noticed: bool) -> u32 {
    let at_limit = sd > 0 && sd as u128 * PPM as u128 >= p.debtLimitPpm as u128 * r as u128;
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
    notice_until: u32,
    p: &MarginParams,
) -> (u32, u32) {
    let period = p.ratePeriod.max(1);
    let passed = now.saturating_sub(stepped) / period;
    for _ in 0..passed.min(p.rateStepsMax) {
        let at = stepped + period;
        rate = rate_step(rate, sd, r, p, at < notice_until);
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
/// reference reserve `RR[t]`, `KR = RR[base] * RR[quote]`, `SD[t]`, and
/// `FF = maintenance_margin_ppm + fee_ppm + penalty_ppm`.
#[derive(Clone, Copy, Debug)]
pub struct Line {
    pub t: usize,
    pub rr: u64,
    pub kr: W,
    pub sd: u64,
    pub ff: u64,
}

impl Line {
    /// INSIDE with depth `b` (W's counted levels; 0 where nothing is
    /// lent by orders): `z = RR[t] + B - SD[t] > 0` and
    /// `C * z^2 * PPM >= D * KR * FF`. Nothing owed: inside.
    pub fn inside(&self, c: u64, d: u64, b: u128) -> bool {
        if d == 0 {
            return true;
        }
        let have = self.rr as u128 + b;
        if have <= self.sd as u128 {
            return false;
        }
        let z = w(have - self.sd as u128);
        w(c).mul(z).mul(z).mul(w(PPM)) >= w(d).mul(self.kr).mul(w(self.ff))
    }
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
                    for noticed in [false, true] {
                        assert_eq!(
                            rate_step(rate, sd, r, &p, noticed),
                            model::rate_step(rate, sd, r, &m, noticed),
                            "rate_step({rate}, {sd}, {r}, {noticed})"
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
                            rate_after(rate, stepped, now, sd, r, 0, &p),
                            model::rate_after(rate, stepped, now, sd, r, 0, &m),
                            "rate_after({rate}, {stepped}, {now}, {sd}, {r})"
                        );
                    }
                }
            }
        }
        // By hand: an unused pool at the defaults falls 5% a period, to the floor at last.
        assert_eq!(rate_step(50_000, 0, 1_000_000, &p, false), 47_500);
        assert_eq!(
            rate_after(50_000, 0, 7_200, 0, 1_000_000, 0, &p),
            (45_125, 7_200)
        );
        assert_eq!(
            rate_after(50_000, 0, 7_199, 0, 1_000_000, 0, &p),
            (47_500, 3_600)
        );
        // AT THE DEBT LIMIT it rises `rate_max_up_ppm` a period WHATEVER THE
        // GAIN SAYS. (At the defaults the gain says the same there, so the
        // defaults cannot tell.) A gain of 1%: an atom under the limit the
        // formula gives 10,000 * (499,999 - 105,573) / 105,573 = 37,360 ppm.
        let mut g = MarginParams::DEFAULTS;
        g.rateGainPpm = 10_000;
        assert_eq!(rate_step(50_000, 499_999, 1_000_000, &g, false), 51_868);
        assert_eq!(rate_step(50_000, 500_000, 1_000_000, &g, false), 52_500);
        // THE BOUND OF A CATCH-UP, on a rate that still moves (no floor, no
        // ceiling reached): two steps allowed, three periods passed: two
        // steps are made and `stepped` is the clock step's time; with two
        // periods passed, the same two steps and `stepped` is their end.
        let mut b = MarginParams::DEFAULTS;
        b.rateStepsMax = 2;
        assert_eq!(
            rate_after(50_000, 0, 10_801, 0, 1_000_000, 0, &b),
            (45_125, 10_801)
        );
        assert_eq!(
            rate_after(50_000, 0, 7_201, 0, 1_000_000, 0, &b),
            (45_125, 7_200)
        );
        // Both, against the model's functions, on rates and debts that
        // reach no clamp within the steps.
        for q in [g, b] {
            let m = model_params(&q);
            for rate in [20_000u32, 50_000, 777_777] {
                for sd in [0u64, 50_000, 105_573, 300_000, 499_999, 500_000, 900_000] {
                    assert_eq!(
                        rate_step(rate, sd, 1_000_000, &q, false),
                        model::rate_step(rate, sd, 1_000_000, &m, false),
                        "rate_step({rate}, {sd}) under {q:?}"
                    );
                    for now in [7_200u32, 10_800, 10_801, 40_000] {
                        assert_eq!(
                            rate_after(rate, 0, now, sd, 1_000_000, 0, &q),
                            model::rate_after(rate, 0, now, sd, 1_000_000, 0, &m),
                            "rate_after({rate}, 0, {now}, {sd}) under {q:?}"
                        );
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
        let mine = |rr: u64, kr: W, sd: u64, ff: u64| Line {
            t: 1,
            rr,
            kr,
            sd,
            ff,
        };
        let theirs = |rr: u64, kr: W, sd: u64, ff: u64| model::Line {
            t: 1,
            rr,
            kr,
            sd,
            ff,
            narrow: false,
        };
        for rr in [1u64, 1_000_000, 99_614_567_332, u64::MAX] {
            for other in [1u64, 1_003_869_240, u64::MAX] {
                let kr = w(rr).mul(w(other));
                for sd in [0u64, 1, 554_299_106, rr - 1, rr] {
                    for c in AMOUNTS {
                        for d in AMOUNTS {
                            for b in [0u128, 1, 1 << 70] {
                                assert_eq!(
                                    mine(rr, kr, sd, 1_057_000).inside(c, d, b),
                                    theirs(rr, kr, sd, 1_057_000).inside(c, d, b),
                                    "inside({c}, {d}, {b}) at rr {rr} other {other} sd {sd}"
                                );
                            }
                        }
                    }
                }
            }
        }
        // By hand: RR 1,000 of each, nothing lent, FF 1,100,000: a debt of
        // 1,000 needs 1,100 of collateral, and 1,099 is outside.
        let l = mine(1_000, w(1_000_000u64), 0, 1_100_000);
        assert!(l.inside(1_100, 1_000, 0));
        assert!(!l.inside(1_099, 1_000, 0));
        // With half the reserve lent the same debt needs four times as much.
        let l = mine(1_000, w(1_000_000u64), 500, 1_100_000);
        assert!(l.inside(4_400, 1_000, 0));
        assert!(!l.inside(4_399, 1_000, 0));
        // Everything lent: nobody who owes is inside; nothing owed always is.
        let l = mine(1_000, w(1_000_000u64), 1_000, 1_100_000);
        assert!(!l.inside(u64::MAX, 1, 0));
        assert!(l.inside(0, 0, 0));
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
