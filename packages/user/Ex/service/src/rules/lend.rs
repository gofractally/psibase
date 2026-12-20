//! 2e, LEND ORDERS (`actions-2.md` C6, W, L1, L2, 6L, 7L, rules 16 and
//! 16b, K2 and K2a, I11, I15), as the model plays them. Rule 17
//! (`moveLendOrder`) is not built: the model has none.
//!
//! WHAT A LEND ORDER IS. An order of kind 2 rests like a post-only order;
//! its funds stay in its level's row (the pool lends, not the order). It
//! commits to stay: its level counts as depth behind the positions that
//! reach it (W, M3's `B`), a trade does not take what the weakest position
//! needs of it (K2), and it leaves only when it is free (L2), or after a
//! notice and the covers its leaving causes (rule C). For that it earns a
//! part of the interest (C4's lenders' part, C6, L1). No lender bears a loss.
//!
//! WHERE THE STATE IS. Two tables of their own (stage 1's rows gain no
//! field): a generation's lend figures ([`LendGenRow`]) and an order's
//! ([`LendOrderRow`]). THEY ARE WRITTEN AT ONCE, like the positions: the
//! walk W is read from the rows in the middle of an action, and a trial
//! reads what the action has made of them. What the action FOUND of a
//! generation and of an order is kept in hand ([`Held`]) for L1 (a
//! generation is settled at the size the action found, before its first
//! change), for `LIN` and for events 9 and 11.
//!
//! THE LEND INDEX is the second key of [`LendGenRow`]: the generations of
//! a side with `SL > 0`, by rank. W, C6 and L2 read it by a bounded range
//! ([`World::lend_levels`]); nothing here walks a table.
//!
//! A GENERATION THAT CLOSES in the middle of an action keeps its `SL`
//! until the action is done ([`Act::lend_done`]), as the model's does: it
//! still takes one of W's `edge_walk_max` places for the rest of that
//! action and counts for nothing.

use super::*;
use crate::debt::{self as fig, Line};
use ex_model::wide::w;

/// An order of kind LEND (6L).
pub const KIND_LEND: u8 = 2;

/// A generation the action changed or settled: its key, and what the
/// action FOUND of it before its first change.
struct HeldGen {
    side: u8,
    rank: u32,
    g: u32,
    /// `(R, S)` as found, if the generation was open then.
    was: Option<(u64, u128)>,
    /// Its lend figures as found; None: it had none.
    found: Option<LendGenRow>,
}

/// An order of kind LEND the action read: its figures as found and as
/// they are now (`gone`: its order went in this action).
struct HeldOrder {
    id: u64,
    owner: AccountNumber,
    found: Option<LendOrderRow>,
    now: Option<LendOrderRow>,
    gone: bool,
}

/// K2: the weakest position of the side an action's legs take from, as
/// the legs found it, and the depth it still has.
struct K2 {
    line: Line,
    c: u64,
    d: u64,
    b: u128,
    /// The levels of W it reaches: (rank, generation, counted size).
    counted: Vec<(u32, u32, u64)>,
    /// K2a: it was not inside its line when the legs began.
    backlog: bool,
}

/// What an action holds of 2e.
#[derive(Default)]
pub(super) struct Held {
    gens: Vec<HeldGen>,
    orders: Vec<HeldOrder>,
    /// W(t) as last read, per token; None: a level or a lend row changed since.
    walk: [Option<Vec<(u32, u32, u64)>>; 2],
    k2: Option<K2>,
    /// The action met or made a lend row. While it has not, nothing of
    /// 2e is read when it is done: an action in a market nobody lends in
    /// pays ONE read (that there is no lend row) for each generation it
    /// changes, and no more.
    any: bool,
    /// Events 9 and 11 of the action, made when it is done.
    pub(super) said9: Vec<Event>,
    pub(super) said11: Vec<Event>,
}

impl Held {
    /// A level or a lend row changed: W is read again when it is next asked.
    pub(super) fn stale(&mut self) {
        self.walk = [None, None];
    }
}

fn figures(l: &LendGenRow) -> (u128, u128, u128, u128) {
    (l.sl, l.sn, l.gacc, l.snap_a)
}

/// L1 on the lend row of a generation in hand, with what is owed of the
/// token it offers (`A`, the edge): with `sf = SL - SN`, the shares that
/// gave no notice, AS THE ACTION FOUND the generation: if it earns and
/// was open with `sf > 0`: `gacc += floor((A - snapA) * floor(sf * R / S)
/// / sf)`; always `snapA = A`.
fn settle(h: &HeldGen, d: &DebtRow, mut row: LendGenRow) -> LendGenRow {
    if let (Some((r, s)), Some(found)) = (h.was, &h.found) {
        if found.sl > 0 && fig::not_beyond(h.side, h.rank, d.earn_edge) {
            let sf = found.sl.saturating_sub(found.sn);
            row.gacc = row
                .gacc
                .saturating_add(fig::l1_gain(d.a, row.snap_a, sf, r, s));
        }
    }
    row.snap_a = d.a;
    row
}

impl<'a, W: World> Act<'a, W> {
    // ----- the rows in hand ---------------------------------------------------

    /// BEFORE THE FIRST CHANGE an action makes to a generation (a fill, a
    /// join, a leaving, a close) and before L1 on it: what the action
    /// found of it. `g`: the generation's row as it stands (a second call
    /// for the same generation changes nothing). One read of its lend
    /// row; a generation that has one makes a quiet action read what is
    /// owed. Answers its place in hand.
    pub(super) fn lend_at(&mut self, g: &GenRow) -> usize {
        if let Some(i) = self.held_key(g.side, g.rank, g.g) {
            return i;
        }
        // A generation not yet written (its first order is joining) has
        // no lend row; and a trial's cover step keeps only the key.
        let fresh = g.n == 0 && g.s == 0;
        let found = if fresh || self.keep_lend {
            None
        } else {
            self.w.lend_gen(g.market, g.side, g.rank, g.g)
        };
        if found.is_some() {
            self.lend.any = true;
            self.need_debt();
        }
        self.lend.gens.push(HeldGen {
            side: g.side,
            rank: g.rank,
            g: g.g,
            was: (g.open && !fresh).then_some((g.r, g.s)),
            found,
        });
        self.lend.gens.len() - 1
    }

