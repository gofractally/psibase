//! Rules revision 4 (notes/exchange-rules-r4.md), where it differs from
//! revision 3. Everything here is used only when `Params::rules` is `R4`.
//!
//! - THE LENDER LOCK. Lending is opt-in per order (`PriceLevel::lend`).
//!   Committed depth is counted from the reference price outward: the
//!   lendable orders at their prices and what the relay would trade along
//!   its curve. The EDGE is the price at which that depth equals total
//!   debt. A level's LINE is the worst price its collateral pays for its
//!   debt, with the taker fee, the penalty and the maintenance margin
//!   taken off. A level is inside while its line is beyond the edge; in
//!   the model's terms `ratio * z^2 >= K * factor`, z = reference reserve
//!   + lendable orders the line reaches (not the level's own members')
//!   - total debt. A cancel of a lendable order, or a move of it away
//!   from the market, is accepted only if no level is then past the edge;
//!   nothing is ever charged for it.
//! - THE TRIGGER. The relay's part is valued at the reference price: the
//!   slow average (`TriggerRef`). Spot does not enter it.
//! - COVERS are at the covered's cost at the batch's one price, with a
//!   penalty to relay equity. MINIMUM COVER: the least fraction of the
//!   failing levels that brings them back inside; what is left of a level
//!   keeps its collateral and so its exact (higher) ratio, stored on the
//!   level (`RatioLevel::ratio`). A level that cannot be covered in part
//!   is covered whole.
//! - THE RELAY'S DISCIPLINE: a speed limit (the relay does not trade
//!   further than `speed_ppm` from the slow average), a surcharge away
//!   from the average with no free leg (`FeeMode::R4`), and no chase: after
//!   a cover the side a reversal trades at stays at the price before the
//!   cover and decays to the new one over `nochase_window`.
//! - THE PRICE GRID: a limit price has at most k significant bits, k = N
//!   near the slow average and one less per doubling of distance.
use super::*;

pub const LOCKED: &str = "cancel: locked: without this order the edge would pass a borrower's line";
pub const LOCKED_MOVE: &str = "move: locked: moved away from the market the edge would pass a borrower's line";

/// The side a reversal trades at after a cover: log2 prices (Q32) of the
/// relay before the cover (`top`) and after it (`low`), and when.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NoChase {
    pub top: i64,
    pub low: i64,
    pub t0: u64,
}

/// Where the edge of side `d` lies.
#[derive(Clone, Debug)]
pub struct Edge {
    /// False: committed depth is less than the debt (no price pays it).
    pub reached: bool,
    /// The reference relay's reserve of the debt token at the edge.
    pub v: u64,
    /// The lendable price levels inside the edge, from the market outward.
    pub inside: Vec<i32>,
    pub order_depth: u64,
    pub relay_depth: u64,
    /// Price levels read to find it.
    pub walked: usize,
}

/// The sig-bits price table: tick i is the i-th price with `n` significant
/// bits counted from 1.0, as an integer over 2^48. `octaves` doublings each way.
pub fn sig_table(n: u32, octaves: i32) -> Vec<u128> {
    let m = 1i32 << (n - 1);
    let t = octaves * m;
    (-t..=t)
        .map(|i| {
            let (e, r) = (i.div_euclid(m), i.rem_euclid(m));
            ((m + r) as u128) << (48 + e - (n as i32 - 1)) as u32
        })
        .collect()
}

impl PriceLevel {
    /// What the lendable orders of the level hold, leaving out `not`'s.
    pub fn lend_size(&self, not: Option<&BTreeSet<Acct>>) -> u64 {
        self.lend.iter().filter(|a| not.map_or(true, |n| !n.contains(a))).map(|a| self.size_of(self.makers[a])).sum()
    }
}

