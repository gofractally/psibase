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
    (
        i.to_u64().unwrap_or(u64::MAX),
        carry.to_u64().expect("under YEAR * PPM"),
    )
}

/// C4: the lenders' part `IL` of an interest `i` charged on a debt that
/// stood at `sd0`: 0 when no lendable atom earns.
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
        .expect("at most I")
}

/// THE DEBT LIMIT'S ONE READING (19 Dec, the coordinator's ruling C (3)): what is lent of a
/// token is measured against WHAT THE POOL CAN SELL of it, its reserve above its floor:
/// `SD[t] * 1,000,000 <= debt_limit_ppm * (R[t] - floor[t])`. This is that `R[t] - floor[t]`
/// (0 at or under the floor). Read alike by 9m's borrow (M4 (d)), the exit slice's cut (C5),
/// C3's "at its limit" and the leaver's-wait trial.
pub fn sellable(r: u64, floor: u64) -> u64 {
    r.saturating_sub(floor)
}

/// The floor of the pool's reserve of token `t`: one atom of each token (N6, 20 Dec: stage
/// 1's `MIN_RESERVE`; before, `MINX` of the base and `MINY` of the quote).
pub fn floor_of(_bp: u8, _t: usize) -> u64 {
    MIN_RESERVE
}

/// C3: one step of the rate. `sd`, `r`: the debt and the pool's reserve of
/// the token; `noticed`: the step's time is before `notice_until`.
/// `can_sell` (19 Dec, the coordinator's ruling C (3)): the reserve above its floor
/// (`sellable`); "at its limit" reads it, the utilisation reads `r` as before.
pub fn rate_step(
    rate: u32,
    sd: u64,
    r: u64,
    can_sell: u64,
    p: &MarginParams,
    noticed: bool,
) -> u32 {
    let at_limit =
        sd > 0 && sd as u128 * PPM as u128 >= p.debt_limit_ppm as u128 * can_sell as u128;
    let dev: i128 = if at_limit || noticed {
        p.rate_max_up_ppm as i128
    } else {
        // `u = floor(SD * PPM / R)`; signed, toward zero.
        let u = (sd as u128 * PPM as u128 / r.max(1) as u128) as i128;
        let target = p.util_target_ppm.max(1) as i128;
        (p.rate_gain_ppm as i128 * (u - target) / target)
            .clamp(-(p.rate_max_down_ppm as i128), p.rate_max_up_ppm as i128)
    };
    let next = rate as i128 + rate as i128 * dev / PPM as i128;
    next.clamp(p.rate_floor_ppm as i128, p.rate_ceiling_ppm as i128) as u32
}

/// C3: the rate and `stepped` after every whole `rate_period` since
/// `stepped` up to `now`, at most `rate_steps_max` of them (if more had
/// passed, `stepped = now` after the last).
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
    let period = p.rate_period.max(1);
    let passed = now.saturating_sub(stepped) / period;
    for _ in 0..passed.min(p.rate_steps_max) {
        // The step's time is the end of its period.
        let at = stepped + period;
        rate = rate_step(rate, sd, r, can_sell, p, at < notice_until);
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
    w(ds)
        .mul(w(sd))
        .div_ceil(w(total))
        .to_u64()
        .expect("at most SD")
}

/// The weakest index's key of a position: `min(2^128 - 1, floor(held[c] * 2^96 / ds[t]))`.
pub fn rkey(collateral: u64, ds: u128) -> u128 {
    w(collateral)
        .shl(96)
        .div_floor(w(ds.max(1)))
        .to_u128()
        .unwrap_or(u128::MAX)
}

// ---------------------------------------------------------------------------
// The line (M3), the creation test (M4), the walk (W).

use crate::clock::{self, Band};
use crate::fault::{Fault, Faults};
use crate::ledger::Address;
use crate::math::*;
use crate::model::{add, narrow, no, Data, Event, Legs, LevelKey, Model, Run, TakeResult, R};
use crate::params::bit;
use crate::stage2::{CoverLeg, CoverWorst, Event2, LendGen, PoolLeg, Position, TakeMore};
use crate::wide::W;

/// What M3 reads of a market for a token `t`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Line {
    /// The place of the token owed (0 base, 1 quote).
    pub t: usize,
    /// `RR[t]`, and `KR = RR[base] * RR[quote]`.
    pub rr: u64,
    pub kr: W,
    /// `SD[t]`.
    pub sd: u64,
    /// `FF = maintenance_margin_ppm + fee_ppm + penalty_ppm`.
    pub ff: u64,
    /// The floor of the pool's reserve of `t`. READ ONLY WHERE THE TOKENS ARE ASKED AT THE
    /// POOL AS IT STANDS (`inside_at_pool`, the slice's test there; C4b's tokens test): 19 Dec,
    /// the coordinator's ruling on the play at the bound: the floor leaves the AVERAGE's
    /// reading.
    /// PLANTED (LineFloorUnread): 0: those two ask the tokens down to nothing.
    pub floor: u64,
    /// PLANTED (LineFloorAtAverage): `inside` asks `z >= floor[t]` too, reading (alpha) of
    /// ruling C as it was built first: at a pool a trade left at `R - floor = SD`, once the
    /// average has caught up, EVERY position owing the token is outside its line whatever it
    /// holds.
    pub floor_at_average: bool,
    /// PLANTED (LineProduct128): the test's products are kept to 128 bits.
    pub narrow: bool,
}

impl Line {
    /// Whether a position with collateral `c` owing `d` REACHES a level of
    /// the lender side of `t` at price `p`: a bid (t = quote) when
    /// `C * m * 2^x * PPM >= D * FF`, an ask (t = base) when
    /// `C * PPM >= D * m * 2^x * FF`.
    pub fn reaches(&self, c: u64, d: u64, p: Price) -> bool {
        if self.t == 1 {
            w(c).mul(p.scaled()).mul(w(PPM)) >= w(d).mul(w(self.ff)).shl(64)
        } else {
            w(c).mul(w(PPM)).shl(64) >= w(d).mul(p.scaled()).mul(w(self.ff))
        }
    }

    /// INSIDE with depth `b`: `z = RR[t] + B - SD[t] > 0` and
    /// `C * z^2 * PPM >= D * KR * FF`. Nothing owed: inside.
    /// 19 Dec, the coordinator's ruling on the play at the bound (P1): A POSITION IS COVERED
    /// ONLY FOR A REASON IN ITS OWN COLLATERAL AT THE WORST PRICE. No count of the pool's
    /// tokens makes a position with ample collateral "outside": the floor is NOT read here
    /// (ruling C's reading (alpha), `z >= floor[t]`, stood for some hours; planted as
    /// LineFloorAtAverage). Whether the pool holds the tokens is asked at the pool as it
    /// stands, by the rules that can lower them (P2).
    pub fn inside(&self, c: u64, d: u64, b: u128) -> bool {
        if d == 0 {
            return true;
        }
        let have = self.rr as u128 + b;
        if have <= self.sd as u128
            || (self.floor_at_average && have - (self.sd as u128) < self.floor as u128)
        {
            return false;
        }
        let z = w(have - self.sd as u128);
        let (left, right) = (
            w(c).mul(z).mul(z).mul(w(PPM)),
            w(d).mul(self.kr).mul(w(self.ff)),
        );
        if self.narrow {
            let low = |v: W| (v.0[1] as u128) << 64 | v.0[0] as u128;
            return low(left) >= low(right);
        }
        left >= right
    }

    /// `inside` WITH THE RESERVES OF THE POOL AS IT STANDS in `rr` and `kr` (the slice's own
    /// test there, C5): the tokens are asked too, `z >= floor[t]`: with every debt of the
    /// token covered the pool is left at its floor or above.
    pub fn inside_at_pool(&self, c: u64, d: u64, b: u128) -> bool {
        d == 0
            || ((self.rr as u128 + b).saturating_sub(self.sd as u128) >= self.floor as u128
                && self.inside(c, d, b))
    }
}

/// C5's cut, what a slice reads once before its search (`Model::slice_cut`).
#[derive(Clone, Debug)]
pub struct SliceCut {
    floors: [u64; 2],
    sd: [u64; 2],
    limit: u128,
    of_reserve: bool,
    /// The weakest of each token that is owed: its line, collateral, debt and `B`.
    weak: Vec<(Line, u64, u64, u128)>,
}

/// K2: the weakest position of the side an action's legs take from, as the
/// legs found it, and the depth it still has.
#[derive(Clone, Debug)]
pub struct K2 {
    line: Line,
    c: u64,
    d: u64,
    b: u128,
    /// The levels of W it reaches, each with its counted size.
    counted: Vec<(LevelKey, u32, u64)>,
    /// K2a: the weakest was not inside when the legs began.
    backlog: bool,
    /// K2's first sentence applies (planted off: only K2a is left).
    first: bool,
}

impl Model {
    /// `debt(t)` of `ds` debt shares in a market.
    pub fn debt(&self, mk: u32, t: usize, ds: u128) -> u64 {
        let d = &self.s2.markets[&mk].debt[t];
        debt_of(ds, d.sd, d.ds)
    }

    /// M3's reading of the market for token `t`: the reference reserves
    /// from the pool as it stands and the clock's average.
    pub fn line(&self, mk: u32, t: usize) -> Line {
        let (m, m2) = (&self.markets[&mk], &self.s2.markets[&mk]);
        // PLANTED (LineAtPool): the pool as it stands.
        let rr = if self.faults.has(Fault::LineAtPool) {
            [m.x, m.y]
        } else {
            self.s2.reference_reserves(mk, m.x, m.y)
        };
        let p = &m2.params;
        Line {
            t,
            rr: rr[t],
            kr: w(rr[0]).mul(w(rr[1])),
            sd: m2.debt[t].sd,
            ff: p.maintenance_margin_ppm as u64 + m.fee_ppm as u64 + p.penalty_ppm as u64,
            floor: if self.faults.has(Fault::LineFloorUnread) {
                0
            } else {
                floor_of(m.bp, t)
            },
            floor_at_average: self.faults.has(Fault::LineFloorAtAverage),
            narrow: self.faults.has(Fault::LineProduct128),
        }
    }

    /// W(t): the first `edge_walk_max` entries of the lend index on the
    /// lender side of `t` (bids for quote, asks for base), best first, each
    /// with its counted size `floor(counted * R / S)`. `now` is the market's
    /// clock: every action that reads W has stepped it.
    pub fn walk_w(&self, mk: u32, t: usize) -> Vec<(LevelKey, u32, u64)> {
        let side = if t == 1 { BID } else { ASK };
        let m2 = &self.s2.markets[&mk];
        let most = m2.params.edge_walk_max as usize;
        let size = |key: &LevelKey, g: &u32, lg: &LendGen| {
            let gen = self
                .levels
                .get(key)?
                .gens
                .get(g)
                .filter(|gen| gen.open && gen.s > 0)?;
            // W (run 5, the coordinator's 21:50 decision, C: NO THINNING): a level
            // counts ALL its lendable shares `SL`, those under notice too. A noticed
            // order counts WHOLE until it has left: by its owner's `cancel` or
            // `cancelAll` or anybody's `endNotice`, at or after its end and after the
            // covers its leaving causes (`covers_before_leaving`). Nothing of W reads
            // the time or `notice_secs`.
            // PLANTED (NoticeCountedLess): the shares under notice count for nothing.
            let counted = if self.faults.has(Fault::NoticeCountedLess) {
                lg.free()
            } else {
                lg.sl
            };
            Some((
                *key,
                *g,
                w(counted).mul(w(gen.r)).div_floor(w(gen.s)).to_u64()?,
            ))
        };
        let all = self
            .s2
            .lend
            .range(((mk, side, 0), 0)..=((mk, side, u32::MAX), u32::MAX))
            .filter(|(_, lg)| lg.sl > 0);
        if side == BID {
            all.rev()
                .take(most)
                .filter_map(|((key, g), lg)| size(key, g, lg))
                .collect()
        } else {
            all.take(most)
                .filter_map(|((key, g), lg)| size(key, g, lg))
                .collect()
        }
    }

    /// The levels of W(t) a position `(c, d)` reaches, and `B`, their counted sizes together.
    pub(crate) fn reached(
        &self,
        line: &Line,
        mk: u32,
        c: u64,
        d: u64,
    ) -> (Vec<(LevelKey, u32, u64)>, u128) {
        let f = self.faults;
        let counted: Vec<_> = self
            .walk_w(mk, line.t)
            .into_iter()
            .filter(|(key, _, _)| {
                f.has(Fault::DepthNotReached) || line.reaches(c, d, Price::from_rank(key.2))
            })
            .collect();
        let b = counted.iter().map(|x| x.2 as u128).sum();
        (counted, b)
    }

    /// M3: whether a position is inside its line, for the token it owes.
    /// `less`: counted size taken out of `B` first (L2).
    pub fn inside_less(&self, mk: u32, p: &Position, less: u128) -> bool {
        (0..2).all(|t| {
            if p.ds[t] == 0 {
                return true;
            }
            let (c, d) = (p.held[1 - t], self.debt(mk, t, p.ds[t]));
            let line = self.line(mk, t);
            let (_, b) = self.reached(&line, mk, c, d);
            line.inside(c, d, b.saturating_sub(less))
        })
    }

    pub fn inside_position(&self, mk: u32, p: &Position) -> bool {
        self.inside_less(mk, p, 0)
    }

    /// M3 WITH A LEND ORDER GONE (L2; and C of 21:50, the covers a leaving causes): whether
    /// `p` is inside its line for the token the order `id` offers when the order's counted
    /// size, `ceil(sl * R / S)`, is taken out of `B` (where `p` reaches the order's level
    /// and the level is in the walk). True where the order is not lendable or `p` does not
    /// owe that token.
    pub fn inside_without(&self, mk: u32, p: &Position, id: u64) -> bool {
        let Some(lo) = self
            .s2
            .lend_orders
            .get(&id)
            .filter(|lo| lo.sl > 0 && lo.key.0 == mk)
        else {
            return true;
        };
        let t = crate::lend::lent_token(lo.key.1);
        if p.ds[t] == 0 {
            return true;
        }
        let (c, d) = (p.held[1 - t], self.debt(mk, t, p.ds[t]));
        let line = self.line(mk, t);
        let (counted, b) = self.reached(&line, mk, c, d);
        let mine = if counted
            .iter()
            .any(|(key, g, _)| *key == lo.key && *g == lo.g)
        {
            let gen = &self.levels[&lo.key].gens[&lo.g];
            w(lo.sl)
                .mul(w(gen.r))
                .div_ceil(w(gen.s.max(1)))
                .to_u128()
                .unwrap_or(u128::MAX)
        } else {
            0
        };
        line.inside(c, d, b.saturating_sub(mine))
    }