    fn held_key(&self, side: u8, rank: u32, g: u32) -> Option<usize> {
        self.lend
            .gens
            .iter()
            .position(|h| h.side == side && h.rank == rank && h.g == g)
    }

    /// A generation's lend row as the action leaves it for now. W reads it.
    fn put_lg(&mut self, l: &LendGenRow) {
        self.w.put_lend_gen(l);
        self.lend.any = true;
        self.lend.stale();
    }

    /// The lend figures of an order as the action has them; None: it is
    /// not of kind LEND.
    fn lo(&mut self, o: &OrderRow) -> Option<LendOrderRow> {
        if o.kind != KIND_LEND {
            return None;
        }
        if let Some(h) = self.lend.orders.iter().find(|h| h.id == o.id) {
            return h.now.clone();
        }
        let found = self.w.lend_order(o.id);
        self.lend.orders.push(HeldOrder {
            id: o.id,
            owner: o.owner,
            found: found.clone(),
            now: found.clone(),
            gone: false,
        });
        found
    }

    /// An order's lend figures as the action leaves them, written at once.
    fn put_lo(&mut self, o: &OrderRow, row: LendOrderRow) {
        self.lo(o);
        self.w.put_lend_order(&row);
        if let Some(h) = self.lend.orders.iter_mut().find(|h| h.id == o.id) {
            h.now = Some(row);
        }
    }

    // ----- L1 -----------------------------------------------------------------

    /// L1 ([`settle`]) on a generation in hand. `A` and the edge move
    /// only in the clock step, which comes first, so settling at the size
    /// the action found is L1's "before any change" whenever in the
    /// action it is worked out; a second time adds nothing.
    fn settled(&self, i: usize, row: LendGenRow) -> LendGenRow {
        let h = &self.lend.gens[i];
        settle(h, &self.debt[fig::lent_token(h.side)], row)
    }

    /// L1 on the generation in hand at `i`, written. No lend row: nothing.
    fn l1(&mut self, i: usize) {
        let h = &self.lend.gens[i];
        let Some(row) = self.w.lend_gen(self.m.id, h.side, h.rank, h.g) else {
            return;
        };
        let after = self.settled(i, row.clone());
        if after != row {
            // (`gacc` and `snapA` are not read by W.)
            self.w.put_lend_gen(&after);
        }
    }

    // ----- W, M3's depth --------------------------------------------------------

    /// W(t): the first `edge_walk_max` entries of the lend index on the
    /// lender side of the token at `t` (bids for quote, asks for base),
    /// best first, each with its counted size `floor(SL * R / S)`: a
    /// level counts ALL its lendable shares, those under notice too. One
    /// range read of the index and one read of each entry's generation;
    /// kept until a level or a lend row changes.
    pub(super) fn walk(&mut self, t: usize) -> Vec<(u32, u32, u64)> {
        if let Some(walked) = &self.lend.walk[t] {
            return walked.clone();
        }
        let (id, side) = (self.m.id, fig::lender_side(t));
        let entries = self
            .w
            .lend_levels(id, side, 0, u32::MAX, true, self.params.edgeWalkMax);
        let mut walked = Vec::with_capacity(entries.len());
        for l in entries {
            // (A generation that closed in this action is in the index
            // until the action is done: it takes its place and counts nothing.)
            let open = self
                .w
                .gen(id, side, l.rank, l.g)
                .filter(|g| g.open && g.s > 0);
            if let Some(g) = open {
                walked.push((l.rank, l.g, fig::size_of(l.sl, g.r, g.s)));
            }
        }
        self.lend.walk[t] = Some(walked.clone());
        walked
    }

    /// The levels of W a position `(c, d)` reaches by `line`, and `B`,
    /// their counted sizes together.
    fn reached(&mut self, line: &Line, c: u64, d: u64) -> (Vec<(u32, u32, u64)>, u128) {
        let counted: Vec<(u32, u32, u64)> = self
            .walk(line.t)
            .into_iter()
            .filter(|(rank, _, _)| line.reaches(c, d, Price::from_rank(*rank)))
            .collect();
        let b = counted.iter().map(|x| x.2 as u128).sum();
        (counted, b)
    }

    /// M3's `B` for a position `(c, d)` by `line`.
    pub(super) fn depth(&mut self, line: &Line, c: u64, d: u64) -> u128 {
        self.reached(line, c, d).1
    }

    /// M3 WITH A LEND ORDER GONE (L2; rule C, the covers a leaving
    /// causes): whether `p` is inside its line for the token the order
    /// offers when the order's counted size, `ceil(sl * R / S)`, is taken
    /// out of `B` (where `p` reaches the order's level and the level is
    /// in the walk). True where the order is not lendable or `p` does not
    /// owe that token.
    pub(super) fn inside_without(&mut self, p: &Position, o: &OrderRow, sl: u128) -> bool {
        let t = fig::lent_token(o.side);
        if sl == 0 || p.ds[t] == 0 {
            return true;
        }
        let (c, d) = (p.held[1 - t], self.owes(t, p.ds[t]));
        let line = self.line(t);
        let (counted, b) = self.reached(&line, c, d);
        let mine = if counted
            .iter()
            .any(|(rank, g, _)| *rank == o.rank && *g == o.g)
        {
            match self.w.gen(o.market, o.side, o.rank, o.g) {
                Some(g) => fig::size_up(sl, g.r, g.s),
                None => 0,
            }
        } else {
            0
        };
        line.inside(c, d, b.saturating_sub(mine))
    }