impl Market {
    pub fn r4(&self) -> bool {
        self.p.rules == Rules::R4
    }
    /// A level's collateral per debt unit: the grid's, or the exact ratio a minimum cover left it at.
    pub fn ratio_of(&self, d: usize, level: i32) -> u128 {
        match self.debt[d].levels.get(&level) {
            Some(l) if l.ratio != 0 => l.ratio,
            _ => self.rprice(level),
        }
    }
    pub fn locked_at(&self, d: usize, units: u128, level: i32) -> u64 {
        muldiv_ceil(units, self.ratio_of(d, level), 1 << 64) as u64
    }
    /// The slow average as a price over 2^48.
    pub fn ref_price_q48(&self) -> u128 {
        if !self.avg.on {
            return muldiv(self.res[QUOTE] as u128, PRICE_ONE, self.res[BASE] as u128);
        }
        let (m, whole) = exp2_q32((self.avg.slow >> 16) as i128);
        let sh = 14 - whole;
        if sh >= 0 {
            m >> (sh.min(100) as u32)
        } else {
            m << ((-sh).min(60) as u32)
        }
    }
    /// The relay's reserve of token `d` as the trigger values it.
    pub fn ref_reserve(&self, d: usize) -> u64 {
        let spot = self.res[d];
        if self.p.trigger_ref == TriggerRef::Spot || !self.avg.on {
            return spot;
        }
        let slow = (self.avg.slow >> 16) as i128;
        let lk = log2_q32(self.k) as i128;
        let e = if d == QUOTE { lk + slow } else { lk - slow };
        let v = exp2_int(e >> 1, MAX as u128) as u64;
        if self.p.trigger_ref == TriggerRef::WorseOfSpotAndAverage {
            v.min(spot)
        } else {
            v
        }
    }
    /// Whether a level of collateral ratio `ratio` can pay an order at price `pt` (fee, penalty and margin on top).
    fn line_reaches(&self, d: usize, ratio: u128, pt: u128) -> bool {
        let db = &self.debt[d];
        let r = db.shares * ratio;
        let f = self.fee_factor();
        if d == QUOTE {
            mul(db.sd * f, 1 << 80) <= mul(r, pt * PPM)
        } else {
            mul(pt * f, db.sd) <= mul(r, PPM << 16)
        }
    }
    /// The levels of side `d` whose line is past the edge.
    pub fn r4_failing_levels(&self, d: usize) -> Vec<i32> {
        let db = &self.debt[d];
        if db.shares == 0 {
            return vec![];
        }
        let base = self.ref_reserve(d) as i128 - ceil_atoms(db.sd) as i128;
        let lend: Vec<(u128, &PriceLevel)> = self.book[d].iter().filter(|(_, l)| !l.lend.is_empty()).map(|(t, l)| (self.price(*t), l)).collect();
        let mut bad = vec![];
        for (j, lvl) in &db.levels {
            let ratio = self.ratio_of(d, *j);
            let mut b = 0i128;
            for (pt, l) in &lend {
                if self.line_reaches(d, ratio, *pt) {
                    b += l.lend_size(Some(&lvl.members)) as i128;
                }
            }
            if !self.bound_ratio(d, ratio, base + b) {
                bad.push(*j);
            }
        }
        bad
    }
    /// The edge of side `d` (no account's orders left out): a walk over
    /// the lendable price levels from the market outward.
    pub fn r4_edge(&self, d: usize) -> Edge {
        let sd = ceil_atoms(self.debt[d].sd);
        let rd = self.ref_reserve(d);
        let ticks: Vec<i32> = if d == QUOTE { self.book[d].keys().rev().copied().collect() } else { self.book[d].keys().copied().collect() };
        let (mut cum, mut inside, mut walked) = (0u64, vec![], 0);
        for t in ticks {
            if sd == 0 {
                break;
            }
            walked += 1;
            let ls = self.book[d][&t].lend_size(None);
            if ls == 0 {
                continue;
            }
            if rd.saturating_sub(self.v_lim(d, t)) + cum >= sd {
                break;
            }
            inside.push(t);
            cum += ls;
        }
        let relay_depth = sd.saturating_sub(cum);
        Edge { reached: rd > relay_depth, v: rd.saturating_sub(relay_depth), inside, order_depth: cum, relay_depth, walked }
    }
    /// A level's debt in atoms; with `cumulative`, of every level at or below its ratio.
    pub fn level_debt(&self, d: usize, level: i32, cumulative: bool) -> u64 {
        let db = &self.debt[d];
        if db.shares == 0 {
            return 0;
        }
        let r = self.ratio_of(d, level);
        let units: u128 = db.levels.iter().filter(|(j, _)| **j == level || (cumulative && self.ratio_of(d, **j) <= r)).map(|(_, l)| l.units).sum();
        ceil_atoms(muldiv_ceil(units, db.sd, db.shares))
    }
    /// Level capacity (rules r4 section 3): the most debt the level may
    /// hold, `level_cap_ppm * (m - 1) / (2m)` of the relay's reserve of the
    /// debt token, m the level's ratio over the relay's price. None: off.
    pub fn level_cap(&self, d: usize, level: i32) -> Option<u64> {
        let db = &self.debt[d];
        if self.p.level_cap_ppm == 0 || db.shares == 0 {
            return None;
        }
        let rq48 = muldiv(db.shares, self.ratio_of(d, level) << 16, db.sd);
        let m_ppm = muldiv(rq48 * self.res[d] as u128, PPM, (self.res[1 - d] as u128) << 48);
        if m_ppm <= PPM {
            return Some(0);
        }
        Some(muldiv(self.p.level_cap_ppm as u128 * self.res[d] as u128, m_ppm - PPM, 2 * m_ppm * PPM).min(MAX as u128) as u64)
    }