    /// (THE LEAVER'S-WAIT TRIAL only.) The pool's two reserves with `n` of its `T` shares
    /// gone, as a slice takes them (`part`).
    pub fn reserves_less(&self, mk: u32, n: u64) -> [u64; 2] {
        let m = &self.markets[&mk];
        let part = |v: u64| mul_div_floor(v, n.min(m.t), m.t.max(1)) as u64;
        [m.x - part(m.x), m.y - part(m.y)]
    }

    /// (THE LEAVER'S-WAIT TRIAL only.) M3 WITH `n` POOL SHARES GONE: whether `p` is inside
    /// its line for every token it owes when the reference reserves are read from the pool
    /// less the part `n` shares take; `SD`, the levels and the average as they stand.
    pub fn inside_reserve_less(&self, mk: u32, p: &Position, n: u64) -> bool {
        let [x, y] = self.reserves_less(mk, n);
        let rr = self.s2.reference_reserves(mk, x, y);
        (0..2).all(|t| {
            if p.ds[t] == 0 {
                return true;
            }
            let (c, d) = (p.held[1 - t], self.debt(mk, t, p.ds[t]));
            let mut line = self.line(mk, t);
            line.rr = rr[t];
            line.kr = w(rr[0]).mul(w(rr[1]));
            let (_, b) = self.reached(&line, mk, c, d);
            line.inside(c, d, b)
        })
    }

    /// (THE LEAVER'S-WAIT TRIAL only.) The debt limit of token `t` with `n` pool shares
    /// gone: `SD[t] * 1,000,000 <= debt_limit_ppm * (R[t] - floor[t])`, as rule 18's slice
    /// reads it (19 Dec, ruling C (3): of what the pool can sell).
    pub fn limit_fits_less(&self, mk: u32, t: usize, n: u64) -> bool {
        let m2 = &self.s2.markets[&mk];
        let r = self.reserves_less(mk, n)[t];
        let can = if self.faults.has(Fault::DebtLimitOfReserve) {
            r
        } else {
            sellable(r, floor_of(self.markets[&mk].bp, t))
        };
        m2.debt[t].sd as u128 * PPM as u128 <= m2.params.debt_limit_ppm as u128 * can as u128
    }

    /// C5'S CUT, WHAT IS READ ONCE (19 Dec, the coordinator's ruling C): the floors, what is
    /// lent and its limit, and for the weakest position of each token the figures of "can be
    /// covered in full" (C4b's own, `payable_figures`: I16's line raised for the rounding,
    /// its collateral and debt, and `B`, the counted sizes of the levels of walk W it
    /// reaches). None of it changes while a slice is searched: a slice moves the two
    /// reserves and nothing else, and whether a level is reached reads the position and the
    /// level's price, never a reserve. So the search's probes are arithmetic on this.
    /// PLANTED (SliceUnaskedI16): the weakest are not asked (the rule before 19 Dec).
    pub fn slice_cut(&self, mk: u32) -> SliceCut {
        let f = self.faults;
        let (m, m2) = (&self.markets[&mk], &self.s2.markets[&mk]);
        let weak = if f.has(Fault::SliceUnaskedI16) {
            vec![]
        } else {
            (0..2)
                .filter_map(|t| {
                    let (_, p) = self.s2.weakest(mk, t, None)?;
                    self.payable_figures(mk, t, p, 0, false)
                })
                .collect()
        };
        SliceCut {
            floors: [floor_of(m.bp, 0), floor_of(m.bp, 1)],
            sd: [m2.debt[0].sd, m2.debt[1].sd],
            // PLANTED (SliceIgnoresDebtLimit): down to what is lent.
            limit: if f.has(Fault::SliceIgnoresDebtLimit) {
                PPM as u128
            } else {
                m2.params.debt_limit_ppm as u128
            },
            of_reserve: f.has(Fault::DebtLimitOfReserve),
            weak,
        }
    }

    /// C5'S CUT, THE TEST `ok` of a slice that would leave the pool `(x, y)`:
    /// 1. both reserves at their floors or above;
    /// 2. the debt limit of each token on what the pool can sell:
    ///    `SD[t] * 1,000,000 <= debt_limit_ppm * (R'[t] - floor[t])`;
    /// 3. I16 for the weakest of each token, C4b's own test with `(x, y)` for the pool,
    ///    once at the average (the reference reserves of `(x, y)`: a slice does not move
    ///    the average) and once at the pool as it stands.
    pub fn slice_fits(&self, mk: u32, cut: &SliceCut, x: u64, y: u64) -> bool {
        let r = [x, y];
        if r[0] < cut.floors[0] || r[1] < cut.floors[1] {
            return false;
        }
        let within = (0..2).all(|t| {
            let can = if cut.of_reserve {
                r[t]
            } else {
                r[t] - cut.floors[t]
            };
            cut.sd[t] as u128 * PPM as u128 <= cut.limit * can as u128
        });
        within
            && cut.weak.iter().all(|(line, c, d, b)| {
                let at = |rr: [u64; 2]| Line {
                    rr: rr[line.t],
                    kr: w(rr[0]).mul(w(rr[1])),
                    ..line.clone()
                };
                // At the average: the price. At the pool as it stands: the tokens too.
                at(self.s2.reference_reserves(mk, x, y)).inside(*c, *d, *b)
                    && at(r).inside_at_pool(*c, *d, *b)
            })
    }

    /// C4's bound, the test (run 5, the 22:30 decision, B): whether a position owing `t`
    /// could be covered IN FULL once `extra` more interest of `t` is charged: M3's test with
    /// the maintenance margin read as 1 (`FF0 = 1,000,000 + fee_ppm + penalty_ppm`, I16's),
    /// `SD[t] + extra` for `SD[t]`, the position's debt `debt_of(ds, SD[t] + extra, DS[t])`,
    /// its collateral as counted (`held`), the reference reserves at the clock's average as
    /// this step left it, and W's levels at their COUNTED sizes (never more than they
    /// commit, so the bound errs to charging less while a notice thins). `at_line`: M3 itself.
    /// THE ROUNDING (run 5, the coordinator's 19 Dec 01:20 decision, shape (a); the exact
    /// margin, R1): the test asks `ceil(FF0 / (min_position - 1))` ppm MORE than I16's (`FF0`
    /// raised by it; 101 at the defaults, 111 at a penalty of 10%). The derivation:
    /// 1. I16 asks of every position `C * (..) >= D * FF0`, with `D` its debt ROUNDED UP by
    ///    its own atom; the bound makes the WEAKEST (the least `C` a debt share) pass.
    /// 2. A position beside it holds no less a share, but its rounded debt may be up to one
    ///    atom more of its own exact debt; a position of size owes at least `min_position`,
    ///    so its exact debt is over `min_position - 1` and the atom is under
    ///    `1 / (min_position - 1)` of it.
    /// 3. So it passes I16 when the weakest passes with `FF0 * (1 + 1 / (min_position - 1))`:
    ///    `FF0 + ceil(FF0 / (min_position - 1))`.
    /// (`min_position` under 2, which rule 21 refuses: `FF0` more.)
    /// PLANTED (InterestBoundExact): I16's own test, nothing more.
    /// PLANTED (InterestBoundOfOne): `ceil(1,000,000 / (min_position - 1))`, the atom taken
    /// of 1,000,000 and not of `FF0` (the form before the derivation).
    pub fn payable_with(&self, mk: u32, t: usize, p: &Position, extra: u64, at_line: bool) -> bool {
        self.payable_figures(mk, t, p, extra, at_line)
            .is_some_and(|(line, c, owed, b)| line.inside(c, owed, b))
    }

    /// `payable_with`'s figures: its line, the position's collateral and debt, and `B`, the
    /// counted sizes of the levels of W it reaches. None: `SD[t] + extra` passes its type.
    pub fn payable_figures(
        &self,
        mk: u32,
        t: usize,
        p: &Position,
        extra: u64,
        at_line: bool,
    ) -> Option<(Line, u64, u64, u128)> {
        let (m, m2) = (&self.markets[&mk], &self.s2.markets[&mk]);
        let d = &m2.debt[t];
        let sd = d.sd.checked_add(extra)?;
        let (c, owed) = (p.held[1 - t], debt_of(p.ds[t], sd, d.ds));
        let mut line = self.line(mk, t);
        line.sd = sd;
        if !at_line {
            let ff0 = PPM + m.fee_ppm as u64 + m2.params.penalty_ppm as u64;
            let atoms = (m2.params.min_position as u64).max(2) - 1;
            let more = if self.faults.has(Fault::InterestBoundExact) {
                0
            } else if self.faults.has(Fault::InterestBoundOfOne) {
                PPM.div_ceil(atoms)
            } else {
                ff0.div_ceil(atoms)
            };
            line.ff = ff0 + more;
        }
        let (_, b) = self.reached(&line, mk, c, owed);
        Some((line, c, owed, b))
    }

    /// THE LEAST POSITION (run 5, the coordinator's 21:00 decision, point 5): a position
    /// that owes `t` is OF SIZE when it owes at least `min_position` atoms of `t` and
    /// holds at least `min_position` atoms of its collateral. One that owes nothing is.
    /// PLANTED (LeastWrongSide): the collateral is read on the row of the token owed.
    pub fn of_size(&self, mk: u32, p: &Position) -> bool {
        let least = self.s2.markets[&mk].params.min_position as u64;
        let wrong = self.faults.has(Fault::LeastWrongSide);
        (0..2).all(|t| {
            let held = if wrong { p.held[t] } else { p.held[1 - t] };
            p.ds[t] == 0 || (held >= least && self.debt(mk, t, p.ds[t]) >= least)
        })
    }

