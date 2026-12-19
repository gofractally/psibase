//! 2e: lending by people (actions-2.md C6, W, L1, L2, 6L, 7L, 16, 16b,
//! I11, I15). Rule 17 (`moveLendOrder`) is NOT built: the text leaves two
//! things open (CONTRACT-NOTES.md, run 4).
//!
//! A2c 2026-12-18 (run 5): THE OWNER ANSWERED BOTH on 2026-12-18. The pool
//! lends; lend orders commit depth and stay in their own rows; NO LENDER
//! EVER TAKES A LOSS ("everything is covered first": actions-2.md I16, no
//! default). One margin account PER MARKET. Both are what is built below;
//! the places named stay named, as where an other answer would have landed.
//!
//! THE TWO OPEN QUESTIONS (OWNER-2.md (a) 2 and 4), what this code is built
//! on, and the only places an other answer would change it:
//!
//! "Whose money is lent": built on A, the pool lends. A lend order's funds
//! stay in its own LEVEL row; it commits to stay and buy collateral, earns
//! a part of the interest, and bears no loss. With B (lend orders are lent
//! out and share losses) these change, and nothing else of this file:
//!   - `lent2`: the order's funds would leave its LEVEL row (now: stage 1's
//!     one transfer SPOT -> LEVEL and no other);
//!   - `interest_now2` / `leave_interest2` / `pay_interest2`: what a leaving
//!     order is paid (now: its interest out of `OWED`, from the POOL row, and
//!     never less; since 19 Dec what the row cannot pay is owed to the owner,
//!     `owe_interest2`: the due figure, rule 24);
//!   - `debt.rs` `lose` (K6): a loss would be taken from `OWED` or from the
//!     orders (now: pot, reserve, `LOST`; never a lender).
//!
//! "One margin account per market, or one for all": built on per market.
//! With one for all these change, and nothing else of this file:
//!   - `lend_checks2` and `lent2`: the role (I15) and `lend_orders` are kept
//!     per (account, market) by `position_of(account, market)`;
//!   - `lend_follow`: the same count, lowered per (account, market);
//!   - `lender_text2` (run 5): the words of I15's refusal are chosen from
//!     the sender's lend orders of THAT market.
//!
//! Run 5 (the coordinator's 19:40 line): shape (c), an order under notice
//! earns nothing (`earning_shares`, `interest_of`, rule 16 in `notice2`).
//! Run 5 (the coordinator's 21:50 decision, C and D): NO THINNING. A noticed
//! order counts WHOLE until it has left (`walk_w` in debt.rs reads `SL`); its
//! end is fixed when the notice is given; at or after it the order leaves by
//! its owner's `cancel` or `cancelAll` or by anybody's `endNotice`, each
//! after the covers its leaving causes (`covers_before_leaving` in debt.rs;
//! `leave2`, `notice2`). The level's batches of notices, their re-base and
//! the side rule (commit 4954408f82, the measured alternative) are gone.
//! None of this depends on the two questions above.

use crate::fault::Fault;
use crate::ledger::Address;
use crate::math::{mul_div_ceil, Price, ASK, BID};
use crate::model::{no, Data, LevelKey, Model, Run, R};
use crate::params::{bit, PPM};
use crate::stage2::{Action2, LendGen, LendOrder};
use crate::wide::{w, W};

/// The token a side's lenders offer, and whose debt they stand behind: a
/// bid offers quote (1), an ask base (0).
pub fn lent_token(side: u8) -> usize {
    if side == BID {
        1
    } else {
        0
    }
}

/// Whether a level of rank `rank` is NOT BEYOND the edge `edge` (0: none):
/// at it, or between it and the market.
pub fn not_beyond(side: u8, rank: u32, edge: u32) -> bool {
    edge != 0
        && if side == BID {
            rank >= edge
        } else {
            rank <= edge
        }
}