    // ---------------------------------------------------------------- the grid

    /// The significant bits a limit price at `tick` may have now.
    pub fn grid_bits(&self, tick: i32) -> u32 {
        let n = self.p.grid_n;
        let (p, s) = (self.price(tick), self.ref_price_q48().max(1));
        let diff = p.abs_diff(s);
        let den = if self.p.grid_symmetric { p.min(s) } else { s } * self.p.grid_d0_ppm.max(1) as u128;
        let mut c = 0u32;
        while c < n && diff * PPM > den << c {
            c += 1;
        }
        n.saturating_sub(c).max(self.p.grid_kmin.min(n))
    }
    /// Whether a limit order may be placed at `tick` now.
    pub fn grid_ok(&self, tick: i32) -> bool {
        if self.p.grid != Grid::SigBits {
            return true;
        }
        if !self.tick_ok(tick) {
            return false;
        }
        let n = self.p.grid_n;
        let r = tick.rem_euclid(1 << (n - 1)) as u32;
        r % (1 << (n - self.grid_bits(tick))) == 0
    }
    /// The nearest placeable tick at or beyond `tick`, going away from the market.
    pub fn grid_snap(&self, hold: usize, mut tick: i32) -> i32 {
        let step = if hold == QUOTE { -1 } else { 1 };
        for _ in 0..(1 << self.p.grid_n) {
            if !self.tick_ok(tick) || self.grid_ok(tick) {
                break;
            }
            tick += step;
        }
        tick
    }

