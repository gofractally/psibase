//! MARGIN, PART 3: FORCED COVERS. The service's side of the model's
//! `cover.rs`, function for function; the reference is the model.
//!
//! WHAT A COVER IS. A group of borrowers (a step) whose collateral no
//! longer stands above its line is paid back by force: the exchange buys
//! the token they owe, from the pool and the resting orders at the better
//! price first, and their collateral pays for it, with the market's fee
//! and a charge. A cover is made BEFORE the action that would leave the
//! group past its line, from the state as it stood ([`covered`]).
//!
//! A COVER WRITES NO PERSON'S ROW. It writes the group's one record (the
//! step's row; for a group covered whole, one `ClosedRow`), whatever the
//! number of members. Each member is brought to date at his own next act
//! ([`Act::hand_over`]), or by anybody's action that names the market,
//! for a few of them at a time (`sweep`: [`collect`]). So no action costs
//! more for the number of people covered.
//!
//! THE ARITHMETIC IS THE MODEL'S, called: what a position truly is now
//! (`Book::now`), the line test, the ladder, the fee on a purchase.

use crate::margin::{self, margin_row, ratio_at, step_of, BOOKS};
use crate::math::{self, ASK, BID};
use crate::rules::{send, Act, Event, Leg, World, R};
use crate::rules::{NO_MARKET, OVERFLOW, TERMS_PAID, TERMS_POOL};
use crate::tables::{ChaseRow, ClosedRow, DebtRow, MarketRow, OwedRow, PositionRow, StepRow};
use crate::trial::Trial;
use crate::two;
use ex_model::clock::lq;
use ex_model::cover as model;
use ex_model::cover::Sets;
use ex_model::margin as part2;
use ex_model::wide::{w as wide, W as Wide};
use ex_model::Faults;
use psibase::services::tokens::Address;
use psibase::AccountNumber;

/// No fault is planted in a service.
const F: Faults = Faults::NONE;

/// A cover's books do not add up: the action fails by this name.
pub const ALARM: &str = "fault: cover books";

/// WHAT AN ACTION NOTES OF ITS COVERS, kept by the copy the action is
/// tried on (and copied with it).
#[derive(Clone, Default, Debug)]
pub struct Notes {
    /// How many positions the action has handed over for, whoever they
    /// belong to: all its covers and its own effect share the one count.
    pub swept: u32,
    /// How many hand-overs the action made, each one that wrote something
    /// (the model's `handed`): what an action accepted as a collection
    /// only answers ([`at_the_limit`]).
    pub handed: u32,
    /// How many covers (events 13) the action made.
    pub covers: u32,
    /// The accounts the action handed over for and said so (event 15), in
    /// the order of each one's first.
    pub covered: Vec<AccountNumber>,
    /// What a payment of the action's own was short of, on the copy its
    /// effect was tried on (read by [`collected`]).
    pub short: Option<Short>,
}

/// A ROW OF THE EXCHANGE A PAYMENT OF THE ACTION'S OWN ASKED FOR MORE THAN
/// IT HOLDS, while covered borrowers who owe that row are behind.
#[derive(Clone, Copy, Debug)]
pub struct Short {
    /// The pool's row of the market (else the row its orders are paid
    /// from), of this token, and what it lacks.
    pub pool: bool,
    pub row: Address,
    pub token: u32,
    pub missing: u64,
    /// The payment is a claim's: it is paid as far as its row reaches.
    pub claim: bool,
}

fn cover_leg(market: u32) -> Leg {
    Leg {
        w: model::transfer::COVER.0,
        mk: market,
        ..Default::default()
    }
}

/// An error of the model's one arithmetic, in the service's words.
fn said(e: String) -> &'static str {
    if e == "overflow" {
        OVERFLOW
    } else {
        BOOKS
    }
}

fn limbs4(r: &[u64; 4]) -> Wide {
    let mut l = [0u64; 8];
    l[..4].copy_from_slice(r);
    Wide(l)
}

fn position_of(p: &PositionRow) -> part2::Position {
    part2::Position {
        token: p.token,
        step: p.step,
        units: p.units,
        principal: p.principal,
        cost: p.cost,
        round: p.round,
        kept: Wide(p.kept),
        held: p.held,
        seen: p.seen,
        bought: Wide(p.bought),
        charged: Wide(p.charged),
        extra: p.extra,
        allow: p.allow,
    }
}

fn step_as(s: &StepRow) -> part2::Step {
    part2::Step {
        units: s.units,
        locked: s.locked,
        members: s.members,
        ratio: limbs4(&s.ratio),
        round: s.round,
        kept: Wide(s.kept),
        held: s.held,
        spare: s.spare,
        slack: s.slack,
        behind: s.behind,
        covers: s.covers,
        seq: s.seq,
        time: s.time,
        bought: Wide(s.bought),
        charged: Wide(s.charged),
        extra: s.extra,
        allow: s.allow,
    }
}

fn closed_as(c: &ClosedRow) -> part2::Closed {
    part2::Closed {
        all: c.all,
        units: c.units,
        kept: Wide(c.kept),
        surplus: c.surplus,
        left: c.left,
        members: c.members,
        covers: c.covers,
        seq: c.seq,
        time: c.time,
        bought: Wide(c.bought),
        charged: Wide(c.charged),
    }
}

/// The record of a position's group: the step's row while the group
/// stands, else the record of the whole cover that closed it.
pub enum Group {
    Live(StepRow),
    Closed(ClosedRow),
}

/// The group a position stands in. Two reads by their keys at most.
pub fn group_of<W: World>(w: &mut W, p: &PositionRow) -> R<Group> {
    if let Some(st) = w
        .step(p.market, p.token, p.step)
        .filter(|s| s.round == p.round)
    {
        return Ok(Group::Live(st));
    }
    let closed = w.closed(p.market, p.token, margin::step_key(p.step), p.round);
    closed.map(Group::Closed).ok_or(BOOKS)
}

/// WHAT A POSITION TRULY IS NOW: its row brought to date against its
/// group's record. The model's `Book::now`, called with the one record it
/// reads. Nothing is written.
pub fn now_of(p: &PositionRow, group: &Group) -> R<part2::Now> {
    let mut book = part2::Book::default();
    match group {
        Group::Live(st) => {
            book.steps.insert((p.market, p.token, p.step), step_as(st));
        }
        Group::Closed(c) => {
            let key = (p.market, p.token, p.step, p.round);
            book.closed.insert(key, closed_as(c));
        }
    }
    book.now(p.market, &position_of(p), F).map_err(said)
}

/// What one unit of a group at `kept` 1 gains of `amount`:
/// `ceil(amount * kept / units)` (the model's `a_unit`).
fn a_unit(amount: u64, kept: Wide, units: u128) -> Wide {
    wide(amount).mul(kept).div_ceil(wide(units.max(1)))
}

fn mul_div(a: u128, b: u128, d: u128) -> u128 {
    wide(a)
        .mul(wide(b))
        .div_floor(wide(d))
        .to_u128()
        .unwrap_or(u128::MAX)
}

fn mul_div_ceil(a: u128, b: u128, d: u128) -> u128 {
    wide(a)
        .mul(wide(b))
        .div_ceil(wide(d))
        .to_u128()
        .unwrap_or(u128::MAX)
}

/// What a purchase did (the model's `Bought`).
#[derive(Default)]
struct Bought {
    paid: u64,
    got: u64,
    from_pool: u64,
    /// From resting orders: each fill's price, what its level's row
    /// delivers and what its makers are paid.
    fills: Vec<(math::Price, u64, u64)>,
}

/// A step taken out for a whole cover: its row as the cover found it,
/// and what the cover buys for it.
struct Whole {
    st: StepRow,
    debt: u64,
}

/// A step in a cover of a part of it: its row as the cover found it, the
/// figure it stood at, and what the cover leaves it: the units kept, the
/// running figure of what a unit has kept, the spare units.
struct Part {
    step: i32,
    st: StepRow,
    old: Wide,
    keep: u128,
    kept: Wide,
    spare: u128,
    debt: u64,
}

/// The refusal of a cover of a part: never seen outside (the caller covers
/// the group whole instead).
const PART: &str = "partial";

/// A written figure as the step's row holds it.
fn limbs_of(r: Wide) -> R<[u64; 4]> {
    if r.0[4..].iter().any(|l| *l != 0) {
        return Err(OVERFLOW);
    }
    Ok([r.0[0], r.0[1], r.0[2], r.0[3]])
}

/// The row of what the covered have not handed over, written: gone where
/// both its figures are 0.
fn write_owed<W: World>(w: &mut W, row: &OwedRow) {
    if row.owed == 0 && row.paid_due == 0 {
        w.del_owed(row);
    } else {
        w.put_owed(row);
    }
}

fn owed_row<W: World>(w: &mut W, market: u32, token: u32) -> OwedRow {
    w.owed(market, token).unwrap_or(OwedRow {
        market,
        token,
        owed: 0,
        paid_due: 0,
    })
}

/// THE STEPS OF ONE TOKEN PAST THEIR LINE, ascending, with `more` added to
/// all that is owed (the model's `failing_side`). `d`: 0 the base owed, 1
/// the quote. A walk of the token's steps in their key's order: at most
/// `stepsMax` rows.
fn failing_side<W: World>(
    w: &mut W,
    m: &MarketRow,
    k: u128,
    slow: i64,
    d: usize,
    more: u128,
) -> Vec<i32> {
    let token = if d == 0 { m.base } else { m.quote };
    let Some(mut db) = w.debt(m.id, token).filter(|x| x.shares > 0) else {
        return vec![];
    };
    db.sd = db.sd.saturating_add(more);
    let pp = margin::params(w, m.id);
    let ref_d = part2::ref_reserve(k, slow, d == 1);
    let mut bad = vec![];
    let mut from = Some(0u32);
    while let Some(st) = from.and_then(|rung| w.step_from(m.id, token, rung)) {
        let step = step_of(&st);
        let ratio = ratio_at(Some(&st), step);
        if !part2::line_ok(db.shares, db.sd, ratio, ref_d, k, m.fee_ppm, &pp) {
            bad.push(step);
        }
        from = st.rung.checked_add(1);
    }
    bad
}

