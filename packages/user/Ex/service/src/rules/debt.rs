//! STAGE 2's DEBT, THE STEPS OF AN ACTION (`actions-2.md` C3, C4 with
//! C4b, M1 to M4, K1 with K1a to K1c, K3 to K5, rules 9m, 14 and 15). The
//! figures are `crate::debt`, pure functions; here is what an action does
//! with them: it reads and writes rows, sends transfers, says events.
//!
//! WHERE THE STATE IS. A position is WRITTEN AT ONCE ([`Act::put_pos`]):
//! the weakest index is a key of the positions' table, so it is always
//! what the action has made of them. The two rows of what is owed
//! ([`Act::debt`]) are in hand like the pool's row and written when the
//! action is done ([`Act::debt_done`]).
//!
//! A TRIAL ([`trial::Trial`]) is the action's own code run on a copy
//! ([`Act::copy`]): K1b tries the action's legs, K3's search tries a cover
//! step (and, ahead of an action, the legs after it), and the service's
//! own rule at K5 and K6 tries the step it is about to make.
//!
//! LEND ORDERS (2e) are in [`super::lend`]: M3's depth `B` (the levels
//! of W a position reaches), K2 and K2a, C6 and the leaving of a lend
//! order; here are C4's lenders' part ([`Act::charge`]) and the places
//! that ask them. K6 is not built at all (the 22:30 decision, H): see
//! [`Act::cover_of`].

use super::trial::Trial;
use super::*;
use crate::debt::{self as fig, Line, Own};
use ex_model::wide::w;

const PPM: u64 = 1_000_000;

pub const OVER_LIMIT: &str = "over the margin limit";

/// K1's turn at `createMarket`, and at the first clock step of a market
/// made before stage 2: quote.
pub const FIRST_TURN: u8 = 1;

/// What is owed of a token nobody has borrowed yet.
pub fn no_debt(market: u32, t: u8) -> DebtRow {
    DebtRow {
        market,
        t,
        sd: 0,
        ds: 0,
        icarry: 0,
        rate: 0,
        stepped: 0,
        notice_until: 0,
        owed: 0,
        a: 0,
        lin: 0,
        earn_edge: 0,
        due: 0,
    }
}

/// WHAT A COVER STEP IS MADE AHEAD OF ([`Act::cover_of`]). A step made
/// ahead pays no reward (its penalty goes whole to the pool), and K3's
/// search asks what is left AFTER what it is ahead of.
#[derive(Clone, Copy)]
pub(super) enum Ahead<'o> {
    /// K1, K1c, rule 14: of nothing.
    No,
    /// K1b: of the action's own legs.
    Legs,
    /// Rule C: of the leaving of a lend order (its row, and its lendable shares).
    Leaving(&'o OrderRow, u128),
}

/// What the legs are told before their first leg ([`Act::first_leg`]).
pub enum First {
    /// Make the leg.
    Go,
    /// Covers were looked for: the market is read again.
    Again,
    /// K1a: somebody is still outside: the legs end before their first.
    End,
}

/// THE ACTION ITSELF, as K1b tries it: the three actions whose own legs
/// take (a take, a `placeLimit` that takes, an `enterPool` that converts).
#[derive(Clone, Copy, Debug)]
pub enum Tried {
    Take {
        market: u32,
        mode: u8,
        side: u8,
        amount: u64,
        worst: Ratio,
        at_least: u64,
    },
    Place(OrderIn),
    Enter {
        market: u32,
        base: u64,
        quote: u64,
        at_least: u64,
    },
}

impl Tried {
    /// The action, whole, on a trial's world; no covers come before its legs there.
    fn run(&self, w: &mut Trial) -> R<()> {
        match *self {
            Tried::Take {
                market,
                mode,
                side,
                amount,
                worst,
                at_least,
            } => take_as(w, market, mode, side, amount, worst, at_least, true).map(|_| ()),
            Tried::Place(o) => place_limit_as(w, &o, true).map(|_| ()),
            Tried::Enter {
                market,
                base,
                quote,
                at_least,
            } => enter_pool_as(w, market, base, quote, at_least, true).map(|_| ()),
        }
    }
}

/// How K4's sale is made: by a cover step, or by `payBack` (rule 15).
struct SaleOpts {
    /// THE SALE OF A COVER STEP (K1, K1b, K1c, `cover`, 16b's covers), for
    /// which the book's levels are read as the rulings of 19 Dec say (K4:
    /// "a cover takes a level only when the pool's leg has reached its
    /// price"); `payBack`'s own sale keeps its limits and is not.
    cover: bool,
    /// 9b bounds its pool legs (rule 15). A cover step's are not bounded.
    bounded: bool,
    /// The most levels it takes.
    levels: u32,
    /// The sender's worst price (rule 15).
    limit: Option<Ratio>,
    /// Rule 15: the sale never leaves the position weaker.
    own: Option<Own>,
}

/// What K4's sale did.
#[derive(Default, Debug)]
struct Sale {
    base: u64,
    quote: u64,
    fee: u64,
    pool_base: u64,
    levels: u32,
    /// Of the token owed, in all.
    raised: u64,
    /// Of the collateral, without fees: in all, to the levels, to the pool.
    sold: u64,
    to_levels: u64,
    to_pool: u64,
    /// Each level's delivery, in leg order.
    fills: Vec<(Price, u64)>,
    last_level: Option<Price>,
    /// It ended because what is left of the collateral cannot pay for one
    /// more atom AT THE POOL, or, in a sale that is no cover's, at a level
    /// (19 Dec, ruling A: a cover's sale never because of a level's price).
    out_of_collateral: bool,
    /// Rule 9's `stopped`, and rule 15's 4.
    stopped: u8,
}

/// Rule 15's `stopped` 4: the position's own break-even ended the sale.
/// 3 goes before 4: where the band left pool trade undone in the same
/// sale, the result says 3.
fn even_ends(s: &mut Sale) {
    if s.stopped == 0 {
        s.stopped = 4;
    }
}

/// C5's CUT, what a slice reads once before its search
/// ([`Act::slice_cut`]) and the test its probes make of it.
pub(super) struct SliceCut {
    floors: [u64; 2],
    /// What is lent of the two tokens, and `debt_limit_ppm`.
    sd: [u64; 2],
    limit: u32,
    /// The part BAND is open, and the clock's average: where the
    /// reference reserves of a pool are read (C2; a slice does not move
    /// the average).
    band: bool,
    slow: i64,
    /// The weakest of each token that is owed: its line of "can be
    /// covered in full", its collateral, its debt and `B`.
    weak: Vec<(Line, u64, u64, u128)>,
}

impl SliceCut {
    /// THE TEST `ok` of a slice that would leave the pool `(x, y)`:
    /// 1. both reserves at their floors or above;
    /// 2. the debt limit of each token on what the pool can sell:
    ///    `SD[t] * 1,000,000 <= debt_limit_ppm * (R'[t] - floor[t])`;
    /// 3. I16 for the weakest of each token, C4b's own test with `(x, y)`
    ///    for the pool: once with its reference reserves at the average
    ///    and once with `(x, y)` as it stands.
    /// Arithmetic only: under 20 wide products a probe.
    pub(super) fn fits(&self, x: u64, y: u64) -> bool {
        let r = [x, y];
        if r[0] < self.floors[0] || r[1] < self.floors[1] {
            return false;
        }
        let within = (0..2).all(|t| {
            let can = fig::sellable(r[t], self.floors[t]);
            self.sd[t] as u128 * PPM as u128 <= self.limit as u128 * can as u128
        });
        if !within {
            return false;
        }
        if self.weak.is_empty() {
            return true;
        }
        let average = if self.band {
            let (b, q) = math::ref_reserves(x, y, self.slow);
            [b, q]
        } else {
            r
        };
        self.weak.iter().all(|(line, c, d, b)| {
            [average, r].iter().all(|rr| {
                Line {
                    rr: rr[line.t],
                    kr: w(rr[0]).mul(w(rr[1])),
                    ..*line
                }
                .inside(*c, *d, *b)
            })
        })
    }
}

/// What one cover step did, as far as a trial of it is read.
#[derive(Clone, Copy, Debug)]
struct Step {
    /// The step met K6's condition (nothing is left that could pay for
    /// another atom, and the position still owes) or K5's cap (the row
    /// could not pay the whole penalty after the sale).
    cannot: bool,
    /// What K6 would book: the debt the sale of all the collateral leaves unpaid.
    loss: u64,
}

/// What a trial of a cover step left ([`Act::try_step`]).
struct Seen {
    /// The position owes nothing or is inside its line.
    inside: bool,
    /// It owes nothing or is of size.
    sized: bool,
    /// The step.
    step: Step,
}