    // ----- C6 -----------------------------------------------------------------

    /// C6's threshold: the rank of the last level of W(t) that earns; 0:
    /// none. With `cum` the counted sizes of the levels before it, a
    /// level earns while the pool's part at its price and `cum` together
    /// are under `SD[t]`.
    fn threshold(&mut self, t: usize) -> u32 {
        let sd = self.debt[t].sd as u128;
        if sd == 0 {
            return 0;
        }
        let rr = self.rr();
        let kr = w(rr[0]).mul(w(rr[1]));
        let (mut cum, mut edge) = (0u128, 0);
        for (rank, _, counted) in self.walk(t) {
            let part = fig::pool_part(t, rr[t], kr, Price::from_rank(rank));
            if part as u128 + cum >= sd {
                break;
            }
            edge = rank;
            cum += counted as u128;
        }
        edge
    }

    /// C6, in the clock step after the slice: WHO EARNS. `earn_edge` of
    /// each token moves toward the threshold past at most `earn_step`
    /// levels of the lend index; each level it passes is settled (L1)
    /// before its status flips. Outward (the threshold is further from
    /// the market than the edge): the next index levels beyond the edge
    /// and not beyond the threshold, nearest first; the edge stands on
    /// the last taken. Inward: the earning levels beyond the threshold,
    /// furthest first; the edge stands on the next of them, or on the
    /// threshold when none is left. One bounded range read of the index a
    /// token whose edge moves, and one read of each passed generation.
    /// (`LIN` follows when the action is done.)
    pub(super) fn c6(&mut self) {
        let id = self.m.id;
        for t in 0..2 {
            let side = fig::lender_side(t);
            let e_true = self.threshold(t);
            let edge = self.debt[t].earn_edge;
            if e_true == edge {
                continue;
            }
            let step = self.params.earnStep;
            let bid = side == BID;
            let outward = e_true != 0 && !fig::not_beyond(side, e_true, edge);
            let new_edge = if outward {
                // Beyond the edge (all of them when there is none), not beyond the threshold.
                let (lo, hi) = if bid {
                    (e_true, if edge == 0 { u32::MAX } else { edge - 1 })
                } else {
                    (if edge == 0 { 0 } else { edge + 1 }, e_true)
                };
                let pass = self.w.lend_levels(id, side, lo, hi, true, step);
                let mut at = edge;
                for l in pass {
                    self.pass(&l);
                    at = l.rank;
                }
                at
            } else {
                // Not beyond the edge, beyond the threshold (all of them when it is none).
                let (lo, hi) = if bid {
                    (edge, if e_true == 0 { u32::MAX } else { e_true - 1 })
                } else {
                    (if e_true == 0 { 0 } else { e_true + 1 }, edge)
                };
                let pass = self
                    .w
                    .lend_levels(id, side, lo, hi, false, step.saturating_add(1));
                for l in pass.iter().take(step as usize) {
                    self.pass(l);
                }
                match pass.get(step as usize) {
                    // The furthest level that still earns.
                    Some(l) => l.rank,
                    None => e_true,
                }
            };
            self.debt[t].earn_edge = new_edge;
        }
    }

    /// C6 passes a level: L1 on its generation with the edge as it stood.
    fn pass(&mut self, l: &LendGenRow) {
        if let Some(g) = self.w.gen(l.market, l.side, l.rank, l.g) {
            let i = self.lend_at(&g);
            self.l1(i);
        }
    }

    // ----- 6L -----------------------------------------------------------------

    /// 6L's checks, after stage 1's (to `insufficient funds`) and before
    /// `would cross`: `lending not open`; `borrower cannot lend` (the
    /// sender's position in the market owes); `lend too small` (what it
    /// offers is under `ceil(R * min_lend_ppm / PPM)`, `R` the pool's
    /// reserve of the offered token as it stands after C1).
    pub(super) fn lend_checks(&mut self, side: u8, offered: u64) -> R<()> {
        if self.open & part::LEND == 0 {
            return Err("lending not open");
        }
        if self.pos(self.sender).ds != [0, 0] {
            return Err("borrower cannot lend");
        }
        // A bid offers quote, an ask base.
        let r = if side == BID { self.p.y } else { self.p.x };
        let least = math::mul_div_ceil64(r, self.params.minLendPpm as u64, 1_000_000);
        if (offered as u128) < least {
            return Err("lend too small");
        }
        Ok(())
    }

    /// 6L's effects on the generation the order joined, after L1 on it
    /// as the action found it: `sl = s`, `SL += s`, `gacc0 = gacc`, the
    /// owner's `lend_orders += 1` (a position row is made if there is
    /// none). Nothing of the order's funds moves here: they are in its
    /// level's row, by stage 1's one transfer.
    pub(super) fn lent(&mut self, id: u64) -> R<()> {
        let o = self.w.order(id).ok_or("fault: order")?;
        let g = self.gen_of(&o)?;
        // (`rest` took the generation in hand before the join.)
        let i = self.lend_at(&g);
        let row = self
            .w
            .lend_gen(o.market, o.side, o.rank, o.g)
            .unwrap_or(LendGenRow {
                market: o.market,
                side: o.side,
                rank: o.rank,
                g: o.g,
                sl: 0,
                sn: 0,
                gacc: 0,
                snap_a: 0,
                n: 0,
            });
        let mut row = self.settled(i, row);
        row.sl = row.sl.checked_add(o.s).ok_or(OVERFLOW)?;
        row.n = row.n.checked_add(1).ok_or(OVERFLOW)?;
        self.put_lg(&row);
        self.put_lo(
            &o,
            LendOrderRow {
                id,
                sl: o.s,
                gacc0: row.gacc,
                ifix: 0,
                itaken: 0,
                notice_ends: 0,
            },
        );
        let mut p = self.pos(o.owner);
        p.lend_orders = p.lend_orders.checked_add(1).ok_or(OVERFLOW)?;
        self.put_pos(o.owner, p);
        Ok(())
    }