/// THE STEPS PAST THEIR LINE of a market: the quote owed first, then the
/// base; each ascending (the model's `failing`). Read from the rows as
/// they are written: between two acts.
pub fn failing<W: World>(w: &mut W, market: u32) -> R<Vec<(usize, i32)>> {
    let (Some(m), Some(p)) = (w.market(market), w.pool(market)) else {
        return Ok(vec![]);
    };
    let Some(clock) = w.clock(market) else {
        return Ok(vec![]);
    };
    let mut all = vec![];
    for d in [1usize, 0] {
        let side = failing_side(w, &m, p.k, clock.slow, d, 0);
        all.extend(side.into_iter().map(|s| (d, s)));
    }
    Ok(all)
}

/// THE POSITION THE COLLECTION HANDS OVER FOR NEXT in a market (the
/// model's `Book::late`): one a cover has touched and nobody has brought
/// to date. The groups covered whole first (the market's first
/// `ClosedRow`: every member of it is behind), then the market's steps in
/// their key's order (the lower token number first; at most `stepsMax`
/// rows a token) for one with members behind; of the group, the first row
/// of its stretch in the positions' second key, which is the member
/// furthest behind. No scan: reads at or after a key, and the walk over
/// the steps. None: nobody is behind.
pub fn late<W: World>(w: &mut W, market: u32) -> Option<AccountNumber> {
    let first = |w: &mut W, token: u32, step: i32, round: u32, under: u32| {
        w.member_first(market, token, step, round)
            .filter(|p| p.seen < under)
            .map(|p| p.account)
    };
    let closed = w.closed_from(market, 0, 0, 0);
    let closed = closed.and_then(|c| {
        first(
            w,
            c.token,
            c.rung as i32 - part2::LADDER_SPAN,
            c.round,
            c.covers,
        )
    });
    if closed.is_some() {
        return closed;
    }
    let m = w.market(market)?;
    for token in [m.base.min(m.quote), m.base.max(m.quote)] {
        let mut from = Some(0u32);
        while let Some(st) = from.and_then(|rung| w.step_from(market, token, rung)) {
            if st.behind > 0 {
                let found = first(w, token, step_of(&st), st.round, st.covers);
                if found.is_some() {
                    return found;
                }
            }
            from = st.rung.checked_add(1);
        }
    }
    None
}

impl<'a, W: World> Act<'a, W> {
    /// The token owed and the token of the collateral: `d` 0 the base
    /// owed, 1 the quote.
    fn pair(&self, d: usize) -> (u32, u32) {
        if d == 0 {
            (self.m.base, self.m.quote)
        } else {
            (self.m.quote, self.m.base)
        }
    }

    /// What the pool's row is owed of `token` moves by `by`.
    fn owe(&mut self, token: u32, by: i128) {
        if by == 0 {
            return;
        }
        let mut row = owed_row(self.w, self.m.id, token);
        row.owed += by;
        write_owed(self.w, &row);
    }

    /// What the pool's row owes the row the orders are paid from, of
    /// `token`, is paid as far as the pool's row reaches.
    fn pay_paid_due(&mut self, token: u32) -> R<()> {
        let mut row = owed_row(self.w, self.m.id, token);
        let pool = self.pool_at();
        let pays = row.paid_due.min(self.w.look(token, &pool).amount);
        if pays == 0 {
            return Ok(());
        }
        let paid = self.paid_at();
        let leg = cover_leg(self.m.id);
        send(self.w, token, &pool, &paid, pays, TERMS_PAID, &leg)?;
        row.paid_due -= pays;
        write_owed(self.w, &row);
        self.paid_touched = true;
        Ok(())
    }

    /// THE HAND-OVER (the model's `hand_over`): `who`'s position in this
    /// market is brought to date against its group's record and written;
    /// what its margin row owes the pool's row for ALL the covers since
    /// it was last brought to date goes in ONE transfer; and the account's
    /// event 15 is sent, with the last of those covers' own time and
    /// number. Ten covers cost what one costs. Answers whether anything
    /// was written.
    ///
    /// WHO DOES IT: the account's own action, before anything else of it
    /// reads the position or the margin row ([`Act::margin_enter`]); and
    /// any action that names the market, for at most `sweep` positions
    /// ([`collect`]). This is the one place a margin row is debited
    /// outside its owner's own action: by what its group's record says a
    /// cover cost it, and to the pool's row only.
    pub(crate) fn hand_over(&mut self, who: AccountNumber) -> R<bool> {
        let id = self.m.id;
        let Some(p) = self.w.position(who, id) else {
            return Ok(false);
        };
        let group = group_of(self.w, &p)?;
        let now = now_of(&p, &group)?;
        if now.same(&position_of(&p)) {
            return Ok(false);
        }
        let d = (p.token != self.m.base) as usize;
        let (td, tc) = self.pair(d);
        // What the members' roundings left, for the pool; what the pool's
        // row is owed less.
        let mut dust = 0u64;
        let mut owed = -(now.owes as i128);
        match group {
            Group::Live(mut st) => {
                // A rounding of this row's units took one of the group's spare.
                if p.kept != st.kept {
                    st.spare = st.spare.saturating_sub(1);
                }
                st.held = st.held.checked_sub(now.owes).ok_or(ALARM)?;
                if p.seen < st.covers {
                    st.behind = st.behind.checked_sub(1).ok_or(ALARM)?;
                }
                if st.behind == 0 {
                    // Everybody is up to date: the group's collateral is
                    // the sum of its members', and what was kept for their
                    // roundings is the pool's.
                    dust = st.locked.checked_sub(st.held).ok_or(ALARM)?;
                    owed += dust as i128;
                    (st.locked, st.slack) = (st.held, 0);
                }
                let mut q = p.clone();
                (q.units, q.principal, q.cost) = (now.units, now.principal, now.cost);
                (q.held, q.kept) = (now.keeps, st.kept);
                (q.bought, q.charged) = (st.bought, st.charged);
                q.seen = st.covers;
                self.w.put_step(&st);
                self.w.put_position(&q);
            }
            Group::Closed(mut cl) => {
                cl.units = cl.units.checked_sub(now.answers).ok_or(ALARM)?;
                cl.left = cl.left.checked_sub(now.keeps).ok_or(ALARM)?;
                cl.members = cl.members.checked_sub(1).ok_or(ALARM)?;
                self.w.del_position(&p);
                if cl.members == 0 {
                    // The last of the group: the record goes, and what the
                    // members' roundings left of the surplus is the pool's.
                    dust = cl.left;
                    owed += dust as i128;
                    self.w.del_closed(&cl);
                } else {
                    self.w.put_closed(&cl);
                }
            }
        }
        self.owe(tc, owed);
        if dust > 0 {
            let dc = self.debts().of(tc);
            dc.residual = dc.residual.checked_add(part2::fp(dust)).ok_or(OVERFLOW)?;
        }
        let (from, pool) = (margin_row(self.ex, who, id), self.pool_at());
        let leg = cover_leg(id);
        send(self.w, tc, &from, &pool, now.owes, TERMS_POOL, &leg)?;
        // The orders are paid first out of every hand-over.
        self.pay_paid_due(tc)?;
        if now.covers > 0 {
            if let Some(notes) = self.w.cover_notes() {
                if !notes.covered.contains(&who) {
                    notes.covered.push(who);
                }
            }
            self.w.emit(Event::Covered {
                account: who,
                market: id,
                token: td,
                sold: now.owes,
                repaid: now.repaid,
                charge: now.charge,
                covers: now.covers,
                time: now.time,
                seq: now.seq,
            });
        }
        if let Some(notes) = self.w.cover_notes() {
            notes.handed += 1;
        }
        Ok(true)
    }

    /// The model's `buy_exact`: `want` atoms of the token owed from the
    /// pool and the resting orders, the better price first, the pool down
    /// to where the next order is the better. No speed limit, no surcharge.
    ///
    /// THE LEVEL LIMIT (settled 25 Dec): one purchase buys from at most
    /// `max_levels` levels of resting orders (the configuration's figure,
    /// the most an ordinary order's take may fill; a leg from the pool is
    /// none). What is then still to buy comes from the pool alone, at the
    /// pool's price: the orders further on are not read and stay resting.
    /// COST: at most `max_levels` fills a purchase, and two reads of the
    /// best level for each (one for the pool's leg up to it, one for the
    /// fill), whatever the book holds; before, as many as there were levels
    /// on the purchase's way.
    ///
    /// The pool's and the orders' books only: the transfers are
    /// [`Act::pay_fills`].
    fn buy_exact(&mut self, d: usize, want: u64) -> R<Bought> {
        let side = if d == 0 { ASK } else { BID };
        let mut b = Bought::default();
        let mut dead = false;
        let most = self.max_levels as usize;
        while b.got < want {
            let left = want - b.got;
            let best = if b.fills.len() < most {
                self.best(side)?
            } else {
                None
            };
            let k = self.p.k;
            let (u, v) = if d == 0 {
                (self.p.y, self.p.x)
            } else {
                (self.p.x, self.p.y)
            };
            let stop = if dead {
                v as u128
            } else {
                match &best {
                    Some((p, _)) => {
                        let lim = if d == 0 {
                            math::base_limit(k, *p)
                        } else {
                            math::quote_limit(k, *p)
                        };
                        lim.unwrap_or(u128::MAX)
                    }
                    None => 1,
                }
            };
            if v as u128 > stop {
                let take = (left as u128).min(v as u128 - stop) as u64;
                let nv = v - take;
                let nu = k.div_ceil(nv as u128);
                if nu > u64::MAX as u128 {
                    dead = true;
                    continue;
                }
                let nu = (nu as u64).max(u);
                if d == 0 {
                    (self.p.x, self.p.y) = (nv, nu);
                } else {
                    (self.p.x, self.p.y) = (nu, nv);
                }
                b.paid = b.paid.checked_add(nu - u).ok_or(OVERFLOW)?;
                b.got += take;
                b.from_pool += take;
                continue;
            }
            let Some((p, g)) = best else { break };
            let take = left.min(g.r);
            // What the order is paid, rounded up.
            let inp = if d == 0 {
                math::quote_ceil(take, p)
            } else {
                math::all_base(take, p)
            }
            .ok_or(OVERFLOW)?;
            self.fill(g, p, take, inp)?;
            b.paid = b.paid.checked_add(inp).ok_or(OVERFLOW)?;
            b.got += take;
            b.fills.push((p, take, inp));
        }
        Ok(b)
    }