impl<'a, W: World> Act<'a, W> {
    // ----- the rows --------------------------------------------------------

    /// What is owed of the two tokens, read once an action. A market made
    /// before this build has no rows: it gets them at this clock step, as
    /// `createMarket` writes them.
    pub(super) fn read_debt(&mut self) {
        let id = self.m.id;
        self.debt_stored = true;
        self.debt_read = true;
        for t in 0..2 {
            let row = match self.w.debt(id, t as u8) {
                Some(row) => row,
                None => {
                    self.debt_stored = false;
                    DebtRow {
                        rate: self.params.rateInitialPpm,
                        stepped: self.now,
                        ..no_debt(id, t as u8)
                    }
                }
            };
            self.debt0[t] = row.clone();
            self.debt[t] = row;
        }
        self.weak0 = [self.weak_figures(0), self.weak_figures(1)];
    }

    /// A QUIET ACTION (`cancel`, `claim`, `cancelAll` of orders that are
    /// not of kind LEND) met a generation that has lend figures: it reads
    /// what is owed, for L1 and `LIN`, and the market's clock, whose time
    /// event 7 says. It makes no clock step. (Such a market has its rows:
    /// a lend order was placed in it, after a clock step.)
    pub(super) fn need_debt(&mut self) {
        if self.debt_read {
            return;
        }
        if let Some(clock) = self.w.clock(self.m.id) {
            self.clock = clock;
        }
        self.read_debt();
    }

    /// THE ACTION IS DONE: the rows of what is owed, and event 7 once per
    /// token whose pictured figures or whose weakest position changed.
    pub(super) fn debt_done(&mut self) {
        let said = |r: &DebtRow| {
            (
                r.sd,
                r.ds,
                r.rate,
                r.stepped,
                r.notice_until,
                r.a,
                r.lin,
                r.owed,
                r.earn_edge,
                r.due,
            )
        };
        for t in 0..2 {
            if !self.debt_stored || self.debt[t] != self.debt0[t] {
                self.w.put_debt(&self.debt[t]);
            }
            let weak = self.weak_figures(t);
            if said(&self.debt[t]) != said(&self.debt0[t]) || weak != self.weak0[t] {
                let token = [self.m.base, self.m.quote][t];
                // (The time is the market's clock's: a quiet action steps none.)
                self.w.emit(Event::DebtChanged(
                    self.debt[t].clone(),
                    token,
                    weak,
                    self.clock.time,
                ));
            }
        }
    }