    /// 9m step 3, the words of the refusal when a lender would borrow
    /// (I15): `lender cannot borrow` when one of the sender's lendable
    /// orders of the market rests in an OPEN generation (he cancels it
    /// under 7L); `claim filled lend orders first` when none does (each
    /// was filled whole, or its generation closed: a `claim` of each
    /// removes it). Read on the refusal's path only: the sender's orders
    /// of the market by the index `cancelAll` reads, and for each of kind
    /// LEND its lend row and its generation.
    pub(super) fn lender_text(&mut self) -> &'static str {
        let mine = self.w.orders_of(self.sender, self.m.id, usize::MAX);
        for o in mine.iter().filter(|o| o.kind == KIND_LEND) {
            let lendable = self.lo(o).is_some_and(|lo| lo.sl > 0);
            if lendable
                && self
                    .w
                    .gen(o.market, o.side, o.rank, o.g)
                    .is_some_and(|g| g.open)
            {
                return "lender cannot borrow";
            }
        }
        "claim filled lend orders first"
    }

    // ----- L2, K1a for a lend order ---------------------------------------------

    /// L2: whether an order may leave now. Free: an order that is not
    /// lendable; one whose token nobody owes, or whose generation is
    /// closed; one whose notice has ended; and one without whose WHOLE
    /// counted size the weakest position owing the token it offers is
    /// still inside its line.
    pub(super) fn free(&mut self, o: &OrderRow) -> bool {
        let Some(lo) = self.lo(o).filter(|lo| lo.sl > 0) else {
            return true;
        };
        let t = fig::lent_token(o.side);
        let open = self
            .w
            .gen(o.market, o.side, o.rank, o.g)
            .is_some_and(|g| g.open);
        if self.debt[t].sd == 0 || !open {
            return true;
        }
        if lo.notice_ends != 0 && self.clock.time >= lo.notice_ends {
            return true;
        }
        let Some(weak) = self.weakest(t, false) else {
            return true;
        };
        self.inside_without(&Position::of(Some(weak)), o, lo.sl)
    }

    /// Whether an order's notice has ENDED: it is lendable, under notice,
    /// and the market's clock is at or past its end.
    fn notice_ended(&mut self, o: &OrderRow) -> bool {
        self.lo(o)
            .is_some_and(|lo| lo.sl > 0 && lo.notice_ends != 0 && self.clock.time >= lo.notice_ends)
    }

    /// K1a for a lend order: one resting in an OPEN generation does not
    /// leave while the weakest position owing the token it offers is not
    /// inside its line (while COVER is open).
    fn held(&mut self, o: &OrderRow) -> bool {
        if o.kind != KIND_LEND || self.open & part::COVER == 0 {
            return false;
        }
        let open = self
            .w
            .gen(o.market, o.side, o.rank, o.g)
            .is_some_and(|g| g.open);
        if !open {
            return false;
        }
        match self.weakest(fig::lent_token(o.side), false) {
            Some(weak) => !self.inside(&Position::of(Some(weak))),
            None => false,
        }
    }

    /// RULE C, THE COVERS A LEND ORDER'S LEAVING CAUSES, MADE FIRST, at
    /// the state before it leaves. While `weakest(t)` of the token the
    /// order offers, anybody's, would not be inside its line with the
    /// order's counted size out of `B`: if the action has a cover step
    /// left (`covers_per_action`; K1's steps counted), that position gets
    /// ONE cover step now, of the least amount (K3's search) after which
    /// it is inside WITHOUT the order or owes nothing; its penalty goes
    /// whole to the pool and nobody is rewarded, as for any cover made
    /// ahead. No step left, or a position that cannot be covered in full:
    /// the order does not leave in this action. Answers whether it
    /// leaves. No position but the weakest is read.
    fn covers_before_leaving(&mut self, o: &OrderRow) -> R<bool> {
        let Some(lo) = self.lo(o).filter(|lo| lo.sl > 0) else {
            return Ok(true);
        };
        if self.open & part::COVER == 0 {
            return Ok(true);
        }
        let t = fig::lent_token(o.side);
        let most = self.params.coversPerAction;
        loop {
            let Some(weak) = self.weakest(t, false) else {
                return Ok(true);
            };
            let who = weak.account;
            if self.inside_without(&Position::of(Some(weak)), o, lo.sl) {
                return Ok(true);
            }
            if self.k1_covers >= most {
                return Ok(false);
            }
            // M1 first, as K1 does.
            self.covering = Some(who);
            let p = self.count_of(who)?;
            if p.ds[t] == 0 || self.inside_without(&p, o, lo.sl) {
                // What M1 counted took it inside without the order.
                self.covering = None;
                continue;
            }
            let covered = self.cover_of(who, t, p, debt::Ahead::Leaving(o, lo.sl))?;
            self.covering = None;
            if !covered {
                return Ok(false);
            }
            self.k1_covers += 1;
        }
    }

    // ----- 7L -----------------------------------------------------------------

    /// 7L: `cancel` of an order of kind LEND, after the action's clock
    /// step. K1 FIRST, as before anything is taken out (the sender's own
    /// position covered like any other). Then `notice needed` (L2, read
    /// from the state the action is made in). Then K1a: while the weakest
    /// position owing the token it offers is outside, the action is
    /// ACCEPTED WITH NOTHING MOVED and event 18 says so; and for an order
    /// whose notice has ended, the covers its leaving causes: where they
    /// do not fit the action's cover steps, the same. Answers whether it
    /// leaves.
    fn leave(&mut self, o: &OrderRow) -> R<bool> {
        self.k1_steps(false)?;
        if !self.free(o) {
            return Err("notice needed");
        }
        if self.held(o) || (self.notice_ended(o) && !self.covers_before_leaving(o)?) {
            self.stays(3, o.id);
            return Ok(false);
        }
        Ok(true)
    }

    /// Event 18: the lend order `order` stayed (`action`: 3 `cancel`, 4
    /// `cancelAll`, 5 `endNotice`).
    fn stays(&mut self, action: u8, order: u64) {
        self.waits.push(Event::CoversFirst {
            account: self.sender,
            market: self.m.id,
            action,
            token: 0,
            amount: 0,
            order,
        });
    }

    /// 7L: L1 on the order's generation, then what interest the order may
    /// take NOW: `ifix + floor(sl * (gacc - gacc0) / 2^64) - itaken`; an
    /// order under notice earns nothing from `giveNotice` on, where its
    /// accrual was fixed. Whether the POOL row can pay it is another
    /// question ([`Act::row_pays`]): since the due figure (19 Dec) it
    /// refuses nothing here.
    fn interest_now(&mut self, o: &OrderRow) -> R<u64> {
        let Some(lo) = self.lo(o) else {
            return Ok(0);
        };
        let g = self.gen_of(o)?;
        let i = self.lend_at(&g);
        self.l1(i);
        let gacc = self
            .w
            .lend_gen(o.market, o.side, o.rank, o.g)
            .map_or(lo.gacc0, |l| l.gacc);
        let accrued = if lo.notice_ends == 0 {
            fig::earned_q64(lo.sl, gacc, lo.gacc0)
        } else {
            0
        };
        let interest = (lo.ifix as u128)
            .saturating_add(accrued)
            .saturating_sub(lo.itaken as u128);
        math::narrow(interest).ok_or("fault: interest")
    }

    /// 7L: whether the POOL row holds `interest` of the token the order
    /// offers, AS THE ROW STANDS. One read of the row, none for no
    /// interest. (Whole or wait: no part of an interest is ever paid.)
    fn row_pays(&mut self, o: &OrderRow, interest: u64) -> bool {
        if interest == 0 {
            return true;
        }
        let (token, at) = (self.offered(o.side), self.pool_at());
        self.w.look(token, &at).amount >= interest
    }

    /// THE DUE FIGURE (rule 24, 19 Dec), 7L for an order that LEAVES
    /// (`cancel`, `cancelAll`): its interest is paid whole where the POOL
    /// row holds it; where it does not, none of it is paid and all of it
    /// is owed to the owner ([`Act::owe_interest`]). Never `pool is lent
    /// out`: a lender free to leave leaves.
    fn leave_interest(&mut self, o: &OrderRow, interest: u64) -> R<()> {
        if interest == 0 {
            return Ok(());
        }
        if self.row_pays(o, interest) {
            return self.pay_interest(o, interest);
        }
        self.owe_interest(o, interest)
    }

    /// THE DUE FIGURE: `interest` of an order that left moves from `OWED`
    /// to what the pool owes its owner: `OWED -= i`, `DUE += i`, the
    /// owner's `due[t] += i`; NO transfer. The order has taken it
    /// (`itaken`): nothing more of it comes from the order. Where a figure
    /// does not fit, the action is `overflow`: the sender's own action,
    /// nobody else is stopped.
    fn owe_interest(&mut self, o: &OrderRow, interest: u64) -> R<()> {
        let t = fig::lent_token(o.side);
        let mut lo = self.lo(o).ok_or("fault: lend order")?;
        lo.itaken = add(lo.itaken, interest)?;
        self.put_lo(o, lo);
        let d = &mut self.debt[t];
        d.owed = d.owed.checked_sub(interest).ok_or("fault: owed")?;
        d.due = add(d.due, interest)?;
        let mut p = self.pos(o.owner);
        p.due[t] = add(p.due[t], interest)?;
        self.put_pos(o.owner, p);
        Ok(())
    }

    /// 7L: the interest POOL -> SPOT(owner), ONE transfer (`"interest"`,
    /// with the order and its price), after what stage 1 pays; `itaken`
    /// and `OWED` follow.
    fn pay_interest(&mut self, o: &OrderRow, interest: u64) -> R<()> {
        if interest == 0 {
            return Ok(());
        }
        let t = fig::lent_token(o.side);
        let leg = Leg {
            w: "interest",
            mk: self.m.id,
            s: Some(o.side),
            p: Some(Price::from_rank(o.rank)),
            o: Some(o.id),
            ..Default::default()
        };
        let (token, from) = (self.offered(o.side), self.pool_at());
        pay_person(self.w, token, &from, o.owner, interest, &leg);
        let mut lo = self.lo(o).ok_or("fault: lend order")?;
        lo.itaken = add(lo.itaken, interest)?;
        self.put_lo(o, lo);
        let d = &mut self.debt[t];
        d.owed = d.owed.checked_sub(interest).ok_or("fault: owed")?;
        Ok(())
    }

    /// A lend order WENT (its stage 1 order is gone): its lendable shares
    /// leave its generation's `SL` (and `SN` if it was under notice), its
    /// owner's count falls, and its row goes with it. A generation that
    /// closed has no `SL` to leave.
    fn lend_gone(&mut self, o: &OrderRow) -> R<()> {
        let Some(lo) = self.lo(o) else {
            return Ok(());
        };
        if let Some(mut row) = self.w.lend_gen(o.market, o.side, o.rank, o.g) {
            row.n = row.n.checked_sub(1).ok_or("fault: lend")?;
            if lo.sl > 0 && row.sl > 0 {
                row.sl = row.sl.checked_sub(lo.sl).ok_or("fault: lend")?;
                if lo.notice_ends != 0 {
                    row.sn = row.sn.saturating_sub(lo.sl);
                }
            }
            self.put_lg(&row);
        }
        if lo.sl > 0 {
            let mut p = self.pos(o.owner);
            p.lend_orders = p.lend_orders.saturating_sub(1);
            self.put_pos(o.owner, p);
        }
        self.w.del_lend_order(&lo);
        if let Some(h) = self.lend.orders.iter_mut().find(|h| h.id == o.id) {
            h.gone = true;
        }
        Ok(())
    }

    /// Rule 7 for an order of the sender, with 7L. Answers whether it left.
    pub(super) fn cancel_one(&mut self, o: &OrderRow) -> R<bool> {
        let lend = o.kind == KIND_LEND;
        if lend && !self.leave(o)? {
            return Ok(false);
        }
        self.take_out(o)?;
        Ok(true)
    }

    /// An order that leaves: its interest is worked out, stage 1 removes
    /// and pays it, the interest is paid LAST where the POOL row holds it
    /// and is owed to the owner where it does not (the row is asked as
    /// stage 1's part left it), and a lend order leaves the count.
    fn take_out(&mut self, o: &OrderRow) -> R<()> {
        let interest = self.interest_now(o)?;
        self.remove(o.clone())?;
        self.leave_interest(o, interest)?;
        self.lend_gone(o)
    }

    /// Rule 8 with 7L: `claim` also pays an order of kind LEND its
    /// interest; `nothing done` only when stage 1's part pays and removes
    /// nothing AND no interest is due.
    ///
    /// THE DUE FIGURE (19 Dec): stage 1's part is made WHATEVER THE POOL
    /// ROW HOLDS (the proceeds are the owner's and are in the PAID row; an
    /// order of a closed generation is removed). The interest is paid
    /// whole where the row holds it, as the row stood before stage 1's
    /// part; else it waits: owed to the owner where this claim removed
    /// the order, LEFT ON THE ORDER where the order stays (a later `claim`
    /// or the leaving settles it). `pool is lent out` only for a claim
    /// that would do nothing else.
    pub(super) fn claim_one(&mut self, o: OrderRow) -> R<()> {
        let interest = self.interest_now(&o)?;
        let pays = self.row_pays(&o, interest);
        let (did, removed) = match self.claim(o.clone()) {
            Ok(removed) => (true, removed),
            Err(text) if text == NOTHING && interest > 0 => (false, false),
            Err(text) => return Err(text),
        };
        if pays {
            self.pay_interest(&o, interest)?;
        } else if !did {
            return Err(LENT_OUT);
        } else if removed {
            self.owe_interest(&o, interest)?;
        }
        if removed {
            self.lend_gone(&o)?;
        }
        Ok(())
    }

    /// Rule 7b with 7L, after C1 where an order of kind LEND is among
    /// the orders examined (`lends`): K1 first, then the orders ONE BY
    /// ONE, lowest id first, each judged as the state stands when its
    /// turn comes (the lend orders taken before it are out of the count).
    /// A lend order that is not free is passed over; one that is held, or
    /// whose notice has ended and whose leaving's covers do not fit the
    /// action, stays (event 18, `action` 4); every other leaves as by
    /// `cancel`. At most `CANCEL_ALL_MAX` leave.
    ///
    /// `mine`: the orders it examines; `beyond`: one of the sender's lies
    /// past them. Answers how many left and `more`: an order lies beyond
    /// the last one JUDGED (past the examined, or past the one at which
    /// the limit was reached; an order judged and left is not "more").
    /// `nothing done`: none left, none stayed, and `more` is false.
    pub(super) fn cancel_all(
        &mut self,
        mine: &[OrderRow],
        lends: bool,
        beyond: bool,
    ) -> R<CancelAllOut> {
        if lends {
            self.k1_steps(false)?;
        }
        let (mut done, mut stayed) = (0usize, 0usize);
        // An examined order the limit left unjudged.
        let mut left = false;
        for o in mine {
            if done >= math::CANCEL_ALL_MAX {
                left = true;
                break;
            }
            if o.kind == KIND_LEND {
                if !self.free(o) {
                    continue;
                }
                if self.held(o) || (self.notice_ended(o) && !self.covers_before_leaving(o)?) {
                    self.stays(4, o.id);
                    stayed += 1;
                    continue;
                }
            }
            self.take_out(o)?;
            done += 1;
        }
        let more = beyond || left;
        if done == 0 && stayed == 0 && !more {
            return Err(NOTHING);
        }
        Ok(CancelAllOut {
            cancelled: done as u32,
            more,
        })
    }

    // ----- rules 16 and 16b -------------------------------------------------------

    /// Rule 16, after `no order`, `not owner`, `not lendable`, `notice
    /// given` and C1: `not needed` (the order is free, L2). Then L1 on
    /// its generation; what the order earned so far is FIXED (`ifix`): it
    /// earns nothing from here on; `notice_ends = now + notice_secs`,
    /// fixed (a later `notice_secs` is for the notices given after it);
    /// the generation's `SN += sl` (the order counts WHOLE in W until it
    /// has left); the token's `notice_until` is at least its end.
    fn give_notice(&mut self, o: &OrderRow) -> R<()> {
        if self.free(o) {
            return Err("not needed");
        }
        let mut lo = self.lo(o).ok_or("fault: lend order")?;
        let ends = self
            .now
            .checked_add(self.params.noticeSecs)
            .ok_or(OVERFLOW)?;
        let g = self.gen_of(o)?;
        let i = self.lend_at(&g);
        self.l1(i);
        let mut row = self
            .w
            .lend_gen(o.market, o.side, o.rank, o.g)
            .ok_or("fault: lend")?;
        let fixed = fig::earned_q64(lo.sl, row.gacc, lo.gacc0);
        lo.ifix = (lo.ifix as u128)
            .saturating_add(fixed)
            .min(u64::MAX as u128) as u64;
        lo.gacc0 = row.gacc;
        lo.notice_ends = ends;
        row.sn = row.sn.checked_add(lo.sl).ok_or(OVERFLOW)?;
        self.put_lg(&row);
        self.put_lo(o, lo);
        let d = &mut self.debt[fig::lent_token(o.side)];
        d.notice_until = d.notice_until.max(ends);
        Ok(())
    }

    /// Rule 16b, after `no order`, `no notice` and C1: A LEAVING. K1
    /// first; while somebody owing the token it offers is outside, or
    /// where the covers its leaving causes do not fit the action's cover
    /// steps, the action is ACCEPTED WITH NOTHING MOVED: the covers
    /// stand, event 18 (`action` 5) says so to the sender, and the next
    /// press goes on. Else L1, and the order stops being lendable: `sl =
    /// 0`, `notice_ends = 0`, its shares leave `SL` and `SN`, its owner's
    /// count falls; it rests on as an ordinary order.
    fn end_notice(&mut self, o: &OrderRow) -> R<()> {
        self.k1_steps(false)?;
        if self.held(o) || !self.covers_before_leaving(o)? {
            self.stays(5, o.id);
            return Ok(());
        }
        let mut lo = self.lo(o).ok_or("fault: lend order")?;
        let g = self.gen_of(o)?;
        let i = self.lend_at(&g);
        self.l1(i);
        let mut row = self
            .w
            .lend_gen(o.market, o.side, o.rank, o.g)
            .ok_or("fault: lend")?;
        if row.sl > 0 {
            // (A generation that closed has no `SL` to leave.)
            row.sl = row.sl.checked_sub(lo.sl).ok_or("fault: lend")?;
            row.sn = row.sn.saturating_sub(lo.sl);
        }
        self.put_lg(&row);
        lo.sl = 0;
        lo.notice_ends = 0;
        self.put_lo(o, lo);
        let mut p = self.pos(o.owner);
        p.lend_orders = p.lend_orders.saturating_sub(1);
        self.put_pos(o.owner, p);
        Ok(())
    }

    // ----- K2, K2a ------------------------------------------------------------------

    /// K2 and K2a, at the start of an action's own legs (after K1 and
    /// K1b; also in a trial of the legs, and before `payBack`'s sale):
    /// `weakest(t)` of the token whose lender side the legs take from (a
    /// sell takes bids, quote's lenders; a buy takes asks, base's), the
    /// levels of W it reaches with their counted sizes, its `B`, and
    /// whether it is inside its line. Nothing while COVER is closed.
    pub(super) fn k2_start(&mut self, buy: bool) {
        self.lend.k2 = None;
        if self.open & part::COVER == 0 {
            return;
        }
        let t = if buy { 0 } else { 1 };
        let Some(weak) = self.weakest(t, false) else {
            return;
        };
        let p = Position::of(Some(weak));
        let (c, d) = (p.held[1 - t], self.owes(t, p.ds[t]));
        let line = self.line(t);
        let (counted, b) = self.reached(&line, c, d);
        let backlog = !line.inside(c, d, b);
        self.lend.k2 = Some(K2 {
            line,
            c,
            d,
            b,
            counted,
            backlog,
        });
    }

    /// BEFORE A LEVEL LEG that takes `q` of the `R` of the generation
    /// `g`. K2a: the weakest was not inside when the legs began, and the
    /// generation has lend figures: the legs end. K2: if the level is one
    /// the weakest reaches, its counted size (at most `R`) would fall by
    /// `ceil(size * q / R)`; if the weakest would not be inside with `B`
    /// lowered by that, the legs end before this leg; if not, `B` and the
    /// level's counted size are lowered by it. Answers whether the legs
    /// end. One read (the generation's lend row) only where K2a's
    /// condition stands.
    pub(super) fn k2_ends(&mut self, g: &GenRow, q: u64) -> bool {
        let Some(k) = &mut self.lend.k2 else {
            return false;
        };
        // K2a: a level at which SHARES ARE LENDABLE (`SL > 0`). A lend row
        // that stands with none (its lender gave notice of all of it and
        // is not yet out, or what he lends is netted) ends no leg.
        if k.backlog
            && self
                .w
                .lend_gen(g.market, g.side, g.rank, g.g)
                .is_some_and(|l| l.sl > 0)
        {
            return true;
        }
        let Some(at) = k
            .counted
            .iter()
            .position(|(rank, gen, _)| *rank == g.rank && *gen == g.g)
        else {
            return false;
        };
        let size = k.counted[at].2.min(g.r);
        let cut = math::mul_div_ceil64(size, q, g.r.max(1));
        let less = k.b.saturating_sub(cut);
        if !k.line.inside(k.c, k.d, less) {
            return true;
        }
        k.b = less;
        k.counted[at].2 = size.saturating_sub(cut.min(u64::MAX as u128) as u64);
        false
    }

    // ----- when the action is done ----------------------------------------------------

    /// THE ACTION IS DONE, before the rows of what is owed are written.
    /// Every generation in hand whose `(R, S, SL - SN)` is not what the
    /// action found (or that closed) is settled (L1); a generation that
    /// closed loses its `SL` and `SN` and with them its place in the lend
    /// index (its orders keep what they earned and stop being lendable);
    /// a lend row no order of kind LEND rests in any more is removed;
    /// `LIN` follows by what each generation in hand earned on before and
    /// earns on now (I11). Then event 9 for each generation whose lend
    /// figures are not what the action found (one that went: `SL`, `SN`
    /// 0, the other two as they last were), by side, price and
    /// generation; and event 11 for each order of kind LEND whose figures
    /// are not what it found (one that went: `sl` 0, `noticeEnds` 0), by
    /// order.
    pub(super) fn lend_done(&mut self) -> R<()> {
        if !self.lend.any {
            // No generation in hand has a lend row, and no order of kind
            // LEND changed without one.
            return Ok(());
        }
        let id = self.m.id;
        let mut gens = core::mem::take(&mut self.lend.gens);
        gens.sort_by_key(|h| (h.side, h.rank, h.g));
        for h in &gens {
            let Some(stored) = self.w.lend_gen(id, h.side, h.rank, h.g) else {
                continue;
            };
            let t = fig::lent_token(h.side);
            let gen = self.w.gen(id, h.side, h.rank, h.g).filter(|g| g.open);
            // What it earned on as found, and what it earns on now.
            let was = match (h.was, &h.found) {
                (Some((r, s)), Some(f)) if f.sl > 0 => Some((r, s, f.sl.saturating_sub(f.sn))),
                _ => None,
            };
            let mut row = stored.clone();
            let now = gen
                .as_ref()
                .map(|g| (g.r, g.s, row.sl.saturating_sub(row.sn)));
            if was.is_some() && was != now {
                row = settle(h, &self.debt[t], row);
            }
            if now.is_none() && row.sl > 0 {
                // It closed (TS A5).
                row.sl = 0;
                row.sn = 0;
            }
            // I11: LIN.
            let size0 = match was {
                Some((r, s, sf)) if fig::not_beyond(h.side, h.rank, self.debt0[t].earn_edge) => {
                    fig::size_of(sf, r, s)
                }
                _ => 0,
            };
            let size1 = match &gen {
                Some(g)
                    if row.sl > 0 && fig::not_beyond(h.side, h.rank, self.debt[t].earn_edge) =>
                {
                    fig::size_of(row.sl.saturating_sub(row.sn), g.r, g.s)
                }
                _ => 0,
            };
            let d = &mut self.debt[t];
            d.lin = d
                .lin
                .checked_sub(size0)
                .and_then(|lin| lin.checked_add(size1))
                .ok_or("fault: lin")?;
            let last = if row.n == 0 {
                self.w.del_lend_gen(&stored);
                LendGenRow {
                    sl: 0,
                    sn: 0,
                    ..row
                }
            } else {
                if row != stored {
                    self.w.put_lend_gen(&row);
                }
                row
            };
            if h.found.as_ref().map(figures) != Some(figures(&last)) {
                self.lend.said9.push(Event::LendChanged(last));
            }
        }
        self.lend.stale();
        let mut orders = core::mem::take(&mut self.lend.orders);
        orders.sort_by_key(|h| h.id);
        for h in orders {
            let Some(mut last) = h.now else {
                continue;
            };
            if h.gone {
                last.sl = 0;
                last.notice_ends = 0;
            }
            if h.found.as_ref() != Some(&last) {
                self.lend
                    .said11
                    .push(Event::LendOrderChanged(h.owner, last));
            }
        }
        Ok(())
    }

    /// The generations a trial's cover step took in hand: the action
    /// that follows it in the trial ends them ([`end_closed`]).
    pub(super) fn lend_keys(&self) -> Vec<(u8, u32, u32)> {
        self.lend
            .gens
            .iter()
            .map(|h| (h.side, h.rank, h.g))
            .collect()
    }
}