    /// The transfers of a purchase's fills: each level's row hands the
    /// pool's row the token owed, and the pool's row pays the orders (the
    /// row they are paid from).
    fn pay_fills(&mut self, d: usize, fills: &[(math::Price, u64, u64)]) -> R<()> {
        if fills.is_empty() {
            return Ok(());
        }
        let (td, tc) = self.pair(d);
        let side = if d == 0 { ASK } else { BID };
        let (pool, paid) = (self.pool_at(), self.paid_at());
        let leg = cover_leg(self.m.id);
        let mut pays = 0u64;
        for (p, take, inp) in fills {
            let level = self.level(side, p.rank());
            send(self.w, td, &level, &pool, *take, TERMS_POOL, &leg)?;
            pays = pays.checked_add(*inp).ok_or(OVERFLOW)?;
        }
        // THE POOL'S ROW PAYS THE ORDERS BEFORE THE COVERED HAVE HANDED
        // OVER, as far as it reaches. What it is short of it owes the row
        // the orders are paid from (`OwedRow.paid_due`), and pays first
        // out of every hand-over.
        let reaches = pays.min(self.w.look(tc, &pool).amount);
        send(self.w, tc, &pool, &paid, reaches, TERMS_PAID, &leg)?;
        if pays > reaches {
            let mut row = owed_row(self.w, self.m.id, tc);
            row.paid_due = row.paid_due.checked_add(pays - reaches).ok_or(OVERFLOW)?;
            write_owed(self.w, &row);
        }
        self.paid_touched = true;
        Ok(())
    }

    /// The price (the pool's, as the logarithm the clock keeps) a trade
    /// back that hands the pool the token a cover bought is held to now,
    /// while a cover's row stands: from `top` at `since` in a straight
    /// line to `low` at `since + chaseWindow`. None: no row, no window, or
    /// the row is older. (The model's `chase_now`.)
    pub(crate) fn chase_now(&mut self, d: usize) -> Option<i64> {
        let (td, _) = self.pair(d);
        let n = self.w.chase(self.m.id, td)?;
        let window = two::params_of(self.w, self.m.id).model().cover.chase_window;
        let age = self.now.saturating_sub(n.since);
        if window == 0 || age >= window {
            return None;
        }
        let fall = (n.top - n.low) as i128 * (window - age) as i128 / window as i128;
        Some(n.low + fall as i64)
    }

    /// A cover of the token `d` has just bought from the pool; `l0` was
    /// the pool's price before it and `l1` is its price now. The row is
    /// written only where the price moved away (up for base bought, down
    /// for quote bought); its top is the price before the cover, or the
    /// price still standing from an earlier cover where that is further
    /// from the pool's. Event 7. (The model's `chase_note`.)
    fn chase_note(&mut self, d: usize, l0: i64, l1: i64) {
        let window = two::params_of(self.w, self.m.id).model().cover.chase_window;
        if window == 0 {
            return;
        }
        if (d == 1 && l1 >= l0) || (d == 0 && l1 <= l0) {
            return;
        }
        let top = match self.chase_now(d) {
            Some(a) if d == 1 => a.max(l0),
            Some(a) => a.min(l0),
            None => l0,
        };
        let (td, _) = self.pair(d);
        let row = ChaseRow {
            market: self.m.id,
            token: td,
            top,
            low: l1,
            since: self.now,
        };
        self.w.put_chase(&row);
        self.w.emit(Event::ChaseChanged(row));
    }

    /// A cover has bought from the pool: the slow average goes with the
    /// pool's own move (event 8 says the clock's row again), and the
    /// no-chase row is noted. `before`: the pool before the purchase.
    fn cover_moved(&mut self, d: usize, before: (u64, u64)) -> R<()> {
        let after = (self.p.x, self.p.y);
        if after == before {
            return Ok(());
        }
        let (l0, l1) = (lq(before.0, before.1), lq(after.0, after.1));
        let mut c = self.w.clock(self.m.id).ok_or(two::NO_CLOCK)?;
        c.slow += (l1 - l0) << 16;
        self.w.put_clock(&c);
        self.w.emit(Event::ClockChanged(c));
        self.chase_note(d, l0, l1);
        Ok(())
    }

    /// The books of the token a cover sold: the fee and the charge to its
    /// fee pot; what rounding left to its debt row's `residual`, whole
    /// atoms. (The model's `cover_books`.)
    fn cover_books(
        &mut self,
        d: usize,
        fee: u64,
        charged: u64,
        collected: u64,
        sold: u64,
        dust: u64,
    ) -> R<()> {
        let (_, tc) = self.pair(d);
        let pot = self.pot(tc);
        *pot = pot
            .checked_add(fee)
            .and_then(|p| p.checked_add(charged))
            .ok_or(OVERFLOW)?;
        let left = collected.checked_sub(sold).ok_or(ALARM)?;
        let dc = self.debts().of(tc);
        dc.residual = dc
            .residual
            .checked_add(part2::fp(left) + part2::fp(dust))
            .ok_or(OVERFLOW)?;
        Ok(())
    }