    /// M4 (point 5): the refusal of an owner's own action that would open his position,
    /// or leave it, owing and under the least position.
    /// PLANTED (LeastOff): never refused.
    pub fn sized(&self, mk: u32, p: &Position) -> Result<(), &'static str> {
        if self.of_size(mk, p) || self.faults.has(Fault::LeastOff) {
            Ok(())
        } else {
            Err("position too small")
        }
    }

    /// M3 with the position's debt counted one atom less: what I8 can say
    /// of a position that is not the weakest. (`debt(t)` rounds up and the
    /// weakest index is kept by shares, so two positions an atom apart may
    /// stand in the index the other way round than in the line.)
    pub fn inside_but_an_atom(&self, mk: u32, p: &Position) -> bool {
        (0..2).all(|t| {
            if p.ds[t] == 0 {
                return true;
            }
            let (c, d) = (p.held[1 - t], self.debt(mk, t, p.ds[t]).saturating_sub(1));
            let line = self.line(mk, t);
            let (_, b) = self.reached(&line, mk, c, d);
            line.inside(c, d, b)
        })
    }

    /// Whether `weakest(t)`, if another account's than `me`, is inside (M4 (g)). None: there is none.
    pub fn weakest_other_inside(&self, mk: u32, t: usize, me: &str) -> Option<bool> {
        let (who, p) = self.s2.weakest(mk, t, None)?;
        (who != me).then(|| self.inside_position(mk, p))
    }

    /// M4, the creation test of a position that took new debt in `t`, with
    /// the pool as the action left it. The refusal's text if it fails.
    pub fn creation(
        &self,
        mk: u32,
        t: usize,
        p: &Position,
        weak_before: Option<bool>,
    ) -> Result<(), &'static str> {
        let (m, m2) = (&self.markets[&mk], &self.s2.markets[&mk]);
        let par = &m2.params;
        let c_t = 1 - t;
        let (c, d) = (p.held[c_t], self.debt(mk, t, p.ds[t]));
        let r = [m.x, m.y];
        let sd = m2.debt[t].sd;
        let limit = "over the margin limit";
        // (a) Collateral worth `creation_margin_ppm` of the debt at the pool's price.
        if w(c).mul(w(r[t])).mul(w(PPM)) < w(d).mul(w(r[c_t])).mul(w(par.creation_margin_ppm)) {
            return Err(limit);
        }
        // (b) The pool alone, as it stands.
        let line = self.line(mk, t);
        let alone = if self.faults.has(Fault::CreationAtReference) {
            Line { sd, ..line.clone() }
        } else {
            Line {
                rr: r[t],
                kr: w(m.x).mul(w(m.y)),
                ..line.clone()
            }
        };
        if !alone.inside(c, d, 0) {
            return Err(limit);
        }
        // (c) M3.
        if !self.inside_position(mk, p) {
            return Err(limit);
        }
        // (d) The debt limit, of what the pool can sell (19 Dec, ruling C (3)).
        // PLANTED (DebtLimitOfReserve): of the whole reserve, the reading before.
        let can = if self.faults.has(Fault::DebtLimitOfReserve) {
            r[t]
        } else {
            sellable(r[t], floor_of(m.bp, t))
        };
        if !self.faults.has(Fault::DebtLimitOff)
            && sd as u128 * PPM as u128 > par.debt_limit_ppm as u128 * can as u128
        {
            return Err("over the debt limit");
        }
        // (e) The least debt.
        if !self.faults.has(Fault::LeastDebtOff)
            && (d as u128) < mul_div_ceil(r[t], par.min_debt_ppm as u64, PPM)
        {
            return Err("debt too small");
        }
        // (f) The cap on one position, when set.
        if !self.faults.has(Fault::PositionCapOff)
            && par.position_cap_ppm > 0
            && d as u128 * PPM as u128 > par.position_cap_ppm as u128 * r[t] as u128
        {
            return Err(limit);
        }
        // (g) With `protect_weakest`: the weakest of another account is inside, or was not before.
        if !self.faults.has(Fault::ProtectWeakestOff)
            && par.protect_weakest
            && weak_before == Some(true)
        {
            let me = self
                .s2
                .positions
                .iter()
                .find(|(_, q)| *q == p)
                .map(|((a, _), _)| a.clone())
                .unwrap_or_default();
            if self.weakest_other_inside(mk, t, &me) == Some(false) {
                return Err(limit);
            }
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// The steps of an action.

/// How K4's sale is made: by a cover step, or by `payBack` (rule 15).
struct SaleOpts {
    cover: bool,
    /// 9b and K2 apply (rule 15).
    bounded: bool,
    levels: u32,
    limit: Option<Ratio>,
    /// (The candidate of run 4, not the contract.) The average the worst
    /// price of a cover step is measured from; none: K4 as written.
    worst: Option<i64>,
    /// Rule 15 (run 5, the coordinator's word on rule 15): the sale never
    /// leaves the position weaker; none: a cover step's sale.
    own: Option<Own>,
}

/// Rule 15 (run 5, the coordinator's word on rule 15, 19 Dec): "a repayment
/// never weakens the position". The position's own figures when its
/// `payBack`'s sale begins: collateral `C` and debt `D` in atoms, its debt
/// shares, the market's `SD[t]` and `DS[t]`, the fee's rate.
#[derive(Clone, Copy)]
struct Own {
    c: u64,
    d: u64,
    ds: u128,
    sd: u64,
    total: u128,
    ppm: u32,
    f: Faults,
}

impl Own {
    /// Break-even with the fee counted, as two products: `D * (PPM + fee_ppm)`
    /// and `C * PPM`. A price `P` (quote per base) is at or above a long's
    /// break-even when `P * C * PPM >= D * (PPM + fee_ppm)`, at or under a
    /// short's when `P * D * (PPM + fee_ppm) <= C * PPM`.
    fn sides(&self) -> (W, W) {
        // PLANTED (EvenWithoutFee): the fee is left out.
        let fee = if self.f.has(Fault::EvenWithoutFee) {
            0
        } else {
            self.ppm as u64
        };
        (w(self.d).mul(w(PPM + fee)), w(self.c).mul(w(PPM)))
    }

    /// A level at `p` is not under break-even (a long sells into bids; a
    /// short buys from asks).
    fn level(&self, sell: bool, p: Price) -> bool {
        let (d, c) = self.sides();
        if sell {
            p.scaled().mul(c) >= d.shl(64)
        } else {
            p.scaled().mul(d) <= c.shl(64)
        }
    }

    /// The pool's price AFTER a leg, reserves `(x, y)`, is not under break-even.
    fn pool(&self, sell: bool, x: W, y: W) -> bool {
        let (d, c) = self.sides();
        if sell {
            y.mul(c) >= x.mul(d)
        } else {
            y.mul(d) <= x.mul(c)
        }
    }

    /// THE EXACT TEST, after a leg: with `gone` of the collateral given so
    /// far (fees with it) and `raised` of the token owed, `C' * D >= C * D'`,
    /// where `C' = C - gone` and `D'` is what M2's repayment of
    /// `min(raised, D)` leaves owing, by M2's own arithmetic. (A repayment
    /// that would lower `SD` by nothing is M2's own refusal, `too little to
    /// repay`: it is left to M2.)
    /// PLANTED (EvenGuardOff): not asked.
    fn holds(&self, gone: u64, raised: u64) -> bool {
        if raised >= self.d || self.f.has(Fault::EvenGuardOff) {
            return true;
        }
        let (burn, drop) = repay_figures(self.ds, self.d, self.sd, self.total, raised, self.f);
        if drop == 0 {
            return true;
        }
        let after = debt_of(self.ds - burn, self.sd - drop, self.total - burn);
        w(self.c.saturating_sub(gone)).mul(w(self.d)) >= w(self.c).mul(w(after))
    }
}

/// M2's figures for a repayment of `r` by `ds` shares that owe `owes`: the
/// shares burnt, and what `SD` falls by.
fn repay_figures(ds: u128, owes: u64, sd: u64, total: u128, r: u64, f: Faults) -> (u128, u64) {
    let burn = if r >= owes {
        ds
    } else if f.has(Fault::RepayBurnRoundsUp) {
        // PLANTED: ceil.
        w(ds)
            .mul(w(r))
            .div_ceil(w(owes))
            .to_u128()
            .expect("under ds")
            .min(ds)
    } else {
        w(ds)
            .mul(w(r))
            .div_floor(w(owes))
            .to_u128()
            .expect("under ds")
    };
    let drop = w(burn)
        .mul(w(sd))
        .div_floor(w(total.max(1)))
        .to_u64()
        .expect("at most SD");
    (burn, drop)
}

/// What K4's sale did.
#[derive(Default, Debug)]
struct Sale {
    base: u64,
    quote: u64,
    fee: u64,
    pool_base: u64,
    levels: u32,
    /// Of the token owed: in all, from the levels.
    raised: u64,
    raised_levels: u64,
    /// Of the collateral, without fees: in all, to the levels, to the pool.
    sold: u64,
    to_levels: u64,
    to_pool: u64,
    fills: Vec<(Price, u64)>,
    last_level: Option<Price>,
    /// It ended because what is left of the collateral cannot pay for one more atom AT THE
    /// POOL (19 Dec, ruling A: never because of a level's price).
    out_of_collateral: bool,
    /// 19 Dec (ruling B's alarm): a cover's sale ended with need left at a pool that can sell
    /// none of the token (the reserve stands at its floor).
    dry: bool,
    /// Rule 9's `stopped`.
    stopped: u8,
}

impl Run {
    pub(crate) fn par(&self, mk: u32) -> crate::params::MarginParams {
        self.m.s2.markets[&mk].params
    }

    /// S2: the margin rows of the position K1 or rule 14 is looking at may be debited.
    pub(crate) fn covers2(&self, from: &Address) -> bool {
        self.x2
            .covering
            .as_ref()
            .is_some_and(|(who, mk)| from.beneficiary == *who && from.tag == *mk as u64)
    }

    // ----- M2, the borrow ---------------------------------------------------

    /// A repayment of `r` atoms of token `t` by a position's `ds` shares:
    /// the figures (M2). The caller moves the money.
    ///
    /// Run 5 (the coordinator's (xiv)): a repayment smaller than the debt
    /// that would lower `SD` by nothing is REFUSED, `too little to repay`,
    /// when the action ITSELF brought what repays (`own`: `toMargin` of the
    /// token owed, a margin take's delivery, `payBack`'s sale). A deposit an
    /// action only FOUND in the row (M1: a stranger's, or the owner's own
    /// transfer) repays as before, and so does a cover step: nobody is
    /// refused by an atom somebody else sent.
    fn repay(&mut self, mk: u32, t: usize, ds: &mut u128, r: u64, own: bool) -> R<()> {
        let f = self.f();
        let d = &mut self.m.s2.markets.get_mut(&mk).expect("market").debt[t];
        let owes = debt_of(*ds, d.sd, d.ds);
        let (burn, drop) = repay_figures(*ds, owes, d.sd, d.ds, r, f);
        // PLANTED (RepayForNothing): the rule before run 5.
        if own && r < owes && drop == 0 && !f.has(Fault::RepayForNothing) {
            return no("too little to repay");
        }
        // PLANTED (RepayLowersByAmount): `SD` falls by `r`, not by `drop`.
        d.sd -= if f.has(Fault::RepayLowersByAmount) {
            r.min(d.sd)
        } else {
            drop
        };
        d.ds -= burn;
        *ds -= burn;
        let pot = r.checked_sub(drop).ok_or("fault: repay")?;
        let m = self.mk(mk);
        if t == 0 {
            m.fx = add(m.fx, pot)?;
        } else {
            m.fy = add(m.fy, pot)?;
        }
        Ok(())
    }

    /// M2: while a position holds a token it owes, a repayment
    /// MARGIN -> POOL (`"repay"`). Answers what was repaid. `own`: the
    /// action itself brought what repays (`repay`, run 5).
    pub(crate) fn m2(&mut self, who: &str, mk: u32, p: &mut Position, own: bool) -> R<u64> {
        let tokens = [self.m.markets[&mk].base, self.m.markets[&mk].quote];
        let mut repaid = 0;
        for t in 0..2 {
            if p.ds[t] == 0 {
                continue;
            }
            let owes = self.m.debt(mk, t, p.ds[t]);
            if owes == 0 {
                // Shares that owe nothing are removed.
                let d = &mut self.m.s2.markets.get_mut(&mk).expect("market").debt[t];
                d.ds -= p.ds[t];
                p.ds[t] = 0;
                continue;
            }
            let r = p.held[t].min(owes);
            if r == 0 {
                continue;
            }
            self.repay(mk, t, &mut p.ds[t], r, own)?;
            p.held[t] -= r;
            self.send(
                tokens[t],
                Address::margin(who, mk),
                Address::pool(mk),
                r,
                Data::new("repay", mk),
            )?;
            repaid += r;
        }
        Ok(repaid)
    }

    /// 9m step 3: the sender's position borrows `b` of token `t` from the pool.
    pub(crate) fn borrow(&mut self, mk: u32, t: usize, p: &mut Position, b: u64) -> R<()> {
        let f = self.f();
        let token = [self.m.markets[&mk].base, self.m.markets[&mk].quote][t];
        // PLANTED (ShareTokenNotLent): a test of what the market's tokens are.
        if f.has(Fault::ShareTokenNotLent) {
            let m = &self.m.markets[&mk];
            if [m.base, m.quote]
                .iter()
                .any(|t| self.m.share_of(*t).is_some())
            {
                return no("not lendable");
            }
        }
        let d = &mut self.m.s2.markets.get_mut(&mk).expect("market").debt[t];
        // PLANTED (SharesAfterDebt): the shares are worked out after `SD` was raised.
        let sd = if f.has(Fault::SharesAfterDebt) {
            d.sd.saturating_add(b)
        } else {
            d.sd
        };
        let shares = if d.ds == 0 {
            (b as u128) << 32
        } else {
            w(b).mul(w(d.ds))
                .div_ceil(w(sd.max(1)))
                .to_u128()
                .ok_or("overflow")?
        };
        p.ds[t] = p.ds[t].checked_add(shares).ok_or("overflow")?;
        d.ds = d.ds.checked_add(shares).ok_or("overflow")?;
        d.sd = add(d.sd, b)?;
        p.held[t] = add(p.held[t], b)?;
        if f.has(Fault::WeakestByBorrowed) {
            let key = (self.sender.clone(), mk);
            let was = self.m.s2.borrowed.entry(key).or_default();
            was[t] = was[t].saturating_add(b);
        }
        let me = Address::margin(&self.sender, mk);
        self.send(token, Address::pool(mk), me, b, Data::new("borrow", mk))
    }

    // ----- K1, K2 -------------------------------------------------------------

    /// K1'S TURN (run 5, the coordinator's decision on K1's order, 19 Dec): the two tokens
    /// in the order a cover step looks at them: the token whose turn it is (the market's
    /// `cover_turn`, quote at first), then the other. A step that covered leaves the turn
    /// with the token it did not cover (`cover_step`).
    /// PLANTED (CoverFixedOrder): quote, then base, always (the rule before).
    pub(crate) fn cover_order(&self, mk: u32) -> [usize; 2] {
        let turn = self
            .m
            .s2
            .markets
            .get(&mk)
            .map_or(1, |m2| m2.cover_turn as usize);
        if self.f().has(Fault::CoverFixedOrder) || turn == 1 {
            [1, 0]
        } else {
            [0, 1]
        }
    }

    /// K1 and rule 14, one look: the weakest position of the token whose turn it is,
    /// then the other token's (`cover_order`);
    /// the first that is not inside (M3 after M1) gets one cover step.
    fn cover_one(&mut self, mk: u32, skip_sender: bool) -> R<bool> {
        let f = self.f();
        for t in self.cover_order(mk) {
            let skip = skip_sender.then(|| self.sender.clone());
            let who = if f.has(Fault::CoverOldestFirst) {
                // PLANTED: the position that has owed longest, not the index's first entry.
                self.m
                    .s2
                    .owing
                    .iter()
                    .filter(|((a, m), _)| {
                        *m == mk
                            && Some(a) != skip.as_ref()
                            && self
                                .m
                                .s2
                                .positions
                                .get(&(a.clone(), mk))
                                .is_some_and(|p| p.ds[t] > 0)
                    })
                    .min_by_key(|(_, n)| **n)
                    .map(|((a, _), _)| a.clone())
            } else {
                self.m
                    .s2
                    .weakest(mk, t, skip.as_deref())
                    .map(|(a, _)| a.clone())
            };
            let Some(who) = who else { continue };
            self.x2.covering = Some((who.clone(), mk));
            if !self.x2.looked.contains(&(who.clone(), mk)) {
                self.x2.looked.push((who.clone(), mk));
            }
            // M1 first: a deposit the row holds counts (and repays, M2).
            let p = if f.has(Fault::CoverWithoutCount) {
                self.position_of(&who, mk)
            } else {
                self.count_of(&who, mk)?
            };
            let mut covered = p.ds[t] > 0 && !self.m.inside_position(mk, &p);
            if covered {
                covered = !self.left_outside(&who, mk, t, &p) && self.cover_step(&who, mk, t, p)?;
            }
            self.x2.covering = None;
            if covered {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// H of 22:30, THE SERVICE'S RULE, in the model behind `s2.no_booking` (a state made by
    /// hand): a position K1 cannot cover in full is LEFT OUTSIDE. Whether a cover step of
    /// this position would reach K5's cap or K6 is found by a trial of the step; if so no
    /// step is made, and event 19 says what the sale of all its collateral would leave
    /// unpaid. PLANTED (ShortBooked): the step is made, and K6 books.
    /// THE TRIAL IS THE VERY STEP THAT IS MADE (19 Dec, found by the stage 2 service's
    /// builder): its amount is `cover_amount`, the one function the step itself asks, with
    /// the action that follows (K1b's `ahead`) and the order that leaves (rule 16b's), on
    /// the state the step is made on. PLANTED (TrialWithoutAction): the trial as it was,
    /// its amount searched WITHOUT the action that follows; where K1b's step is larger the
    /// trial says "can be covered in full" and the step then books.
    fn left_outside(&mut self, who: &str, mk: u32, t: usize, p: &Position) -> bool {
        if !self.m.s2.no_booking || self.f().has(Fault::ShortBooked) {
            return false;
        }
        let ahead = if self.f().has(Fault::TrialWithoutAction) {
            None
        } else {
            self.x2.ahead.clone()
        };
        // (A search that fails: the step itself then says so.)
        let Ok(amount) = self.cover_amount(who, mk, t, p, ahead) else {
            return false;
        };
        let mut trial = self.m.run(self.time, &self.sender);
        trial.x2.trial = true;
        trial.x2.covering = Some((who.to_string(), mk));
        trial.x2.to_pot = self.x2.to_pot;
        trial.x2.cover_target = Some(amount);
        if !matches!(trial.cover_step(who, mk, t, p.clone()), Ok(true)) {
            return false;
        }
        let Some(c) = trial.x2.covers.last() else {
            return false;
        };
        let due = mul_div_floor(c.sold, self.par(mk).penalty_ppm as u64, PPM) as u64;
        if c.loss == 0 && c.penalty >= due {
            return false;
        }
        if !self.x2.shorts.iter().any(|s| s.0 == mk && s.1 == t) {
            self.x2.shorts.push((mk, t, c.loss));
        }
        true
    }

    /// K1: before a trade, up to `covers_per_action` cover steps. Run 4
    /// (the coordinator's (i), candidate B): before an action's own TAKING
    /// legs (`taking`) the sender's own position is covered like any other.
    /// `payBack`'s own K1 (rule 15) still passes over it. (The clock's K1, K1c, covers
    /// whoever is the weakest: `k1_steps` from the clock step.)
    pub(crate) fn k1(&mut self, mk: u32, taking: bool) -> R<u32> {
        // PLANTED (K1PassesOwn): the rule before run 4, the sender's own position
        // passed over before a take. PLANTED (PayBackCoversOwn): `payBack` covers it too.
        let pass_own = if taking {
            self.f().has(Fault::K1PassesOwn)
        } else {
            !self.f().has(Fault::PayBackCoversOwn)
        };
        self.k1_steps(mk, pass_own)
    }

    /// E of 22:30: K1 before something is taken out of a margin row or a lend order, the
    /// sender's own position covered like any other. Its transfers and steps are counted
    /// apart (`More::out`), so the action's own row of section 6 stays exact.
    pub(crate) fn k1_out(&mut self, mk: u32) -> R<u32> {
        let (sent, steps) = (self.transfers.len(), self.x2.covers.len());
        let n = self.k1(mk, true)?;
        self.x2.out_k1.0 += self.transfers.len() - sent;
        self.x2.out_k1.1 += self.x2.covers.len() - steps;
        Ok(n)
    }

    /// K1's steps: up to `covers_per_action` in the action, the clock's counted.
    /// `pass_own`: the sender's own position is passed over.
    pub(crate) fn k1_steps(&mut self, mk: u32, pass_own: bool) -> R<u32> {
        if !self.m.s2.is_open(bit::COVER) {
            return Ok(0);
        }
        let most = if self.f().has(Fault::K1Unbounded) {
            u32::MAX
        } else {
            self.par(mk).covers_per_action
        };
        let mut n = 0u32;
        // The cover steps the action's clock step made (K1c) count toward the action's bound.
        let done = self.x2.k1_covers;
        while n.saturating_add(done) < most && self.cover_one(mk, pass_own)? {
            n += 1;
        }
        self.x2.k1_covers += n;
        Ok(n)
    }

    /// Rule 9's legs call this before their first leg: K1, then K2's reading
    /// of the weakest. Answers whether the market must be read again.
    pub(crate) fn k1_first2(&mut self, mk: u32, buy: bool, l: &mut Legs) -> R<bool> {
        if l.k1 || !self.m.s2.is_open(bit::COVER) || !self.m.s2.markets.contains_key(&mk) {
            return Ok(false);
        }
        l.k1 = true;
        if self.x2.trial {
            // K1b: a trial of the legs alone.
            self.k2_start(mk, buy);
            return Ok(true);
        }
        let mut ahead = false;
        if !self.f().has(Fault::CoversAfterLegs) {
            l.covers = self.k1(mk, true)?;
            let (n, hold) = self.k1b(mk)?;
            l.covers += n;
            ahead = hold;
        }
        self.k2_start(mk, buy);
        self.hold_after_k1(mk);
        self.x2.hold_ends |= ahead;
        Ok(true)
    }

    /// K1b (run 5, the coordinator's 21:00 decision, point 6; r4: "covers before the
    /// action that causes them"): after K1 and before the first leg, the action's own
    /// legs are worked out AS A TRIAL on the state as it stands. While the trial leaves a
    /// weakest position (`weakest(quote)`, then `weakest(base)`; anybody's) not inside
    /// its line: if the action has cover steps left (`covers_per_action`, K1's steps
    /// counted), that position gets one cover step NOW, on the state before the legs,
    /// of the least amount (K3's search) after which the trial of the legs leaves it
    /// inside (the whole debt if none does); if it has none left, the legs end before
    /// their first (K1a). Answers the steps made and whether the legs end.
    /// PLANTED (CoverAfterCause): no step before the legs; K1 runs after them.
    /// PLANTED (CausePastBound): the legs run although the trial leaves somebody outside.
    fn k1b(&mut self, mk: u32) -> R<(u32, bool)> {
        let f = self.f();
        let Some(action) = self.x2.action.clone() else {
            return Ok((0, false));
        };
        if self.m.s2.markets[&mk].debt.iter().all(|d| d.sd == 0) || f.has(Fault::NoCoverAhead) {
            return Ok((0, false));
        }
        if f.has(Fault::CoverAfterCause) {
            self.x2.after_cause = Some(mk);
            return Ok((0, false));
        }
        let most = if f.has(Fault::K1Unbounded) {
            u32::MAX
        } else {
            self.par(mk).covers_per_action
        };
        let mut n = 0;
        // PLANTED (K1PassesOwn, the rule before run 4): the sender's own position is passed
        // over here as it is in K1.
        let own = f.has(Fault::K1PassesOwn).then(|| self.sender.clone());
        // PLANTED (CausePastBound): the legs run although they leave somebody outside.
        // (LegsPastBacklog, K1a's fault, is the same failing seen from K1: where K1 left
        // somebody outside, the trial leaves them outside too, so it is planted here as well.)
        let past = f.has(Fault::CausePastBound)
            || f.has(Fault::LegsPastBacklog)
            || f.has(Fault::HoldSkipped);
        loop {
            let mut trial = self.m.run(self.time, &self.sender);
            trial.x2.trial = true;
            if trial.act(&action).is_err() {
                // The action will be refused: it causes nothing.
                return Ok((n, false));
            }
            // (K1's turn decides which of two the trial leaves outside is covered first.)
            let outside = self.cover_order(mk).into_iter().find_map(|t| {
                trial
                    .m
                    .s2
                    .weakest(mk, t, own.as_deref())
                    .filter(|(_, p)| !trial.m.inside_position(mk, p))
                    .map(|(who, _)| (who.clone(), t))
            });
            let Some((who, t)) = outside else {
                return Ok((n, false));
            };
            if self.x2.k1_covers >= most {
                return Ok((n, !past));
            }
            // M1 first, as K1 does.
            self.x2.covering = Some((who.clone(), mk));
            if !self.x2.looked.contains(&(who.clone(), mk)) {
                self.x2.looked.push((who.clone(), mk));
            }
            let p = self.count_of(&who, mk)?;
            let mut covered = false;
            if p.ds[t] > 0 {
                self.x2.ahead = Some(action.clone());
                self.x2.to_pot = true;
                covered = !self.left_outside(&who, mk, t, &p) && self.cover_step(&who, mk, t, p)?;
                self.x2.ahead = None;
                self.x2.to_pot = false;
            }
            self.x2.covering = None;
            if !covered {
                // Nothing of it can be covered (the sender's own row, emptied by M1).
                return Ok((n, !past));
            }
            self.x2.k1_covers += 1;
            n += 1;
        }
    }

    /// C of 21:50 (NO THINNING; r4's sixth addition: the order leaves at its end, positions
    /// still needing it are covered THEN): THE COVERS A LEND ORDER'S LEAVING CAUSES ARE MADE
    /// FIRST, at the state before it leaves. After K1 and K1a's test: while `weakest(t)` of
    /// the token the order offers, anybody's, would not be inside its line (M3) with the
    /// order's counted size out of `B` (`inside_without`): if the action has a cover step
    /// left (`covers_per_action`; K1's steps counted), that position gets ONE cover step
    /// now, of the least amount (K3's search) after which it is inside WITHOUT the order, or
    /// owes nothing (the whole debt if no amount does); its penalty goes to the pool's fee
    /// pot and nobody is rewarded, as for any cover made ahead (K1b). If no step is left the
    /// order does not leave in this action. Answers whether it leaves. No position but the
    /// weakest is read. The steps and their transfers are counted with K1's before a taking
    /// out (`More::out`).
    /// PLANTED (LeavesBeforeCovers): no cover, it leaves. PLANTED (LeavePastBound): it
    /// leaves although a position that needs it has had no step.
    pub(crate) fn covers_before_leaving(&mut self, id: u64) -> R<bool> {
        let (sent, steps) = (self.transfers.len(), self.x2.covers.len());
        let leaves = self.leaving_covers(id);
        self.x2.out_k1.0 += self.transfers.len() - sent;
        self.x2.out_k1.1 += self.x2.covers.len() - steps;
        leaves
    }

    fn leaving_covers(&mut self, id: u64) -> R<bool> {
        let f = self.f();
        let Some((mk, t)) = self
            .m
            .s2
            .lend_orders
            .get(&id)
            .filter(|lo| lo.sl > 0)
            .map(|lo| (lo.key.0, crate::lend::lent_token(lo.key.1)))
        else {
            return Ok(true);
        };
        if !self.m.s2.is_open(bit::COVER) || f.has(Fault::LeavesBeforeCovers) {
            return Ok(true);
        }
        let most = if f.has(Fault::K1Unbounded) {
            u32::MAX
        } else {
            self.par(mk).covers_per_action
        };
        loop {
            let needs = self
                .m
                .s2
                .weakest(mk, t, None)
                .filter(|(_, p)| !self.m.inside_without(mk, p, id))
                .map(|(who, _)| who.clone());
            let Some(who) = needs else {
                return Ok(true);
            };
            if self.x2.k1_covers >= most {
                return Ok(f.has(Fault::LeavePastBound));
            }
            // M1 first, as K1 does.
            self.x2.covering = Some((who.clone(), mk));
            if !self.x2.looked.contains(&(who.clone(), mk)) {
                self.x2.looked.push((who.clone(), mk));
            }
            let p = self.count_of(&who, mk)?;
            if p.ds[t] == 0 || self.m.inside_without(mk, &p, id) {
                // What M1 counted (a deposit its row held) took it inside without the order.
                self.x2.covering = None;
                continue;
            }
            self.x2.leaving = Some(id);
            self.x2.to_pot = true;
            let covered = !self.left_outside(&who, mk, t, &p) && self.cover_step(&who, mk, t, p)?;
            self.x2.leaving = None;
            self.x2.to_pot = false;
            self.x2.covering = None;
            if !covered {
                return Ok(f.has(Fault::LeavePastBound));
            }
            self.x2.k1_covers += 1;
        }
    }

    /// (THE LEAVER'S-WAIT TRIAL only; `s2.leaver`, off by default: nothing here runs.) A
    /// PRESS for the requests of market `mk` whose notice has ended, the earliest end first
    /// (then by account): each leaves as a lender's order does under rule 16b. A press that
    /// runs out of cover steps stops there: the next press goes on.
    pub(crate) fn exit_leavings(&mut self, mk: u32) -> R<()> {
        use crate::stage2::LeaverTrial;
        if self.m.s2.leaver == LeaverTrial::Off || self.x2.trial {
            return Ok(());
        }
        let now = self.time;
        let mut due: Vec<(u32, String)> = self
            .m
            .s2
            .exit_ends
            .iter()
            .filter(|((_, m), ends)| *m == mk && **ends <= now)
            .map(|((who, _), ends)| (*ends, who.clone()))
            .collect();
        due.sort();
        for (_, who) in due {
            if !self.exit_leaves(mk, &who)? {
                self.x2.leaver.kept += 1;
                break;
            }
        }
        Ok(())
    }

    /// One request at or after its notice's end. K1 first, as before anything is taken out
    /// (the sender's own position covered like any other); if somebody is still outside,
    /// nothing moves (K1a). Then THE COVERS ITS LEAVING CAUSES, at the state before it
    /// leaves: while `weakest(t)` (the token whose turn it is first) would not be inside its
    /// line with the leaving shares' part of both reserves gone (B2: or `SD[t]` would be
    /// over the debt limit of what is left), that position gets one cover step of the least
    /// amount after which it is (the whole debt if no amount does), penalty to the fee pot,
    /// nobody rewarded; no step left in the action: nothing of the request moves. Then the
    /// shares leave by a slice of their own generation, as many as the floors and the debt
    /// limit allow. B1 and B2 ask the covers for all of the request the floors allow; B0
    /// for the shares the debt limit allows as the state stands. Answers false when the
    /// cover steps ran out.
    fn exit_leaves(&mut self, mk: u32, who: &str) -> R<bool> {
        use crate::stage2::LeaverTrial;
        let to_limit = self.m.s2.leaver == LeaverTrial::ToLimit;
        let key = (who.to_string(), mk);
        let waiting = |run: &Run| -> (u32, u64) {
            let Some(e) = run.m.s2.exits.get(&key) else {
                return (0, 0);
            };
            let shares = run
                .m
                .s2
                .exit_figures(who, mk)
                .map_or(0, |(shares, _)| shares);
            (e.g, shares)
        };
        let (g, back) = waiting(self);
        if back == 0 {
            return Ok(true);
        }
        // What the floors allow of it, and (B1, and the slice itself) the debt limit.
        let fits = |run: &Run, n: u64, limit: bool| -> bool {
            let [x, y] = run.m.reserves_less(mk, n);
            // (19 Dec, ruling C: with `limit` the trial asks what the slice asks: the floors,
            // the debt limit on what the pool can sell, I16 for the weakest of each token.)
            x >= MIN_RESERVE
                && y >= MIN_RESERVE
                && (!limit || run.m.slice_fits(mk, &run.m.slice_cut(mk), x, y))
        };
        let within = self.m.s2.leaver == LeaverTrial::WithinLimit;
        let n = largest(back, |n| fits(self, n, within));
        if n == 0 {
            // (B0: the debt limit holds it all; the wait goes on.)
            return Ok(true);
        }
        if !self.m.s2.is_open(bit::COVER) {
            return self.exit_slice(mk, g, largest(n, |n| fits(self, n, true)));
        }
        // K1, then K1a's test.
        let (sent, steps) = (self.transfers.len(), self.x2.covers.len());
        self.k1(mk, true)?;
        let most = self.par(mk).covers_per_action;
        let mut leaves = !self.somebody_outside(mk);
        while leaves {
            let needs = self.cover_order(mk).into_iter().find_map(|t| {
                self.m
                    .s2
                    .weakest(mk, t, None)
                    .filter(|(_, p)| {
                        !self.m.inside_reserve_less(mk, p, n)
                            || (to_limit && !self.m.limit_fits_less(mk, t, n))
                    })
                    .map(|(who, _)| (who.clone(), t))
            });
            let Some((weak, t)) = needs else {
                break;
            };
            if self.x2.k1_covers >= most {
                leaves = false;
                break;
            }
            // M1 first, as K1 does.
            self.x2.covering = Some((weak.clone(), mk));
            if !self.x2.looked.contains(&(weak.clone(), mk)) {
                self.x2.looked.push((weak.clone(), mk));
            }
            let p = self.count_of(&weak, mk)?;
            if p.ds[t] == 0
                || (self.m.inside_reserve_less(mk, &p, n)
                    && !(to_limit && !self.m.limit_fits_less(mk, t, n)))
            {
                self.x2.covering = None;
                continue;
            }
            let inside = self.m.inside_position(mk, &p);
            self.x2.leaving_shares = Some(n);
            self.x2.to_pot = true;
            let covered =
                !self.left_outside(&weak, mk, t, &p) && self.cover_step(&weak, mk, t, p)?;
            self.x2.leaving_shares = None;
            self.x2.to_pot = false;
            self.x2.covering = None;
            if !covered {
                leaves = false;
                break;
            }
            self.x2.k1_covers += 1;
            self.x2.leaver.covers += 1;
            self.x2.leaver.covers_inside += inside as u32;
        }
        self.x2.out_k1.0 += self.transfers.len() - sent;
        self.x2.out_k1.1 += self.x2.covers.len() - steps;
        if !leaves {
            return Ok(false);
        }
        // The covers moved the pool: what the floors and the debt limit allow now.
        let (g, back) = waiting(self);
        let n = largest(n.min(back), |n| fits(self, n, true));
        self.exit_slice(mk, g, n)
    }

    fn exit_slice(&mut self, mk: u32, g: u32, n: u64) -> R<bool> {
        if n > 0 {
            self.x2.only_gen = Some(g);
            let left = self.slice(mk, Some(n));
            self.x2.only_gen = None;
            let left = left?;
            self.x2.leaver.left += (left > 0) as u32;
            self.x2.leaver.shares += left;
        }
        Ok(true)
    }

    /// C4's bound (run 5, the coordinator's 22:30 decision, B; r4 section 4, "interest is
    /// never charged past what the worst level can pay"): the most of the interest `i` of
    /// token `t` that a clock step charges. `ok(j)`: with `SD[t] + j`, `weakest(t)` can be
    /// covered in full (`Model::payable_with`). `ok(i)`: all of it. Else, not `ok(0)`:
    /// nothing. Else `lo = 0`, `hi = i`; while `hi - lo > 1`: `mid = lo + floor((hi - lo) / 2)`,
    /// `ok(mid)` moves `lo`, anything else moves `hi`; the step charges `lo` (rounding always
    /// toward "can be covered"). At most 64 trials after the two, nothing sent, the rows read
    /// are the weakest's and W's. No position owes `t`: all of it.
    /// PLANTED (InterestBoundOff): all of it, always. (InterestBoundAtLine): `ok` is M3,
    /// "inside its line". (InterestBoundOther): the position after the weakest in the index.
    /// 19 DEC (the coordinator's ruling on the stream's finding, point 3: no action leaves
    /// the pool less above its floor than is lent): `ok(j)` ALSO asks that THE TOKENS ARE
    /// THERE AT THE POOL AS IT STANDS: `R[t] + B >= SD[t] + j + floor[t]`, `B` the same
    /// counted sizes. The test above reads the reserves at the average, and a pool that a
    /// trade or a slice left at its bound stands under the average's reserve of the token:
    /// without this a clock step's interest puts what is lent over what the pool can sell
    /// (the stream of 19 Dec, seed 2: by 2 atoms).
    /// PLANTED (InterestPastSellable): not asked.
    pub(crate) fn interest_bound(&self, mk: u32, t: usize, i: u64) -> u64 {
        let f = self.f();
        if i == 0 || f.has(Fault::InterestBoundOff) {
            return i;
        }
        let Some((first, weakest)) = self.m.s2.weakest(mk, t, None) else {
            return i;
        };
        let p = if f.has(Fault::InterestBoundOther) {
            match self.m.s2.weakest(mk, t, Some(first.as_str())) {
                Some((_, p)) => p,
                None => return i,
            }
        } else {
            weakest
        };
        let at_line = f.has(Fault::InterestBoundAtLine);
        let stands = {
            let m = &self.m.markets[&mk];
            [m.x, m.y][t] as u128
        };
        let ok = |j: u64| {
            self.m
                .payable_figures(mk, t, p, j, at_line)
                .is_some_and(|(line, c, owed, b)| {
                    line.inside(c, owed, b)
                        && (f.has(Fault::InterestPastSellable)
                            || stands + b >= line.sd as u128 + line.floor as u128)
                })
        };
        if ok(i) {
            return i;
        }
        if !ok(0) {
            return 0;
        }
        let (mut lo, mut hi) = (0u64, i);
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

    /// K1a (run 5, the coordinator's 21:00 decision, point 2): whether a
    /// weakest position of either token, the sender's own or not, is not
    /// inside its line (M3) as the state stands.
    pub(crate) fn somebody_outside(&self, mk: u32) -> bool {
        [1usize, 0].iter().any(|t| {
            self.m
                .s2
                .weakest(mk, *t, None)
                .is_some_and(|(_, p)| !self.m.inside_position(mk, p))
        })
    }

    /// K1a for a trade: after K1, while somebody is outside, the action's own
    /// legs END before their first (`stopped = 2`); the covers stand.
    /// PLANTED (LegsPastBacklog): the legs go on.
    fn hold_after_k1(&mut self, mk: u32) {
        let f = self.f();
        self.x2.hold_ends = !f.has(Fault::LegsPastBacklog)
            && !f.has(Fault::HoldSkipped)
            && self.somebody_outside(mk);
    }

    /// Rule 4: what comes before a conversion's legs (an entry whose amounts are not in the
    /// proportion of the pool's rows): K1b, K2 and K1a's test. K1 ITSELF HAS BEEN MADE
    /// (run 5, the coordinator's decision of 19 Dec: one rule for both entries; `before2`,
    /// `enter_first2`): the proportion is read here from the rows the clock step and K1
    /// left, the state the entry is made in, and no second K1 follows.
    /// PLANTED (EnterPoolNoCovers, the rule before): K1 is made HERE, only where the rows
    /// as the action found them say "a conversion".
    pub(crate) fn k1_enter2(&mut self, mk: u32, base: u64, quote: u64) -> R<()> {
        if !self.m.s2.is_open(bit::COVER) || !self.m.s2.markets.contains_key(&mk) {
            return Ok(());
        }
        if self.x2.in_proportion {
            // Rule 4c: the covers were made before the figure was read; no legs follow.
            return Ok(());
        }
        let m = &self.m.markets[&mk];
        let (rx, ry) = (m.x as u128 + m.fx as u128, m.y as u128 + m.fy as u128);
        let excess = w(base).mul(w(ry)).cmp(&w(quote).mul(w(rx)));
        if excess.is_ne() {
            if self.x2.trial {
                self.k2_start(mk, excess.is_lt());
                return Ok(());
            }
            let mut ahead = false;
            if !self.f().has(Fault::CoversAfterLegs) {
                if self.f().has(Fault::EnterPoolNoCovers) {
                    self.k1(mk, true)?;
                }
                ahead = self.k1b(mk)?.1;
            }
            // Too much base: the conversion sells it, into the bids.
            self.k2_start(mk, excess.is_lt());
            self.hold_after_k1(mk);
            self.x2.hold_ends |= ahead;
        }
        Ok(())
    }

    /// K2 and K2a, at the start of the action's own legs: `weakest(t)` of
    /// the token whose lender side the trade takes from (a sell takes bids,
    /// quote's lenders; a buy takes asks, base's), its `B`, and whether it
    /// is inside its line.
    pub(crate) fn k2_start(&mut self, mk: u32, buy: bool) {
        self.x2.k2 = None;
        let f = self.f();
        if !self.m.s2.is_open(bit::COVER) || (f.has(Fault::K2Off) && f.has(Fault::K2aOff)) {
            return;
        }
        let t = if buy { 0 } else { 1 };
        let Some((_, p)) = self.m.s2.weakest(mk, t, None) else {
            return;
        };
        let (c, d) = (p.held[1 - t], self.m.debt(mk, t, p.ds[t]));
        let line = self.m.line(mk, t);
        let (counted, b) = self.m.reached(&line, mk, c, d);
        let backlog = !f.has(Fault::K2aOff) && !line.inside(c, d, b);
        self.x2.k2 = Some(K2 {
            line,
            c,
            d,
            b,
            counted,
            backlog,
            first: !f.has(Fault::K2Off),
        });
    }

    /// Before a level leg that takes `q` of the level's `R`. K2a: the
    /// weakest was not inside when the legs began, and the level's open
    /// generation is lendable: the legs end. K2: whether the weakest would
    /// not be inside with `B` lowered by `ceil(counted size * q / R)`. If
    /// so the legs end before this leg; if not, `B` is lowered by it.
    ///
    /// WHERE K2a CAN BE THE RULE THAT ENDS A LEG (run 5, the coordinator's 22:30 decision, F,
    /// and his answer 3; a finding, K2a is not struck): `sale`: the sale of `payBack`, which
    /// K1a never stops (vector `payback-lend-level-held`). A TRADE's legs are ended before
    /// their first by K1a, and by K1b's last resort, whenever somebody is outside, so there
    /// K2a's condition can never be the one: THE CHECK: the model panics if it is. (A trial
    /// of the legs, K1b's, is no leg. `LegsPastBacklog` planted is a rule set of earlier
    /// times, where K2a was the rule that ended a trade's leg: the check stands aside.)
    /// PLANTED (HoldSkipped): K1a and K1b's last resort are skipped: the check trips.
    pub(crate) fn k2_ends2(&mut self, key: LevelKey, g: u32, q: u64, sale: bool) -> bool {
        let earlier = self.f().has(Fault::LegsPastBacklog);
        let trial = self.x2.trial;
        // WHICH GENERATION K2a AND K2 SPEAK OF (19 Dec, the coordinator's decision on the three
        // from the service, 2: the words are the rule): one whose `SL > 0`, lendable shares
        // that a position may count in its `B`. A generation that keeps its lend row with
        // `SL = 0` (every order of kind LEND in it has stopped being lendable, rule 16b) is
        // counted in nobody's `B`: a leg that takes from it lowers nothing, and neither K2a
        // nor K2 ends it. PLANTED (K2aByRow): the row alone decides, the reading before.
        let by_row = self.f().has(Fault::K2aByRow);
        let lendable = self
            .m
            .s2
            .lend
            .get(&(key, g))
            .is_some_and(|lg| by_row || lg.sl > 0);
        let Some(k) = &mut self.x2.k2 else {
            return false;
        };
        if !lendable {
            return false;
        }
        if k.backlog {
            assert!(
                sale || trial || earlier,
                "K2a's condition would end a trade's leg: the weakest position was outside when the legs began, and K1a did not end them"
            );
            return true;
        }
        if !k.first {
            return false;
        }
        let Some(at) = k
            .counted
            .iter()
            .position(|(kk, gg, _)| *kk == key && *gg == g)
        else {
            return false;
        };
        let r = self.m.levels[&key].gens[&g].r;
        let size = k.counted[at].2.min(r);
        let cut = mul_div_ceil(size, q, r.max(1));
        let less = k.b.saturating_sub(cut);
        if !k.line.inside(k.c, k.d, less) {
            return true;
        }
        k.b = less;
        k.counted[at].2 = size.saturating_sub(cut.min(u64::MAX as u128) as u64);
        false
    }

    // ----- K3 to K6 -------------------------------------------------------------

    /// K4's sale: the collateral of a position owing `t` is sold for `t`,
    /// best price first across the pool and the levels, until `target` of
    /// `t` is raised (a long sells base and stops at the least amount that
    /// reaches it; a short buys exactly `target` base), the collateral
    /// cannot pay for another atom with its fee, or the level bound is met.
    /// Figures only: the caller sends the transfers.
    fn sale(&mut self, mk: u32, t: usize, target: u64, held_c: u64, o: &SaleOpts) -> R<Sale> {
        let f = self.f();
        let ppm = self.m.markets[&mk].fee_ppm;
        let sell = t == 1;
        let (side, book) = if sell { (SELL, BID) } else { (BUY, ASK) };
        let mut s = Sale::default();
        let mut left = held_c;
        let mut used = 0u32;
        // The most that can be paid with its fee on top.
        let afford =
            |left: u64| largest(left, |a| a as u128 + fee(a, ppm, f) as u128 <= left as u128);
        if o.bounded {
            self.k2_start(mk, !sell);
        }
        // 19 Dec (rulings A and D): a level at which a cover can trade nothing is NO LEVEL:
        // from there the sale goes on as on an empty book.
        let mut no_levels = false;
        loop {
            let need = target - s.raised.min(target);
            if need == 0 {
                break;
            }
            if used >= o.levels {
                s.stopped = 1;
                break;
            }
            let found = if no_levels {
                None
            } else {
                self.m.best(mk, book)
            };
            if let (true, Some((key, g))) = (sell, found) {
                if !can_buy(self.m.levels[&key].gens[&g].r, Price::from_rank(key.2)) {
                    self.close(key, g)?;
                    used += 1;
                    continue;
                }
            }
            // (Point 6, 2 and 4: a cover's pool legs are priced from the kept product and
            // hand over to a level as a take's do.)
            let (x, y, k) = {
                let m = &self.m.markets[&mk];
                (m.x, m.y, m.k)
            };
            let band = if o.bounded {
                self.band2(mk, x, y)
            } else if let Some(slow) = o.worst {
                // (The candidate.) The band's edge from that average; 9b's
                // other bound is not a cover's.
                Band {
                    rr: Some(clock::ref_reserves(x, y, slow)),
                    speed: self.par(mk).speed_ppm,
                    sd: [0, 0],
                }
            } else {
                Band::NONE
            };
            let level = found.filter(|(k, _)| {
                let p = Price::from_rank(k.2);
                o.limit.is_none_or(|l| within(side, p, l, f))
                    // (The candidate.) A level beyond the edge is not taken.
                    && !(o.worst.is_some() && band.beyond(!sell, p.scaled()))
                    // Rule 15 (run 5): nor one under the position's own break-even.
                    && o.own.is_none_or(|e| e.level(sell, p))
            });
            // Rule 15's `stopped` = 4 (the coordinator's readings at rule 15, 19 Dec): the
            // position's OWN BREAK-EVEN ended the sale. 3 goes before 4: where the band left
            // pool trade undone in the same sale, the result says 3.
            // PLANTED (EvenCodeOff): never said. PLANTED (EvenCodeFirst): 4 goes before 3.
            let even_ends = |s: &mut Sale| {
                if !f.has(Fault::EvenCodeOff)
                    && (s.stopped == 0 || (s.stopped == 3 && f.has(Fault::EvenCodeFirst)))
                {
                    s.stopped = 4;
                }
            };
            // The best level is within the sender's price and under his break-even.
            let passed_over = level.is_none()
                && found.is_some_and(|(k, _)| {
                    let p = Price::from_rank(k.2);
                    o.limit.is_none_or(|l| within(side, p, l, f))
                        && o.own.is_some_and(|e| !e.level(sell, p))
                });
            let pool_beats_limit = o.limit.is_none_or(|l| {
                let (yb, xq) = (w(y).mul(w(l.base)), w(x).mul(w(l.quote)));
                if sell {
                    yb > xq
                } else {
                    yb < xq
                }
            });
            if level.is_none() && !pool_beats_limit {
                if passed_over {
                    even_ends(&mut s);
                }
                break;
            }
            let pool_beats_level = level.is_none_or(|(key, _)| {
                let p = Price::from_rank(key.2);
                if sell {
                    sell_room(x, y, k, p, f) > 0
                } else {
                    buy_room(x, k, p, f) > 0
                }
            });
            if pool_beats_level {
                let mut bounds: Vec<Bound> = o.limit.iter().map(|l| Bound::Ratio(*l)).collect();
                if let Some((key, _)) = level {
                    bounds.push(Bound::Price(Price::from_rank(key.2)));
                }
                if sell {
                    // The least `dx` that raises what is needed.
                    let room = u64::MAX - x;
                    let reach = largest(room, |dx| sell_proceeds(x, y, k, dx, f) < need)
                        .saturating_add(1)
                        .min(room);
                    // Rule 15 (run 5): the pool's price after the leg is not under the
                    // position's own break-even.
                    let even = |dx: u64, dy: u64| {
                        o.own
                            .is_none_or(|e| e.pool(true, w(x).add(w(dx)), w(y - dy)))
                    };
                    let free = sell_pool_leg(x, y, k, reach, &bounds, f, |dx, dy| {
                        band.sell(x, y, dx, dy) && even(dx, dy)
                    });
                    let dx = free.min(afford(left));
                    let dy = sell_proceeds(x, y, k, dx, f);
                    if dx > 0 && dy > 0 {
                        let fe = fee(dx, ppm, f);
                        // Rule 15, the exact test: a leg that would leave the position
                        // weaker is not made, and the sale ends.
                        if o.own.is_some_and(|e| {
                            !e.holds(held_c - left + dx + fe, s.raised.saturating_add(dy))
                        }) {
                            even_ends(&mut s);
                            break;
                        }
                        let m = self.mk(mk);
                        m.x = add(m.x, dx)?;
                        m.y -= dy;
                        m.fx = add(m.fx, fe)?;
                        let after = (m.x, m.y);
                        s.base += dx;
                        s.quote = add(s.quote, dy)?;
                        s.fee = add(s.fee, fe)?;
                        s.pool_base += dx;
                        s.raised = add(s.raised, dy)?;
                        s.sold += dx;
                        s.to_pool += dx;
                        left -= dx + fe;
                        s.last_level = None;
                        self.x2.pool_legs.push(PoolLeg {
                            market: mk,
                            cover: o.cover,
                            buy: false,
                            before: (x, y),
                            after,
                        });
                        continue;
                    }
                    if sell_proceeds(x, y, k, free, f) > 0 {
                        // The pool would trade; the collateral cannot pay for it.
                        s.out_of_collateral = true;
                        break;
                    }
                    if o.bounded
                        && band.bounds()
                        && free < sell_pool_leg(x, y, k, reach, &bounds, f, even)
                    {
                        s.stopped = 3;
                    } else if o.own.is_some()
                        && free < sell_pool_leg(x, y, k, reach, &bounds, f, |_, _| true)
                    {
                        // The break-even cut the pool leg (at or before the band's edge).
                        even_ends(&mut s);
                    }
                } else {
                    // A buy of exactly what is needed.
                    let even = |dx: u64, dy: u128| {
                        o.own
                            .is_none_or(|e| e.pool(false, w(x - dx), w(y).add(w(dy))))
                    };
                    let free = buy_pool_leg(x, y, k, need, &bounds, f, |dx, dy| {
                        band.buy(x, y, dx, dy) && even(dx, dy)
                    });
                    let dx = largest(free, |dx| {
                        let dy = buy_cost(x, y, k, dx, f);
                        dy <= u64::MAX as u128
                            && dy + fee(dy as u64, ppm, f) as u128 <= left as u128
                    });
                    if dx > 0 {
                        let dy = narrow(buy_cost(x, y, k, dx, f))?;
                        let fe = fee(dy, ppm, f);
                        if o.own.is_some_and(|e| {
                            !e.holds(held_c - left + dy + fe, s.raised.saturating_add(dx))
                        }) {
                            even_ends(&mut s);
                            break;
                        }
                        let m = self.mk(mk);
                        m.x -= dx;
                        m.y = add(m.y, dy)?;
                        m.fy = add(m.fy, fe)?;
                        let after = (m.x, m.y);
                        s.base += dx;
                        s.quote = add(s.quote, dy)?;
                        s.fee = add(s.fee, fe)?;
                        s.pool_base += dx;
                        s.raised += dx;
                        s.sold = add(s.sold, dy)?;
                        s.to_pool = add(s.to_pool, dy)?;
                        left -= dy + fe;
                        s.last_level = None;
                        self.x2.pool_legs.push(PoolLeg {
                            market: mk,
                            cover: o.cover,
                            buy: true,
                            before: (x, y),
                            after,
                        });
                        continue;
                    }
                    if free > 0 {
                        s.out_of_collateral = true;
                        break;
                    }
                    if o.bounded
                        && band.bounds()
                        && free < buy_pool_leg(x, y, k, need, &bounds, f, even)
                    {
                        s.stopped = 3;
                    } else if o.own.is_some()
                        && free < buy_pool_leg(x, y, k, need, &bounds, f, |_, _| true)
                    {
                        even_ends(&mut s);
                    }
                }
            }
            // 19 Dec (ruling B's alarm): whether the pool, asked alone (no level, no
            // collateral), can sell nothing of the token: its reserve stands at its floor.
            let pool_sells_none = |need: u64| {
                if sell {
                    let room = u64::MAX - x;
                    let reach = largest(room, |dx| sell_proceeds(x, y, k, dx, f) < need)
                        .saturating_add(1)
                        .min(room);
                    let most = sell_pool_leg(x, y, k, reach, &[], f, |_, _| true);
                    sell_proceeds(x, y, k, most, f) == 0
                } else {
                    buy_pool_leg(x, y, k, need, &[], f, |_, _| true) == 0
                }
            };
            // The level leg; a round that makes no leg ends the sale.
            let Some((key, g)) = level else {
                if passed_over {
                    even_ends(&mut s);
                }
                s.dry = o.cover && pool_sells_none(need);
                break;
            };
            let p = Price::from_rank(key.2);
            // 19 Dec (ruling B, "the pool's own reach"): A COVER TAKES A LEVEL ONLY WHEN THE
            // POOL'S LEG HAS REACHED ITS PRICE: the pool leg the level's price alone allows
            // (the floor and the collateral set aside) trades nothing more. Where the pool
            // can sell no more of the token before that, the sale ends there as on an empty
            // book: an order of a third party at a price worse than the pool's never changes
            // a cover step.
            // PLANTED (CoverPaysAnyLevel): this bound alone taken out: any level, at any price
            // (a level of which nothing can be paid is still no level).
            // PLANTED (LevelEndsCover): the WHOLE reading before 19 Dec: any level, and one of
            // which nothing can be paid ends the sale as out of collateral.
            if o.cover && !f.has(Fault::CoverPaysAnyLevel) && !f.has(Fault::LevelEndsCover) {
                let reached = if sell {
                    let room = u64::MAX - x;
                    let reach = largest(room, |dx| sell_proceeds(x, y, k, dx, f) < need)
                        .saturating_add(1)
                        .min(room);
                    let by_price = reach.min(sell_room(x, y, k, p, f));
                    sell_proceeds(x, y, k, by_price, f) == 0
                } else {
                    buy_room(x, k, p, f) == 0
                };
                if !reached {
                    s.dry = pool_sells_none(need);
                    break;
                }
            }
            let gen = self.m.levels[&key].gens[&g].clone();
            // `free`: what the level and the need allow; `d`: what the collateral can pay of it.
            let (free, d) = if sell {
                let cap = max_base(gen.r, p);
                let reach = largest(cap, |d| quote_floor(d, p).is_some_and(|q| q < need))
                    .saturating_add(1)
                    .min(cap);
                (reach, reach.min(afford(left)))
            } else {
                let free = need.min(gen.r);
                (
                    free,
                    largest(free, |d| {
                        quote_ceil(d, p)
                            .is_some_and(|q| q as u128 + fee(q, ppm, f) as u128 <= left as u128)
                    }),
                )
            };
            let raises = |d: u64| {
                if sell {
                    quote_floor(d, p).unwrap_or(0)
                } else {
                    d
                }
            };
            let nothing = d == 0 || raises(d) == 0;
            // 19 Dec (ruling D, under C4c: never a refusal inside the clock step or K1): a
            // level whose accumulator, or any figure the fill feeds, would pass its type is a
            // level at which the cover can trade nothing.
            // PLANTED (LevelFigureUnasked): not asked; the fill answers `overflow`, and with
            // it every action of the market whose K1 comes to that level.
            let unfit = o.cover && !nothing && !f.has(Fault::LevelFigureUnasked) && {
                let gives = if sell { Some(d) } else { quote_ceil(d, p) };
                let m = &self.m.markets[&mk];
                let (pot, unclaimed) = if sell {
                    (m.fx, m.unclaimed[0])
                } else {
                    (m.fy, m.unclaimed[1])
                };
                !gives.is_some_and(|gives| {
                    gen.acc.checked_add(acc_step(gives, gen.s)).is_some()
                        && gen.due.checked_add(gives).is_some()
                        && unclaimed.checked_add(gives).is_some()
                        && pot.checked_add(fee(gives, ppm, f)).is_some()
                })
            };
            if nothing || unfit {
                // 19 Dec (ruling A): A LEVEL AT WHICH THE COVER CAN TRADE NOTHING IS NO LEVEL:
                // the sale goes on as on an empty book (the pool alone, or its end). K6 is
                // never entered because of a level's price.
                // PLANTED (LevelEndsCover): the reading before 19 Dec: such a level ends the
                // sale as OUT OF COLLATERAL, and K6 takes all that is left and books the rest.
                if o.cover && (unfit || !f.has(Fault::LevelEndsCover)) {
                    no_levels = true;
                    continue;
                }
                if raises(free) > 0 {
                    s.out_of_collateral = true;
                }
                break;
            }
            let (gives, delivers) = if sell {
                (d, raises(d))
            } else {
                (quote_ceil(d, p).ok_or("overflow")?, d)
            };
            let fe = fee(gives, ppm, f);
            // Rule 15, the exact test (before K2 counts the leg).
            if o.own.is_some_and(|e| {
                !e.holds(
                    held_c - left + gives + fe,
                    s.raised.saturating_add(delivers),
                )
            }) {
                even_ends(&mut s);
                break;
            }
            if o.bounded && self.k2_ends2(key, g, delivers, true) {
                s.stopped = 2;
                break;
            }
            let grown = gen
                .acc
                .checked_add(acc_step(gives, gen.s))
                .ok_or("overflow")?;
            {
                let due = add(gen.due, gives)?;
                let gen = self.gen(key, g);
                gen.r -= delivers;
                gen.acc = grown;
                gen.due = due;
            }
            let m = self.mk(mk);
            if sell {
                m.unclaimed[0] = add(m.unclaimed[0], gives)?;
                m.fx = add(m.fx, fe)?;
            } else {
                m.unclaimed[1] = add(m.unclaimed[1], gives)?;
                m.fy = add(m.fy, fe)?;
            }
            let (b, q) = if sell {
                (gives, delivers)
            } else {
                (delivers, gives)
            };
            s.base += b;
            s.quote = add(s.quote, q)?;
            s.fee = add(s.fee, fe)?;
            s.levels += 1;
            used += 1;
            s.fills.push((p, delivers));
            s.last_level = Some(p);
            s.raised = add(s.raised, delivers)?;
            s.raised_levels += delivers;
            s.sold = add(s.sold, gives)?;
            s.to_levels = add(s.to_levels, gives)?;
            left -= gives + fe;
            let r = self.m.levels[&key].gens[&g].r;
            if (!sell && r == 0) || (sell && !can_buy(r, p)) {
                self.close(key, g)?;
            }
        }
        Ok(s)
    }

    /// K3 to K6: one cover step of the position of `who`, which owes `t`
    /// and is not inside its line.
    /// (The candidate of run 4, not the contract.) The average a cover
    /// step's worst price is measured from, by the model's switch.
    fn cover_worst(&self, mk: u32) -> Option<i64> {
        let m2 = &self.m.s2.markets[&mk];
        if !self.m.s2.is_open(bit::BAND) || m2.params.speed_ppm == 0 {
            return None;
        }
        match self.m.s2.cover_worst {
            CoverWorst::Off => None,
            CoverWorst::Edge | CoverWorst::Plain => Some(m2.slow),
            CoverWorst::Opening => Some(self.m.s2.opening.get(&mk).copied().unwrap_or(m2.slow)),
        }
    }

    /// K3 (run 5, the coordinator's 21:00 decision, point 1; r4 section 5
    /// "minimum cover"): the least amount a cover step of this position can
    /// raise that leaves it with no debt or inside its line (M3). THE RULE
    /// IS THIS SEARCH, to the atom (actions-2.md K3, the run 5 line):
    /// `fit(a) = D if D - a < least else a`; `ok(a)`: the step K4 to K6 made
    /// with the amount `fit(a)` on the state as it stands leaves the position
    /// with no debt or inside; `lo = min(least, D)`: if `ok(lo)` the amount
    /// is `fit(lo)`; else `hi = D` and while `hi - lo > 1`: `mid = lo +
    /// floor((hi - lo) / 2)`, `ok(mid)` moves `hi` to `mid`, else `lo`; the
    /// amount is `fit(hi)`, the least tried amount that passed (toward
    /// inside), the whole debt if none did. At most 64 trials, each the
    /// arithmetic of one sale over at most `cover_levels_max` levels and the
    /// pool; a trial writes nothing and reads no row the first did not.
    /// PLANTED (CoverOneShort): `fit(lo)`, the last amount that failed.
    fn least_cover(
        &self,
        who: &str,
        mk: u32,
        t: usize,
        p: &Position,
        d: u64,
        least: u64,
        ahead: Option<crate::model::Action>,
        leaving: Option<u64>,
    ) -> R<u64> {
        // (The leaver's-wait trial only.)
        let gone = self.x2.leaving_shares;
        let to_limit = self.m.s2.leaver == crate::stage2::LeaverTrial::ToLimit;
        // (inside or no debt, of size or no debt) after a trial step of `target`.
        let tried =
            |target: u64| -> R<(bool, bool)> {
                let mut trial = self.m.run(self.time, &self.sender);
                trial.x2.trial = true;
                trial.x2.covering = Some((who.to_string(), mk));
                trial.x2.cover_target = Some(target);
                trial.x2.to_pot = ahead.is_some();
                Ok(match trial.cover_step(who, mk, t, p.clone()) {
                    Ok(true) => {
                        // K1b: the step is one an action's legs cause: they follow it.
                        if let Some(action) = &ahead {
                            if trial.act(action).is_err() {
                                return Ok((false, true));
                            }
                        }
                        trial.m.s2.positions.get(&(who.to_string(), mk)).map_or(
                            (true, true),
                            |after| {
                                (
                                    after.ds[t] == 0
                                        || (trial.m.inside_position(mk, after)
                                            // C of 21:50: the step is one a lend order's
                                            // leaving causes: inside WITHOUT the order.
                                            && leaving.map_or(true, |id| {
                                                trial.m.inside_without(mk, after, id)
                                            })
                                            // (The leaver's-wait trial only: the step is
                                            // one a pool request's leaving causes.)
                                            && gone.map_or(true, |n| {
                                                trial.m.inside_reserve_less(mk, after, n)
                                                    && (!to_limit
                                                        || trial.m.limit_fits_less(mk, t, n))
                                            })),
                                    trial.m.of_size(mk, after),
                                )
                            },
                        )
                    }
                    // (The candidate only: a step that waits.)
                    Ok(false) => (false, true),
                    // 19 Dec (the coordinator, with the due figure): A TRIAL THAT FAILS IS
                    // NOT "not inside". No trial is known to fail (the audit in
                    // CONTRACT-NOTES.md); one that did would be the action's refusal, in its
                    // words, not a silent cover of the whole debt.
                    Err(text) => return Err(text),
                })
            };
        let ok = |target: u64| tried(target).map(|r| r.0);
        let fit = |target: u64| if d - target < least { d } else { target };
        // Point 5: a step that would leave the position owing and under the least
        // position takes the whole debt. PLANTED (CoverLeavesDust): it does not.
        let whole = |target: u64| -> R<u64> {
            Ok(
                if target < d && !tried(target)?.1 && !self.f().has(Fault::CoverLeavesDust) {
                    d
                } else {
                    target
                },
            )
        };
        let (mut lo, mut hi) = (least.min(d), d);
        if ok(fit(lo))? {
            return whole(fit(lo));
        }
        while hi - lo > 1 {
            let mid = lo + (hi - lo) / 2;
            if ok(fit(mid))? {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        if self.f().has(Fault::CoverOneShort) {
            return Ok(fit(lo));
        }
        whole(fit(hi))
    }

    /// K3, THE AMOUNT OF A COVER STEP of this position on the state as it stands: ONE
    /// function, asked by the step that is made and by rule H's trial of it (`left_outside`)
    /// with the same `ahead` (K1b: the action whose legs follow the step) and the same
    /// leaving order (`x2.leaving`, rule 16b), so that the step tried is the step made.
    fn cover_amount(
        &self,
        who: &str,
        mk: u32,
        t: usize,
        p: &Position,
        ahead: Option<crate::model::Action>,
    ) -> R<u64> {
        let par = self.par(mk);
        let m = &self.m.markets[&mk];
        let d = self.m.debt(mk, t, p.ds[t]);
        let least = mul_div_ceil([m.x, m.y][t], par.min_debt_ppm as u64, PPM) as u64;
        // PLANTED (CoverNotToInside): the amount of the rule before run 5, a tenth of the
        // debt (its parameter is struck).
        if self.f().has(Fault::CoverNotToInside) {
            let old_step = self.m.s2.old_cover_step_ppm as u64;
            let target = d.min((mul_div_ceil(d, old_step, PPM) as u64).max(least));
            return Ok(if d - target < least { d } else { target });
        }
        // Run 5: the least that leaves it inside (`least_cover`).
        self.least_cover(who, mk, t, p, d, least, ahead, self.x2.leaving)
    }

    /// Answers whether a step was made: always, as the contract stands. (Under the candidate a
    /// step that could sell nothing within its worst price is not made and waits.)

    fn cover_step(&mut self, who: &str, mk: u32, t: usize, mut p: Position) -> R<bool> {
        let f = self.f();
        let c = 1 - t;
        let par = self.par(mk);
        let m = self.m.markets[&mk].clone();
        let tokens = [m.base, m.quote];
        let d = self.m.debt(mk, t, p.ds[t]);
        // K3: the amount a trial was told to try, or `cover_amount`.
        let target = match self.x2.cover_target.take() {
            Some(set) => set,
            None => self.cover_amount(who, mk, t, &p, self.x2.ahead.clone())?,
        };
        // K4.
        let lq0 = clock::lq(m.x, m.y);
        let worst = self.cover_worst(mk);
        let s = self.sale(
            mk,
            t,
            target,
            p.held[c],
            &SaleOpts {
                cover: true,
                bounded: false,
                // PLANTED (CoverLevelsUnbounded): K4's `Lc` not applied.
                levels: if f.has(Fault::CoverLevelsUnbounded) {
                    u32::MAX
                } else {
                    par.cover_levels_max
                },
                limit: None,
                worst,
                own: None,
            },
        )?;
        if worst.is_some() && s.sold == 0 && !s.out_of_collateral && p.held[c] > 0 {
            // (The candidate.) Nothing could be sold within the worst price: the step waits.
            return Ok(false);
        }
        // 19 Dec (ruling B's ALARM, like `unfit` and `kept`): a cover was DUE and nothing
        // could be sold because the pool can sell none of the token. "Wait" here is not a
        // quiet branch: a due cover that cannot be made is a fault of construction; `dry`
        // names it for the step check, which fails such a step.
        // PLANTED (DryCoverUnsaid): not said.
        if s.dry && s.sold == 0 && !f.has(Fault::DryCoverUnsaid) {
            self.x2.dry.push((who.to_string(), mk, t));
        }
        let slow_moved = if self.m.s2.cover_worst == CoverWorst::Plain {
            // (The candidate's third shape.) The cover does not carry the average.
            0
        } else {
            let after = &self.m.markets[&mk];
            (clock::lq(after.x, after.y) - lq0) << 16
        };
        if !f.has(Fault::AverageNotCarried) {
            // The cover carries the average (D28).
            self.m.s2.markets.get_mut(&mk).expect("market").slow += slow_moved;
            if slow_moved != 0 && !self.x2.clock.contains(&mk) {
                self.x2.clock.push(mk);
            }
        }
        // K1's turn: after a step that covered, the token it did NOT cover is next; event 8
        // says so. PLANTED (TurnNotKept): the turn stays where it was.
        if !f.has(Fault::TurnNotKept) {
            let m2 = self.m.s2.markets.get_mut(&mk).expect("market");
            if m2.cover_turn as usize != 1 - t {
                m2.cover_turn = (1 - t) as u8;
                if !self.x2.clock.contains(&mk) {
                    self.x2.clock.push(mk);
                }
            }
        }
        // What was raised repays as M2 without passing through the margin row.
        let repaid = s.raised.min(d);
        self.repay(mk, t, &mut p.ds[t], repaid, false)?;
        let excess = s.raised - repaid;
        // THE DUE FIGURE (19 Dec, the coordinator's "no action fails because the POOL row
        // cannot make a payment that is not the action's purpose"): the excess is paid
        // POOL -> MARGIN as before when the row holds it, as the row stands when that
        // transfer is made (the levels' payments have entered it); else NONE of it is sent:
        // it is owed to the covered account (`due[t]`, `DUE`) and is not in `held[t]`.
        // PLANTED (ExcessUntested): sent without asking, the rule before: a row emptied on
        // purpose stops every cover step, and with it the market.
        // PLANTED (ExcessDropped): what the row cannot pay is written nowhere.
        // PLANTED (ExcessOwedHeld): the owed excess is counted in `held[t]` too.
        let row_then = self.m.ledger.balance(&Address::pool(mk), tokens[t]) as u128
            + s.fills
                .iter()
                .map(|(_, amount)| *amount as u128)
                .sum::<u128>();
        let excess_owed = excess > 0 && row_then < excess as u128 && !f.has(Fault::ExcessUntested);
        if excess_owed {
            // 19 Dec (the coordinator's ruling of C4 applied here: never a refusal inside K1):
            // AN EXCESS THAT DOES NOT FIT `DUE[t]` OR THE POSITION'S FIGURE STAYS IN THE
            // RESERVE `R[t]` IT WAS RAISED FROM. The step is made, the debt repaid whole,
            // nothing is owed for it. THE ONE PLACE AN ACCOUNT GOES WITHOUT ATOMS THAT WERE
            // ITS OWN: under what one atom of its collateral fetches, and only with `DUE` of
            // the token within one excess of 2^64. `kept` names it for the step check, which
            // fails such a step.
            // PLANTED (ExcessFitUnasked): not asked; the add answers `overflow`.
            // PLANTED (ExcessKeptDropped): it does not stay in the reserve either.
            let all = self.m.s2.markets[&mk].debt[t].due;
            let fits = p.due[t].checked_add(excess).is_some() && all.checked_add(excess).is_some();
            if fits || f.has(Fault::ExcessFitUnasked) {
                if !f.has(Fault::ExcessDropped) {
                    p.due[t] = add(p.due[t], excess)?;
                    let debt = &mut self.m.s2.markets.get_mut(&mk).expect("market").debt[t];
                    debt.due = add(debt.due, excess)?;
                }
            } else {
                if !f.has(Fault::ExcessKeptDropped) {
                    let m = self.mk(mk);
                    if t == 0 {
                        m.x = add(m.x, excess)?;
                    } else {
                        m.y = add(m.y, excess)?;
                    }
                }
                self.x2.kept.push((who.to_string(), mk, t, excess));
            }
            if f.has(Fault::ExcessOwedHeld) {
                p.held[t] = add(p.held[t], excess)?;
            }
        } else {
            p.held[t] = add(p.held[t], excess)?;
        }
        p.held[c] -= s.sold + s.fee;
        // K5.
        let uncapped = mul_div_floor(s.sold, par.penalty_ppm as u64, PPM) as u64;
        // PLANTED (PenaltyUncapped): more than is left is asked of the margin row.
        let penalty = if f.has(Fault::PenaltyUncapped) {
            uncapped
        } else {
            uncapped.min(p.held[c])
        };
        // K5's reward. Run 5 (the coordinator's 19 Dec 00:10 decision, (b)): a cover step
        // made AHEAD of an action's legs (K1b) pays no reward: its penalty goes whole to the
        // fee pot of the pool, never to the sender whose action causes the cover.
        // PLANTED (AheadPaysSender): the sender is paid, as for any cover (the rule before).
        let ahead = std::mem::take(&mut self.x2.to_pot);
        let reward = if ahead && !f.has(Fault::AheadPaysSender) {
            0
        } else {
            mul_div_floor(penalty, par.cover_reward_ppm as u64, PPM) as u64
        };
        p.held[c] = p.held[c].saturating_sub(penalty);
        // K6: nothing is left that could pay for another atom, and it still owes.
        let (mut dust, mut loss) = (0, 0);
        if p.ds[t] > 0 && (p.held[c] == 0 || s.out_of_collateral) {
            dust = p.held[c];
            p.held[c] = 0;
            loss = self.lose(mk, t, &mut p.ds[t])?;
        }
        {
            let to_pot = penalty - reward + dust;
            // PLANTED (PenaltyToReserve): into the reserve, not the fee pot.
            let reserve = f.has(Fault::PenaltyToReserve);
            let m = self.mk(mk);
            match (c == 0, reserve) {
                (true, false) => m.fx = add(m.fx, to_pot)?,
                (false, false) => m.fy = add(m.fy, to_pot)?,
                (true, true) => m.x = add(m.x, to_pot)?,
                (false, true) => m.y = add(m.y, to_pot)?,
            }
        }
        // The transfers, in K4's order.
        let (book, side) = if t == 1 { (BID, SELL) } else { (ASK, BUY) };
        let me = Address::margin(who, mk);
        let deal = |w: &'static str| Data::new(w, mk).deal(s.base, s.quote);
        for (price, amount) in &s.fills {
            self.send(
                tokens[t],
                Address::level(mk, book, price.rank()),
                Address::pool(mk),
                *amount,
                deal("repay").at(*price),
            )?;
        }
        self.send(
            tokens[c],
            me.clone(),
            Address::paid(mk),
            s.to_levels,
            deal("cover"),
        )?;
        self.send(
            tokens[c],
            me.clone(),
            Address::pool(mk),
            s.to_pool + s.fee + penalty - reward + dust,
            deal("cover").fee(s.fee),
        )?;
        if !excess_owed {
            self.send(
                tokens[t],
                Address::pool(mk),
                me.clone(),
                excess,
                deal("cover"),
            )?;
        }
        let payer = if f.has(Fault::RewardFromPool) {
            Address::pool(mk)
        } else if f.has(Fault::CoverFromSpot) {
            Address::spot(who)
        } else {
            me
        };
        let sender = Address::spot(&self.sender);
        // PLANTED (AheadFromPot; made for tests/adv.rs, `adv_weakest_nobody_else_below`): a
        // cover made ahead of an action's legs pays the sender of that action the pool's
        // whole fee pot of the collateral token: a third party pays for the push.
        if ahead && f.has(Fault::AheadFromPot) {
            let m = self.mk(mk);
            let pot = if c == 0 { &mut m.fx } else { &mut m.fy };
            let gift = std::mem::take(pot);
            self.send(
                tokens[c],
                Address::pool(mk),
                sender.clone(),
                gift,
                deal("reward"),
            )?;
        }
        // PLANTED (RewardInTwo): the reward's last atom apart, one transfer more than
        // section 6 allows a cover step (the figures are right; only the bound sees it).
        if f.has(Fault::RewardInTwo) && reward > 1 {
            self.send(
                tokens[c],
                payer.clone(),
                sender.clone(),
                reward - 1,
                deal("reward"),
            )?;
            self.send(tokens[c], payer, sender, 1, deal("reward"))?;
        } else {
            self.send(tokens[c], payer, sender, reward, deal("reward"))?;
        }
        self.put_position_of(who, mk, p);
        // Events 13 and its 3 (a cover is a trade: on the tape, with no account).
        self.x2.cover_events.push(Event2::Covered {
            market: mk,
            token: tokens[t],
            sold: s.sold,
            raised: s.raised,
            penalty,
            time: self.time,
        });
        if s.base > 0 {
            let px = self.print(mk, s.last_level, s.base, s.quote);
            self.x2
                .cover_events
                .push(Event2::CoverTraded(Event::Traded {
                    market: mk,
                    side,
                    base: s.base,
                    quote: s.quote,
                    fee: s.fee,
                    pool_base: s.pool_base,
                    levels: s.levels,
                    px,
                    time: self.time,
                    seq: self.seq(),
                }));
            self.m.trades_in_block += 1;
        }
        self.x2.covers.push(CoverLeg {
            market: mk,
            account: who.to_string(),
            t,
            debt: d,
            target,
            raised: s.raised,
            sold: s.sold,
            fee: s.fee,
            penalty,
            reward,
            dust,
            loss,
            slow_moved,
        });
        Ok(true)
    }

    /// K6: a position's shares are removed; `L = drop` is taken from the
    /// pot of `t`, then from its reserve down to its floor, and what still
    /// remains is added to `LOST`.
    fn lose(&mut self, mk: u32, t: usize, ds: &mut u128) -> R<u64> {
        let f = self.f();
        let d = &mut self.m.s2.markets.get_mut(&mk).expect("market").debt[t];
        let drop = w(*ds)
            .mul(w(d.sd))
            .div_floor(w(d.ds.max(1)))
            .to_u64()
            .expect("at most SD");
        d.sd -= drop;
        d.ds -= *ds;
        *ds = 0;
        let mut left = drop;
        let m = self.m.markets.get_mut(&mk).expect("market");
        let floor = MIN_RESERVE;
        let (pot, reserve) = if t == 0 {
            (&mut m.fx, &mut m.x)
        } else {
            (&mut m.fy, &mut m.y)
        };
        // PLANTED (LossReserveFirst): the pot is passed over.
        let from_pot = if f.has(Fault::LossReserveFirst) {
            0
        } else {
            left.min(*pot)
        };
        *pot -= from_pot;
        left -= from_pot;
        let from_reserve = left.min(reserve.saturating_sub(floor));
        *reserve -= from_reserve;
        left -= from_reserve;
        if from_reserve > 0 {
            // A loss the reserve bore is no trade: the kept product is set again from the
            // reserves as they stand (point 6, 2).
            m.k = m.x as u128 * m.y as u128;
        }
        let d = &mut self.m.s2.markets.get_mut(&mk).expect("market").debt[t];
        d.lost = add(d.lost, left)?;
        self.x2.losses.push((mk, t, drop, left));
        Ok(drop)
    }

    /// Rule 14.
    pub(crate) fn cover(&mut self, mk: u32, max: u32) -> R<u32> {
        if !self.m.markets.contains_key(&mk) {
            return no("no market");
        }
        if !self.m.s2.is_open(bit::COVER) {
            return no("not open");
        }
        if max == 0 || max > self.par(mk).cover_max {
            return no("bad number");
        }
        self.clock_step(mk)?;
        // K1c (run 5, the 22:30 decision, A): the steps this action's own clock step made
        // are steps of the action: they count toward `max`, and `nothing to cover` is said
        // only when neither made one (a refusal would undo the clock step's covers).
        let mut n = self.x2.k1_covers;
        while n < max && self.cover_one(mk, false)? {
            n += 1;
        }
        if n == 0 {
            return no("nothing to cover");
        }
        Ok(n)
    }

    /// Rule 15: the borrower sells collateral to pay debt.
    pub(crate) fn pay_back(&mut self, mk: u32, amount: u64, limit: Ratio) -> R<TakeResult> {
        if !self.m.markets.contains_key(&mk) {
            return no("no market");
        }
        if !self.m.s2.is_open(bit::MARGIN) {
            return no("margin not open");
        }
        if !limit.valid() {
            return no("bad price");
        }
        self.clock_step(mk)?;
        let who = self.sender.clone();
        let p = self.count_of(&who, mk)?;
        let Some(t) = (0..2).find(|t| p.ds[*t] > 0) else {
            return no("nothing owed");
        };
        let covers = self.k1(mk, false)?;
        // K1a: `payBack` is never stopped. PLANTED (PayBackHeld): it is, like a take out.
        if self.f().has(Fault::PayBackHeld) && self.somebody_outside(mk) {
            return no("covers come first");
        }
        let mut p = self.position_of(&who, mk);
        let c = 1 - t;
        let m = self.m.markets[&mk].clone();
        let tokens = [m.base, m.quote];
        let d = self.m.debt(mk, t, p.ds[t]);
        let target = if amount == 0 { d } else { amount.min(d) };
        // Run 5, the coordinator's word on rule 15: a repayment never weakens the
        // position. PLANTED (RepayAnyPrice): the rule before, any price `worstPrice` lets.
        let own = (!self.f().has(Fault::RepayAnyPrice)).then(|| {
            let debt = &self.m.s2.markets[&mk].debt[t];
            Own {
                c: p.held[c],
                d,
                ds: p.ds[t],
                sd: debt.sd,
                total: debt.ds,
                ppm: m.fee_ppm,
                f: self.f(),
            }
        });
        let s = self.sale(
            mk,
            t,
            target,
            p.held[c],
            &SaleOpts {
                cover: false,
                bounded: true,
                levels: self.m.max_levels,
                limit: Some(limit),
                worst: None,
                own,
            },
        )?;
        if s.raised == 0 {
            // NOTHING SOLD IS ACCEPTED (the coordinator's readings at rule 15, 19 Dec, (2)):
            // a repayment is never refused for the price. The action's clock step and the
            // covers it made stand (they are for others; a refusal would take them back);
            // `stopped` says why nothing was sold. (Run 4 (v) was this for K2 alone.)
            // PLANTED (NothingSoldRefused): the rule before: `nothing done` unless K2 ended
            // it. PLANTED (EndedTradeRefused): refused also where K2 ended it.
            let f = self.f();
            let refused = if s.stopped == 2 {
                f.has(Fault::EndedTradeRefused)
            } else {
                f.has(Fault::NothingSoldRefused)
            };
            if refused {
                return no("nothing done");
            }
            self.x2.take = Some(TakeMore {
                covers,
                stopped: s.stopped,
                ..TakeMore::default()
            });
            return Ok(TakeResult::default());
        }
        let repaid = s.raised.min(d);
        // (xiv): what the sale raised is the sender's own repayment.
        self.repay(mk, t, &mut p.ds[t], repaid, true)?;
        let excess = s.raised - repaid;
        p.held[t] = add(p.held[t], excess)?;
        p.held[c] -= s.sold + s.fee;
        let mut penalty = 0;
        if self.f().has(Fault::PayBackPenalty) {
            // PLANTED: K5's penalty on a `payBack`, to the pot.
            penalty =
                (mul_div_floor(s.sold, self.par(mk).penalty_ppm as u64, PPM) as u64).min(p.held[c]);
            p.held[c] -= penalty;
            let m = self.mk(mk);
            if c == 0 {
                m.fx += penalty;
            } else {
                m.fy += penalty;
            }
        }
        let (book, side) = if t == 1 { (BID, SELL) } else { (ASK, BUY) };
        let me = Address::margin(&who, mk);
        let deal = |w: &'static str| Data::new(w, mk).order(side, 0).deal(s.base, s.quote);
        for (price, amount) in &s.fills {
            self.send(
                tokens[t],
                Address::level(mk, book, price.rank()),
                Address::pool(mk),
                *amount,
                deal("repay").at(*price),
            )?;
        }
        self.send(
            tokens[c],
            me.clone(),
            Address::paid(mk),
            s.to_levels,
            deal("pay"),
        )?;
        self.send(
            tokens[c],
            me.clone(),
            Address::pool(mk),
            s.to_pool + s.fee + penalty,
            deal("pay").fee(s.fee),
        )?;
        self.send(tokens[t], Address::pool(mk), me, excess, deal("repay"))?;
        let px = self.print(mk, s.last_level, s.base, s.quote);
        self.traded = Some(Event::Traded {
            market: mk,
            side,
            base: s.base,
            quote: s.quote,
            fee: s.fee,
            pool_base: s.pool_base,
            levels: s.levels,
            px,
            time: self.time,
            seq: self.seq(),
        });
        // Point 5: what it leaves owing is of size.
        self.m.sized(mk, &p).map_err(String::from)?;
        self.put_position_of(&who, mk, p);
        let stopped = if s.raised >= target { 0 } else { s.stopped };
        self.x2.take = Some(TakeMore {
            borrowed: 0,
            repaid,
            covers,
            stopped,
        });
        Ok(TakeResult {
            base: s.base,
            quote: s.quote,
            fee: s.fee,
            levels: s.levels,
        })
    }
}

// ---------------------------------------------------------------------------
// I8's walk.

/// What liquidating every position of a market's token would leave unpaid.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Short {
    pub market: u32,
    /// The place of the token owed.
    pub t: usize,
    /// Positions covered whole.
    pub positions: u32,
    /// K6's losses booked on the way.
    pub loss: u64,
    /// Debt of positions the market as it stands could not cover.
    pub stuck: u64,
}

impl Model {
    /// I8 ("S2-liquidate-all"): every position covered whole, weakest
    /// first, quote's side then base's, against the market as it stands (no
    /// level bound, no reward). Answers, per market and token with debt,
    /// what that books as a loss and what it could not cover. Works on a copy.
    pub fn liquidate_all(&self) -> Vec<Short> {
        let mut out = vec![];
        for (&mk, m2) in &self.s2.markets {
            for t in [1usize, 0] {
                if m2.debt[t].ds == 0 {
                    continue;
                }
                let mut run = self.run(m2.time, crate::ledger::EX);
                // The measure covers WHOLE debts (the old step at 1,000,000, read by the rule
                // before run 5's K3), whatever shape is being measured.
                run.m.faults = crate::Faults::one(Fault::CoverNotToInside);
                run.m.s2.cover_worst = CoverWorst::Off;
                run.m.s2.old_cover_step_ppm = PPM as u32;
                {
                    let par = &mut run.m.s2.markets.get_mut(&mk).expect("market").params;
                    par.cover_levels_max = MAX_LEVELS_MOST;
                    par.cover_reward_ppm = 0;
                }
                let mut short = Short {
                    market: mk,
                    t,
                    ..Short::default()
                };
                let mut passed: Vec<String> = vec![];
                loop {
                    let next = run
                        .m
                        .s2
                        .positions
                        .iter()
                        .filter(|((a, m), p)| *m == mk && p.ds[t] > 0 && !passed.contains(a))
                        .min_by_key(|((a, _), p)| (rkey(p.held[1 - t], p.ds[t]), a.clone()))
                        .map(|((a, _), p)| (a.clone(), p.clone()));
                    let Some((who, p)) = next else { break };
                    let owed = run.m.debt(mk, t, p.ds[t]);
                    run.x2.covering = Some((who.clone(), mk));
                    let made = run.cover_step(&who, mk, t, p);
                    run.x2.covering = None;
                    let leg = run.x2.covers.last();
                    match (made, leg) {
                        (Ok(true), Some(leg)) if leg.raised > 0 || leg.loss > 0 => {
                            short.loss += leg.loss;
                            if run
                                .m
                                .s2
                                .positions
                                .get(&(who.clone(), mk))
                                .is_none_or(|p| p.ds[t] == 0)
                            {
                                short.positions += 1;
                            }
                        }
                        _ => {
                            // The market could not take any of it.
                            short.stuck += owed;
                            passed.push(who);
                        }
                    }
                }
                out.push(short);
            }
        }
        out
    }
}