    /// The placeable tick for an order holding `hold` about `ppm` of the
    /// price away from the relay's price (a bid below it, an ask above).
    pub fn tick_at(&self, hold: usize, ppm: u64) -> i32 {
        let (x, y) = (self.res[BASE] as u128, self.res[QUOTE] as u128);
        let spot = muldiv(y, PRICE_ONE, x);
        let target = if hold == QUOTE { muldiv(spot, PPM - (ppm as u128).min(PPM - 1), PPM) } else { muldiv(spot, PPM + ppm as u128, PPM) };
        let (mut lo, mut hi) = (-self.pticks, self.pticks);
        // the greatest tick at or below the target
        while lo < hi {
            let mid = (lo + hi + 1).div_euclid(2);
            if self.price(mid) <= target {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        self.grid_snap(hold, if hold == QUOTE { lo } else { (lo + 1).min(self.pticks) })
    }

    // ---------------------------------------------------------------- no chase

    /// The price a reversal sells token `s` at, log2 Q32, while it stands.
    pub fn nc_now(&self, s: usize) -> Option<i64> {
        let n = self.nc[s]?;
        let w = self.p.nochase_window;
        let age = self.now - n.t0;
        if w == 0 || age >= w {
            return None;
        }
        Some(n.low + ((n.top - n.low) as i128 * (w - age) as i128 / w as i128) as i64)
    }
    /// A cover of side `d` has just bought from the relay; `l0` was its price before.
    pub(super) fn nc_note(&mut self, d: usize, l0: i64) {
        if !self.r4() {
            return;
        }
        let l1 = self.lq();
        if self.p.trigger_ref == TriggerRef::AverageWithCovers && self.avg.on {
            // The cover has taken this much of the relay's depth: the averages go with it.
            let by = (l1 - l0) << 16;
            self.avg.slow += by;
            self.avg.fast += by;
            self.avg.reference += by;
        }
        if self.p.nochase_window == 0 {
            return;
        }
        if (d == QUOTE && l1 >= l0) || (d == BASE && l1 <= l0) {
            return;
        }
        let top = match self.nc_now(d) {
            Some(a) if d == QUOTE => a.max(l0),
            Some(a) => a.min(l0),
            None => l0,
        };
        self.nc[d] = Some(NoChase { top, low: l1, t0: self.now });
    }
    /// The no-chase charge as fee bands over the relay's reserve of `s`:
    /// between the reserve now and the reserve at the standing price the
    /// taker pays the standing price, not the curve's.
    pub(super) fn nc_sched(&self, s: usize) -> Option<Sched> {
        let a = self.nc_now(s)? as i128;
        let lk = log2_q32(self.k) as i128;
        let e = if s == QUOTE { lk + a } else { lk - a };
        let ua = exp2_int(e >> 1, MAX as u128) as u64;
        let u0 = self.res[s];
        if ua <= u0 + 16 {
            return None;
        }
        let f = self.p.taker_fee_ppm;
        let mut sc = Sched { bands: vec![(0, f)], stop: None };
        const N: u64 = 16;
        for i in 0..N {
            let b = u0 + ((ua - u0) as u128 * i as u128 / N as u128) as u64;
            let keep = muldiv(b as u128 * b as u128, PPM, ua as u128 * ua as u128) as u64;
            sc.push(b, (f + (1_000_000 - keep.min(1_000_000))).min(900_000));
        }
        sc.push(ua, f);
        Some(sc)
    }
    /// The fee bands of rules r4 for a sale of `s`: the base fee toward the
    /// slow average, the base fee plus a surcharge by distance beyond it,
    /// the speed limit as the reserve where the relay stops, no chase on top.
    pub(super) fn r4_schedule(&self, s: usize) -> Sched {
        let d = &self.p.dir;
        let f = self.p.taker_fee_ppm;
        let n = d.steps_per_dev.max(1) as i128;
        let sig = self.sigma_q32() as i128;
        let slow = (self.avg.slow >> 16) as i128;
        let lk = log2_q32(self.k) as i128;
        let e0 = if s == BASE { lk - slow } else { lk + slow };
        let mut sc = Sched { bands: vec![(0, f)], stop: None };
        for j in 0..4096i128 {
            let rate = d.rate(f, 1, j as u64 + 1);
            let u = exp2_int((e0 + j * sig / n) >> 1, MAX as u128 + 1) as u64;
            sc.push(u, rate);
            if rate >= d.cap_ppm.min(500_000) || u > MAX {
                break;
            }
        }
        if self.p.speed_ppm > 0 {
            let dd = (self.p.speed_ppm * LQ_PER_PPM) as i128;
            sc.stop = Some(exp2_int((e0 + dd) >> 1, MAX as u128) as u64);
        }
        if let Some(nc) = self.nc_sched(s) {
            sc = sc.max_with(&nc);
        }
        sc
    }

    // ---------------------------------------------------------------- orders

    pub(super) fn r4_post(&mut self, acct: Acct, h: usize, tick: i32, amount: u64, lend: bool) -> Res {
        if !self.tick_ok(tick) || !self.grid_ok(tick) {
            return no("post: the price is not on the grid at this distance from the average");
        }
        if let Some(l) = self.book[h].get(&tick) {
            if l.makers.contains_key(&acct) && l.lend.contains(&acct) != lend {
                return no("post: the account's order at this price is of the other kind");
            }
        }
        self.do_post(acct, h, tick, amount)?;
        if lend {
            self.book[h].get_mut(&tick).unwrap().lend.insert(acct);
        }
        Ok(())
    }
    /// Move an order to another price. Returns (lendable, moved away from the market).
    fn r4_move(&mut self, acct: Acct, h: usize, from: i32, to: i32) -> Result<(bool, bool), Refusal> {
        let Some(size) = self.order_size(acct, h, from) else { return Err(Refusal("move: no such order")) };
        if from == to {
            return Err(Refusal("move: already there"));
        }
        let lend = self.book[h][&from].lend.contains(&acct);
        self.do_cancel(acct, h, from, size)?;
        self.r4_post(acct, h, to, size, lend)?;
        Ok((lend, if h == QUOTE { to < from } else { to > from }))
    }
    fn r4_trade(&mut self, acct: Acct, s: usize, amount: u64, min_out: u64) -> Res {
        if amount == 0 || self.wallet[acct][s] < amount {
            return no("trade: funds");
        }
        let (r, left) = self.route_dir(s, amount)?;
        let used = amount - left;
        if r[0] == 0 || used == 0 {
            return no("trade: nothing fills: the relay is at its speed limit and no order rests beyond it");
        }
        if min_out > 0 && (r[0] as u128 * amount as u128) < min_out as u128 * used as u128 {
            return no("trade: output below the least asked");
        }
        self.settle_trade(acct, s, used, 0, r, left)
    }

    // ---------------------------------------------------------------- covers

    /// Cover `num/den` of each named level of side `d` as one batch at one
    /// price, at the covered's cost, with the penalty. What is left of a
    /// level keeps the collateral not charged: its ratio rises and is
    /// stored exact on the level. Err (the state to be thrown away): a
    /// level cannot pay, the market cannot supply, or the ratio would fall.
    pub(super) fn r4_cover_part(&mut self, d: usize, ticks: &[i32], num: u64, den: u64, cause: &'static str) -> Res {
        if num >= den {
            let mut sets: [Vec<i32>; 2] = [vec![], vec![]];
            sets[d] = ticks.to_vec();
            return self.cover(&sets, cause, None);
        }
        struct Part {
            tick: i32,
            locked: u64,
            keep: Vec<(Acct, u128)>,
            covered: u128,
            debt: u64,
            old: u128,
        }
        let c = 1 - d;
        let (sd0, sh0) = (self.debt[d].sd, self.debt[d].shares);
        let mut parts = vec![];
        let mut want = 0u64;
        for &t in ticks {
            let old = self.ratio_of(d, t);
            let Some(lvl) = self.debt[d].levels.remove(&t) else { return no("partial: no such level") };
            let db = &mut self.debt[d];
            let (mut keep, mut covered) = (vec![], 0u128);
            for m in &lvl.members {
                let u = db.pos[*m].take().unwrap().units;
                let uc = muldiv(u, num as u128, den as u128);
                covered += uc;
                keep.push((*m, u - uc));
            }
            if covered == 0 {
                return no("partial: nothing to cover");
            }
            let mut removed = muldiv_ceil(covered, sd0, sh0).min(db.sd);
            db.shares -= covered;
            if db.shares == 0 {
                removed = db.sd;
            }
            db.sd -= removed;
            let debt = ceil_atoms(removed);
            self.residual[d] += fp(debt) - removed;
            want += debt;
            parts.push(Part { tick: t, locked: lvl.locked, keep, covered, debt, old });
        }
        let l0 = self.lq();
        let (paid, got, fr, fo, fills) = self.buy_exact(d, want);
        if got < want {
            return no("partial: the market cannot supply the cover");
        }
        self.nc_note(d, l0);
        let fee = self.fee_on(paid);
        self.fees[c] += fp(fee);
        let sold = paid + fee;
        let (mut levels, mut moved, mut collected) = (vec![], vec![], 0u64);
        for p in &parts {
            let charge = muldiv_ceil(p.debt as u128, sold as u128, want as u128) as u64;
            let pen = ceil_div(charge as u128 * self.p.penalty_ppm as u128, PPM) as u64;
            let n = p.keep.len() as u64;
            if charge + pen + n >= p.locked {
                return no("partial: the level cannot pay for the cover");
            }
            let rest = p.locked - charge - pen;
            let keep: u128 = p.keep.iter().map(|k| k.1).sum();
            if keep == 0 {
                return no("partial: nothing would be left");
            }
            // The exact ratio of what is left, a hair down so that every member's lock rounds up inside it.
            let ratio = muldiv((rest - n) as u128, 1 << 64, keep);
            if ratio < p.old {
                return no("partial: the cover would lower the level's ratio");
            }
            let mut lvl = RatioLevel { ratio, ..RatioLevel::default() };
            for (m, u) in &p.keep {
                if *u == 0 {
                    continue;
                }
                lvl.units += u;
                lvl.locked += muldiv_ceil(*u, ratio, 1 << 64) as u64;
                lvl.members.insert(*m);
                self.debt[d].pos[*m] = Some(Pos { level: p.tick, units: *u });
            }
            self.surplus_dust[c] += fp(rest - lvl.locked);
            self.penalty[c] += fp(pen);
            self.debt[d].levels.insert(p.tick, lvl);
            collected += charge;
            levels.push(BatchLevel { tick: p.tick, units: p.covered, debt: p.debt, collateral: p.locked, charge, surplus: rest, shortfall: 0, penalty: pen });
            moved.push((p.tick, p.tick));
        }
        self.residual[c] += fp(collected - sold);
        let dust_allowance = (levels.len() as u64 + fills + 3) * (1 + ceil_div(sold as u128, want.max(1) as u128) as u64);
        self.events.push(Event::Batch(Batch { cause, side: d, levels, sold, bought: want, from_relay: fr, from_orders: fo, crossed: 0, written_off: 0, charged: collected, dust_allowance, fee, displacer: None, displacer_paid: 0, partial_ppm: ((num as u128 * PPM / den as u128) as u32).max(1), moved }));
        Ok(())
    }
    fn r4_cover_frac(&mut self, sets: &[Vec<i32>; 2], x: u64, cause: &'static str) -> Res {
        for d in 0..2 {
            if !sets[d].is_empty() {
                self.r4_cover_part(d, &sets[d], x, Self::DEN, cause)?;
            }
        }
        Ok(())
    }
    /// The least cover is the least order: a smaller fraction is raised to it.
    fn r4_least(&self, sets: &[Vec<i32>; 2], x: u64) -> u64 {
        let debt: u128 = (0..2).flat_map(|d| sets[d].iter().map(move |j| (d, *j))).map(|(d, j)| self.level_debt(d, j, false) as u128).sum();
        if debt == 0 {
            return Self::DEN;
        }
        x.max(ceil_div(self.p.min_order as u128 * Self::DEN as u128, debt).min(Self::DEN as u128) as u64)
    }
    /// Run `after` with the covers it makes necessary made FIRST, from the
    /// state as it stood (so a cover reaches the committed orders before
    /// the action that would take them away): by minimum cover where it
    /// can be made, else whole levels. Err: `after` was refused, or it
    /// leaves a level of its own making past the edge.
    pub(super) fn r4_covers(&mut self, cause: &'static str, after: &dyn Fn(&mut Market) -> Res) -> Res {
        let rounds = 2 * self.p.max_ratio_levels + 8;
        for round in 0..rounds {
            let mut trial = self.clone();
            after(&mut trial)?;
            let failing = trial.failing(false);
            let mut sets: [Vec<i32>; 2] = [vec![], vec![]];
            for (d, t) in &failing {
                if self.debt[*d].levels.contains_key(t) {
                    sets[*d].push(*t);
                }
            }
            if sets[0].is_empty() && sets[1].is_empty() {
                if !failing.is_empty() {
                    return no("the action leaves its own position past the edge");
                }
                *self = trial;
                return Ok(());
            }
            if self.p.min_cover && round + 4 < rounds {
                let test = |x: u64| {
                    let mut t = self.clone();
                    t.r4_cover_frac(&sets, x, cause).is_ok() && after(&mut t).is_ok() && !t.failing(false).iter().any(|(d, j)| sets[*d].contains(j))
                };
                if test(Self::DEN - 1) {
                    let x = self.r4_least(&sets, Self::least_fraction(&|x| x == Self::DEN || test(x)));
                    let mut t = self.clone();
                    if x < Self::DEN && t.r4_cover_frac(&sets, x, cause).is_ok() {
                        *self = t;
                        continue;
                    }
                }
            }
            self.cover(&sets, cause, None).expect("a cover at the covered's cost is never refused");
        }
        after(self)
    }
    /// A cover at a virtual time inside a gap: the least fraction that
    /// holds to the END of the gap, else the whole level.
    pub(super) fn r4_gap_cover(&mut self, d: usize, levels: &[i32], left: u64, whole: bool) {
        let mut sets: [Vec<i32>; 2] = [vec![], vec![]];
        sets[d] = levels.to_vec();
        if self.p.min_cover && !whole {
            let holds = |x: u64| {
                let mut t = self.clone();
                t.r4_cover_frac(&sets, x, "interest").is_ok() && {
                    t.accrue(d, left);
                    !t.failing_levels(d, false).iter().any(|j| levels.contains(j))
                }
            };
            if holds(Self::DEN - 1) {
                let x = self.r4_least(&sets, Self::least_fraction(&|x| x == Self::DEN || holds(x)));
                let mut t = self.clone();
                if x < Self::DEN && t.r4_cover_frac(&sets, x, "interest").is_ok() {
                    *self = t;
                    return;
                }
            }
        }
        self.cover(&sets, "interest", None).expect("a cover at the covered's cost is never refused");
    }
    /// Who is paid the lenders' part of interest on side `d`: the part of
    /// the debt that lendable orders inside the edge stand for (fp), and
    /// those orders' makers by size, debtors of this side left out.
    pub(super) fn r4_lenders(&self, d: usize, sd0: u128) -> (u128, Vec<(Acct, u64)>) {
        let e = self.r4_edge(d);
        let mut sizes = vec![];
        for t in &e.inside {
            let l = &self.book[d][t];
            for a in &l.lend {
                if self.debt[d].pos[*a].is_none() {
                    sizes.push((*a, l.size_of(l.makers[a])));
                }
            }
        }
        (sd0.min(fp(e.order_depth)), sizes)
    }

    // ---------------------------------------------------------------- actions

    /// Whether a cancel of this order would be refused by the lock now.
    pub fn r4_locked(&self, acct: Acct, hold: usize, tick: i32) -> bool {
        let mut t = self.clone();
        matches!(t.apply(&Action::Cancel { acct, hold, tick }), Err(Refusal(w)) if w == LOCKED)
    }
    pub(super) fn apply_r4(&mut self, a: &Action) -> Res {
        self.step();
        let cause = match *a {
            Action::Cancel { acct, hold, tick } => {
                let Some(size) = self.order_size(acct, hold, tick) else { return no("cancel: no such order") };
                let lend = self.book[hold][&tick].lend.contains(&acct);
                self.do_cancel(acct, hold, tick, size)?;
                if lend && !self.failing(false).is_empty() {
                    return no(LOCKED);
                }
                return Ok(());
            }
            Action::Move { acct, hold, from, to } => {
                let (lend, away) = self.r4_move(acct, hold, from, to)?;
                if lend && away && !self.failing(false).is_empty() {
                    return no(LOCKED_MOVE);
                }
                return Ok(());
            }
            Action::Trade { .. } => "trade",
            Action::Borrow { .. } => "borrow",
            Action::SetLevel { .. } => "collateral",
            _ => "other",
        };
        let a2 = a.clone();
        self.r4_covers(cause, &move |m: &mut Market| m.r4_act(&a2))
    }
    fn r4_act(&mut self, a: &Action) -> Res {
        match *a {
            Action::Trade { acct, sell, amount, min_out } => self.r4_trade(acct, sell, amount, min_out),
            Action::Post { acct, hold, tick, amount } => self.r4_post(acct, hold, tick, amount, false),
            Action::PostLend { acct, hold, tick, amount } => self.r4_post(acct, hold, tick, amount, true),
            Action::Borrow { acct, debt, amount, level } => {
                self.do_borrow(acct, debt, amount, level)?;
                if self.failing_levels(debt, false).contains(&level) {
                    return no("borrow: its own level would be past the edge");
                }
                Ok(())
            }
            Action::SetLevel { acct, debt, level } => {
                let was = self.debt[debt].pos[acct].map(|p| self.ratio_of(debt, p.level));
                self.do_set_level(acct, debt, level)?;
                if was.map_or(false, |w| self.ratio_of(debt, level) < w) && self.failing_levels(debt, false).contains(&level) {
                    return no("withdraw: its own level would be past the edge");
                }
                Ok(())
            }
            _ => self.act(a, 0),
        }
    }
}