    /// A PART OF EVERY POSITION ON THE NAMED STEPS OF ONE TOKEN, `num` of
    /// `GRAIN`, as ONE purchase at one price (the model's `cover_part`).
    /// Each step's row is written and no member's: the units the group
    /// keeps, the collateral left it after the purchase's cost and the
    /// charge, and THE FIGURE THE GROUP NOW STANDS AT, worked out from what
    /// is left (a hair down, so that every member's part rounds inside
    /// it). Each member is brought to date against that row at his own
    /// next act, or by the collection. The atoms set aside for rounding
    /// when each member was filed stay aside. `Err`: this part cannot be
    /// covered so (the state is to be thrown away; the caller covers the
    /// steps whole).
    pub(crate) fn cover_part(
        &mut self,
        d: usize,
        steps: &[i32],
        num: u64,
        cause: u8,
        at: u32,
    ) -> R<()> {
        let grain = model::GRAIN;
        if num >= grain {
            let mut sets: Sets = Default::default();
            sets[d] = steps.to_vec();
            return self.cover_whole(&sets, cause, at);
        }
        let id = self.m.id;
        let fee_ppm = self.m.fee_ppm;
        let pen_ppm = margin::params(self.w, id).penalty_ppm;
        let (td, tc) = self.pair(d);
        let (sd0, sh0) = {
            let db = self.debts().of(td);
            (db.sd, db.shares)
        };
        let stays = (grain - num) as u128;
        let mut parts = vec![];
        let mut want = 0u64;
        for &step in steps {
            let Some(st) = self.w.step(id, td, step) else {
                return Err(PART);
            };
            let old = ratio_at(Some(&st), step);
            // THE SPARE UNITS: each member's units are rounded UP when he
            // is brought to date, so the group keeps one unit a member but
            // one out of the cover (and what is still spare of an earlier
            // cover's, cut as the units are). Their sum then never passes
            // the group's units.
            let spare = mul_div(st.spare, stays, grain as u128);
            let top = (st.members as u128).saturating_sub(1).saturating_sub(spare);
            let covered = mul_div(st.units, num as u128, grain as u128).saturating_sub(top);
            if covered == 0 {
                return Err(PART);
            }
            let kept = Wide(st.kept).mul(wide(stays)).div_floor(wide(grain));
            if kept.bits() <= part2::KEPT_LEAST {
                return Err(PART);
            }
            let db = self.debts().of(td);
            let mut removed = mul_div_ceil(covered, sd0, sh0).min(db.sd);
            db.shares = db.shares.checked_sub(covered).ok_or(BOOKS)?;
            if db.shares == 0 {
                removed = db.sd;
            }
            db.sd -= removed;
            let debt = part2::ceil_atoms(removed);
            db.residual += part2::fp(debt) - removed;
            want = want.checked_add(debt).ok_or(OVERFLOW)?;
            parts.push(Part {
                step,
                keep: st.units - covered,
                st,
                old,
                kept,
                spare: spare + top,
                debt,
            });
        }
        let spot = (self.p.x, self.p.y);
        let b = self.buy_exact(d, want)?;
        if b.got < want {
            return Err(PART);
        }
        self.cover_moved(d, spot)?;
        let fee = model::fee_on(b.paid, fee_ppm);
        let sold = b.paid.checked_add(fee).ok_or(OVERFLOW)?;
        let (mut collected, mut charged, mut dust, mut accounts) = (0u64, 0u64, 0u64, 0u32);
        let mut owed = 0i128;
        let mut rows = vec![];
        for p in &parts {
            // Its part of what the purchase cost: the one price.
            let cost = mul_div_ceil(p.debt as u128, sold as u128, want as u128);
            let cost = u64::try_from(cost).map_err(|_| OVERFLOW)?;
            let pen = (cost as u128 * pen_ppm as u128).div_ceil(math::PPM) as u64;
            let n = p.st.members as u64;
            // What the group's members hold for certain: its count less the
            // atoms an earlier cover kept in it for their roundings (those
            // are the pool's now), and less the atoms set aside when each
            // member was filed, which are not spent and not counted.
            let (aside, more) = (p.st.allow, p.st.extra);
            let base = p.st.locked.saturating_sub(p.st.slack).saturating_sub(aside);
            if cost as u128 + pen as u128 + n as u128 >= base as u128 {
                return Err(PART);
            }
            let rest = base - cost - pen;
            if p.keep == 0 {
                return Err(PART);
            }
            let answers = p.keep.checked_add(more).ok_or(OVERFLOW)?;
            // The exact ratio of what is left, a hair down so that every
            // member's counted collateral rounds up inside it. In the
            // tested ladder's span its own figure (over 2^64 a unit);
            // under it, the finer one.
            let ratio = if p.step >= -part2::LADDER_TICKS {
                let whole = wide(((rest - n) as u128) << 64).div_floor(wide(answers));
                whole.shl(part2::FINE)
            } else {
                wide(rest - n)
                    .shl(64 + part2::FINE)
                    .div_floor(wide(answers))
            };
            if ratio < p.old {
                return Err(PART);
            }
            // THE MOST THE MEMBERS CAN BE LEFT WITH: each one's counted
            // collateral is rounded up, so their sum is at most that of
            // all the units and one atom a member but one. The rest is the
            // pool's at once, and what of the bound the members do not
            // take is the pool's when the last of them is brought to date.
            let locked = part2::counted(answers, ratio)
                .and_then(|c| c.checked_add(n - 1))
                .and_then(|c| c.checked_add(aside))
                .ok_or(OVERFLOW)?;
            dust += (rest + aside).checked_sub(locked).ok_or(OVERFLOW)?;
            // What an earlier cover kept in the group's count for its
            // members' roundings.
            dust += p.st.locked - base - aside;
            owed += p.st.locked as i128 - locked as i128;
            let mut st = p.st.clone();
            let was = Wide(st.kept);
            st.bought = Wide(st.bought).add(a_unit(p.debt, was, st.units)).0;
            st.charged = Wide(st.charged).add(a_unit(pen, was, st.units)).0;
            (st.units, st.locked, st.slack) = (p.keep, locked, n - 1);
            (st.kept, st.spare) = (p.kept.0, p.spare);
            st.ratio = limbs_of(ratio)?;
            (st.behind, st.covers, st.time) = (st.members, st.covers + 1, at);
            accounts += st.members;
            charged += pen;
            collected = collected.checked_add(cost).ok_or(OVERFLOW)?;
            rows.push(st);
        }
        self.owe(tc, owed);
        self.cover_books(d, fee, charged, collected, sold, dust)?;
        self.pay_fills(d, &b.fills)?;
        // The cover's number on the tape: the block's next, taken here.
        let seq = self.w.next_seq();
        for mut st in rows {
            st.seq = seq;
            self.w.put_step(&st);
        }
        if let Some(notes) = self.w.cover_notes() {
            notes.covers += 1;
        }
        let part_ppm = (num as u128 * math::PPM / grain as u128) as u32;
        self.w.emit(Event::CoverMade {
            market: id,
            token: td,
            cause,
            time: at,
            bought: want,
            sold,
            fee,
            charge: charged,
            from_pool: b.from_pool,
            crossed: 0,
            part_ppm: part_ppm.max(1),
            accounts,
            seq,
        });
        self.cover_taped(td, at, want, sold, seq);
        Ok(())
    }

    /// A COVER'S ROW ON THE TAPE: event 13's `token`, `time`, `bought`,
    /// `sold` and `seq` made the tape's row by the model's own function
    /// (`ex_model::tape::Row::of_cover`), and handed to the index service
    /// as one record of its own (`index::COVER`), counted with the
    /// market's records. No record where either amount is 0: the cover
    /// has its number and the tape no row of it.
    fn cover_taped(&mut self, token: u32, at: u32, bought: u64, sold: u64, seq: u64) {
        let row = ex_model::tape::Row::of_cover(self.m.base, token, at, bought, sold, seq, F);
        let Some(row) = row else {
            return;
        };
        self.p.handed += 1;
        self.w.index(crate::index::Record {
            kind: crate::index::COVER,
            px: crate::Px {
                m: row.px.m,
                x: row.px.x,
            },
            market: self.m.id,
            side: row.side,
            traded_base: row.base,
            traded_quote: row.quote,
            fee: 0,
            seq: row.seq,
            base: 0,
            quote: 0,
            shares: 0,
            time: row.time,
            sender: AccountNumber::new(0),
            line: crate::index::LINE_NONE,
            order: 0,
            pooled: None,
            loan: None,
        });
    }

    /// THE NAMED STEPS COVERED WHOLE (the model's `cover_whole`): one
    /// purchase a token; where both tokens are covered, the two covers pay
    /// each other first at the pool's price before them. Each step's row
    /// goes and ONE `ClosedRow` is written for its group; no member's row
    /// is read or written. `Err`: an alarm.
    pub(crate) fn cover_whole(&mut self, sets: &Sets, cause: u8, at: u32) -> R<()> {
        if sets[0].is_empty() && sets[1].is_empty() {
            return Ok(());
        }
        let id = self.m.id;
        let fee_ppm = self.m.fee_ppm;
        let pen_ppm = margin::params(self.w, id).penalty_ppm;
        let mut sides: [Vec<Whole>; 2] = [vec![], vec![]];
        let mut want = [0u64; 2];
        for d in 0..2 {
            let (td, _) = self.pair(d);
            let (sd0, sh0) = {
                let db = self.debts().of(td);
                (db.sd, db.shares)
            };
            let mut steps = sets[d].clone();
            steps.sort();
            for step in steps {
                let st = self.w.step(id, td, step).ok_or(BOOKS)?;
                self.w.del_step(&st);
                let db = self.debts().of(td);
                let mut removed = mul_div_ceil(st.units, sd0, sh0).min(db.sd);
                db.shares = db.shares.checked_sub(st.units).ok_or(BOOKS)?;
                if db.shares == 0 {
                    removed = db.sd;
                }
                db.sd -= removed;
                db.steps = db.steps.checked_sub(1).ok_or(BOOKS)?;
                let debt = part2::ceil_atoms(removed);
                db.residual += part2::fp(debt) - removed;
                want[d] = want[d].checked_add(debt).ok_or(OVERFLOW)?;
                sides[d].push(Whole { st, debt });
            }
        }
        // The two covers pay each other first, at the pool's price before them.
        let spot = [self.p.x, self.p.y];
        let mut cross = [0u64; 2];
        if want[0] > 0 && want[1] > 0 {
            let q_of_b = mul_div(want[0] as u128, spot[1] as u128, spot[0] as u128);
            if want[1] as u128 <= q_of_b {
                cross[1] = want[1];
                cross[0] = mul_div(want[1] as u128, spot[0] as u128, spot[1] as u128) as u64;
            } else {
                cross[0] = want[0];
                cross[1] = q_of_b as u64;
            }
        }
        let mut sold = [0u64; 2];
        let mut fees = [0u64; 2];
        let mut bought: [Bought; 2] = Default::default();
        for d in [1usize, 0] {
            if want[d] == 0 {
                continue;
            }
            let before = (self.p.x, self.p.y);
            let b = self.buy_exact(d, want[d] - cross[d])?;
            self.cover_moved(d, before)?;
            fees[d] = model::fee_on(b.paid, fee_ppm);
            let all = b.paid as u128 + cross[1 - d] as u128 + fees[d] as u128;
            sold[d] = u64::try_from(all).map_err(|_| OVERFLOW)?;
            if want[d] - cross[d] > b.got {
                return Err(model::text::UNSUPPLIED);
            }
            bought[d] = b;
        }
        for d in 0..2 {
            if sides[d].is_empty() {
                continue;
            }
            let (td, tc) = self.pair(d);
            let (mut collected, mut charged, mut dust, mut accounts) = (0u64, 0u64, 0u64, 0u32);
            let mut owed = 0i128;
            // The cover's number on the tape: the block's next, taken here.
            let seq = self.w.next_seq();
            for lv in &sides[d] {
                let st = &lv.st;
                // Its part of what the purchase cost: the one price.
                let cost = mul_div_ceil(lv.debt as u128, sold[d] as u128, want[d] as u128);
                let cost = u64::try_from(cost).map_err(|_| OVERFLOW)?;
                // What the group's members hold for certain.
                let base = st.locked.saturating_sub(st.slack);
                let pay = cost.min(base);
                let pen = (cost as u128 * pen_ppm as u128).div_ceil(math::PPM) as u64;
                let pen = pen.min(base - pay);
                if cost > pay {
                    return Err(model::text::SHORT);
                }
                // THE GROUP IS CLOSED: one record, whatever its members.
                // Each keeps his part of `surplus` when he hands over;
                // what their roundings leave of it is the pool's when the
                // last of them has.
                let surplus = base - pay - pen;
                dust += st.locked - base;
                owed += st.locked as i128 - surplus as i128;
                let kept = Wide(st.kept);
                self.w.put_closed(&ClosedRow {
                    market: id,
                    token: td,
                    rung: st.rung,
                    round: st.round,
                    all: st.units,
                    units: st.units,
                    kept: st.kept,
                    surplus,
                    left: surplus,
                    members: st.members,
                    covers: st.covers + 1,
                    seq,
                    time: at,
                    bought: Wide(st.bought).add(a_unit(lv.debt, kept, st.units)).0,
                    charged: Wide(st.charged).add(a_unit(pen, kept, st.units)).0,
                });
                accounts += st.members;
                charged += pen;
                collected = collected.checked_add(cost).ok_or(OVERFLOW)?;
            }
            self.owe(tc, owed);
            self.cover_books(d, fees[d], charged, collected, sold[d], dust)?;
            self.pay_fills(d, &bought[d].fills)?;
            if let Some(notes) = self.w.cover_notes() {
                notes.covers += 1;
            }
            self.w.emit(Event::CoverMade {
                market: id,
                token: td,
                cause,
                time: at,
                bought: bought[d].got + cross[d],
                sold: sold[d],
                fee: fees[d],
                charge: charged,
                from_pool: bought[d].from_pool,
                crossed: cross[d],
                part_ppm: 0,
                accounts,
                seq,
            });
            self.cover_taped(td, at, bought[d].got + cross[d], sold[d], seq);
        }
        Ok(())
    }
}

