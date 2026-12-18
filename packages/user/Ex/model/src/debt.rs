//! Stage 2's debt (actions-2.md C3, C4, M2 to M4, W, K1 to K6, rules 9m,
//! 14, 15): the figures as pure functions first, then the steps of an
//! action that use them.

use crate::params::{MarginParams, PPM, YEAR};
use crate::wide::w;

/// C4: `(I, icarry)` for `dt` seconds of a debt `sd` at `rate` ppm a year.
/// `num = SD * rate * min(dt, accrue_max) + icarry`, over `YEAR * PPM`.
pub fn interest(sd: u64, rate: u32, dt: u32, accrue_max: u32, icarry: u64) -> (u64, u64) {
    let num = w(sd).mul(w(rate)).mul(w(dt.min(accrue_max))).add(w(icarry));
    let (i, carry) = num.divrem(w(YEAR as u128 * PPM as u128));
    // `rate <= 100,000,000` and an hour is a small part of a year: `I < SD`.
    (i.to_u64().unwrap_or(u64::MAX), carry.to_u64().expect("under YEAR * PPM"))
}

/// C4: the lenders' part `IL` of an interest `i` charged on a debt that
/// stood at `sd0`: 0 when no lendable atom earns.
pub fn lenders_part(i: u64, equity_cut_ppm: u32, lin: u64, sd0: u64) -> u64 {
    if lin == 0 || sd0 == 0 {
        return 0;
    }
    let rest = w(i).mul(w(PPM - (equity_cut_ppm as u64).min(PPM))).div_floor(w(PPM));
    rest.mul(w(lin.min(sd0))).div_floor(w(sd0)).to_u64().expect("at most I")
}

/// C3: one step of the rate. `sd`, `r`: the debt and the pool's reserve of
/// the token; `noticed`: the step's time is before `notice_until`.
pub fn rate_step(rate: u32, sd: u64, r: u64, p: &MarginParams, noticed: bool) -> u32 {
    let at_limit = sd > 0 && sd as u128 * PPM as u128 >= p.debt_limit_ppm as u128 * r as u128;
    let dev: i128 = if at_limit || noticed {
        p.rate_max_up_ppm as i128
    } else {
        // `u = floor(SD * PPM / R)`; signed, toward zero.
        let u = (sd as u128 * PPM as u128 / r.max(1) as u128) as i128;
        let target = p.util_target_ppm.max(1) as i128;
        (p.rate_gain_ppm as i128 * (u - target) / target).clamp(-(p.rate_max_down_ppm as i128), p.rate_max_up_ppm as i128)
    };
    let next = rate as i128 + rate as i128 * dev / PPM as i128;
    next.clamp(p.rate_floor_ppm as i128, p.rate_ceiling_ppm as i128) as u32
}

/// C3: the rate and `stepped` after every whole `rate_period` since
/// `stepped` up to `now`, at most `rate_steps_max` of them (if more had
/// passed, `stepped = now` after the last).
pub fn rate_after(mut rate: u32, mut stepped: u32, now: u32, sd: u64, r: u64, notice_until: u32, p: &MarginParams) -> (u32, u32) {
    let period = p.rate_period.max(1);
    let passed = now.saturating_sub(stepped) / period;
    for _ in 0..passed.min(p.rate_steps_max) {
        // The step's time is the end of its period.
        let at = stepped + period;
        rate = rate_step(rate, sd, r, p, at < notice_until);
        stepped = at;
    }
    if passed > p.rate_steps_max {
        stepped = now;
    }
    (rate, stepped)
}

/// `debt(t) = ceil(ds * SD / DS)`, 0 when `ds = 0`.
pub fn debt_of(ds: u128, sd: u64, total: u128) -> u64 {
    if ds == 0 || total == 0 {
        return 0;
    }
    w(ds).mul(w(sd)).div_ceil(w(total)).to_u64().expect("at most SD")
}

/// The weakest index's key of a position: `min(2^128 - 1, floor(held[c] * 2^96 / ds[t]))`.
pub fn rkey(collateral: u64, ds: u128) -> u128 {
    w(collateral).shl(96).div_floor(w(ds.max(1))).to_u128().unwrap_or(u128::MAX)
}