/// IN A TRIAL, after the action that followed a cover step: the
/// generations the step closed lose their `SL`, as every closed
/// generation does when an action is done (the step itself was no action:
/// it left them in the lend index, where the action's own legs found them).
pub(super) fn end_closed<W: World>(w: &mut W, market: u32, keys: &[(u8, u32, u32)]) {
    for (side, rank, g) in keys {
        let Some(mut row) = w.lend_gen(market, *side, *rank, *g) else {
            continue;
        };
        let open = w.gen(market, *side, *rank, *g).is_some_and(|g| g.open);
        if !open && row.sl > 0 {
            row.sl = 0;
            row.sn = 0;
            w.put_lend_gen(&row);
        }
    }
}

/// Rule 16, `giveNotice`. `no order`; `not owner`; `not lendable` (not of
/// kind LEND, or no longer lendable); `notice given`; C1; `not needed`.
pub fn give_notice<W: World>(w: &mut W, order: u64) -> R<()> {
    let o = w.order(order).ok_or("no order")?;
    if o.owner != w.sender() {
        return Err("not owner");
    }
    let lo = match w.lend_order(order) {
        Some(lo) if lo.sl > 0 => lo,
        _ => return Err("not lendable"),
    };
    if lo.notice_ends != 0 {
        return Err("notice given");
    }
    let mut act = Act::new(w, o.market)?;
    act.give_notice(&o)?;
    act.done()
}

/// Rule 16b, `endNotice`, by anybody. `no order`; `no notice` (the order
/// is not lendable, has given none, or its notice has not ended); C1.
pub fn end_notice<W: World>(w: &mut W, order: u64) -> R<()> {
    let o = w.order(order).ok_or("no order")?;
    let lo = match w.lend_order(order) {
        Some(lo) if lo.sl > 0 && lo.notice_ends != 0 => lo,
        _ => return Err("no notice"),
    };
    if w.now() < lo.notice_ends {
        return Err("no notice");
    }
    let mut act = Act::new(w, o.market)?;
    act.end_notice(&o)?;
    act.done()
}