/// THE BOUNDED COLLECTION (the model's `collect`): every action that names
/// a market hands over for at most `sweep` positions of it that a cover
/// has touched and nobody has brought to date ([`late`]: the groups
/// covered whole first), whoever they belong to, before its own effect.
/// All the action's covers and its own effect share the one count.
pub fn collect<U: World>(w: &mut Trial<U>, market: u32) -> R<()> {
    let most = two::params_of(w, market).model().cover.sweep;
    if w.notes().swept >= most || late(w, market).is_none() {
        return Ok(());
    }
    let mut act = Act::new(w, market)?;
    loop {
        let swept = act.w.notes().swept;
        if swept >= most {
            break;
        }
        let Some(who) = late(act.w, market) else {
            break;
        };
        act.w.notes().swept += 1;
        if !act.hand_over(who)? {
            break;
        }
    }
    act.done()
}

/// THE MOST positions one action hands over for (`collectMost`).
fn collect_most<W: World>(w: &mut W, market: u32) -> u32 {
    two::params_of(w, market).model().cover.collect_most
}

/// Hand-overs in the collection's own order ([`late`]) as far as the most
/// one action may make, whatever any payment needs (the model's
/// `collect_to_the_most`). For an action accepted as a collection only
/// ([`at_the_limit`]) and for the read [`payable`]: no action that is done
/// collects more than its own payment needs.
fn collect_to_the_most<U: World>(w: &mut Trial<U>, market: u32) -> R<()> {
    let most = collect_most(w, market);
    if w.notes().swept >= most || late(w, market).is_none() {
        return Ok(());
    }
    let mut act = Act::new(w, market)?;
    while act.w.notes().swept < most {
        let Some(who) = late(act.w, market) else {
            break;
        };
        act.w.notes().swept += 1;
        if !act.hand_over(who)? {
            break;
        }
    }
    act.done()
}

/// WHAT AN ACTION AT THE MOST SAYS, its row still short (ONE PLACE; the
/// model's `at_the_most`): what was asked is not done in this action. (But
/// a claim, which is paid as far as its row reaches and keeps what it
/// collected: [`Act::claim_pays`].) With `TOO_LARGE` where the pool's row
/// holds something after the hand-overs, so that a smaller payment goes;
/// else with `COLLECTING`: the row holds nothing, or it is the row the
/// orders are paid from, whose payments have no smaller size. WHAT BECOMES
/// OF THE ACTION is [`at_the_limit`]'s: a collection only, or with nobody
/// to hand over for a refusal with this text.
fn at_the_most<W: World>(w: &mut W, pool: bool, row: &Address, token: u32) -> R<()> {
    if pool && w.look(token, row).amount > 0 {
        return Err(model::text::TOO_LARGE);
    }
    Err(model::text::COLLECTING)
}

/// WHAT AN ACTION THAT NAMES A MARKET DID (settled 25 Dec): what was
/// asked, with what its rules answer; or, at the most it may collect, A
/// COLLECTION ONLY, with how many positions it handed over for (at least
/// one). Two shapes, so that no caller takes the second for the first.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Did<T> {
    Done(T),
    Collected(u32),
}

impl<T> Did<T> {
    /// What was answered, where what was asked was done.
    pub fn done(self) -> Option<T> {
        match self {
            Did::Done(answer) => Some(answer),
            Did::Collected(_) => None,
        }
    }

    pub fn map<V>(self, f: impl FnOnce(T) -> V) -> Did<V> {
        match self {
            Did::Done(answer) => Did::Done(f(answer)),
            Did::Collected(n) => Did::Collected(n),
        }
    }
}

/// AN ACTION AT THE MOST IT MAY COLLECT, its row still short (the model's
/// `Run::at_the_limit`; ONE PLACE, for every action that names a market
/// but a claim and a move, [`done_or_refused`]; a cancel and a pool exit
/// among them): IT IS ACCEPTED AS A
/// COLLECTION ONLY. `stood`: the action as the books stood before its
/// collection and its own effect, the market's clock step made (a cancel
/// makes none of its own). `said`: what the action was refused with;
/// anything but the limit's two texts stays the refusal it was.
///
/// KEPT: the clock step, and the collection's hand-overs in its own order
/// ([`late`]) as far as the most one action may make. NOT KEPT: anything
/// of what was asked, nor the covers only the asked effect would have made
/// due. ITS COST is one more collection of at most `collectMost`
/// hand-overs, on the copy taken before the first.
///
/// NOBODY TO HAND OVER FOR as the books stood (or the market collects
/// nothing): there is nothing to keep, and the action is refused whole
/// with what it said. So `Collected` always says at least one.
fn at_the_limit<'a, U: World, T>(
    w: &mut Trial<'a, U>,
    stood: Trial<'a, U>,
    market: u32,
    said: &'static str,
) -> R<Did<T>> {
    if said != model::text::TOO_LARGE && said != model::text::COLLECTING {
        return Err(said);
    }
    let tried = core::mem::replace(w, stood);
    w.learn(tried);
    collect(w, market)?;
    collect_to_the_most(w, market)?;
    match w.notes().handed {
        0 => Err(said),
        handed => Ok(Did::Collected(handed)),
    }
}

impl<W: World> Act<'_, W> {
    /// BEFORE A PAYMENT OF THE ACTION'S OWN from the pool's row (`pool`) or
    /// from the row the orders are paid from (the model's `short`; never a
    /// cover's own transfer, which asks for no more than is there). `Ok`:
    /// the transfer is tried. The row holds less than `amount` and covered
    /// borrowers who owe it are behind: the copy this effect is tried on
    /// notes what is missing and answers `SHORT_ROW`, and [`collected`]
    /// hands over for as many as bring it; at the most one action may
    /// collect, [`at_the_most`]. The pool's row cannot pay what it has
    /// lent: at once where all that the covered owe it would not bring it
    /// this much.
    ///
    /// WHAT IT READS: the token's debt row (in hand, or one row by its
    /// key) and the row of what the covered have not handed over (one row
    /// by its key); the paying row and the first position behind only
    /// where one of the two says something is lent or owed.
    pub(crate) fn row_pays(&mut self, pool: bool, token: u32, amount: u64) -> R<()> {
        if !self.margin_open || amount == 0 || self.dry {
            return Ok(());
        }
        let id = self.m.id;
        let lent = pool
            && match &mut self.debts {
                Some(d) => margin::lent(d.of(token)),
                None => self.w.debt(id, token).as_ref().map_or(0, margin::lent),
            } > 0;
        let owed = owed_row(self.w, id, token);
        let due = owed.paid_due as i128;
        // What the hand-overs still to come bring this row: the pool's row
        // all that the covered owe it, less what it owes the orders' row,
        // which every hand-over pays first; the orders' row what the
        // pool's row owes it.
        let comes = if pool { owed.owed - due } else { due };
        if !lent && comes <= 0 {
            return Ok(());
        }
        let from = if pool { self.pool_at() } else { self.paid_at() };
        let holds = self.w.look(token, &from).amount;
        if holds >= amount {
            return Ok(());
        }
        let missing = amount - holds;
        if comes <= 0 || late(self.w, id).is_none() {
            // Nobody owes this row anything: the pool's row cannot pay
            // what it has lent.
            return match lent {
                true => Err(part2::text::LENT_OUT),
                false => Ok(()),
            };
        }
        // AT ONCE, and nothing collected: all that the covered owe the row
        // would not bring it this much, because the rest is lent.
        if lent && missing as i128 > comes {
            return Err(part2::text::LENT_OUT);
        }
        let most = collect_most(self.w, id);
        let notes = self.w.cover_notes().ok_or(ALARM)?;
        if notes.swept >= most {
            return at_the_most(self.w, pool, &from, token);
        }
        notes.short = Some(Short {
            pool,
            row: from,
            token,
            missing,
            claim: false,
        });
        Err(model::text::SHORT_ROW)
    }

    /// WHAT A CLAIM IS PAID NOW of the `claimable` its order may claim of
    /// `token` (the model's `claim_pays`): all of it where the row the
    /// orders are paid from holds it. Where it does not and covered
    /// borrowers who owe that row are behind, the claim's action collects
    /// what is missing, as any payment; and at the most one action may
    /// collect, the row still short, the claim is paid what the row holds.
    /// It keeps what it collected, and the rest stays claimable on the
    /// order. Never refused whole for this.
    pub(crate) fn claim_pays(&mut self, token: u32, claimable: u64) -> R<u64> {
        if !self.margin_open || claimable == 0 || self.dry {
            return Ok(claimable);
        }
        let id = self.m.id;
        if owed_row(self.w, id, token).paid_due == 0 {
            return Ok(claimable);
        }
        let row = self.paid_at();
        let holds = self.w.look(token, &row).amount;
        if holds >= claimable || late(self.w, id).is_none() {
            // (Nobody owes the row what it is short of: the transfer is
            // tried.)
            return Ok(claimable);
        }
        let most = collect_most(self.w, id);
        let notes = self.w.cover_notes().ok_or(ALARM)?;
        if notes.swept < most {
            notes.short = Some(Short {
                pool: false,
                row,
                token,
                missing: claimable - holds,
                claim: true,
            });
            return Err(model::text::SHORT_ROW);
        }
        // (Nothing collected and nothing to pay: the action would do
        // nothing at all. Only where the market collects nothing.)
        if holds == 0 && notes.swept == 0 {
            return Err(model::text::COLLECTING);
        }
        Ok(holds)
    }
}