/// C6: the pool's part at a level of price `p`: `max(0, RR[t] - vlim(t, P))`,
/// `vlim(quote, P) = ceil(sqrt(KR * P))`, `vlim(base, P) = ceil(sqrt(KR / P))`,
/// exact: `vlim` is the least `v` whose square is not under the product.
pub fn pool_part(t: usize, rr: u64, kr: W, p: Price) -> u64 {
    let one = w(1u64).shl(64);
    let ok = |v: u64| {
        let sq = w(v).mul(w(v));
        if t == 1 {
            sq.mul(one) >= kr.mul(p.scaled())
        } else {
            sq.mul(p.scaled()) >= kr.mul(one)
        }
    };
    if !ok(rr) {
        return 0;
    }
    // The least `v <= rr` with `ok(v)`.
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

impl Model {
    /// Whether a lend level earns: its rank is not beyond `earn_edge` of the token it offers.
    pub fn earns(&self, key: LevelKey) -> bool {
        let edge = self
            .s2
            .markets
            .get(&key.0)
            .map_or(0, |m| m.debt[lent_token(key.1)].earn_edge);
        not_beyond(key.1, key.2, edge)
    }

    /// The shares of a generation that EARN (run 5, shape (c)): those that
    /// gave no notice, `SL - SN`.
    pub fn earning_shares(&self, lg: &LendGen) -> u128 {
        // PLANTED (NoticedEarns): every lendable share, noticed or not.
        if self.faults.has(Fault::NoticedEarns) {
            lg.sl
        } else {
            lg.free()
        }
    }

    /// The EARNING size `floor((SL - SN) * R / S)` of a generation in
    /// the lend index; 0 when it is not in it.
    pub fn lend_size(&self, key: LevelKey, g: u32) -> u64 {
        let Some(lg) = self.s2.lend.get(&(key, g)).filter(|lg| lg.sl > 0) else {
            return 0;
        };
        let Some(gen) = self
            .levels
            .get(&key)
            .and_then(|l| l.gens.get(&g))
            .filter(|gen| gen.open && gen.s > 0)
        else {
            return 0;
        };
        w(self.earning_shares(lg))
            .mul(w(gen.r))
            .div_floor(w(gen.s))
            .to_u64()
            .unwrap_or(u64::MAX)
    }

    /// THE LEND INDEX of a side, best first: the open generations with `SL > 0`.
    pub fn lend_index(&self, mk: u32, side: u8) -> Vec<(LevelKey, u32)> {
        let mut all: Vec<(LevelKey, u32)> = self
            .s2
            .lend
            .range(((mk, side, 0), 0)..=((mk, side, u32::MAX), u32::MAX))
            .filter(|((key, g), lg)| {
                lg.sl > 0
                    && self
                        .levels
                        .get(key)
                        .and_then(|l| l.gens.get(g))
                        .is_some_and(|gen| gen.open && gen.s > 0)
            })
            .map(|(k, _)| *k)
            .collect();
        if side == BID {
            all.reverse();
        }
        all
    }

    /// I11: `LIN[t]` as the levels and the edge say it.
    pub fn lin_of(&self, mk: u32, t: usize) -> u64 {
        let side = if t == 1 { BID } else { ASK };
        self.lend_index(mk, side)
            .into_iter()
            .filter(|(key, _)| self.earns(*key))
            .map(|(key, g)| self.lend_size(key, g))
            .fold(0u64, |a, b| a.saturating_add(b))
    }

    /// C6's threshold `e_true`: the rank of the last level of W(t) that
    /// earns; 0: none.
    pub fn threshold(&self, mk: u32, t: usize) -> u32 {
        let (m, m2) = (&self.markets[&mk], &self.s2.markets[&mk]);
        let sd = m2.debt[t].sd as u128;
        if sd == 0 {
            return 0;
        }
        // PLANTED (ThresholdAtPool): the pool as it stands.
        let rr = if self.faults.has(Fault::ThresholdAtPool) {
            [m.x, m.y]
        } else {
            self.s2.reference_reserves(mk, m.x, m.y)
        };
        let kr = w(rr[0]).mul(w(rr[1]));
        let (mut cum, mut edge) = (0u128, 0);
        for (key, _, c) in self.walk_w(mk, t) {
            let pp = pool_part(t, rr[t], kr, Price::from_rank(key.2));
            if pp as u128 + cum >= sd {
                break;
            }
            edge = key.2;
            cum += c as u128;
        }
        edge
    }

    /// An order's interest, `ifix + floor(sl * (gacc - gacc0) / 2^64) - itaken`,
    /// with its generation as it was last settled. Run 5, shape (c): an order
    /// under notice earns nothing from `giveNotice` on, where its accrual was
    /// fixed: its interest is `ifix - itaken`.
    pub fn interest_of(&self, id: u64) -> u64 {
        let Some(lo) = self.s2.lend_orders.get(&id) else {
            return 0;
        };
        let gacc = self
            .s2
            .lend
            .get(&(lo.key, lo.g))
            .map_or(lo.gacc0, |lg| lg.gacc);
        // PLANTED (NoticedEarns): it goes on accruing.
        let accrued = if lo.notice_ends == 0 || self.faults.has(Fault::NoticedEarns) {
            earned_q64(lo.sl, gacc, lo.gacc0)
        } else {
            0
        };
        (lo.ifix as u128 + accrued).saturating_sub(lo.itaken as u128) as u64
    }

    /// L2: whether an order may leave now. An order that is not lendable is free.
    pub fn free_order(&self, id: u64) -> bool {
        let Some(lo) = self.s2.lend_orders.get(&id).filter(|lo| lo.sl > 0) else {
            return true;
        };
        let mk = lo.key.0;
        let t = lent_token(lo.key.1);
        let m2 = &self.s2.markets[&mk];
        let open = self
            .levels
            .get(&lo.key)
            .and_then(|l| l.gens.get(&lo.g))
            .is_some_and(|gen| gen.open);
        if m2.debt[t].sd == 0 || !open {
            // Nothing is owed of what it backs, or its generation is closed.
            return true;
        }
        if lo.notice_ends != 0 && m2.time >= lo.notice_ends {
            return true;
        }
        let Some((_, weak)) = self.s2.weakest(mk, t, None) else {
            return true;
        };
        // The weakest with the order's WHOLE counted size out of `B`, where it counts the
        // order's level (run 5, C of 21:50: under a notice too, until the order has left).
        self.inside_without(mk, weak, id)
    }

    /// Whether an order's notice has ENDED: it is lendable, under notice, and the market's
    /// clock is at or past its `notice_ends` (fixed when the notice was given, D of 21:50).
    pub fn notice_ended(&self, id: u64) -> bool {
        self.s2.lend_orders.get(&id).is_some_and(|lo| {
            lo.sl > 0
                && lo.notice_ends != 0
                && self
                    .s2
                    .markets
                    .get(&lo.key.0)
                    .is_some_and(|m2| m2.time >= lo.notice_ends)
        })
    }
}

/// `floor(sl * (gacc - gacc0) / 2^64)`.
pub fn earned_q64(sl: u128, gacc: u128, gacc0: u128) -> u128 {
    w(sl)
        .mul(w(gacc.saturating_sub(gacc0)))
        .shr(64)
        .to_u128()
        .unwrap_or(u128::MAX)
}

impl Run {
    // ----- L1 ---------------------------------------------------------------

    /// The lend generations as the action found them. `A` and the earning
    /// set move only in the clock step, which comes first, so settling a
    /// generation at the size the action found is L1's "before any change".
    pub(crate) fn lend_start(&mut self) {
        let m = &self.m;
        self.x2.lend0 =
            m.s2.lend
                .iter()
                .filter(|(_, lg)| lg.sl > 0)
                .filter_map(|((key, g), lg)| {
                    let gen = m.levels.get(key)?.gens.get(g).filter(|gen| gen.open)?;
                    Some(((*key, *g), (gen.r, gen.s, m.earning_shares(lg))))
                })
                .collect();
    }

    /// L1: settling a generation's interest. With `sf = SL - SN`, the
    /// shares that gave no notice (run 5, shape (c)): if it earns and `sf > 0`:
    /// `gacc += floor((A - snapA) * floor(sf * R / S) / sf)`; always `snapA = A`.
    pub(crate) fn l1(&mut self, key: LevelKey, g: u32) {
        let t = lent_token(key.1);
        let Some(a) = self.m.s2.markets.get(&key.0).map(|m| m.debt[t].a) else {
            return;
        };
        let earns = self.m.earns(key);
        // PLANTED (FillNotSettled): the generation as the change left it.
        let was = if self.f().has(Fault::FillNotSettled) {
            let sl = self
                .m
                .s2
                .lend
                .get(&(key, g))
                .map_or(0, |lg| self.m.earning_shares(lg));
            self.m
                .levels
                .get(&key)
                .and_then(|l| l.gens.get(&g))
                .filter(|gen| gen.open)
                .map(|gen| (gen.r, gen.s, sl))
        } else {
            self.x2.lend0.get(&(key, g)).copied()
        };
        let Some(lg) = self.m.s2.lend.get_mut(&(key, g)) else {
            return;
        };
        if let Some((r, s, sl)) = was {
            if earns && sl > 0 && s > 0 && a > lg.snap_a {
                let size = w(sl).mul(w(r)).div_floor(w(s));
                let add = w(a - lg.snap_a)
                    .mul(size)
                    .div_floor(w(sl))
                    .to_u128()
                    .unwrap_or(u128::MAX);
                lg.gacc = lg.gacc.saturating_add(add);
            }
        }
        lg.snap_a = a;
    }

    // ----- C6 ---------------------------------------------------------------

    /// C6: who earns. `earn_edge` moves toward the threshold past at most
    /// `earn_step` lend levels; each level it passes is settled (L1) before
    /// its status flips. (`LIN` follows at the action's end, I11.)
    pub(crate) fn c6(&mut self, mk: u32) {
        for t in 0..2 {
            let side = if t == 1 { BID } else { ASK };
            let e_true = self.m.threshold(mk, t);
            let m2 = &self.m.s2.markets[&mk];
            let edge = m2.debt[t].earn_edge;
            if e_true == edge {
                continue;
            }
            // PLANTED (EarnStepUnbounded): straight to the threshold.
            let step = if self.f().has(Fault::EarnStepUnbounded) {
                usize::MAX
            } else {
                m2.params.earn_step as usize
            };
            let index = self.m.lend_index(mk, side);
            // Outward: the threshold is further from the market than the edge.
            let outward = e_true != 0 && !not_beyond(side, e_true, edge);
            let new_edge = if outward {
                let pass: Vec<(LevelKey, u32)> = index
                    .into_iter()
                    .filter(|(k, _)| !not_beyond(side, k.2, edge) && not_beyond(side, k.2, e_true))
                    .take(step)
                    .collect();
                let mut at = edge;
                for (key, g) in pass {
                    self.l1(key, g);
                    at = key.2;
                }
                at
            } else {
                // Inward, from the furthest earning level.
                let pass: Vec<(LevelKey, u32)> = index
                    .into_iter()
                    .rev()
                    .filter(|(k, _)| not_beyond(side, k.2, edge) && !not_beyond(side, k.2, e_true))
                    .collect();
                for (key, g) in pass.iter().take(step) {
                    self.l1(*key, *g);
                }
                match pass.get(step) {
                    // The furthest level that still earns.
                    Some((key, _)) if step < pass.len() => key.2,
                    _ => e_true,
                }
            };
            self.m.s2.markets.get_mut(&mk).expect("market").debt[t].earn_edge = new_edge;
        }
    }

    // ----- 6L ---------------------------------------------------------------

    /// The kinds `placeLimit` knows: LEND (2) once the build has the part.
    pub(crate) fn kinds2(&self) -> u8 {
        if self.m.s2.built & bit::LEND != 0 {
            2
        } else {
            1
        }
    }

    /// 6L's checks, after stage 1's and before `would cross`.
    pub(crate) fn lend_checks2(&self, mk: u32, book: u8, offered: u64) -> R<()> {
        if !self.m.s2.is_open(bit::LEND) {
            return no("lending not open");
        }
        // (Per market: the open question "one margin account for all" would read every market here.)
        if self.position_of(&self.sender, mk).ds != [0, 0] {
            return no("borrower cannot lend");
        }
        let (m, par) = (&self.m.markets[&mk], self.par(mk));
        // A bid offers quote, an ask base.
        let r = if book == BID { m.y } else { m.x };
        if (offered as u128) < mul_div_ceil(r, par.min_lend_ppm as u64, PPM)
            && !self.f().has(Fault::LendTooSmallOff)
        {
            return no("lend too small");
        }
        Ok(())
    }

    /// 6L's effects on the generation the order joined, after L1 on it:
    /// `sl = s`, `SL += s`, `gacc0 = gacc`, `lend_orders += 1`.
    /// (Whose money is lent, A: nothing of the order's funds moves here.)
    pub(crate) fn lent2(&mut self, id: u64) -> R<()> {
        let o = self.m.orders[&id].clone();
        let key = (o.market, o.side, o.price.rank());
        self.m.s2.lend.entry((key, o.g)).or_default();
        self.l1(key, o.g);
        let lg = self.m.s2.lend.get_mut(&(key, o.g)).expect("just made");
        lg.sl += o.s;
        let gacc0 = lg.gacc;
        self.m.s2.lend_orders.insert(
            id,
            LendOrder {
                owner: o.owner.clone(),
                key,
                g: o.g,
                sl: o.s,
                gacc0,
                ifix: 0,
                itaken: 0,
                notice_ends: 0,
            },
        );
        let mut p = self.position_of(&o.owner, o.market);
        p.lend_orders += 1;
        self.put_position_of(&o.owner, o.market, p);
        Ok(())
    }

    /// 9m step 3, the words of the refusal when a lender tries to borrow
    /// (I15). Run 5 (the coordinator's (xiii)): a lender whose order was
    /// filled whole stays a lender of the market until he claims; when that
    /// is ALL that keeps him one (every lend order he still has in the market
    /// sits in a closed generation), the refusal says what he can do.
    /// (Per (account, market): the open question "one margin account for all".)
    /// The model reads his orders of the market for it, on the refusal's
    /// path only; what a service reads is at 9m in actions-2.md, the run 5 line.
    pub(crate) fn lender_text2(&self, mk: u32) -> &'static str {
        // PLANTED (FilledLenderNotTold): one text whatever keeps him a lender.
        if self.f().has(Fault::FilledLenderNotTold) {
            return "lender cannot borrow";
        }
        let resting = self.m.s2.lend_orders.values().any(|lo| {
            lo.owner == self.sender
                && lo.key.0 == mk
                && lo.sl > 0
                && self
                    .m
                    .levels
                    .get(&lo.key)
                    .and_then(|l| l.gens.get(&lo.g))
                    .is_some_and(|gen| gen.open)
        });
        if resting {
            "lender cannot borrow"
        } else {
            "claim filled lend orders first"
        }
    }

    // ----- 7L ---------------------------------------------------------------

    /// L2, for the engine.
    pub(crate) fn free2(&self, id: u64) -> bool {
        // PLANTED (CancelAllTakesLocked) is asked by `cancelAll` alone.
        self.m.free_order(id)
    }

    /// 7L: `cancel` of a lendable order. Answers whether it leaves.
    /// E of 22:30: K1 FIRST (after the action's clock step), as before a trade's own legs;
    /// if the order is then still held (`held2`: somebody owing the token it offers is
    /// outside), the action is ACCEPTED WITH NOTHING MOVED: the covers stand and event 18
    /// says so. PLANTED (TakeOutRefused): the rule before: no K1, refused `covers come first`.
    /// C of 21:50 (NO THINNING): an order whose notice has ENDED leaves only after THE
    /// COVERS ITS LEAVING CAUSES (`covers_before_leaving`); where they do not fit the
    /// action's cover steps it is accepted with nothing moved, as above, and the next press
    /// goes on.
    /// L2 (19 Dec, the coordinator's answer on rule C's shapes, (a)): `notice needed` is
    /// read AFTER the action's clock step and K1, from the state the action is made in, as
    /// `cancelAll` reads it for each order and as every other figure an action decides on.
    /// (Until then it was read after the clock step, which 7L makes first, and BEFORE this
    /// K1.) PLANTED (LeaveReadsFirst): read before K1, as it was.
    pub(crate) fn leave2(&mut self, id: u64) -> R<bool> {
        let f = self.f();
        let Some(mk) = self.m.s2.lend_orders.get(&id).map(|lo| lo.key.0) else {
            return Ok(true);
        };
        // The rule before E of 22:30 (planted) read L2 first too.
        let first = f.has(Fault::LeaveReadsFirst) || f.has(Fault::TakeOutRefused);
        if first && !self.free2(id) && !f.has(Fault::LeaveNotFree) {
            return no("notice needed");
        }
        if f.has(Fault::TakeOutRefused) {
            if self.held2(id) {
                return no("covers come first");
            }
            return Ok(true);
        }
        self.clock_step(mk)?;
        self.k1_out(mk)?;
        if !first && !self.free2(id) && !f.has(Fault::LeaveNotFree) {
            return no("notice needed");
        }
        if self.held2(id) {
            self.x2.waits.push((3, mk, 0, 0, id));
            return Ok(false);
        }
        if self.m.notice_ended(id) && !self.covers_before_leaving(id)? {
            self.x2.waits.push((3, mk, 0, 0, id));
            return Ok(false);
        }
        Ok(true)
    }

    /// K1a (run 5, the coordinator's 21:00 decision, point 2): an order of
    /// kind LEND resting in an open generation does not leave while the
    /// weakest position owing the token it offers is not inside its line
    /// (its notice ended or not; `endNotice` itself moves nothing and is not
    /// stopped). PLANTED (TakeOutPastBacklog): it leaves.
    pub(crate) fn held2(&self, id: u64) -> bool {
        let Some(lo) = self.m.s2.lend_orders.get(&id) else {
            return false;
        };
        let open = self
            .m
            .levels
            .get(&lo.key)
            .and_then(|l| l.gens.get(&lo.g))
            .is_some_and(|gen| gen.open);
        open && self.m.s2.is_open(bit::COVER)
            && !self.f().has(Fault::TakeOutPastBacklog)
            && self
                .m
                .s2
                .weakest(lo.key.0, lent_token(lo.key.1), None)
                .is_some_and(|(_, p)| !self.m.inside_position(lo.key.0, p))
    }

    /// 7L: `cancelAll` does C1 when an order of kind LEND is among the orders it examines
    /// (`ids`: the first `CANCEL_ALL_EXAMINED` of the sender's in the market; run 5, 19 Dec:
    /// read within that bound, not by a search of all the sender's orders). Answers whether
    /// one is there.
    pub(crate) fn lenders_clock2(&mut self, mk: u32, ids: &[u64]) -> R<bool> {
        let lends = ids.iter().any(|id| self.m.s2.lend_orders.contains_key(id));
        if lends {
            self.clock_step(mk)?;
        }
        Ok(lends)
    }

    /// 7L: L1 on the order's generation, then what interest it may take now.
    pub(crate) fn interest_now2(&mut self, id: u64) -> u64 {
        let Some(lo) = self.m.s2.lend_orders.get(&id).cloned() else {
            return 0;
        };
        self.l1(lo.key, lo.g);
        self.m.interest_of(id)
    }

    /// 7L: whether the POOL row holds `i` of the token the order offers, as the row stands.
    /// PLANTED (InterestPoolUnchecked): not asked (the transfer then fails in the ledger).
    pub(crate) fn row_pays2(&self, id: u64, i: u64) -> bool {
        let Some(lo) = self.m.s2.lend_orders.get(&id) else {
            return true;
        };
        let m = &self.m.markets[&lo.key.0];
        let token = [m.base, m.quote][lent_token(lo.key.1)];
        i == 0
            || self.m.ledger.balance(&Address::pool(lo.key.0), token) >= i
            || self.f().has(Fault::InterestPoolUnchecked)
    }

    /// THE DUE FIGURE (19 Dec), 7L for an order that LEAVES (`cancel`, `cancelAll`): its
    /// interest is paid whole when the POOL row holds it; else none of it is paid and all
    /// of it is owed to the owner (`owe_interest2`). Never `pool is lent out`.
    pub(crate) fn leave_interest2(&mut self, id: u64, i: u64) -> R<()> {
        if i == 0 {
            return Ok(());
        }
        if self.row_pays2(id, i) {
            return self.pay_interest2(id, i);
        }
        self.owe_interest2(id, i)
    }

    /// THE DUE FIGURE: `i` of an order's interest moves from `OWED` to the owner's "due
    /// from the pool": `OWED -= i`, `DUE += i`, the owner's `due[t] += i`; no transfer. The
    /// order has taken it (`itaken`): nothing more of it comes from the order.
    /// PLANTED (DueOwedKept): `OWED` still counts it.
    /// PLANTED (DueInterestDropped): it leaves `OWED` and is written nowhere.
    pub(crate) fn owe_interest2(&mut self, id: u64, i: u64) -> R<()> {
        let f = self.f();
        let lo = self.m.s2.lend_orders[&id].clone();
        let (mk, t) = (lo.key.0, lent_token(lo.key.1));
        self.m
            .s2
            .lend_orders
            .get_mut(&id)
            .expect("lend order")
            .itaken += i;
        let d = &mut self.m.s2.markets.get_mut(&mk).expect("market").debt[t];
        if !f.has(Fault::DueOwedKept) {
            d.owed = d.owed.checked_sub(i).ok_or("fault: owed")?;
        }
        if f.has(Fault::DueInterestDropped) {
            return Ok(());
        }
        d.due = d.due.checked_add(i).ok_or("overflow")?;
        let mut p = self.position_of(&lo.owner, mk);
        p.due[t] = p.due[t].checked_add(i).ok_or("overflow")?;
        self.put_position_of(&lo.owner, mk, p);
        Ok(())
    }

    /// 7L: the interest POOL -> SPOT(owner) (`"interest"`); `itaken` and `OWED` follow.
    /// (Whose money is lent, A: out of `OWED`, from the POOL row.)
    pub(crate) fn pay_interest2(&mut self, id: u64, i: u64) -> R<()> {
        if i == 0 {
            return Ok(());
        }
        let f = self.f();
        let lo = self.m.s2.lend_orders[&id].clone();
        let (mk, t) = (lo.key.0, lent_token(lo.key.1));
        let m = &self.m.markets[&mk];
        let token = [m.base, m.quote][t];
        // PLANTED (InterestInTwo): the last atom apart, one transfer more
        // than section 6 allows (the figures are right; only the bound sees it).
        let parts = if f.has(Fault::InterestInTwo) && i > 1 {
            vec![i - 1, 1]
        } else {
            vec![i]
        };
        for part in parts {
            self.send(
                token,
                Address::pool(mk),
                Address::spot(&lo.owner),
                part,
                Data::new("interest", mk)
                    .order(lo.key.1, id)
                    .at(Price::from_rank(lo.key.2)),
            )?;
        }
        if !f.has(Fault::InterestNotTaken) {
            self.m
                .s2
                .lend_orders
                .get_mut(&id)
                .expect("lend order")
                .itaken += i;
        }
        if !f.has(Fault::OwedKept) {
            let d = &mut self.m.s2.markets.get_mut(&mk).expect("market").debt[t];
            d.owed = d.owed.checked_sub(i).ok_or("fault: owed")?;
        }
        Ok(())
    }

    // ----- 16, 16b ----------------------------------------------------------

    /// Rules 16 and 16b.
    pub(crate) fn notice2(&mut self, action: &Action2) -> R<()> {
        match *action {
            Action2::GiveNotice { order } => {
                let Some(o) = self.m.orders.get(&order).cloned() else {
                    return no("no order");
                };
                if o.owner != self.sender {
                    return no("not owner");
                }
                let lo = match self.m.s2.lend_orders.get(&order) {
                    Some(lo) if lo.sl > 0 => lo.clone(),
                    _ => return no("not lendable"),
                };
                if lo.notice_ends != 0 {
                    return no("notice given");
                }
                self.clock_step(o.market)?;
                if self.m.free_order(order) {
                    return no("not needed");
                }
                let ends = self
                    .time
                    .checked_add(self.par(o.market).notice_secs)
                    .ok_or("overflow")?;
                // Run 5, shape (c): L1 on its generation as the action found
                // it, then what the order earned so far is fixed: it earns
                // nothing from here on.
                self.l1(lo.key, lo.g);
                let f = self.f();
                let gacc = self.m.s2.lend[&(lo.key, lo.g)].gacc;
                let rec = self.m.s2.lend_orders.get_mut(&order).expect("lend order");
                // PLANTED (NoticeNotSettled): what it earned so far is dropped.
                if !f.has(Fault::NoticeNotSettled) {
                    let fixed = earned_q64(lo.sl, gacc, lo.gacc0);
                    rec.ifix = (rec.ifix as u128 + fixed).min(u64::MAX as u128) as u64;
                }
                rec.gacc0 = gacc;
                rec.notice_ends = ends;
                // Run 5, C of 21:50 (NO THINNING): the level keeps ONE notice figure, the
                // shares under notice: they count whole in W until the order has left and
                // earn nothing. (D: `ends` is fixed here; a later `notice_secs` is for the
                // notices given after it.)
                self.m
                    .s2
                    .lend
                    .get_mut(&(lo.key, lo.g))
                    .expect("its generation")
                    .sn += lo.sl;
                if !self.f().has(Fault::NoticeRateOff) {
                    let d = &mut self.m.s2.markets.get_mut(&o.market).expect("market").debt
                        [lent_token(lo.key.1)];
                    d.notice_until = d.notice_until.max(ends);
                }
                Ok(())
            }
            Action2::EndNotice { order } => {
                if !self.m.orders.contains_key(&order) {
                    return no("no order");
                }
                let lo = match self.m.s2.lend_orders.get(&order) {
                    Some(lo) if lo.sl > 0 && lo.notice_ends != 0 => lo.clone(),
                    _ => return no("no notice"),
                };
                if self.time < lo.notice_ends && !self.f().has(Fault::EndNoticeEarly) {
                    return no("no notice");
                }
                // C1 (the action names an order of the market). Run 5, C of 21:50: THE ORDER
                // LEAVES THE COUNT HERE, so 16b is a leaving: K1 first, then the covers its
                // leaving causes, at the state before it leaves. While somebody owing the
                // token it offers is outside, or where those covers do not fit the action's
                // cover steps, the action is ACCEPTED WITH NOTHING MOVED: the covers stand,
                // event 18 (action 5) says so to the sender, and the next press goes on.
                let mk = lo.key.0;
                self.clock_step(mk)?;
                self.k1_out(mk)?;
                if self.held2(order) || !self.covers_before_leaving(order)? {
                    self.x2.waits.push((5, mk, 0, 0, order));
                    return Ok(());
                }
                // L1, then the order stops being lendable.
                self.l1(lo.key, lo.g);
                let f = self.f();
                // (Run 5, shape (c): its accrual was fixed at `giveNotice`.)
                let fixed = if f.has(Fault::NoticedEarns) {
                    // PLANTED: what it went on earning under the notice.
                    let gacc = self.m.s2.lend[&(lo.key, lo.g)].gacc;
                    earned_q64(lo.sl, gacc, lo.gacc0)
                } else {
                    0
                };
                let rec = self.m.s2.lend_orders.get_mut(&order).expect("lend order");
                rec.ifix = (rec.ifix as u128 + fixed).min(u64::MAX as u128) as u64;
                rec.sl = 0;
                rec.notice_ends = 0;
                let keeps = f.has(Fault::EndNoticeKeepsWeight);
                let lg = self
                    .m
                    .s2
                    .lend
                    .get_mut(&(lo.key, lo.g))
                    .expect("its generation");
                if lg.sl > 0 {
                    // (A generation that closed has left the index already.)
                    lg.sl -= lo.sl;
                    // PLANTED (EndNoticeKeepsWeight): the level's `SN` keeps the shares.
                    if !keeps {
                        lg.sn = lg.sn.saturating_sub(lo.sl);
                    }
                }
                let mut p = self.position_of(&lo.owner, lo.key.0);
                p.lend_orders = p.lend_orders.saturating_sub(1);
                self.put_position_of(&lo.owner, lo.key.0, p);
                Ok(())
            }
            _ => unreachable!("rules 16 and 16b"),
        }
    }

    // ----- after an action ---------------------------------------------------

    /// A lend order that went (its stage 1 order is gone): its shares leave its
    /// generation's `SL` (and `SN` if it was under notice) and its owner's count falls.
    /// Called at the action's end for every such order, and by `cancelAll` after each
    /// order it took, so that the next one is judged with this one out of the count.
    pub(crate) fn lend_gone2(&mut self, id: u64) {
        if self.m.orders.contains_key(&id) {
            return;
        }
        let f = self.f();
        let Some(mut lo) = self.m.s2.lend_orders.remove(&id) else {
            return;
        };
        if lo.sl > 0 {
            if let Some(lg) = self
                .m
                .s2
                .lend
                .get_mut(&(lo.key, lo.g))
                .filter(|lg| lg.sl > 0)
            {
                lg.sl -= lo.sl;
                if lo.notice_ends != 0 {
                    lg.sn = lg.sn.saturating_sub(lo.sl);
                }
            }
            // PLANTED (LendCountKept): the count stays.
            if !f.has(Fault::LendCountKept) {
                // (Per (account, market): the open question "one margin account for all".)
                let mut p = self.position_of(&lo.owner, lo.key.0);
                p.lend_orders = p.lend_orders.saturating_sub(1);
                self.put_position_of(&lo.owner, lo.key.0, p);
            }
        }
        lo.sl = 0;
        lo.notice_ends = 0;
        self.x2.lend_orders_gone.push((id, lo));
    }

    /// After an action: lend orders that went leave their generation's
    /// `SL` (and `SN`, `E`) and their owner's count; every generation whose
    /// figures changed is settled (L1); a generation that closed leaves the
    /// lend index; `LIN` follows (I11).
    pub(crate) fn lend_follow(&mut self) {
        if self.m.s2.lend.is_empty() && self.m.s2.lend_orders.is_empty() {
            return;
        }
        let f = self.f();
        let gone: Vec<u64> = self
            .m
            .s2
            .lend_orders
            .keys()
            .filter(|id| !self.m.orders.contains_key(id))
            .copied()
            .collect();
        for id in gone {
            self.lend_gone2(id);
        }
        let keys: Vec<(LevelKey, u32)> = self.m.s2.lend.keys().copied().collect();
        let mut closed = vec![];
        for (key, g) in keys {
            let sl = self.m.s2.lend[&(key, g)].sl;
            let earning = self.m.earning_shares(&self.m.s2.lend[&(key, g)]);
            let now = self
                .m
                .levels
                .get(&key)
                .and_then(|l| l.gens.get(&g))
                .filter(|gen| gen.open)
                .map(|gen| (gen.r, gen.s, earning));
            let was = self.x2.lend0.get(&(key, g)).copied();
            if was.is_some() && was != now {
                self.l1(key, g);
            }
            if now.is_none() && sl > 0 {
                // It closed (TS A5): its orders stop being lendable and keep what they earned.
                let lg = self.m.s2.lend.get_mut(&(key, g)).expect("lend generation");
                (lg.sl, lg.sn) = (0, 0);
                closed.push((key, g));
            }
        }
        // A generation no order of kind LEND rests in any more is dropped.
        let orders = &self.m.s2.lend_orders;
        let gone: Vec<(LevelKey, u32)> = self
            .m
            .s2
            .lend
            .keys()
            .filter(|k| !orders.values().any(|lo| (lo.key, lo.g) == **k))
            .copied()
            .collect();
        for k in gone {
            let last = self.m.s2.lend.remove(&k).expect("lend generation");
            self.x2.lend_gone.push((
                k,
                LendGen {
                    sl: 0,
                    sn: 0,
                    ..last
                },
            ));
        }
        // I11: LIN.
        let markets: Vec<u32> = self.m.s2.markets.keys().copied().collect();
        for mk in markets {
            for t in 0..2 {
                let mut lin = self.m.lin_of(mk, t);
                if f.has(Fault::LinKeepsClosed) {
                    // PLANTED: what closed in this action stays counted.
                    for (key, g) in closed
                        .iter()
                        .filter(|(key, _)| key.0 == mk && lent_token(key.1) == t)
                    {
                        if let Some((r, s, sl)) = self.x2.lend0.get(&(*key, *g)) {
                            lin = lin.saturating_add(
                                w(*sl)
                                    .mul(w(*r))
                                    .div_floor(w((*s).max(1)))
                                    .to_u64()
                                    .unwrap_or(0),
                            );
                        }
                    }
                }
                self.m.s2.markets.get_mut(&mk).expect("market").debt[t].lin = lin;
            }
        }
    }
}