    /// A COPY of the world as the action has it NOW, for a trial: the
    /// world beneath, with the rows the action holds in hand written into
    /// the copy. Nothing done on it reaches the world.
    fn copy(&mut self) -> Trial<'_> {
        let mut t = Trial::new(&mut *self.w);
        t.put_pool(&self.p);
        t.put_clock(&self.clock);
        t.put_debt(&self.debt[0]);
        t.put_debt(&self.debt[1]);
        self.q.copy_to(&mut t);
        t
    }

    // ----- the positions (M1, M2) ---------------------------------------------

    /// The position of `who` as the action has it.
    pub(super) fn pos(&mut self, who: AccountNumber) -> Position {
        if let Some((_, _, now)) = self.positions.iter().find(|(a, _, _)| *a == who) {
            return *now;
        }
        let p = Position::of(self.w.position(who, self.m.id));
        self.positions.push((who, p, p));
        p
    }

    /// A position as the action leaves it, WRITTEN AT ONCE (the weakest
    /// index is read from the rows). All zero: no row.
    pub(super) fn put_pos(&mut self, who: AccountNumber, p: Position) {
        if self.pos(who) == p {
            return;
        }
        if p == Position::default() {
            self.w.del_position(who, self.m.id);
        } else {
            self.w.put_position(&p.row(who, self.m.id));
        }
        if let Some(entry) = self.positions.iter_mut().find(|(a, _, _)| *a == who) {
            entry.2 = p;
        }
    }

    /// M1 alone: the position of `who` with its two margin rows read: what
    /// a row holds above `held` is added to it. Not yet repaid, not
    /// written (`toMargin` repays once, after its move).
    pub(super) fn counted(&mut self, who: AccountNumber) -> Position {
        let mut p = self.pos(who);
        let row = margin_row(self.ex, who, self.m.id);
        for (t, token) in [self.m.base, self.m.quote].into_iter().enumerate() {
            p.held[t] = p.held[t].max(self.w.look(token, &row).amount);
        }
        p
    }

    /// M1, then M2: what the rows hold of a token the position owes
    /// repays. A deposit the action FOUND: never refused for being small.
    pub(super) fn count_of(&mut self, who: AccountNumber) -> R<Position> {
        let mut p = self.counted(who);
        self.m2(who, &mut p, false)?;
        self.put_pos(who, p);
        Ok(p)
    }

    /// M1 and M2 for the sender.
    pub(super) fn count(&mut self) -> R<Position> {
        self.count_of(self.sender)
    }

    /// `debt(t)` of `ds` debt shares.
    pub(super) fn owes(&self, t: usize, ds: u128) -> u64 {
        fig::debt_of(ds, self.debt[t].sd, self.debt[t].ds)
    }

    /// A repayment of `r` atoms of the token at `t` by a position's `ds`
    /// shares: the figures (M2). The caller moves the money. `own`: the
    /// action ITSELF brought what repays (`toMargin` of the token owed, a
    /// margin take's delivery, `payBack`'s sale): then a repayment smaller
    /// than the debt that would lower `SD` by nothing is refused.
    fn repay(&mut self, t: usize, ds: &mut u128, r: u64, own: bool) -> R<()> {
        let d = &mut self.debt[t];
        let owes = fig::debt_of(*ds, d.sd, d.ds);
        let (burn, drop) = fig::repay_figures(*ds, owes, d.sd, d.ds, r);
        if own && r < owes && drop == 0 {
            return Err("too little to repay");
        }
        d.sd -= drop;
        d.ds -= burn;
        *ds -= burn;
        // What the repayment pays above the fall of `SD` is the pool's.
        let over = r.checked_sub(drop).ok_or("fault: repay")?;
        let pot = if t == 0 {
            &mut self.p.fx
        } else {
            &mut self.p.fy
        };
        *pot = add(*pot, over)?;
        Ok(())
    }

    /// M2: while a position holds a token it owes, a repayment
    /// MARGIN -> POOL. Answers what was repaid.
    pub(super) fn m2(&mut self, who: AccountNumber, p: &mut Position, own: bool) -> R<u64> {
        let tokens = [self.m.base, self.m.quote];
        let mut repaid = 0;
        for t in 0..2 {
            if p.ds[t] == 0 {
                continue;
            }
            let owes = self.owes(t, p.ds[t]);
            if owes == 0 {
                // Shares that owe nothing are removed.
                self.debt[t].ds -= p.ds[t];
                p.ds[t] = 0;
                continue;
            }
            let r = p.held[t].min(owes);
            if r == 0 {
                continue;
            }
            self.repay(t, &mut p.ds[t], r, own)?;
            p.held[t] -= r;
            if !self.dry {
                let leg = Leg {
                    w: "repay",
                    mk: self.m.id,
                    ..Default::default()
                };
                let to = self.pool_at();
                debit_margin(
                    self.w,
                    who,
                    self.m.id,
                    tokens[t],
                    &to,
                    r,
                    TERMS_POOL,
                    &leg,
                    self.covering,
                )?;
            }
            repaid += r;
        }
        Ok(repaid)
    }

    /// 9m step 3: the sender's position borrows `b` of the token at `t`
    /// from the pool: POOL -> MARGIN.
    pub(super) fn borrow(&mut self, t: usize, p: &mut Position, b: u64) -> R<()> {
        let d = &mut self.debt[t];
        let shares = fig::borrow_shares(b, d.sd, d.ds).ok_or(OVERFLOW)?;
        p.ds[t] = p.ds[t].checked_add(shares).ok_or(OVERFLOW)?;
        d.ds = d.ds.checked_add(shares).ok_or(OVERFLOW)?;
        d.sd = add(d.sd, b)?;
        p.held[t] = add(p.held[t], b)?;
        if !self.dry {
            let token = [self.m.base, self.m.quote][t];
            let leg = Leg {
                w: "borrow",
                mk: self.m.id,
                ..Default::default()
            };
            let (from, to) = (self.pool_at(), margin_row(self.ex, self.sender, self.m.id));
            send(self.w, token, &from, &to, b, TERMS_MARGIN, &leg);
        }
        Ok(())
    }

    /// RULE 24, `claimDue`, after `no market` and the clock step with its
    /// covers: of the sender's position AS THE CLOCK STEP LEFT IT (a cover
    /// of the sender in that step adds to what is claimed), per token:
    /// a figure the POOL row holds WHOLE is paid POOL -> SPOT (`"due"`),
    /// `DUE[t]` falls by it and the figure is 0; one the row does not hold
    /// WAITS, never a part. Nothing due: `nothing to claim`. Something due
    /// and neither token paid: `pool is lent out`. At most two transfers.
    /// It reads the sender's position row and, per token that is due, the
    /// POOL row: nothing that grows with what anybody holds.
    pub(super) fn claim_due(&mut self) -> R<()> {
        let sender = self.sender;
        let mut p = self.pos(sender);
        if p.due == [0, 0] {
            return Err("nothing to claim");
        }
        let pool = self.pool_at();
        let leg = Leg {
            w: "due",
            mk: self.m.id,
            ..Default::default()
        };
        let mut paid = false;
        for (t, token) in [self.m.base, self.m.quote].into_iter().enumerate() {
            let due = p.due[t];
            if due == 0 || self.w.look(token, &pool).amount < due {
                continue;
            }
            let d = &mut self.debt[t];
            d.due = d.due.checked_sub(due).ok_or("fault: pool due")?;
            p.due[t] = 0;
            pay_person(self.w, token, &pool, sender, due, &leg);
            paid = true;
        }
        if !paid {
            return Err(LENT_OUT);
        }
        self.put_pos(sender, p);
        Ok(())
    }

    // ----- the line (M3), the creation test (M4) -------------------------------

    /// C2: the reference reserves `[base, quote]`: the pool's own while
    /// the part BAND is closed.
    pub(super) fn rr(&self) -> [u64; 2] {
        if self.open & part::BAND != 0 {
            let (b, q) = math::ref_reserves(self.p.x, self.p.y, self.clock.slow);
            [b, q]
        } else {
            [self.p.x, self.p.y]
        }
    }

    /// M3's reading of the market for the token at `t`: the reference
    /// reserves from the pool as it stands and the clock's average, and
    /// the floor of the pool's reserve of the token (19 Dec, ruling C,
    /// reading (alpha): `z >= floor[t]`).
    pub(super) fn line(&self, t: usize) -> Line {
        let rr = self.rr();
        Line {
            t,
            rr: rr[t],
            kr: w(rr[0]).mul(w(rr[1])),
            sd: self.debt[t].sd,
            ff: self.params.maintenanceMarginPpm as u64
                + self.m.fee_ppm as u64
                + self.params.penaltyPpm as u64,
            floor: fig::floor_of(self.m.bp, t),
        }
    }

    /// M3: whether a position is inside its line, for the token it owes,
    /// with the depth `B` of the levels of W it reaches.
    pub(super) fn inside(&mut self, p: &Position) -> bool {
        for t in 0..2 {
            if p.ds[t] == 0 {
                continue;
            }
            let (c, d) = (p.held[1 - t], self.owes(t, p.ds[t]));
            let line = self.line(t);
            let b = self.depth(&line, c, d);
            if !line.inside(c, d, b) {
                return false;
            }
        }
        true
    }

    /// C4b's test, THE FIGURES: whether a position owing the token at `t`
    /// could be covered IN FULL once `extra` more interest of it is
    /// charged is M3 with the maintenance margin read as 1 (`FF0 =
    /// 1,000,000 + fee_ppm + penalty_ppm`), `SD + extra` for `SD`, and THE
    /// EXACT MARGIN: `ceil(FF0 / (min_position - 1))` ppm more than that;
    /// the levels of W it reaches by that line at their counted sizes.
    /// Answers that line, the position's collateral and debt, and `B`.
    /// None: `SD + extra` passes its type. (C4b asks them with the
    /// interest it is about to charge; C5's cut with none, and with the
    /// reserves a slice would leave.)
    fn payable_figures(
        &mut self,
        t: usize,
        p: &Position,
        extra: u64,
    ) -> Option<(Line, u64, u64, u128)> {
        let d = &self.debt[t];
        let sd = d.sd.checked_add(extra)?;
        let (c, owed) = (p.held[1 - t], fig::debt_of(p.ds[t], sd, d.ds));
        let ff0 = PPM + self.m.fee_ppm as u64 + self.params.penaltyPpm as u64;
        let atoms = (self.params.minPosition as u64).max(2) - 1;
        let line = Line {
            sd,
            ff: ff0 + ff0.div_ceil(atoms),
            ..self.line(t)
        };
        let b = self.depth(&line, c, owed);
        Some((line, c, owed, b))
    }

    /// C5's CUT, WHAT IS READ ONCE before a slice is searched (19 Dec,
    /// ruling C): the two floors, what is lent of each token, and for the
    /// weakest position of each token that is owed the figures of "can be
    /// covered in full" ([`Act::payable_figures`] with no more interest:
    /// its line, collateral, debt and `B`). None of it changes while a
    /// slice is searched: a slice moves the two reserves and nothing
    /// else, and whether a level is reached reads the position and the
    /// level's price, never a reserve. THE COST: the weakest index's
    /// first row of each token (2 rows) and walk W of each (at most
    /// `edge_walk_max` lend levels a token: 32 by default, 256 at rule
    /// 21's most): at most 2 + 2 * `edge_walk_max` rows, once a slice.
    pub(super) fn slice_cut(&mut self) -> SliceCut {
        let mut weak = Vec::with_capacity(2);
        for t in 0..2 {
            let Some(row) = self.weakest(t, false) else {
                continue;
            };
            let p = Position::of(Some(row));
            if let Some(figures) = self.payable_figures(t, &p, 0) {
                weak.push(figures);
            }
        }
        SliceCut {
            floors: [fig::floor_of(self.m.bp, 0), fig::floor_of(self.m.bp, 1)],
            sd: [self.debt[0].sd, self.debt[1].sd],
            limit: self.params.debtLimitPpm,
            band: self.open & part::BAND != 0,
            slow: self.clock.slow,
            weak,
        }
    }

    /// THE LEAST POSITION: a position that owes a token is OF SIZE when
    /// it owes at least `min_position` atoms of it and holds at least
    /// `min_position` atoms of its collateral. One that owes nothing is.
    pub(super) fn of_size(&self, p: &Position) -> bool {
        let least = self.params.minPosition as u64;
        (0..2).all(|t| p.ds[t] == 0 || (p.held[1 - t] >= least && self.owes(t, p.ds[t]) >= least))
    }

    /// M4 (h): the refusal of an owner's own action that would open his
    /// position, or leave it, owing and under the least position.
    pub(super) fn sized(&self, p: &Position) -> R<()> {
        if self.of_size(p) {
            Ok(())
        } else {
            Err("position too small")
        }
    }

    /// M4, the creation test of a position that took new debt of the
    /// token at `t`, with the pool as the action left it.
    pub(super) fn creation(&mut self, t: usize, p: &Position, weak_before: Option<bool>) -> R<()> {
        let par = self.params;
        let c_t = 1 - t;
        let (c, d) = (p.held[c_t], self.owes(t, p.ds[t]));
        let r = [self.p.x, self.p.y];
        let sd = self.debt[t].sd;
        // (a) Collateral worth `creation_margin_ppm` of the debt at the pool's price.
        if !fig::worth_creation(c, d, r[t], r[c_t], par.creationMarginPpm) {
            return Err(OVER_LIMIT);
        }
        // (b) The pool alone, as it stands.
        let alone = Line {
            rr: r[t],
            kr: w(r[0]).mul(w(r[1])),
            ..self.line(t)
        };
        if !alone.inside(c, d, 0) {
            return Err(OVER_LIMIT);
        }
        // (c) M3.
        if !self.inside(p) {
            return Err(OVER_LIMIT);
        }
        // (d) The debt limit, of what the pool can sell: its reserve
        // above its floor (19 Dec, ruling C (3)).
        let can = fig::sellable(r[t], fig::floor_of(self.m.bp, t));
        if sd as u128 * PPM as u128 > par.debtLimitPpm as u128 * can as u128 {
            return Err("over the debt limit");
        }
        // (e) The least debt.
        if (d as u128) < math::mul_div_ceil64(r[t], par.minDebtPpm as u64, PPM) {
            return Err("debt too small");
        }
        // (f) The cap on one position, when set.
        if par.positionCapPpm > 0
            && d as u128 * PPM as u128 > par.positionCapPpm as u128 * r[t] as u128
        {
            return Err(OVER_LIMIT);
        }
        // (g) With `protect_weakest`: the weakest of another account is
        // inside, or was not before the action.
        if par.protectWeakest
            && weak_before == Some(true)
            && self.weakest_other_inside(t) == Some(false)
        {
            return Err(OVER_LIMIT);
        }
        Ok(())
    }

    // ----- the weakest ----------------------------------------------------------

    /// `weakest(t)`: the first entry of the weakest index for the token
    /// at `t`; `pass_own`: the first that is not the sender's. None:
    /// nobody (else) owes it. (No position owes a token of which no debt
    /// share exists: then the index is not read.)
    pub(super) fn weakest(&mut self, t: usize, pass_own: bool) -> Option<PositionRow> {
        if self.debt[t].ds == 0 {
            return None;
        }
        let first = self.w.weak(self.m.id, t as u8, 0)?;
        if pass_own && first.account == self.sender {
            self.w.weak(self.m.id, t as u8, 1)
        } else {
            Some(first)
        }
    }

    /// Event 7's `weakC`, `weakS`: the collateral and the debt shares of
    /// `weakest(t)`; both 0: none.
    fn weak_figures(&mut self, t: usize) -> (u64, u128) {
        self.weakest(t, false).map_or((0, 0), |row| {
            let p = Position::of(Some(row));
            (p.held[1 - t], p.ds[t])
        })
    }

    /// Whether `weakest(t)`, if another account's than the sender's, is
    /// inside its line (M4 (g)). None: there is none.
    pub(super) fn weakest_other_inside(&mut self, t: usize) -> Option<bool> {
        let row = self.weakest(t, false)?;
        (row.account != self.sender).then(|| self.inside(&Position::of(Some(row))))
    }

    /// K1's ORDER BETWEEN THE TWO TOKENS, AND THE ONE PLACE IT IS: K1
    /// TAKES TURNS. The token whose turn it is (the clock row's
    /// `cover_turn`, quote at first), then the other; a step that covered
    /// leaves the turn with the token it did not cover ([`Act::step`]).
    /// (Every look for "the weakest that is outside" goes through here:
    /// K1, rule 14, K1b's reading of a trial, K1a.)
    fn cover_order(&self) -> [usize; 2] {
        if self.clock.cover_turn == 0 {
            [0, 1]
        } else {
            [1, 0]
        }
    }

    /// The first weakest position, in K1's order, that is not inside its
    /// line as the state stands, with the place of the token it owes.
    fn first_outside(&mut self) -> Option<(AccountNumber, usize)> {
        for t in self.cover_order() {
            if let Some(row) = self.weakest(t, false) {
                let account = row.account;
                if !self.inside(&Position::of(Some(row))) {
                    return Some((account, t));
                }
            }
        }
        None
    }

    /// K1a: whether a weakest position of either token, the sender's own
    /// or not, is not inside its line as the state stands.
    pub(super) fn somebody_outside(&mut self) -> bool {
        self.first_outside().is_some()
    }

    // ----- the clock's part (C3, C4, C4b) ----------------------------------------

    /// C4b: the most of the interest `i` of the token at `t` that a clock
    /// step charges: no more than leaves `weakest(t)` able to be covered
    /// in full ([`Act::payable_figures`], at the average) AND THE TOKENS
    /// THERE AT THE POOL AS IT STANDS (19 Dec, the ruling on the stream's
    /// finding, point 3): `R[t] + B >= SD[t] + j + floor[t]`, `B` the same
    /// counted sizes, `R[t]` the pool's reserve before this step's slice.
    /// (A pool that a trade left at its bound stands under the average's
    /// reserve of the token: the test at the average alone would let the
    /// interest put what is lent over what the pool can sell.) All of it
    /// if both hold with all of it; nothing if they do not hold with
    /// nothing; else by halving, toward "can be covered". At most 64
    /// trials after the two; one row read. Nobody owes the token: all of
    /// it. What is not charged is forgone.
    fn interest_bound(&mut self, t: usize, i: u64) -> u64 {
        if i == 0 {
            return i;
        }
        let Some(row) = self.weakest(t, false) else {
            return i;
        };
        let p = Position::of(Some(row));
        let stands = [self.p.x, self.p.y][t] as u128;
        let mut ok = |j: u64| {
            self.payable_figures(t, &p, j)
                .is_some_and(|(line, c, owed, b)| {
                    line.inside(c, owed, b) && stands + b >= line.sd as u128 + line.floor as u128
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

    /// The clock step's part for what is owed, for each token C4 then C3:
    /// the rate's gate, the interest of `dt` seconds at the rate BEFORE
    /// this step's C3 (what the division leaves is carried, whatever is
    /// charged), C4b's bound, the interest added to `SD` and to the fee
    /// pot of its token, then the rate's steps while BORROW is open.
    /// Answers whether interest was DUE (C4's figure over 0, also where
    /// the bound cut it to nothing): K1 follows such a step (K1c).
    ///
    /// IT NEVER REFUSES (C4c, 19 Dec: "the clock step never refuses for a
    /// figure that does not fit"): its answer is no `R`.
    pub(super) fn charge(&mut self, dt: u32, borrow_since: u32) -> bool {
        let borrow = self.open & part::BORROW != 0;
        let (now, par) = (self.now, self.params);
        let reserves = [self.p.x, self.p.y];
        // C3's "at its limit" reads the debt limit as 9m does: of what the
        // pool can sell, its reserve above its floor (19 Dec, ruling C (3)).
        let can_sell = [0usize, 1].map(|t| fig::sellable(reserves[t], fig::floor_of(self.m.bp, t)));
        let mut wanted = [0u64; 2];
        for t in 0..2 {
            let d = &mut self.debt[t];
            // The gate: the rate starts when BORROW opens. A market that
            // has had no clock step since then starts here.
            if borrow && d.stepped < borrow_since {
                d.rate = par.rateInitialPpm;
                d.stepped = borrow_since;
            }
            let (i, carry) = fig::interest(d.sd, d.rate, dt, par.accrueMax, d.icarry);
            d.icarry = carry;
            wanted[t] = i;
        }
        // What is not charged is not carried.
        let charged = [
            self.interest_bound(0, wanted[0]),
            self.interest_bound(1, wanted[1]),
        ];
        for t in 0..2 {
            let i = charged[t];
            if i > 0 {
                // C4, THE LENDERS' PART `IL` of the interest, by `LIN` and
                // `SD` as the step found them: it raises `A`, the interest
                // per lendable atom that earns (Q64), and `OWED`; the rest
                // goes to the fee pot.
                let d = &self.debt[t];
                let il = fig::lenders_part(i, par.equityCutPpm, d.lin, d.sd);
                let per = if il > 0 {
                    ((il as u128) << 64) / d.lin as u128
                } else {
                    0
                };
                let pot = [self.p.fx, self.p.fy][t];
                // C4c, WHOLE OR NOT AT ALL: all four adds are asked before
                // any is made. If one would pass its type (`SD`, the pot,
                // `OWED`, `A`), nothing of this token's interest is charged
                // in this clock step and nothing of it is booked or carried;
                // the step and its K1 go on, and the other token is judged
                // on its own. Never a part: debt charged and the pot not
                // credited would break I1'.
                if let (Some(sd), Some(pot), Some(owed), Some(a)) = (
                    d.sd.checked_add(i),
                    pot.checked_add(i - il),
                    d.owed.checked_add(il),
                    d.a.checked_add(per),
                ) {
                    let d = &mut self.debt[t];
                    (d.sd, d.owed, d.a) = (sd, owed, a);
                    if t == 0 {
                        self.p.fx = pot;
                    } else {
                        self.p.fy = pot;
                    }
                }
            }
            if borrow {
                let d = &mut self.debt[t];
                (d.rate, d.stepped) = fig::rate_after(
                    d.rate,
                    d.stepped,
                    now,
                    d.sd,
                    reserves[t],
                    can_sell[t],
                    d.notice_until,
                    &par,
                );
            }
        }
        wanted != [0, 0]
    }

    // ----- K1 ---------------------------------------------------------------------

    /// K1 and rule 14, ONE LOOK: in K1's order of the tokens, the weakest
    /// position owing each (`pass_own`: the sender's passed over); the
    /// first that is not inside its line after M1 gets one cover step.
    /// Answers whether a step was made.
    pub(super) fn cover_one(&mut self, pass_own: bool) -> R<bool> {
        for t in self.cover_order() {
            let Some(row) = self.weakest(t, pass_own) else {
                continue;
            };
            let who = row.account;
            self.covering = Some(who);
            // M1 first: a deposit the row holds counts (and repays, M2).
            let p = self.count_of(who)?;
            let mut covered = p.ds[t] > 0 && !self.inside(&p);
            if covered {
                covered = self.cover_of(who, t, p, Ahead::No)?;
            }
            self.covering = None;
            if covered {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// K1's steps: up to `covers_per_action` in the action, the clock's
    /// (K1c) counted. Nothing while COVER is closed; none in a dry run,
    /// and none in a trial of an action's own legs.
    pub(super) fn k1_steps(&mut self, pass_own: bool) -> R<u32> {
        if self.open & part::COVER == 0 || self.dry || self.trial {
            return Ok(0);
        }
        let most = self.params.coversPerAction;
        let done = self.k1_covers;
        let mut n = 0u32;
        while n.saturating_add(done) < most && self.cover_one(pass_own)? {
            n += 1;
        }
        self.k1_covers += n;
        Ok(n)
    }

    /// BEFORE AN ACTION'S OWN TAKING LEGS, once: K1 (the sender's own
    /// position covered like any other), then K1b, then K1a: whether
    /// somebody is still outside ([`Act::hold`]). Answers the steps made.
    pub(super) fn before_legs(&mut self) -> R<u32> {
        let n = self.k1_steps(false)?;
        Ok(n + self.ahead_of_legs()?)
    }

    /// THE SAME WITHOUT K1, for legs whose action has made its K1 already
    /// (rule 4: `enterPool` makes it after its clock step whatever its
    /// amounts, and a conversion's legs come after it): K1b, with the
    /// steps the action has left, then K1a. ONE K1 AN ACTION: K1 ends at
    /// the first look that covers nothing, also with a step left and
    /// somebody else outside; made again it would cover the next.
    pub(super) fn ahead_of_legs(&mut self) -> R<u32> {
        self.k1_done = true;
        if self.open & part::COVER == 0 || self.dry || self.trial {
            return Ok(0);
        }
        let (n, ends) = self.k1b()?;
        self.hold = self.somebody_outside() || ends;
        Ok(n)
    }

    /// Rule 9's legs ask this before each leg they are about to make.
    /// Before the first: the covers ([`Act::before_legs`]), then K2's
    /// reading of the weakest of the side the legs take from (`buy`: the
    /// asks; also in a trial of the legs), after which the market is read
    /// again. After that: K1a.
    pub(super) fn first_leg(&mut self, l: &mut Legs, buy: bool) -> R<First> {
        if !self.k1_done {
            l.covers = self.before_legs()?;
            self.k2_start(buy);
            if self.open & part::COVER != 0 && !self.dry && !self.trial {
                return Ok(First::Again);
            }
        }
        if self.hold {
            l.held = true;
            return Ok(First::End);
        }
        Ok(First::Go)
    }

    /// K1b, COVERS BEFORE THE ACTION THAT CAUSES THEM: after K1 and
    /// before the first leg the action's own legs are worked out AS A
    /// TRIAL on the state as it stands. While the trial leaves a weakest
    /// position (K1's order; anybody's) not inside its line: if the
    /// action has cover steps left, that position gets one cover step
    /// NOW, on the state before the legs, of the least amount after
    /// which the trial of the legs leaves it inside (K3's search with
    /// the legs after the step); if it has none left, the legs end
    /// before their first (K1a). Such a step pays no reward: its penalty
    /// goes whole to the pool. Answers the steps made and whether the
    /// legs end.
    fn k1b(&mut self) -> R<(u32, bool)> {
        let Some(action) = self.tried else {
            return Ok((0, false));
        };
        if self.debt[0].sd == 0 && self.debt[1].sd == 0 {
            return Ok((0, false));
        }
        let (market, most) = (self.m.id, self.params.coversPerAction);
        let mut n = 0;
        loop {
            let outside = {
                let mut copy = self.copy();
                if action.run(&mut copy).is_err() {
                    // The action will be refused: it causes nothing.
                    return Ok((n, false));
                }
                match Act::new(&mut copy, market) {
                    Ok(mut end) => end.first_outside(),
                    Err(_) => None,
                }
            };
            let Some((who, t)) = outside else {
                return Ok((n, false));
            };
            if self.k1_covers >= most {
                return Ok((n, true));
            }
            // M1 first, as K1 does.
            self.covering = Some(who);
            let p = self.count_of(who)?;
            let covered = p.ds[t] > 0 && self.cover_of(who, t, p, Ahead::Legs)?;
            self.covering = None;
            if !covered {
                // Nothing of it can be covered.
                return Ok((n, true));
            }
            self.k1_covers += 1;
            n += 1;
        }
    }

    // ----- K3 to K5 ---------------------------------------------------------------

    /// ONE COVER STEP of the position of `who`, which owes the token at
    /// `t` and is not inside its line (`ahead`: K1b's, before the legs of
    /// the action that causes it; or rule C's, before the leaving of a
    /// lend order). K3 finds the amount; then THE
    /// SERVICE'S RULE AT K5 AND K6 (the 22:30 decision, H): the step is
    /// TRIED first, and if the sale of the collateral would not pay the
    /// debt it is to pay, or not the whole penalty, NO STEP IS MADE: the
    /// position is left outside, nothing of it is sold, and event 19
    /// says what the sale would leave unpaid, once per action and token.
    /// (The service books no loss and caps no penalty.) Answers whether
    /// a step was made.
    pub(super) fn cover_of(
        &mut self,
        who: AccountNumber,
        t: usize,
        p: Position,
        ahead: Ahead,
    ) -> R<bool> {
        let d = self.owes(t, p.ds[t]);
        let reserve = [self.p.x, self.p.y][t];
        let least = math::mul_div_ceil64(reserve, self.params.minDebtPpm as u64, PPM) as u64;
        // A step made ahead pays no reward.
        let to_pot = !matches!(ahead, Ahead::No);
        let action = match ahead {
            Ahead::Legs => self.tried,
            _ => None,
        };
        let leaving = match ahead {
            Ahead::Leaving(o, sl) => Some((o, sl)),
            _ => None,
        };
        let target = self.least_cover(who, t, d, least, to_pot, action.as_ref(), leaving)?;
        // (A trial of the step that fails: the step itself then says so.)
        if let Ok(seen) = self.try_step(who, t, target, to_pot, None, None) {
            if seen.step.cannot {
                if !self.shorts.iter().any(|s| s.0 == t) {
                    self.shorts.push((t, seen.step.loss));
                }
                return Ok(false);
            }
        }
        self.step(who, t, p, target, to_pot)?;
        Ok(true)
    }

    /// A TRIAL OF ONE COVER STEP of `target` on a copy of the state as it
    /// stands, then (K1b) of the action whose legs follow it; what it
    /// leaves of the position (`leaving`, rule C: inside its line also
    /// WITHOUT the lend order that is to leave).
    ///
    /// A STEP THAT FAILS THERE IS NOT "not inside" (K4's line of 19 Dec):
    /// its refusal is answered, and K3's search hands it up as the
    /// action's. (No trial fails for its excess any more, and none is
    /// known to fail.) An ACTION that is refused on the copy after the
    /// step is, as before: not inside.
    fn try_step(
        &mut self,
        who: AccountNumber,
        t: usize,
        target: u64,
        to_pot: bool,
        ahead: Option<&Tried>,
        leaving: Option<(&OrderRow, u128)>,
    ) -> R<Seen> {
        let market = self.m.id;
        let mut copy = self.copy();
        let (step, touched) = {
            let mut act = Act::new(&mut copy, market)?;
            act.trial = true;
            // A step is no action: the lend rows stay as it leaves them.
            act.keep_lend = true;
            act.covering = Some(who);
            let p = act.pos(who);
            let step = act.step(who, t, p, target, to_pot)?;
            let touched = act.lend_keys();
            act.done()?;
            (step, touched)
        };
        let after = |w: &mut Trial| -> R<(bool, bool)> {
            if let Some(action) = ahead {
                action.run(w)?;
                super::lend::end_closed(w, market, &touched);
            }
            let mut end = Act::new(w, market)?;
            let after = end.pos(who);
            let inside = after.ds[t] == 0
                || (end.inside(&after)
                    && leaving.is_none_or(|(o, sl)| end.inside_without(&after, o, sl)));
            Ok((inside, end.of_size(&after)))
        };
        let (inside, sized) = after(&mut copy).unwrap_or((false, true));
        Ok(Seen {
            inside,
            sized,
            step,
        })
    }

    /// K3, THE LEAST THAT LEAVES THE POSITION INSIDE. The rule is this
    /// search, to the atom. `fit(a) = D if D - a < least else a`;
    /// `ok(a)`: the step K4 to K5 made with the amount `fit(a)` on the
    /// state as it stands (and, ahead of an action, that action's legs
    /// after it) leaves the position with no debt or inside its line
    /// (ahead of a lend order's leaving: inside also without the order).
    /// `lo = min(least, D)`: if `ok(lo)` the amount is `fit(lo)`; else
    /// `hi = D` and while `hi - lo > 1`: `mid = lo + floor((hi - lo) /
    /// 2)`, `ok(mid)` moves `hi`, else `lo`; the amount is `fit(hi)`: the
    /// least tried amount that passed, the whole debt if none did. And a
    /// step that would leave the position owing and under the least
    /// position takes the whole debt. At most 64 trials after the first.
    /// A trial whose STEP fails refuses the action, in the step's words.
    fn least_cover(
        &mut self,
        who: AccountNumber,
        t: usize,
        d: u64,
        least: u64,
        to_pot: bool,
        ahead: Option<&Tried>,
        leaving: Option<(&OrderRow, u128)>,
    ) -> R<u64> {
        let fit = |target: u64| if d - target < least { d } else { target };
        let (mut lo, mut hi) = (least.min(d), d);
        let first = self.try_step(who, t, fit(lo), to_pot, ahead, leaving)?;
        // The amount, and whether the trial that passed with it left the
        // position of size (no amount passed: the whole debt).
        let (target, sized) = if first.inside {
            (fit(lo), first.sized)
        } else {
            let mut sized = true;
            while hi - lo > 1 {
                let mid = lo + (hi - lo) / 2;
                let seen = self.try_step(who, t, fit(mid), to_pot, ahead, leaving)?;
                if seen.inside {
                    hi = mid;
                    sized = seen.sized;
                } else {
                    lo = mid;
                }
            }
            (fit(hi), sized)
        };
        Ok(if target < d && !sized { d } else { target })
    }

    /// K4's sale, and rule 15's: the collateral of a position owing the
    /// token at `t` is sold for it, best price first across the pool and
    /// the levels, until `target` is raised (a long sells base and stops
    /// at the least amount that reaches it; a short buys exactly `target`
    /// base), the collateral cannot pay for another atom with its fee, or
    /// the level bound is met. Figures, the pool in hand and the levels'
    /// rows; the caller sends the transfers.
    fn sale(&mut self, t: usize, target: u64, held_c: u64, o: &SaleOpts) -> R<Sale> {
        let ppm = self.m.fee_ppm;
        let minx = math::minx(self.m.bp);
        let sell = t == 1;
        let book = if sell { BID } else { ASK };
        let fee = |a: u64| math::fee(a, ppm);
        // The most that can be paid with its fee on top.
        let afford =
            |left: u64| math::largest(left, |a| a as u128 + fee(a) as u128 <= left as u128);
        let within = |p: Price| o.limit.is_none_or(|l| math::within(!sell, p, l));
        let mut s = Sale::default();
        let mut left = held_c;
        let mut used = 0u32;
        if o.bounded {
            // Rule 15: K2 reads the weakest of the side the sale takes from.
            self.k2_start(!sell);
        }
        // 19 Dec (rulings A and D): a level at which a cover can trade
        // nothing is NO LEVEL: from there the book is empty for the rest
        // of this sale, and the next round is the pool alone.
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
            let found = if no_levels { None } else { self.best(book)? };
            if let (true, Some((p, g))) = (sell, &found) {
                // A bid that cannot buy is closed as it is and counted.
                if !math::can_buy(g.r, *p) {
                    self.close(g.clone())?;
                    used += 1;
                    continue;
                }
            }
            let (x, y) = (self.p.x, self.p.y);
            let band = if o.bounded { self.band() } else { Band::NONE };
            let best_within = found.as_ref().is_some_and(|(p, _)| within(*p));
            // Rule 15: nor a level under the position's own break-even.
            let level =
                found.filter(|(p, _)| within(*p) && o.own.is_none_or(|e| e.level(sell, *p)));
            // The best level is within the sender's price and under his break-even.
            let passed_over = level.is_none() && best_within && o.own.is_some();
            let pool_beats_limit = o.limit.is_none_or(|l| fig::pool_beats_limit(sell, x, y, l));
            if level.is_none() && !pool_beats_limit {
                if passed_over {
                    even_ends(&mut s);
                }
                break;
            }
            let pool_beats_level = level.as_ref().is_none_or(|(p, _)| {
                if sell {
                    math::pool_better_than(x, y, *p)
                } else {
                    math::pool_cheaper_than(x, y, *p)
                }
            });
            if pool_beats_level {
                let mut bounds: Vec<Bound> = o.limit.iter().map(|l| Bound::Exact(*l)).collect();
                if let Some((p, _)) = &level {
                    bounds.push(Bound::Grid(*p));
                }
                if sell {
                    // The least `dx` that raises what is needed.
                    let room = u64::MAX - x;
                    let reach = math::largest(room, |dx| math::sell_proceeds(x, y, dx) < need)
                        .saturating_add(1)
                        .min(room);
                    // Rule 15: the pool's price after the leg is not under
                    // the position's own break-even.
                    let even = |dx: u64, dy: u64| {
                        o.own
                            .is_none_or(|e| e.pool(true, w(x).add(w(dx)), w(y - dy)))
                    };
                    let free = math::sale_sell_leg(x, y, reach, &bounds, |dx, dy| {
                        band.sell_fits(x, y, dx) && even(dx, dy)
                    });
                    let dx = free.min(afford(left));
                    let dy = math::sell_proceeds(x, y, dx);
                    if dx > 0 && dy > 0 {
                        let fe = fee(dx);
                        // Rule 15, the exact test: a leg that would leave
                        // the position weaker is not made, and the sale ends.
                        if o.own.is_some_and(|e| {
                            !e.holds(held_c - left + dx + fe, s.raised.saturating_add(dy))
                        }) {
                            even_ends(&mut s);
                            break;
                        }
                        self.p.x = add(x, dx)?;
                        self.p.y -= dy;
                        self.p.fx = add(self.p.fx, fe)?;
                        s.base += dx;
                        s.quote = add(s.quote, dy)?;
                        s.fee = add(s.fee, fe)?;
                        s.pool_base += dx;
                        s.raised = add(s.raised, dy)?;
                        s.sold += dx;
                        s.to_pool += dx;
                        left -= dx + fe;
                        s.last_level = None;
                        continue;
                    }
                    if math::sell_proceeds(x, y, free) > 0 {
                        // The pool would trade; the collateral cannot pay for it.
                        s.out_of_collateral = true;
                        break;
                    }
                    if o.bounded
                        && band.bounds()
                        && free < math::sale_sell_leg(x, y, reach, &bounds, even)
                    {
                        s.stopped = 3;
                    } else if o.own.is_some()
                        && free < math::sale_sell_leg(x, y, reach, &bounds, |_, _| true)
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
                    let free = math::sale_buy_leg(x, y, need, minx, &bounds, |dx, dy| {
                        band.buy_fits(x, y, dx) && even(dx, dy)
                    });
                    let dx = math::largest(free, |dx| {
                        let dy = math::buy_cost(x, y, dx);
                        dy <= u64::MAX as u128 && dy + fee(dy as u64) as u128 <= left as u128
                    });
                    if dx > 0 {
                        let dy = amount(math::buy_cost(x, y, dx))?;
                        let fe = fee(dy);
                        if o.own.is_some_and(|e| {
                            !e.holds(held_c - left + dy + fe, s.raised.saturating_add(dx))
                        }) {
                            even_ends(&mut s);
                            break;
                        }
                        self.p.x -= dx;
                        self.p.y = add(y, dy)?;
                        self.p.fy = add(self.p.fy, fe)?;
                        s.base += dx;
                        s.quote = add(s.quote, dy)?;
                        s.fee = add(s.fee, fe)?;
                        s.pool_base += dx;
                        s.raised += dx;
                        s.sold = add(s.sold, dy)?;
                        s.to_pool = add(s.to_pool, dy)?;
                        left -= dy + fe;
                        s.last_level = None;
                        continue;
                    }
                    if free > 0 {
                        s.out_of_collateral = true;
                        break;
                    }
                    if o.bounded
                        && band.bounds()
                        && free < math::sale_buy_leg(x, y, need, minx, &bounds, even)
                    {
                        s.stopped = 3;
                    } else if o.own.is_some()
                        && free < math::sale_buy_leg(x, y, need, minx, &bounds, |_, _| true)
                    {
                        even_ends(&mut s);
                    }
                }
            }
            // The level leg; a round that makes no leg ends the sale.
            let Some((p, g)) = level else {
                if passed_over {
                    even_ends(&mut s);
                }
                break;
            };
            // 19 Dec (ruling B, "the pool's own reach"): A COVER TAKES A
            // LEVEL ONLY WHEN THE POOL'S LEG HAS REACHED ITS PRICE: the pool
            // leg that the level's price ALONE allows (the floor and the
            // collateral set aside) trades nothing more. A buy: one more
            // base atom at the pool would pass the level's price; a sell:
            // the most the pool takes before its price is under the bid's
            // raises nothing. Where the pool sells no more of the token for
            // another reason (its floor), the sale ends there as on an
            // empty book: AN ORDER OF A THIRD PARTY AT A PRICE WORSE THAN
            // THE POOL'S NEVER CHANGES A COVER STEP, and under the service's
            // rule at K5 and K6 it makes no trial say "cannot be covered".
            if o.cover {
                let reached = if sell {
                    let room = u64::MAX - x;
                    let reach = math::largest(room, |dx| math::sell_proceeds(x, y, dx) < need)
                        .saturating_add(1)
                        .min(room);
                    let by_price = math::largest(reach, |dx| math::sell_within(x, y, dx, p));
                    math::sell_proceeds(x, y, by_price) == 0
                } else {
                    !math::buy_fits(x, y, 1, Bound::Grid(p))
                };
                if !reached {
                    break;
                }
            }
            // `free`: what the level and the need allow; `d`: what the
            // collateral can pay of it.
            let (free, d) = if sell {
                let cap = math::max_base(g.r, p);
                let reach =
                    math::largest(cap, |d| math::quote_floor(d, p).is_some_and(|q| q < need))
                        .saturating_add(1)
                        .min(cap);
                (reach, reach.min(afford(left)))
            } else {
                let free = need.min(g.r);
                (
                    free,
                    math::largest(free, |d| {
                        math::quote_ceil(d, p)
                            .is_some_and(|q| q as u128 + fee(q) as u128 <= left as u128)
                    }),
                )
            };
            let raises = |d: u64| {
                if sell {
                    math::quote_floor(d, p).unwrap_or(0)
                } else {
                    d
                }
            };
            let nothing = d == 0 || raises(d) == 0;
            // 19 Dec (ruling D, under C4c: never a refusal inside the clock
            // step or K1): a level whose accumulator, or any figure the
            // fill feeds (its `due`, the market's `unclaimed`, the fee
            // pot), would pass its type is a level at which the cover can
            // trade nothing. (A sale that is no cover's is the sender's own
            // action: its fill answers `overflow`, as a take's does.)
            let unfit = o.cover && !nothing && {
                let gives = if sell {
                    Some(d)
                } else {
                    math::quote_ceil(d, p)
                };
                let pot = if sell { self.p.fx } else { self.p.fy };
                let unclaimed = *self.unclaimed(g.side);
                !gives.is_some_and(|gives| {
                    g.acc.checked_add(math::acc_step(gives, g.s)).is_some()
                        && g.due.checked_add(gives).is_some()
                        && unclaimed.checked_add(gives).is_some()
                        && pot.checked_add(fee(gives)).is_some()
                })
            };
            if nothing || unfit {
                // 19 Dec (ruling A): A LEVEL AT WHICH THE COVER CAN TRADE
                // NOTHING IS NO LEVEL: the sale goes on as on an empty book
                // (the pool alone, or its end). Out of collateral is said
                // only at the pool.
                if o.cover {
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
                (math::quote_ceil(d, p).ok_or(OVERFLOW)?, d)
            };
            let fe = fee(gives);
            // Rule 15, the exact test.
            if o.own.is_some_and(|e| {
                !e.holds(
                    held_c - left + gives + fe,
                    s.raised.saturating_add(delivers),
                )
            }) {
                even_ends(&mut s);
                break;
            }
            // Rule 15: K2 and K2a. (A cover step's sale is not held by them.)
            if o.bounded && self.k2_ends(&g, delivers) {
                s.stopped = 2;
                break;
            }
            if sell {
                self.p.fx = add(self.p.fx, fe)?;
            } else {
                self.p.fy = add(self.p.fy, fe)?;
            }
            self.fill(g, p, delivers, gives)?;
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
            s.sold = add(s.sold, gives)?;
            s.to_levels = add(s.to_levels, gives)?;
            left -= gives + fe;
        }
        Ok(s)
    }

    /// K3's amount is known: K4, K5. The sale; what it raised repays as
    /// M2 without passing through the margin row, and what it raised
    /// above the debt is paid into it; the penalty, `penalty_ppm` of what
    /// was sold, goes to the pool's fee pot of the collateral but for the
    /// reward, `cover_reward_ppm` of it, which goes to the sender's spot
    /// row (`to_pot`: no reward; a step made ahead of an action's legs
    /// never pays the sender who causes it). The cover carries the
    /// average. Events 13 and its 3; the position's 10.
    ///
    /// K5's cap and K6 are reached only in a trial, where they are
    /// counted as the model counts them so that K3's search is the
    /// model's; on the chain [`Act::cover_of`] has tried the step first.
    fn step(
        &mut self,
        who: AccountNumber,
        t: usize,
        mut p: Position,
        target: u64,
        to_pot: bool,
    ) -> R<Step> {
        let c = 1 - t;
        let (id, par) = (self.m.id, self.params);
        let tokens = [self.m.base, self.m.quote];
        let d = self.owes(t, p.ds[t]);
        // K4.
        let lq0 = math::lq(self.p.x, self.p.y);
        let s = self.sale(
            t,
            target,
            p.held[c],
            &SaleOpts {
                cover: true,
                bounded: false,
                levels: par.coverLevelsMax,
                limit: None,
                own: None,
            },
        )?;
        // The cover carries the average (D28): event 8 says so.
        let moved = (math::lq(self.p.x, self.p.y) - lq0) << 16;
        // K1's turn: the token this step did not cover is next. Event 8
        // says both.
        let next = (1 - t) as u8;
        if moved != 0 || self.clock.cover_turn != next {
            self.clock.slow += moved;
            self.clock.cover_turn = next;
            self.w.put_clock(&self.clock);
            self.stepped = true;
        }
        let repaid = s.raised.min(d);
        self.repay(t, &mut p.ds[t], repaid, false)?;
        let excess = s.raised - repaid;
        let (pool, paid) = (self.pool_at(), self.paid_at());
        // THE DUE FIGURE (K4, 19 Dec: "no action fails because the POOL
        // row cannot make a payment that is not the action's purpose"):
        // the excess is paid POOL -> MARGIN as before where the row holds
        // it AS IT STANDS WHEN THAT TRANSFER IS MADE (the levels' payments
        // of this step have entered it); where it does not, NONE of it is
        // sent: it is owed to the covered account (`due[t]`, `DUE[t]`) and
        // is not in `held[t]`. Whole or owed, never in part. One read of
        // the row, only for a step that raised an excess.
        let owed = excess > 0 && {
            let comes: u128 = s.fills.iter().map(|(_, out)| *out as u128).sum();
            self.w.look(tokens[t], &pool).amount as u128 + comes < excess as u128
        };
        if owed {
            // K4 with C4c's ruling (never a refusal inside K1): AN EXCESS
            // THAT DOES NOT FIT `DUE[t]` OR THE POSITION'S FIGURE STAYS IN
            // THE RESERVE `R[t]` IT WAS RAISED FROM. The step is made, the
            // debt is repaid whole, nothing is owed for it. THE ONE PLACE
            // AN ACCOUNT GOES WITHOUT ATOMS THAT WERE ITS OWN: one excess
            // (under what one atom of its collateral fetches), and only
            // with the row short of it and `DUE` of the token within one
            // excess of 2^64. No play at a real supply reaches it.
            match (
                p.due[t].checked_add(excess),
                self.debt[t].due.checked_add(excess),
            ) {
                (Some(mine), Some(all)) => {
                    p.due[t] = mine;
                    self.debt[t].due = all;
                }
                _ => {
                    let reserve = if t == 0 { &mut self.p.x } else { &mut self.p.y };
                    *reserve = add(*reserve, excess)?;
                }
            }
        } else {
            p.held[t] = add(p.held[t], excess)?;
        }
        p.held[c] -= s.sold + s.fee;
        // K5.
        let due = math::mul_div_floor64(s.sold, par.penaltyPpm as u64, PPM) as u64;
        let penalty = due.min(p.held[c]);
        let reward = if to_pot {
            0
        } else {
            math::mul_div_floor64(penalty, par.coverRewardPpm as u64, PPM) as u64
        };
        p.held[c] -= penalty;
        // Nothing is left that could pay for another atom, and it still owes.
        let short = p.ds[t] > 0 && (p.held[c] == 0 || s.out_of_collateral);
        let (mut dust, mut loss) = (0, 0);
        if (short || penalty < due) && !self.trial {
            // The service makes no such step.
            return Err("fault: cover");
        }
        if short {
            dust = p.held[c];
            p.held[c] = 0;
            loss = self.lost(t, &mut p.ds[t]);
        }
        let pot = self.pot(tokens[c]);
        *pot = add(*pot, penalty - reward + dust)?;
        // The transfers, in K4's order.
        let (book, side) = if t == 1 { (BID, 1) } else { (ASK, math::BUY) };
        let deal = Leg {
            mk: id,
            bq: Some((s.base, s.quote)),
            ..Default::default()
        };
        for (price, out) in &s.fills {
            let from = self.level(book, price.rank());
            let leg = Leg {
                w: "repay",
                p: Some(*price),
                ..deal
            };
            send(self.w, tokens[t], &from, &pool, *out, TERMS_POOL, &leg);
        }
        let cover = Leg { w: "cover", ..deal };
        let covered = Some(who);
        debit_margin(
            self.w,
            who,
            id,
            tokens[c],
            &paid,
            s.to_levels,
            TERMS_PAID,
            &cover,
            covered,
        )?;
        if s.to_levels != 0 {
            self.paid_touched = true;
        }
        let to_pool = add(add(s.to_pool, s.fee)?, penalty - reward + dust)?;
        let with_fee = Leg {
            f: Some(s.fee),
            ..cover
        };
        debit_margin(
            self.w, who, id, tokens[c], &pool, to_pool, TERMS_POOL, &with_fee, covered,
        )?;
        if !owed {
            let me = margin_row(self.ex, who, id);
            send(self.w, tokens[t], &pool, &me, excess, TERMS_MARGIN, &cover);
        }
        // K5's reward: out of the covered row to the sender's spot row.
        let to = spot(self.ex, self.sender);
        let leg = Leg {
            w: "reward",
            ..deal
        };
        debit_margin(
            self.w, who, id, tokens[c], &to, reward, TERMS_SPOT, &leg, covered,
        )?;
        self.put_pos(who, p);
        if !self.covered.contains(&who) {
            self.covered.push(who);
        }
        // Events 13 and its 3: a cover is a trade, on the tape, with no account.
        self.cover_events.push(Event::Covered {
            market: id,
            token: tokens[t],
            sold: s.sold,
            raised: s.raised,
            penalty,
            time: self.now,
        });
        if s.base > 0 {
            let px = s
                .last_level
                .map_or(math::px_of_pool(self.p.x, self.p.y), math::px_of_grid);
            let seq = self.w.next_seq();
            self.cover_events.push(Event::Traded {
                market: id,
                side,
                base: s.base,
                quote: s.quote,
                fee: s.fee,
                pool_base: s.pool_base,
                levels: s.levels,
                px,
                time: self.now,
                seq,
            });
            // The index service keeps the tape: one record for this trade,
            // with the pool as the step left it.
            self.p.handed += 1;
            let r = crate::index::Record {
                kind: crate::index::TRADED,
                px,
                side,
                traded_base: s.base,
                traded_quote: s.quote,
                fee: s.fee,
                seq,
                ..pool_record(&self.p, self.now)
            };
            self.w.index(r);
        }
        Ok(Step {
            cannot: short || penalty < due,
            loss,
        })
    }

    /// IN A TRIAL ONLY: what K6 would do to the figures, as the model
    /// books it (the position's shares removed; `SD` falls by their part;
    /// that much is taken from the pot of the token, then from its
    /// reserve down to its floor). K3's search reads a trial that ends
    /// here as "no debt left", as the model's does. Answers the amount.
    fn lost(&mut self, t: usize, ds: &mut u128) -> u64 {
        let d = &mut self.debt[t];
        let drop = w(*ds)
            .mul(w(d.sd))
            .div_floor(w(d.ds.max(1)))
            .to_u64()
            .map_or(d.sd, |v| v.min(d.sd));
        d.sd -= drop;
        d.ds -= (*ds).min(d.ds);
        *ds = 0;
        let floor = if t == 0 {
            math::minx(self.m.bp)
        } else {
            math::MINY
        };
        let (pot, reserve) = if t == 0 {
            (&mut self.p.fx, &mut self.p.x)
        } else {
            (&mut self.p.fy, &mut self.p.y)
        };
        let from_pot = drop.min(*pot);
        *pot -= from_pot;
        let from_reserve = (drop - from_pot).min(reserve.saturating_sub(floor));
        *reserve -= from_reserve;
        drop
    }

    // ----- rules 14 and 15 -----------------------------------------------------------

    /// Rule 14, after `not open` and `bad number`: the steps this
    /// action's own clock step made (K1c) are steps of the action: they
    /// count toward `max`, and `nothing to cover` is said only when
    /// neither made one.
    pub(super) fn cover(&mut self, max: u32) -> R<u32> {
        let mut n = self.k1_covers;
        while n < max && self.cover_one(false)? {
            n += 1;
        }
        if n == 0 {
            return Err("nothing to cover");
        }
        Ok(n)
    }

    /// Rule 15, after its argument checks: the borrower sells collateral
    /// to pay debt. No penalty, no reward. K1 first (it passes over the
    /// sender's own position); `payBack` is never stopped by K1a. A
    /// REPAYMENT NEVER WEAKENS THE POSITION: the sale takes no level under
    /// the position's own break-even and makes no leg that would leave it
    /// weaker ([`Own`]). NOTHING SOLD IS ACCEPTED: `stopped` says why.
    pub(super) fn pay_back(&mut self, amount: u64, limit: Ratio) -> R<TakeOut> {
        let who = self.sender;
        let p = self.count()?;
        let Some(t) = (0..2).find(|t| p.ds[*t] > 0) else {
            return Err("nothing owed");
        };
        let covers = self.k1_steps(true)?;
        let mut p = self.pos(who);
        let c = 1 - t;
        let id = self.m.id;
        let tokens = [self.m.base, self.m.quote];
        let d = self.owes(t, p.ds[t]);
        let target = if amount == 0 { d } else { amount.min(d) };
        // The position's own figures, taken once, when the sale begins.
        let own = Own {
            c: p.held[c],
            d,
            ds: p.ds[t],
            sd: self.debt[t].sd,
            total: self.debt[t].ds,
            fee_ppm: self.m.fee_ppm,
        };
        let s = self.sale(
            t,
            target,
            p.held[c],
            &SaleOpts {
                cover: false,
                bounded: true,
                levels: self.max_levels,
                limit: Some(limit),
                own: Some(own),
            },
        )?;
        if s.raised == 0 {
            // The clock step and the covers stand: they are for others.
            return Ok(TakeOut {
                covers,
                stopped: s.stopped,
                ..Default::default()
            });
        }
        let repaid = s.raised.min(d);
        // What the sale raised is the sender's own repayment.
        self.repay(t, &mut p.ds[t], repaid, true)?;
        let excess = s.raised - repaid;
        p.held[t] = add(p.held[t], excess)?;
        p.held[c] -= s.sold + s.fee;
        let (book, side) = if t == 1 { (BID, 1) } else { (ASK, math::BUY) };
        let deal = Leg {
            mk: id,
            s: Some(side),
            o: Some(0),
            bq: Some((s.base, s.quote)),
            ..Default::default()
        };
        let (pool, paid) = (self.pool_at(), self.paid_at());
        for (price, out) in &s.fills {
            let from = self.level(book, price.rank());
            let leg = Leg {
                w: "repay",
                p: Some(*price),
                ..deal
            };
            send(self.w, tokens[t], &from, &pool, *out, TERMS_POOL, &leg);
        }
        let pay = Leg { w: "pay", ..deal };
        debit_margin(
            self.w,
            who,
            id,
            tokens[c],
            &paid,
            s.to_levels,
            TERMS_PAID,
            &pay,
            None,
        )?;
        if s.to_levels != 0 {
            self.paid_touched = true;
        }
        let with_fee = Leg {
            f: Some(s.fee),
            ..pay
        };
        debit_margin(
            self.w,
            who,
            id,
            tokens[c],
            &pool,
            add(s.to_pool, s.fee)?,
            TERMS_POOL,
            &with_fee,
            None,
        )?;
        let me = margin_row(self.ex, who, id);
        let back = Leg { w: "repay", ..deal };
        send(self.w, tokens[t], &pool, &me, excess, TERMS_MARGIN, &back);
        let px = s
            .last_level
            .map_or(math::px_of_pool(self.p.x, self.p.y), math::px_of_grid);
        self.tape = Some(Event::Traded {
            market: id,
            side,
            base: s.base,
            quote: s.quote,
            fee: s.fee,
            pool_base: s.pool_base,
            levels: s.levels,
            px,
            time: self.now,
            seq: 0,
        });
        // What it leaves owing is of size.
        self.sized(&p)?;
        self.put_pos(who, p);
        Ok(TakeOut {
            base: s.base,
            quote: s.quote,
            fee: s.fee,
            levels: s.levels,
            borrowed: 0,
            repaid,
            covers,
            stopped: if s.raised >= target { 0 } else { s.stopped },
        })
    }
}