/// THE COLLECTION FOR A PAYMENT (the model's `collect_enough`): hand-overs,
/// in the collection's own order ([`late`]), until `short.row` holds
/// `short.missing` more than it does; only as many as that. At most
/// `collectMost` in the action, the hand-overs its collection has made
/// already among them. Nobody is left behind and the row is still short:
/// `Ok`, and the next try of the effect says why.
fn collect_enough<U: World>(w: &mut Trial<U>, market: u32, short: &Short) -> R<()> {
    let most = collect_most(w, market);
    let holds = w.look(short.token, &short.row).amount;
    let enough = holds.checked_add(short.missing).ok_or(OVERFLOW)?;
    let mut act = Act::new(w, market)?;
    while act.w.look(short.token, &short.row).amount < enough {
        if act.w.notes().swept >= most {
            // (A claim is paid as far as its row reaches: `claim_pays`.)
            if !short.claim {
                return at_the_most(act.w, short.pool, &short.row, short.token);
            }
            break;
        }
        let Some(who) = late(act.w, market) else {
            break;
        };
        act.w.notes().swept += 1;
        if !act.hand_over(who)? {
            return Err(ALARM);
        }
    }
    act.done()
}

/// THE COLLECTION, THEN THE EFFECT (the model's `collected`): the
/// collection of every action first ([`collect`]). Then `after`, what the
/// action does next, is TRIED ON A COPY: where a payment of it asks the
/// pool's row, or the row the orders are paid from, for more than it holds
/// while covered borrowers are behind ([`Act::row_pays`]), the copy is
/// dropped, the collection hands over for as many more as bring the row
/// what was missing ([`collect_enough`]: at most `collectMost` in the
/// action), and `after` is tried again. So the action's own transfers all
/// come after the hand-overs.
fn collected<U: World, T>(
    w: &mut Trial<U>,
    market: u32,
    after: &dyn Fn(&mut Trial<U>) -> R<T>,
) -> R<T> {
    collect(w, market)?;
    loop {
        let mut trial = w.clone();
        trial.notes().short = None;
        match after(&mut trial) {
            Ok(answer) => {
                *w = trial;
                return Ok(answer);
            }
            Err(said) => {
                let short = trial.notes().short.take();
                w.learn(trial);
                match short {
                    Some(short) if said == model::text::SHORT_ROW => {
                        collect_enough(w, market, &short)?
                    }
                    _ => return Err(said),
                }
            }
        }
    }
}

/// The named steps covered whole, as one act of its own. `at`: the moment
/// the cover is of (now; or the moment inside a gap that interest brought
/// the steps to their line).
fn cover_whole<U: World>(w: &mut Trial<U>, market: u32, sets: &Sets, cause: u8, at: u32) -> R<()> {
    let mut act = Act::new(w, market)?;
    act.cover_whole(sets, cause, at)?;
    act.done()
}

/// `x` of `GRAIN` of every position on the named steps covered, as one act
/// of its own: the base owed first, then the quote (the model's
/// `cover_frac`). `Err`: not so (the copy it was tried on is dropped).
fn cover_frac<U: World>(
    w: &mut Trial<U>,
    market: u32,
    sets: &Sets,
    x: u64,
    cause: u8,
    at: u32,
) -> R<()> {
    let mut act = Act::new(w, market)?;
    for d in 0..2 {
        if !sets[d].is_empty() {
            act.cover_part(d, &sets[d], x, cause, at)?;
        }
    }
    act.done()
}

/// A COVER BUYS AT LEAST `coverMin` ATOMS, or all (the model's `least`):
/// the part `x` of `GRAIN`, raised to the part of what the named steps owe
/// that `coverMin` is.
fn least<U: World>(w: &mut Trial<U>, m: &MarketRow, sets: &Sets, x: u64) -> u64 {
    let grain = model::GRAIN as u128;
    let mut debt = 0u128;
    for d in 0..2 {
        let td = if d == 0 { m.base } else { m.quote };
        let Some(db) = w.debt(m.id, td) else {
            continue;
        };
        for step in &sets[d] {
            if let Some(st) = w.step(m.id, td, *step) {
                debt += part2::owed(st.units, db.sd, db.shares) as u128;
            }
        }
    }
    if debt == 0 {
        return model::GRAIN;
    }
    let min = two::params_of(w, m.id).model().cover.cover_min as u128;
    x.max((min * grain).div_ceil(debt).min(grain) as u64)
}

/// `after` RUNS WITH THE COVERS IT MAKES NECESSARY MADE FIRST, from the
/// state as it stood (the model's `covers` and `covers_first`): `after`
/// is tried on a copy; the steps it leaves past their line that stood
/// before it are covered on the state without it; and it is tried again,
/// until a try leaves nothing to cover. That try is the action. `Err`:
/// `after` was refused, or it leaves a step of its own making past the
/// line; or an alarm.
fn covers<U: World, T>(
    w: &mut Trial<U>,
    market: u32,
    cause: u8,
    after: &dyn Fn(&mut Trial<U>) -> R<T>,
) -> R<T> {
    let m = w.market(market).ok_or(NO_MARKET)?;
    let rounds = 2 * margin::params(w, market).steps_max + model::ROUNDS_MORE;
    let at = w.now();
    for round in 0..rounds {
        let mut trial = w.clone();
        // (The collection, before the action's own effect: of what the
        // covers made so far have left to hand over, too.)
        let answer = collected(&mut trial, market, after)?;
        let failing = failing(&mut trial, market)?;
        let mut sets: Sets = Default::default();
        for (d, step) in &failing {
            let td = if *d == 0 { m.base } else { m.quote };
            if w.step(market, td, *step).is_some() {
                sets[*d].push(*step);
            }
        }
        if sets[0].is_empty() && sets[1].is_empty() {
            if !failing.is_empty() {
                return Err(part2::text::PAST_LINE);
            }
            *w = trial;
            return Ok(answer);
        }
        w.learn(trial);
        // THE LEAST PART THAT BRINGS THE STEPS BACK INSIDE THEIR LINE is
        // covered where a part can be (while more than a few rounds are
        // left): found by halving, each try on a copy that is dropped: the
        // part covered, then the action, then the line. Else the steps
        // are covered whole.
        if round + model::ROUNDS_WHOLE < rounds {
            let grain = model::GRAIN;
            let tried = std::cell::RefCell::new(&mut *w);
            let test = |x: u64| {
                let mut w = tried.borrow_mut();
                let mut t = w.clone();
                let holds = cover_frac(&mut t, market, &sets, x, cause, at).is_ok()
                    && collected(&mut t, market, after).is_ok()
                    && self::failing(&mut t, market)
                        .is_ok_and(|bad| !bad.iter().any(|(d, j)| sets[*d].contains(j)));
                w.learn(t);
                holds
            };
            let mut part = None;
            if test(grain - 1) {
                part = Some(model::least_fraction(&|x| x == grain || test(x)));
            }
            if let Some(x) = part {
                let x = least(w, &m, &sets, x);
                let mut t = w.clone();
                if x < grain && cover_frac(&mut t, market, &sets, x, cause, at).is_ok() {
                    *w = t;
                    continue;
                }
            }
        }
        cover_whole(w, market, &sets, cause, at)?;
    }
    collected(w, market, after)
}

/// Interest for `secs` seconds on one token's debt (the model's `accrue`).
fn accrue(db: &mut DebtRow, secs: u32) -> R<()> {
    if db.sd == 0 || secs == 0 {
        return Ok(());
    }
    let charged = part2::interest(db.sd, db.rate, secs, F);
    db.sd = db.sd.checked_add(charged).ok_or(OVERFLOW)?;
    db.earned = db.earned.checked_add(charged).ok_or(OVERFLOW)?;
    db.time += secs;
    Ok(())
}

/// Interest for `secs` seconds on a market's debt of the tokens named,
/// written and said (event 11) where it changed a row.
fn accrue_rows<W: World>(w: &mut W, m: &MarketRow, tokens: &[u32], secs: u32) -> R<()> {
    for token in tokens {
        let Some(mut db) = w.debt(m.id, *token) else {
            continue;
        };
        let was = db.clone();
        accrue(&mut db, secs)?;
        if db != was {
            w.put_debt(&db);
            w.emit(Event::DebtChanged(db));
        }
    }
    Ok(())
}

/// The steps of one token past the line `secs` on, nothing else having
/// changed (the model's `triggered`).
fn triggered<W: World>(w: &mut W, m: &MarketRow, d: usize, secs: u32) -> Vec<i32> {
    let token = if d == 0 { m.base } else { m.quote };
    let Some(db) = w.debt(m.id, token).filter(|x| x.shares > 0) else {
        return vec![];
    };
    let (Some(p), Some(clock)) = (w.pool(m.id), w.clock(m.id)) else {
        return vec![];
    };
    let more = part2::interest(db.sd, db.rate, secs, F);
    failing_side(w, m, p.k, clock.slow, d, more)
}

/// INTEREST OVER THE GAP SINCE IT WAS LAST CHARGED, IN VIRTUAL TIME (the
/// model's `gap`): it runs to the moment the first step comes to its line,
/// that step is covered THERE for the least that holds to the gap's end
/// ([`gap_cover`]), and the rest go on from that moment. The moment is
/// found by halving the seconds left, each try a walk of the token's steps
/// (at most `stepsMax` rows, read once). At most `4 * stepsMax` and a few
/// covers in part; past that a step is covered whole.
fn gap<U: World>(w: &mut Trial<U>, market: u32) -> R<()> {
    let m = w.market(market).ok_or(NO_MARKET)?;
    let now = w.now();
    let both = [m.base, m.quote];
    let rows = both.iter().filter_map(|t| w.debt(market, *t));
    let waited = rows
        .filter(|d| d.sd > 0)
        .map(|d| now.saturating_sub(d.time));
    let mut left = waited.max().unwrap_or(0);
    let most = 4 * margin::params(w, market).steps_max + model::ROUNDS_MORE;
    let mut rounds = 0u32;
    loop {
        let mut first: Option<(u32, usize, Vec<i32>)> = None;
        for d in 0..2 {
            if triggered(w, &m, d, left).is_empty() {
                continue;
            }
            let (mut lo, mut hi) = (0, left);
            if !triggered(w, &m, d, 0).is_empty() {
                hi = 0;
            }
            while lo + 1 < hi {
                let mid = lo + (hi - lo) / 2;
                if triggered(w, &m, d, mid).is_empty() {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            if first.as_ref().is_none_or(|f| hi < f.0) {
                first = Some((hi, d, triggered(w, &m, d, hi)));
            }
        }
        let Some((secs, d, steps)) = first else {
            break;
        };
        accrue_rows(w, &m, &both, secs)?;
        left -= secs;
        rounds += 1;
        gap_cover(w, &m, d, &steps, left, rounds > most)?;
    }
    accrue_rows(w, &m, &both, left)
}

/// A COVER AT A MOMENT INSIDE THE GAP (the model's `gap_cover`): the least
/// part that holds to the END of the gap, else the whole steps. `left`:
/// the seconds from that moment to now.
fn gap_cover<U: World>(
    w: &mut Trial<U>,
    m: &MarketRow,
    d: usize,
    steps: &[i32],
    left: u32,
    whole: bool,
) -> R<()> {
    let mut sets: Sets = Default::default();
    sets[d] = steps.to_vec();
    let at = w.now() - left;
    let token = if d == 0 { m.base } else { m.quote };
    if !whole {
        let grain = model::GRAIN;
        let tried = std::cell::RefCell::new(&mut *w);
        let holds = |x: u64| {
            let mut w = tried.borrow_mut();
            let mut t = w.clone();
            let stands = cover_frac(&mut t, m.id, &sets, x, model::INTEREST, at).is_ok()
                && accrue_rows(&mut t, m, &[token], left).is_ok()
                && !triggered(&mut t, m, d, 0).iter().any(|j| steps.contains(j));
            w.learn(t);
            stands
        };
        let mut part = None;
        if holds(grain - 1) {
            part = Some(model::least_fraction(&|x| x == grain || holds(x)));
        }
        if let Some(x) = part {
            let x = least(w, m, &sets, x);
            let mut t = w.clone();
            if x < grain && cover_frac(&mut t, m.id, &sets, x, model::INTEREST, at).is_ok() {
                *w = t;
                return Ok(());
            }
        }
    }
    cover_whole(w, m.id, &sets, model::INTEREST, at)
}

/// THE MARKET'S CLOCK STEP WITH THE COVERS TIME HAS MADE DUE (the model's
/// `clock_step`): where the clock moves (once a market and block time),
/// the average first; then interest over the gap, a step it brought to
/// its line covered at that moment ([`gap`]); then the rate's periods,
/// from the pool as it then stands; then the steps past their line at the
/// new average are covered.
fn clock_covers<U: World>(w: &mut Trial<U>, market: u32) -> R<()> {
    let p = w.pool(market).ok_or(NO_MARKET)?;
    let now = w.now();
    if !two::clock_step(w, &p, now)? {
        return Ok(());
    }
    gap(w, market)?;
    margin::rates_step(w, market)?;
    covers(w, market, model::CLOCK, &|_| Ok(()))
}

/// Event 10 of an action, in ONE place (the model says a position by
/// comparing what stood before the action with what stands after it): for
/// each account the action handed over for and said so, in that order,
/// then for the sender, where the account's position, one of its two
/// margin rows of the market, or the figure a cover wrote on the group it
/// stands in is not what it was BEFORE the action. What was before is
/// what the chain has under the copy the action ran on: a few reads by
/// their keys an account, most of them made by the action already; a
/// margin row the action neither looked at nor moved is not asked for.
fn positions_said<U: World>(w: &mut Trial<U>, market: u32) {
    let Some(m) = w.market(market) else {
        return;
    };
    let (ex, sender) = (w.ex(), w.sender());
    let mut accounts = w.notes().covered.clone();
    if !accounts.contains(&sender) {
        accounts.push(sender);
    }
    for who in accounts {
        let row = margin_row(ex, who, market);
        let (p0, p1) = (w.position_before(who, market), w.position(who, market));
        // The figure a cover wrote on the group the position stands in
        // (0: none; a group covered whole has no figure).
        let r0 = p0.as_ref().and_then(|p| {
            let st = w.step_before(market, p.token, p.step);
            st.filter(|s| s.round == p.round)
        });
        let r1 = p1.as_ref().and_then(|p| {
            let st = w.step(market, p.token, p.step);
            st.filter(|s| s.round == p.round)
        });
        let (r0, r1) = (
            r0.map_or([0; 4], |s| s.ratio),
            r1.map_or([0; 4], |s| s.ratio),
        );
        let moved = [m.base, m.quote].map(|token| w.held_moved(token, &row));
        let rows_same = moved.iter().all(|h| h.is_none_or(|(was, is)| was == is));
        if p0 == p1 && rows_same && r0 == r1 {
            continue;
        }
        let held = [m.base, m.quote].map(|token| w.look(token, &row).amount);
        w.emit(Event::PositionChanged {
            account: who,
            market,
            held,
            pos: p1,
            ratio: r1,
        });
    }
}

/// How an action that names a market makes its covers, where it may be
/// accepted as a collection only ([`covered`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// Every such action but an order's cancel.
    Action,
    /// An order's cancel. `own_margin`: the order is the sender's own
    /// margin order.
    Cancel { own_margin: bool },
}

/// Whether an action that names `market` makes covers there: margin is
/// open, and the market is there with its clock.
fn makes_covers<U: World>(w: &mut Trial<U>, market: u32) -> bool {
    let there = w.market(market).is_some() && w.clock(market).is_some();
    two::is_open(w, two::part::MARGIN) && there
}

/// AN ACTION THAT NAMES A MARKET AND IS NEVER A COLLECTION ONLY, with its
/// covers: DONE, OR REFUSED, by its type (it answers what `after` answers,
/// and no [`Did`]). The market's clock step with the covers time has made
/// due, then the covers its own effect would make due, then the effect:
/// as [`covered`] does, but that [`at_the_limit`] is not asked, and its
/// refusal stays a refusal. Two actions go this way:
///
/// - AN ORDER'S CLAIM: it is paid as far as its row reaches and keeps what
///   it collected ([`Act::claim_pays`]).
/// - A MOVE into or out of a margin account (settled 25 Dec): it pays
///   between its sender's own rows, never from the pool's; and it may
///   stand in ONE transaction beside its sender's own transfer (a deposit
///   moved on, a withdrawal from margin), which must not go alone. That
///   transaction is all or nothing.
pub fn done_or_refused<U: World, T>(
    w: &mut Trial<U>,
    market: u32,
    after: &dyn Fn(&mut Trial<U>) -> R<T>,
) -> R<T> {
    if !makes_covers(w, market) {
        return after(w);
    }
    clock_covers(w, market)?;
    let answer = covers(w, market, model::ACTION, after)?;
    positions_said(w, market);
    Ok(answer)
}

/// AN ACTION THAT NAMES A MARKET, WITH ITS COVERS (the model's `act`):
/// the market's clock step first, with the covers time has made due; then
/// the covers the action's own effect would make due are made BEFORE that
/// effect, from the state as it stood. AN ORDER'S CANCEL makes no cover of
/// its own (nothing but the sender's own position can be past its line
/// after one, and then it is refused); it collects as every action does.
/// The cancel of the sender's own margin order makes the market's clock
/// step as its own effect begins, after the collection, with the covers
/// time has made due; any other cancel makes no clock step. `after`: the
/// action's own effect. Where margin is not open, or the market is not
/// there, `after` alone.
///
/// AT THE MOST IT MAY COLLECT, its row still short, the action is accepted
/// AS A COLLECTION ONLY ([`at_the_limit`], [`Did::Collected`]): the copy
/// goes back to where the books stood (after the clock step; before the
/// collection, for a cancel) and hands over as far as the most. (A claim
/// and a move are never at the limit: [`done_or_refused`].)
pub fn covered<U: World, T>(
    w: &mut Trial<U>,
    market: u32,
    kind: Kind,
    after: &dyn Fn(&mut Trial<U>) -> R<T>,
) -> R<Did<T>> {
    if !makes_covers(w, market) {
        return after(w).map(Did::Done);
    }
    let did = match kind {
        Kind::Cancel { own_margin } => {
            let stood = w.clone();
            let tried = collected(w, market, &|w| {
                if own_margin {
                    clock_covers(w, market)?;
                }
                after(w)
            });
            match tried {
                Ok(answer) => {
                    if !failing(w, market)?.is_empty() {
                        return Err(part2::text::PAST_LINE);
                    }
                    Did::Done(answer)
                }
                Err(said) => at_the_limit(w, stood, market, said)?,
            }
        }
        Kind::Action => {
            clock_covers(w, market)?;
            let stood = w.clone();
            match covers(w, market, model::ACTION, after) {
                Ok(answer) => Did::Done(answer),
                Err(said) => at_the_limit(w, stood, market, said)?,
            }
        }
    };
    positions_said(w, market);
    Ok(did)
}

// ===== a trader's own actions ================================================
//
// `take`, `placeLimit`, the three moves, a cancel and a claim, EACH AS ITS
// ACTION RUNS IT on the copy it is tried on: with the market's clock step
// and its covers ([`covered`]; a move and a claim: [`done_or_refused`]).
// The service's actions call these and write
// the copy out; the read [`cover_line_after`] calls the same ones on a copy
// it drops. One code path: what the read tries is what the action does.

/// Rule 9, `take`, with its covers.
pub fn take<U: World>(
    w: &mut Trial<U>,
    market: u32,
    mode: u8,
    side: u8,
    amount: u64,
    worst: math::Ratio,
    at_least: u64,
) -> R<Did<crate::rules::TakeOut>> {
    let after =
        |w: &mut Trial<U>| crate::rules::take(w, market, mode, side, amount, worst, at_least);
    covered(w, market, Kind::Action, &after)
}

/// Rule 6, `placeLimit`, with its covers.
pub fn place_limit<U: World>(
    w: &mut Trial<U>,
    o: &crate::rules::OrderIn,
) -> R<Did<crate::rules::PlaceOut>> {
    let after = |w: &mut Trial<U>| crate::rules::place_limit(w, o);
    covered(w, o.market, Kind::Action, &after)
}

/// `toMargin`, `toSpot`, with their covers. NEVER A COLLECTION ONLY: done,
/// or refused ([`done_or_refused`]).
pub fn moved<U: World>(
    w: &mut Trial<U>,
    which: margin::Move,
    market: u32,
    token: u32,
    amount: u64,
) -> R<()> {
    let after = |w: &mut Trial<U>| margin::moved(w, which, market, token, amount);
    done_or_refused(w, market, &after)
}

/// The cancel or the claim of an order, in the order's market. A cancel
/// makes no cover of its own, and makes the market's clock step only where
/// the order is the sender's own margin order ([`covered`]). A claim is
/// always `Did::Done` ([`done_or_refused`]).
pub fn settled<U: World>(w: &mut Trial<U>, order: u64, claim: bool) -> R<Did<()>> {
    let after = |w: &mut Trial<U>| crate::rules::cancel_or_claim(w, order, claim);
    match w.order(order) {
        Some(o) if claim => done_or_refused(w, o.market, &after).map(Did::Done),
        Some(o) => {
            let own_margin = o.kind >= margin::KIND_ORDER && o.owner == w.sender();
            covered(w, o.market, Kind::Cancel { own_margin }, &after)
        }
        None => after(w).map(Did::Done),
    }
}

// ===== the reads =============================================================

/// What the read `coverLine` answers, and what `coverLineAfter` answers of
/// an action that would not be refused (the model's own records).
pub use ex_model::cover::{CoverLine, LineAfter};

/// What a read that quotes a trade says where the trade would be a
/// collection only: the limit's own text. (No such read reaches it: a dry
/// run pays nothing and is never at the limit, [`Act::row_pays`].)
pub const COLLECTS_ONLY: &str = model::text::COLLECTING;

/// THE READ `payable` (the model's `Payable`): what the pool's row of one
/// token can pay out, atoms.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Payable {
    /// What the row holds.
    pub holds: u64,
    /// THE MOST ONE ACTION CAN HAVE IT PAY RIGHT NOW: what it holds after
    /// the hand-overs one action may make (`collectMost`, in the
    /// collection's order; every hand-over pays the orders' row first). An
    /// action that needs more of the row is refused; one that needs no
    /// more goes, and collects only as many as it needs. As of the state
    /// read: a cover the action itself makes first changes it.
    pub now: u64,
    /// What it holds ONCE EVERYBODY HAS HANDED OVER, the orders' row paid:
    /// `holds` and what the covered owe the row, less what the row owes
    /// the orders' row. A payment over this the pool cannot make whoever
    /// hands over: the rest is lent.
    pub once_all: u64,
}

/// THE READ `payable(market, token)` (the model's `Model::payable`): how
/// much of `token` the pool's row of `market` can pay out, so that a form
/// turns its button off, with the reason, before the press. Nothing is
/// written: `now` is read off a copy that is dropped.
///
/// WHAT IT READS, each by its key, nothing scanned: `holds`, one look at
/// the pool's row; `once_all`, that and the one row of what the covered
/// have not handed over; `now`, the collection of one action ([`collect`],
/// then as far as the most): at most `collectMost` positions, each found
/// as the collection finds it ([`late`]: a read at or after a key, and the
/// walk over the token's steps, at most `stepsMax` rows) with its group's
/// record and its margin row.
pub fn payable<U: World>(w: &mut Trial<U>, market: u32, token: u32) -> Payable {
    let row = crate::rules::pool_row(w.ex(), market);
    let holds = w.look(token, &row).amount;
    let owed = owed_row(w, market, token);
    let comes = owed.owed - owed.paid_due as i128;
    let once_all = (holds as i128 + comes).clamp(0, u64::MAX as i128) as u64;
    let mut copy = w.clone();
    let collected = collect(&mut copy, market).and_then(|_| collect_to_the_most(&mut copy, market));
    let now = match collected {
        Ok(()) => copy.look(token, &row).amount,
        Err(_) => holds,
    };
    Payable {
        holds,
        now,
        once_all,
    }
}

/// The read says when interest alone makes a cover due only within a year
/// of the time it is asked at (the model's `Model::cover_line`).
const LINE_YEAR: u32 = 31_536_000;

/// THE READ `coverLine(account, market)` at `time` (the model's
/// `Model::cover_line`): the price of the SLOW AVERAGE at which some of
/// the account's collateral is sold, the same a day on, and when interest
/// alone makes the cover due. The cover rule's own test turned round
/// (`ex_model::cover::forced_cover`), asked with the rows as they are
/// written: no clock step, nothing written.
///
/// WHAT IT READS, each one row by its key: the position, its group's
/// record, the token's debt row, the market, its pool, its clock and its
/// parameters. None: no position; its group was covered whole (nothing is
/// owed, whatever its row still says); or no price brings a cover.
pub fn cover_line<W: World>(
    w: &mut W,
    account: AccountNumber,
    market: u32,
    time: u32,
) -> R<Option<CoverLine>> {
    let Some(p) = w.position(account, market) else {
        return Ok(None);
    };
    let Group::Live(st) = group_of(w, &p)? else {
        return Ok(None);
    };
    let (Some(m), Some(pool), Some(clock)) = (w.market(market), w.pool(market), w.clock(market))
    else {
        return Ok(None);
    };
    let Some(db) = w.debt(market, p.token) else {
        return Ok(None);
    };
    let quote_owed = p.token == m.quote;
    let of = model::LineOf {
        quote_owed,
        ratio: ratio_at(Some(&st), p.step),
        shares: db.shares,
        sd: db.sd,
        rate: db.rate,
        since: db.time,
        k: pool.k,
        fee_ppm: m.fee_ppm,
        params: margin::params(w, market),
        average_reserve: part2::ref_reserve(pool.k, clock.slow, quote_owed),
    };
    let within = |t: &u32| *t <= time.saturating_add(LINE_YEAR);
    Ok(model::forced_cover(&of, time, F).map(|line| CoverLine {
        token: p.token,
        at: line.at,
        in_a_day: line.in_a_day,
        due_at: line.due_at.filter(within).unwrap_or(0),
    }))
}

/// AN ACTION OF A TRADER'S OWN that the read [`cover_line_after`] tries,
/// with the action's own arguments (the market is the read's).
#[derive(Clone, Copy)]
pub enum Tried {
    Take {
        mode: u8,
        side: u8,
        amount: u64,
        worst: math::Ratio,
        at_least: u64,
    },
    /// (Its `market` is not read: the read's own is.)
    Place(crate::rules::OrderIn),
    Move {
        which: margin::Move,
        token: u32,
        amount: u64,
    },
    Cancel {
        order: u64,
    },
}

/// THE READ `coverLineAfter(account, market, the action)` (the model's
/// `Model::cover_line_after`): the sender's forced-cover line of the state
/// the action would leave, were he to send it now; or the action's
/// refusal. THE ACTION IS RUN BY THE FUNCTION ITS OWN ACTION RUNS ([`take`],
/// [`place_limit`], [`moved`], [`settled`]), on the copy `w`, at `w`'s
/// time and as `w`'s sender; the caller drops the copy, so nothing is
/// written. ITS COST is that action's, its covers among it, and the seven
/// rows of [`cover_line`].
///
/// AN ACTION THAT WOULD COLLECT ONLY (at the most it may collect:
/// [`at_the_limit`]) is answered so, with how many it would hand over for
/// now, and NO LINE: none is the line after what was asked, which would
/// not be done ([`LineAfter::Collects`]).
pub fn cover_line_after<U: World>(w: &mut Trial<U>, market: u32, action: &Tried) -> R<LineAfter> {
    let did = match *action {
        Tried::Take {
            mode,
            side,
            amount,
            worst,
            at_least,
        } => take(w, market, mode, side, amount, worst, at_least)?.map(|_| ()),
        Tried::Place(o) => place_limit(w, &crate::rules::OrderIn { market, ..o })?.map(|_| ()),
        Tried::Move {
            which,
            token,
            amount,
        } => Did::Done(moved(w, which, market, token, amount)?),
        Tried::Cancel { order } => settled(w, order, false)?,
    };
    if let Did::Collected(n) = did {
        return Ok(LineAfter::Collects(n));
    }
    let (account, time) = (w.sender(), w.now());
    Ok(LineAfter::Line(cover_line(w, account, market, time)?))
}
