//! MARGIN, PART 2 (`model/src/margin.rs`), over a [`World`]: a person
//! borrows one of a market's two tokens from the pool's row and keeps the
//! collateral in its own margin rows.
//!
//! THE ARITHMETIC IS THE MODEL'S, called: the ladder ([`model::rung`]),
//! the counted collateral ([`model::counted`]), the filing
//! ([`model::file`]), what units owe ([`model::owed`]), a payment
//! ([`model::payment`]), the tests ([`model::opening_ok`],
//! [`model::debt_limit`], [`model::step_cap`], [`model::line_ok`] on
//! [`model::ref_reserve`]), interest and the rate ([`model::interest`],
//! [`model::utilisation`], [`model::catch_up`]). This file says which rows
//! are read and written, which transfers are sent and in what order.
//!
//! Called too, each written once, in the model: a loan's units
//! ([`model::loan_units`]), the part of `principal` and `cost` a payment
//! takes ([`model::paid_part`]), what a loan fetched ([`model::fetched`];
//! [`model::fetched_at`] for the part that rests), the rate's whole periods
//! ([`model::rate_periods`]), what the pool has lent ([`model::lent`]), an
//! order row's kind read back ([`model::placed_kind`]) and how a margin
//! order's loan is split between what trades at once and what rests
//! ([`model::loan_split`]).
//!
//! THE ROWS. `PositionTable` by (account, market): one read and one write
//! an action of the account. `StepTable` by (market, token, step): the
//! step left and the step joined, a read and a write each. `DebtTable` by
//! (market, token): the market's two, read once an action that steps the
//! clock or is a margin action, written where they changed. After every
//! action that names a market with margin open, the LOWEST occupied step
//! of each token that is owed is read (the first row of the table's own
//! key from (market, token)): on the ladder the lowest step is the first
//! past its line, so one row answers for all. No scan anywhere.

use crate::rules::{
    debit_spot, pool_row, send, spot, Act, Event, Leg, World, KIND_MARGIN, NO_FUNDS, NO_MARKET,
    OVERFLOW, R, TERMS_OWN, TERMS_POOL, TERMS_SPOT,
};
use crate::tables::*;
use crate::two;
use ex_model::margin as model;
use ex_model::margin::{text, PositionParams};
use ex_model::wide::W as Wide;
use ex_model::Faults;
use psibase::services::tokens::{Address, Kind, Tag};
use psibase::AccountNumber;

/// No fault is planted in a service.
const F: Faults = Faults::NONE;

/// A margin row's terms: `ex` takes funds out, anyone deposits, the row
/// stays when it is empty.
pub const TERMS_MARGIN: u8 = 0x25;

/// The books do not add up: the action fails by this name; nothing is repaired.
pub const BOOKS: &str = "fault: margin books";

/// A refusal that states a figure (`needs more collateral: <atoms>`). The
/// text lives as long as the action, which ends with it.
fn refused(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

/// A person's margin row of a market (one a token of the pair).
pub fn margin_row(ex: AccountNumber, a: AccountNumber, market: u32) -> Address {
    Address {
        trustee: ex,
        beneficiary: a,
        kind: Kind(KIND_MARGIN),
        tag: Tag(market as u64),
    }
}

/// THE ONE DEBIT OF A MARGIN ROW: `ex` takes funds out of a person's
/// margin row only inside an action whose sender is that person.
fn debit_margin<W: World>(
    w: &mut W,
    owner: AccountNumber,
    market: u32,
    token: u32,
    to: &Address,
    amount: u64,
    terms: u8,
    leg: &Leg,
) -> R<()> {
    if w.sender() != owner {
        return Err("fault: margin");
    }
    let from = margin_row(w.ex(), owner, market);
    send(w, token, &from, to, amount, terms, leg)
}

/// A market's fifteen figures of this part.
pub fn params<W: World>(w: &mut W, market: u32) -> PositionParams {
    two::params_of(w, market).model().pos
}

/// A step in the step table's key: moved up by the ladder's span, so the
/// rows of a token lie lowest step first.
pub fn step_key(step: i32) -> u32 {
    (step + model::LADDER_SPAN) as u32
}

/// The step of a step row.
pub fn step_of(s: &StepRow) -> i32 {
    s.rung as i32 - model::LADDER_SPAN
}

/// A group as a filing makes it (the model's `Step::made`): nobody in it
/// yet, each unit still owed whole.
fn step_made(market: u32, token: u32, step: i32, round: u32) -> StepRow {
    StepRow {
        market,
        token,
        rung: step_key(step),
        units: 0,
        locked: 0,
        members: 0,
        ratio: [0; 4],
        round,
        kept: model::kept_one().0,
        held: 0,
        spare: 0,
        slack: 0,
        behind: 0,
        covers: 0,
        seq: 0,
        time: 0,
        bought: [0; 8],
        charged: [0; 8],
        extra: 0,
        allow: 0,
    }
}

/// A step row's own ratio over 2^112; 0: the ladder's.
fn ratio_of(s: &StepRow) -> Wide {
    let mut limbs = [0u64; 8];
    limbs[..4].copy_from_slice(&s.ratio);
    Wide(limbs)
}

/// The ratio a step stands at: its row's where one is written, else the ladder's.
fn ratio_at(row: Option<&StepRow>, step: i32) -> Wide {
    match row.map(ratio_of) {
        Some(r) if !r.is_zero() => r,
        _ => model::rung(step, F),
    }
}

/// What the pool's row of a token holds less than its count: whole atoms lent.
pub fn lent(d: &DebtRow) -> i128 {
    model::lent(d.sd, d.earned, d.residual, F)
}

/// The interest charged so far that is the pool's, whole atoms.
pub fn earned(d: &DebtRow) -> u64 {
    (d.earned >> model::FP) as u64
}

/// A MARKET'S TWO DEBT ROWS in hand: base, quote.
pub struct Debts {
    pub rows: [DebtRow; 2],
    /// As they were stored; none: not made yet.
    before: [Option<DebtRow>; 2],
}

impl Debts {
    /// The two rows; one that is not there is made, at the market's
    /// initial rate, from now.
    pub fn load<W: World>(w: &mut W, m: &MarketRow, now: u32) -> Debts {
        let before = [w.debt(m.id, m.base), w.debt(m.id, m.quote)];
        let rate = model::per_year(params(w, m.id).rate_initial_ppm);
        let fresh = |token: u32| DebtRow {
            market: m.id,
            token,
            sd: 0,
            shares: 0,
            rate,
            rate_time: now,
            time: now,
            earned: 0,
            residual: 0,
            steps: 0,
        };
        Debts {
            rows: [
                before[0].clone().unwrap_or_else(|| fresh(m.base)),
                before[1].clone().unwrap_or_else(|| fresh(m.quote)),
            ],
            before,
        }
    }

    /// THE CLOCK STEP'S PART: interest up to now, then the rate's whole
    /// periods. `x`, `y`: the pool as the step found it.
    pub fn clock(&mut self, x: u64, y: u64, now: u32, pp: &PositionParams) -> R<()> {
        for (d, xd) in self.rows.iter_mut().zip([x, y]) {
            if d.sd > 0 && now > d.time {
                let charged = model::interest(d.sd, d.rate, now - d.time, F);
                d.sd = d.sd.checked_add(charged).ok_or(OVERFLOW)?;
                d.earned = d.earned.checked_add(charged).ok_or(OVERFLOW)?;
                d.time = now;
            }
            let (periods, counted_to) = model::rate_periods(now, d.rate_time, pp.rate_period, F);
            if periods > 0 {
                let limit = model::debt_limit(xd, pp.debt_limit_ppm);
                let at_limit = d.shares > 0 && limit.is_some_and(|l| model::ceil_atoms(d.sd) >= l);
                let used = model::utilisation(d.sd, xd);
                d.rate = model::catch_up(d.rate, used, periods, at_limit, pp, F);
                d.rate_time = counted_to;
            }
        }
        Ok(())
    }

    pub fn of(&mut self, token: u32) -> &mut DebtRow {
        let i = (self.rows[0].token != token) as usize;
        &mut self.rows[i]
    }

    /// The rows that changed are written and said (event 11), lowest token first.
    pub fn write<W: World>(&mut self, w: &mut W) {
        let order = if self.rows[0].token <= self.rows[1].token {
            [0, 1]
        } else {
            [1, 0]
        };
        for i in order {
            if self.before[i].as_ref() != Some(&self.rows[i]) {
                w.put_debt(&self.rows[i]);
                w.emit(Event::DebtChanged(self.rows[i].clone()));
                self.before[i] = Some(self.rows[i].clone());
            }
        }
    }
}

/// The margin part of a clock step made outside an [`Act`] (`poke`,
/// `setParams`, `createMarket`): the market's debt rows, made where they
/// are not there, with interest and the rate's periods where the clock
/// `moved`. They are written; the caller says them with [`Debts::write`]
/// after its own events.
pub fn clock_rows<W: World>(w: &mut W, p: &PoolRow, now: u32, moved: bool) -> R<Option<Debts>> {
    if !two::is_open(w, two::part::MARGIN) {
        return Ok(None);
    }
    let m = w.market(p.id).ok_or(NO_MARKET)?;
    let mut debts = Debts::load(w, &m, now);
    if moved {
        let pp = params(w, p.id);
        debts.clock(p.x, p.y, now, &pp)?;
    }
    Ok(Some(debts))
}

/// UNTIL PART 3. After an action that names a market: a step past its
/// line would be covered now. The action is refused. The lowest occupied
/// step of each token owed answers for all of them.
pub fn cover_check<W: World>(w: &mut W, market: u32) -> R<()> {
    if !two::is_open(w, two::part::MARGIN) {
        return Ok(());
    }
    let (Some(m), Some(p)) = (w.market(market), w.pool(market)) else {
        return Ok(());
    };
    let mut slow = None;
    for (token, quote) in [(m.base, false), (m.quote, true)] {
        let Some(d) = w.debt(market, token).filter(|d| d.shares > 0) else {
            continue;
        };
        let lowest = w.lowest_step(market, token).ok_or(BOOKS)?;
        let slow = match slow {
            Some(s) => s,
            None => *slow.insert(w.clock(market).ok_or(two::NO_CLOCK)?.slow),
        };
        let pp = params(w, market);
        let ref_d = model::ref_reserve(p.k, slow, quote);
        let ratio = ratio_at(Some(&lowest), step_of(&lowest));
        if !model::line_ok(d.shares, d.sd, ratio, ref_d, p.k, m.fee_ppm, &pp) {
            return Err(COVER_DUE);
        }
    }
    Ok(())
}

/// UNTIL FORCED COVERS ARE BUILT (part 3): after the action a step is past
/// its line and a cover would be made. The action is refused in the
/// service's own words (the model makes the cover, and has no such text).
pub const COVER_DUE: &str = "a cover is due and part 3 is not built";

/// The three moves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Move {
    ToMargin,
    ToSpot,
    Withdraw,
}

/// What a margin action notes while it runs.
pub struct Notes {
    /// The sender pays from and is paid into its margin rows of the market.
    mode: bool,
    /// Borrowed, repaid.
    lent: (u64, u64),
    /// The ratio the sender's position stood at when it left its step.
    off: Option<Wide>,
    /// The pool before the action's own trade.
    pool0: (u64, u64, u128),
    /// The action made a loan; it took collateral out of the margin row.
    loaned: bool,
    took_out: bool,
    /// `toSpot`, `withdrawMargin`: the action moved funds of the margin row
    /// out to the sender's own (not to rest in an order).
    moved_out: bool,
    /// The group the sender stood on, as it was before its position left
    /// it, where a cover had written the group's figure: what an action
    /// that reaches no higher figure leaves as it was ([`Act::margin_end`]).
    stood: Option<Stood>,
    /// The sender's position as stored, and as the action leaves it.
    before: Option<PositionRow>,
    pos: Option<PositionRow>,
    /// The sender's margin rows as the action found them: base, quote.
    held: [u64; 2],
    /// The token of the action's first loan or payment.
    loan_token: Option<u32>,
    /// A move: where to (`index::TO_MARGIN`, ...); 0: no move.
    to: u8,
}

/// THE GROUP A POSITION STOOD ON, AS IT WAS BEFORE THE POSITION LEFT IT: its
/// row; and, where the position was the group's last and the row went, the
/// units of the group nobody answered for, which left the token's units
/// with it, and the row as the position left it (emptied).
struct Stood {
    step: StepRow,
    gone: Option<(u128, StepRow)>,
}

fn leg(w: &'static str, mk: u32) -> Leg {
    Leg {
        w,
        mk,
        ..Default::default()
    }
}

impl<'a, W: World> Act<'a, W> {
    fn pos_params(&mut self) -> PositionParams {
        params(self.w, self.m.id)
    }

    /// The sender's margin row of this market.
    pub(crate) fn margin_at(&self) -> Address {
        margin_row(self.ex, self.sender, self.m.id)
    }

    fn held(&mut self, token: u32) -> u64 {
        let at = self.margin_at();
        self.w.look(token, &at).amount
    }

    /// The action pays from and into the sender's margin rows.
    pub(crate) fn margin_mode(&self) -> bool {
        self.mg.as_ref().is_some_and(|g| g.mode)
    }

    /// What the action borrowed and paid back.
    pub fn lent(&self) -> (u64, u64) {
        self.mg.as_ref().map_or((0, 0), |g| g.lent)
    }

    fn debts(&mut self) -> &mut Debts {
        if self.debts.is_none() {
            self.debts = Some(Debts::load(self.w, &self.m, self.now));
        }
        self.debts.as_mut().unwrap()
    }

    /// The clock step moved: interest and the rate, from the pool as the
    /// step found it.
    pub(crate) fn margin_clock(&mut self) -> R<()> {
        if !self.margin_open {
            return Ok(());
        }
        let (x, y, now) = (self.p.x, self.p.y, self.now);
        let pp = self.pos_params();
        self.debts().clock(x, y, now, &pp)
    }

    /// The interest charged so far, whole atoms: (base, quote). A share's
    /// worth counts it as it counts the fee pot.
    pub(crate) fn earned(&mut self) -> (u64, u64) {
        if !self.margin_open {
            return (0, 0);
        }
        match &self.debts {
            Some(d) => (earned(&d.rows[0]), earned(&d.rows[1])),
            None => earned_of(self.w, &self.m),
        }
    }

    /// Before the pool's row pays `amount` of `token`: it cannot pay what
    /// it has lent.
    pub(crate) fn pool_pays(&mut self, token: u32, amount: u64) -> R<()> {
        if !self.margin_open || amount == 0 || self.dry {
            return Ok(());
        }
        let out = match &mut self.debts {
            Some(d) => lent(d.of(token)),
            None => self.w.debt(self.m.id, token).as_ref().map_or(0, lent),
        };
        if out > 0 {
            let pool = pool_row(self.ex, self.m.id);
            if self.w.look(token, &pool).amount < amount {
                return Err(text::LENT_OUT);
            }
        }
        Ok(())
    }

    /// THE START of the sender's own margin action: the clock step, the
    /// pool as it stands, and its position off its step.
    pub(crate) fn margin_enter(&mut self) -> R<()> {
        self.clock_step()?;
        if self.mg.is_some() {
            return Ok(());
        }
        let id = self.m.id;
        self.debts();
        let before = self.w.position(self.sender, id);
        let held = [self.held(self.m.base), self.held(self.m.quote)];
        let (mut off, mut stood) = (None, None);
        if let Some(p) = &before {
            // Its own group: the step of its round.
            let was = self.w.step(id, p.token, p.step);
            let was = was.filter(|s| s.round == p.round).ok_or(BOOKS)?;
            off = Some(ratio_at(Some(&was), p.step));
            let mut st = was.clone();
            st.units = st.units.checked_sub(p.units).ok_or(BOOKS)?;
            st.locked = st.locked.checked_sub(p.held).ok_or(BOOKS)?;
            st.held = st.held.checked_sub(p.held).ok_or(BOOKS)?;
            st.extra = st.extra.checked_sub(p.extra).ok_or(BOOKS)?;
            st.allow = st.allow.checked_sub(p.allow).ok_or(BOOKS)?;
            st.members = st.members.checked_sub(1).ok_or(BOOKS)?;
            let mut gone = None;
            if st.members == 0 {
                // The group's collateral was its last member's.
                if st.locked != 0 || st.held != 0 || st.extra != 0 || st.allow != 0 {
                    return Err(BOOKS);
                }
                // WHAT THE ROUNDINGS LEFT OF THE GROUP'S UNITS (spare units
                // no member had to answer for) leaves the token's units
                // with the group: nothing leaves what is owed, so all who
                // owe the token owe it between them.
                let left = st.units;
                self.w.del_step(&st);
                let d = self.debts().of(p.token);
                d.shares = d.shares.checked_sub(left).ok_or(BOOKS)?;
                d.steps = d.steps.checked_sub(1).ok_or(BOOKS)?;
                gone = Some((left, st));
            } else {
                self.w.put_step(&st);
            }
            // (Only where a cover wrote the group's figure: on the ladder's
            // own figure a filing puts him where he stood by itself.)
            if was.ratio != [0; 4] {
                stood = Some(Stood { step: was, gone });
            }
        }
        self.mg = Some(Notes {
            mode: false,
            lent: (0, 0),
            off,
            pool0: (self.p.x, self.p.y, self.p.k),
            loaned: false,
            took_out: false,
            moved_out: false,
            stood,
            pos: before.clone(),
            before,
            held,
            loan_token: None,
            to: 0,
        });
        Ok(())
    }

    /// The refusal of a margin `take` or `placeLimit` that needs no
    /// person: `margin not open` unless the part is open and the mode is
    /// 1. (The query service's quote of a margin-mode order asks this and
    /// goes no further into margin: it has nobody's account or loan.)
    pub fn margin_checks(&self, mode: u8) -> R<()> {
        if !self.margin_open || mode != 1 {
            return Err(text::NOT_OPEN);
        }
        Ok(())
    }

    /// A margin `take` or `placeLimit` begins: `margin not open` unless
    /// the part is open and the mode is 1.
    pub fn margin_begin(&mut self, mode: u8) -> R<()> {
        self.margin_checks(mode)?;
        self.margin_enter()?;
        self.mg.as_mut().unwrap().mode = true;
        Ok(())
    }

    /// Before the action hands over `need` of `token`: what the margin
    /// row lacks is lent by the pool's row. Answers the loan.
    pub(crate) fn margin_fund(&mut self, token: u32, need: u128) -> R<u64> {
        let held = self.held(token) as u128;
        let Some(b) = need.checked_sub(held).filter(|b| *b > 0) else {
            return Ok(0);
        };
        let b = u64::try_from(b).map_err(|_| OVERFLOW)?;
        let owes = self
            .mg
            .as_ref()
            .and_then(|g| g.pos.as_ref())
            .map(|p| p.token);
        if owes.is_some_and(|t| t != token) {
            return Err(text::OWES_OTHER);
        }
        if b < self.pos_params().min_borrow as u64 {
            return Err(text::BORROW_SMALL);
        }
        self.pool_pays(token, b)?;
        if let Some(g) = self.mg.as_mut() {
            g.loan_token.get_or_insert(token);
        }
        let (pool, to) = (pool_row(self.ex, self.m.id), self.margin_at());
        send(
            self.w,
            token,
            &pool,
            &to,
            b,
            TERMS_MARGIN,
            &leg(model::transfer::BORROW.0, self.m.id),
        )?;
        Ok(b)
    }

    /// The loan's books: `b` atoms of `token`, traded for `fetched` of the other.
    fn margin_lend(&mut self, token: u32, b: u64, fetched: u64) -> R<()> {
        if b == 0 {
            return Ok(());
        }
        let now = self.now;
        let d = self.debts().of(token);
        let n = model::loan_units(b, d.sd, d.shares, F).ok_or(OVERFLOW)?;
        if d.sd == 0 {
            d.time = now;
        }
        d.sd = d.sd.checked_add(model::fp(b)).ok_or(OVERFLOW)?;
        d.shares = d.shares.checked_add(n).ok_or(OVERFLOW)?;
        let (account, market) = (self.sender, self.m.id);
        let g = self.mg.as_mut().ok_or(BOOKS)?;
        let p = g.pos.get_or_insert(PositionRow {
            account,
            market,
            token,
            step: 0,
            units: 0,
            principal: 0,
            cost: 0,
            round: 0,
            kept: [0; 8],
            held: 0,
            seen: 0,
            bought: [0; 8],
            charged: [0; 8],
            extra: 0,
            allow: 0,
        });
        p.units = p.units.checked_add(n).ok_or(OVERFLOW)?;
        p.principal = p.principal.checked_add(b).ok_or(OVERFLOW)?;
        p.cost = p.cost.checked_add(fetched).ok_or(OVERFLOW)?;
        g.lent.0 += b;
        g.loaned = true;
        Ok(())
    }

    /// THE END of the sender's own margin action: the token owed that its
    /// margin row holds pays back; the position is filed again; the tests.
    pub(crate) fn margin_end(&mut self) -> R<()> {
        let Some(mut p) = self.mg.as_ref().and_then(|g| g.pos.clone()) else {
            return Ok(());
        };
        let id = self.m.id;
        let (d, c) = if p.token == self.m.base {
            (self.m.base, self.m.quote)
        } else {
            (self.m.quote, self.m.base)
        };
        let pp = self.pos_params();
        // 1. The payment.
        let have = self.held(d);
        let debt = self.debts().of(d).clone();
        let mut repaid = false;
        if let Some((n, removed, pay)) = model::payment(p.units, debt.sd, debt.shares, have, F) {
            repaid = true;
            let pool = pool_row(self.ex, id);
            debit_margin(
                self.w,
                self.sender,
                id,
                d,
                &pool,
                pay,
                TERMS_POOL,
                &leg(model::transfer::REPAY.0, id),
            )?;
            let debt = self.debts().of(d);
            debt.sd = debt.sd.checked_sub(removed).ok_or(BOOKS)?;
            debt.shares = debt.shares.checked_sub(n).ok_or(BOOKS)?;
            debt.residual += model::fp(pay) - removed;
            let units = p.units;
            let part = |v: u64| model::paid_part(v, n, units, F);
            p.principal -= part(p.principal);
            p.cost -= part(p.cost);
            p.units -= n;
            let g = self.mg.as_mut().unwrap();
            g.lent.1 += pay;
            g.loan_token.get_or_insert(d);
        }
        let g = self.mg.as_ref().unwrap();
        let (loaned, took_out, off, pool0) = (g.loaned, g.took_out, g.off, g.pool0);
        // 2. Nothing is owed any more.
        if p.units == 0 {
            self.mg.as_mut().unwrap().pos = None;
            return Ok(());
        }
        // 3. Filed again, from the margin row alone.
        let collateral = self.held(c);
        // THE ROUNDING ALLOWANCE: the collateral is counted `roundingAtoms`
        // FEWER than the row holds, and for `roundingDebt` atoms MORE than
        // is owed (`extra` units: what that many atoms are in units now,
        // rounded up). Every test below reads the step this files on, so
        // each of them counts both.
        let cp = two::params_of(self.w, id).model().cover;
        let allow = cp.rounding_atoms as u64;
        let extra = {
            let debt = self.debts().of(d);
            if cp.rounding_debt == 0 || debt.sd == 0 {
                0
            } else {
                ex_model::wide::w(model::fp(cp.rounding_debt as u64))
                    .mul(ex_model::wide::w(debt.shares))
                    .div_ceil(ex_model::wide::w(debt.sd))
                    .to_u128()
                    .ok_or(OVERFLOW)?
            }
        };
        let answers = p.units.checked_add(extra).ok_or(OVERFLOW)?;
        let counts = collateral.checked_sub(allow);
        let refusal = if loaned {
            text::UNDER_OPENING
        } else if took_out {
            text::IN_USE
        } else {
            text::PAST_LINE
        };
        // Where the filing puts it, or what it is refused with. Nothing is
        // written yet.
        let mut target = self.filing(d, answers, counts, collateral, allow, refusal, pp.steps_max);
        // FILED NO LOWER THAN A COVER LEFT HIM. The figure a cover in part
        // writes for a group is the line's own, between two steps of the
        // ladder: the ladder's step under it counts less collateral a unit
        // than the cover left him at. An action of his own that borrows
        // nothing and takes nothing out, and that the filing would not put
        // on a figure ABOVE the one the cover wrote for the group he stood
        // on, leaves him on that group: with his units as they were,
        // exactly as he stood; with fewer (he paid back), he joins that
        // group again at its figure with the units he has left. Each only
        // where his row holds what the group then counts for him. And a
        // move out of the margin row that borrows nothing and pays nothing
        // back leaves him as he stood wherever his row still holds what
        // his position counts, also where what it holds reaches a higher
        // figure: what left was nothing any group counts.
        let (moved_out, stood) = {
            let g = self.mg.as_mut().unwrap();
            (g.moved_out, g.stood.take())
        };
        let out_alone = moved_out && !loaned && !repaid;
        if let (true, Some(stood)) = (!(loaned || took_out) || out_alone, stood) {
            let figure = ratio_of(&stood.step);
            let higher = matches!(&target, Ok((_, r)) if *r > figure);
            let holds = if repaid {
                let needs = model::counted(answers, figure);
                counts.is_some_and(|c| needs.is_some_and(|n| n <= c))
            } else {
                collateral >= p.held
            };
            if (!higher || out_alone) && holds {
                if !repaid {
                    return self.stands_on(d, stood);
                }
                target = self.back_on(d, stood);
            }
        }
        let (step, ratio) = target?;
        let fell = off.is_some_and(|r| ratio < r);
        let stored = self.w.step(id, d, step);
        let fresh = stored.is_none();
        // (A step made now is of round 0: no group is covered whole until
        // forced covers are built.)
        let mut st = stored.unwrap_or_else(|| step_made(id, d, step, 0));
        // What of its own row is the group's: the collateral counted, and
        // the atoms no test counted.
        let locked = model::counted(answers, ratio)
            .and_then(|c| c.checked_add(allow))
            .ok_or(OVERFLOW)?;
        (p.extra, p.allow) = (extra, allow);
        st.units = st.units.checked_add(p.units).ok_or(OVERFLOW)?;
        st.locked = st.locked.checked_add(locked).ok_or(OVERFLOW)?;
        st.held = st.held.checked_add(locked).ok_or(OVERFLOW)?;
        st.extra = st.extra.checked_add(extra).ok_or(OVERFLOW)?;
        st.allow = st.allow.checked_add(allow).ok_or(OVERFLOW)?;
        st.members += 1;
        let debt = self.debts().of(d);
        debt.steps += fresh as u32;
        let (shares, sd, step_units) = (debt.shares, debt.sd, st.units);
        self.w.put_step(&st);
        // The row as its group now stands: up to date with all its covers.
        p.step = step;
        (p.round, p.kept, p.held, p.seen) = (st.round, st.kept, locked, st.covers);
        (p.bought, p.charged) = (st.bought, st.charged);
        self.mg.as_mut().unwrap().pos = Some(p);
        // 4. The tests, against the pool BEFORE the action's own trade.
        let (x0, y0, k0) = pool0;
        let pool = if d == self.m.base {
            model::Pool {
                xd: x0,
                xc: y0,
                k: k0,
            }
        } else {
            model::Pool {
                xd: y0,
                xc: x0,
                k: k0,
            }
        };
        let (fee_ppm, k) = (self.m.fee_ppm, self.p.k);
        let opening = || model::opening_ok(shares, sd, ratio, pool, fee_ppm, &pp, F);
        let full = || {
            let fine = step < -model::LADDER_TICKS;
            model::step_cap(shares, sd, ratio, fine, pool, pp.step_cap_ppm)
                .is_some_and(|cap| model::owed(step_units, sd, shares) > cap)
        };
        let slow = self.w.clock(id).ok_or(two::NO_CLOCK)?.slow;
        let past = || {
            let ref_d = model::ref_reserve(k, slow, d == self.m.quote);
            !model::line_ok(shares, sd, ratio, ref_d, k, fee_ppm, &pp)
        };
        if loaned {
            if !opening() {
                return Err(text::UNDER_OPENING);
            }
            if model::debt_limit(pool.xd, pp.debt_limit_ppm)
                .is_some_and(|l| model::ceil_atoms(sd) > l)
            {
                return Err(text::DEBT_LIMIT);
            }
            if full() {
                return Err(text::STEP_FULL);
            }
            if past() {
                return Err(text::PAST_LINE);
            }
        } else if fell && took_out {
            if !opening() {
                return Err(text::IN_USE);
            }
            if full() {
                return Err(text::STEP_FULL);
            }
            if past() {
                return Err(text::PAST_LINE);
            }
        } else if fell && full() {
            return Err(text::STEP_FULL);
        }
        Ok(())
    }

    /// WHERE THE FILING PUTS a position that answers for `answers` units
    /// with `counts` atoms of collateral counted: the step, and the
    /// collateral a unit that step counts; or what the filing is refused
    /// with. Nothing is written.
    #[allow(clippy::too_many_arguments)]
    fn filing(
        &mut self,
        d: u32,
        answers: u128,
        counts: Option<u64>,
        collateral: u64,
        allow: u64,
        refusal: &'static str,
        steps_max: u32,
    ) -> R<(i32, Wide)> {
        let id = self.m.id;
        let has = counts.ok_or(refusal)?;
        let mut step = model::file(answers, has, F).ok_or(refusal)?;
        // Where the ladder's step for the collateral carries a figure a
        // cover wrote above it, the next one down that it reaches. (A read
        // by the key for each such step: at most the token's steps in use.)
        let stored = loop {
            let row = self.w.step(id, d, step);
            let written = row.as_ref().map(ratio_of).filter(|r| !r.is_zero());
            let above = written.is_some_and(|r| model::counted(answers, r).is_none_or(|c| c > has));
            if !above {
                break row;
            }
            step -= model::LADDER_STRIDE;
            if step < -model::LADDER_SPAN {
                return Err(refusal);
            }
        };
        let ratio = ratio_at(stored.as_ref(), step);
        if stored.is_some() || self.debts().of(d).steps < steps_max {
            return Ok((step, ratio));
        }
        // NO STEP IS FREE: he joins the nearest group in use that counts
        // less collateral than he has: of the token's steps in use, the
        // one with the most collateral a unit that his collateral still
        // reaches (a step a cover in part wrote is a step in use like any
        // other: they are compared by what they count, not by their
        // numbers). What he holds beyond what that group counts is not
        // counted and stays free to take out. Only if every group in use
        // counts more than he has is he refused, and the refusal says how
        // many atoms of collateral more join the lowest of them. A walk of
        // the token's steps in their key's order: at most `stepsMax` rows.
        let (mut joins, mut lowest): (Option<(i32, Wide)>, Option<Wide>) = (None, None);
        let mut from = Some(0u32);
        while let Some(st) = from.and_then(|rung| self.w.step_from(id, d, rung)) {
            let at = step_of(&st);
            let r = ratio_at(Some(&st), at);
            if lowest.is_none_or(|l| r < l) {
                lowest = Some(r);
            }
            let reaches = model::counted(answers, r).is_some_and(|c| c <= has);
            if reaches && joins.is_none_or(|(_, j)| r > j) {
                joins = Some((at, r));
            }
            from = st.rung.checked_add(1);
        }
        joins.ok_or_else(|| {
            let needs = lowest
                .and_then(|l| model::counted(answers, l))
                .and_then(|c| c.checked_add(allow))
                .map_or(u64::MAX, |c| c.saturating_sub(collateral));
            refused(format!("{} {needs}", text::NEEDS_MORE))
        })
    }

    /// THE SENDER IS LEFT ON THE GROUP IT STOOD ON, AS IT STOOD (an action
    /// that pays nothing back and reaches no higher figure: a deposit, a
    /// claim, a move out of what no group counts): what
    /// [`Act::margin_enter`] took away is put back to the atom. The
    /// group's row as it was; and, where the sender was its last member
    /// and the row had gone, the units of the group nobody answers for
    /// back in the token's units. The position's own row is not written.
    fn stands_on(&mut self, token: u32, stood: Stood) -> R<()> {
        if let Some((left, _)) = stood.gone {
            let d = self.debts().of(token);
            d.shares = d.shares.checked_add(left).ok_or(OVERFLOW)?;
            d.steps += 1;
        }
        self.w.put_step(&stood.step);
        Ok(())
    }

    /// THE GROUP THE SENDER STOOD ON IS THERE FOR IT TO JOIN AGAIN AT ITS
    /// FIGURE (a payment back that reaches no higher figure): where the
    /// sender was its last member and the row had gone, the row is back as
    /// the sender left it, emptied, and the units of the group nobody
    /// answers for are back in the token's units. Answers where the filing
    /// goes: the group's step and its figure.
    fn back_on(&mut self, token: u32, stood: Stood) -> R<(i32, Wide)> {
        let step = step_of(&stood.step);
        if let Some((left, emptied)) = stood.gone {
            let d = self.debts().of(token);
            d.shares = d.shares.checked_add(left).ok_or(OVERFLOW)?;
            d.steps += 1;
            self.w.put_step(&emptied);
        }
        let row = self.w.step(self.m.id, token, step);
        Ok((step, ratio_at(row.as_ref(), step)))
    }

    /// A margin take's end: the loan's books, then [`Act::margin_end`].
    /// `need`: what it handed over; `got`: what it received.
    pub(crate) fn margin_traded(&mut self, token: u32, b: u64, need: u128, got: u64) -> R<()> {
        let fetched = model::fetched(got, b, need, F);
        self.margin_lend(token, b, fetched)?;
        self.margin_end()
    }

    /// Before a margin order's transfers. `take`: what its part that
    /// trades at once hands over and receives; `offered`: what rests, at
    /// `at`. The margin row's own funds go to the trade first; the loan is
    /// made now for both parts. Answers the loan and what it will have fetched.
    pub(crate) fn margin_rest(
        &mut self,
        buy: bool,
        token: u32,
        take: (u128, u64),
        offered: u64,
        at: crate::math::Price,
    ) -> R<(u64, u64)> {
        let held = self.held(token) as u128;
        let b = self.margin_fund(token, take.0 + offered as u128)?;
        let (b_take, b_rest) = model::loan_split(b, take.0, held, F);
        let mut fetched = model::fetched(take.1, b_take, take.0, F);
        // What the loan that rests fetches at the order's price, rounded down.
        let at = ex_model::math::Price { m: at.m, x: at.x };
        let side = if buy {
            ex_model::math::BUY
        } else {
            ex_model::math::SELL
        };
        fetched += model::fetched_at(b_rest, side, at, F).ok_or(OVERFLOW)?;
        // The margin row's own funds that rest are out of it.
        if offered > b_rest {
            self.mg.as_mut().ok_or(BOOKS)?.took_out = true;
        }
        Ok((b, fetched))
    }

    /// After a margin order's transfers: the loan's books, the filing, the tests.
    pub(crate) fn margin_posted(&mut self, token: u32, lent: (u64, u64)) -> R<()> {
        self.margin_lend(token, lent.0, lent.1)?;
        self.margin_end()
    }

    /// THE MARGIN PART OF THE SENDER'S LINE (`index::Loan`), where the
    /// action was the sender's own margin action; read when it is done.
    pub(crate) fn loan_line(&self) -> Option<crate::index::Loan> {
        let g = self.mg.as_ref()?;
        let principal = |p: &Option<PositionRow>| p.as_ref().map_or(0, |p| p.principal);
        let (borrowed, repaid) = g.lent;
        // What the principal fell by; never under 0.
        let fell = (principal(&g.before) + borrowed).saturating_sub(principal(&g.pos));
        Some(crate::index::Loan {
            borrowed,
            repaid,
            interest: repaid.saturating_sub(fell),
            token: g.loan_token.unwrap_or(0),
            to: g.to,
        })
    }

    /// Event 11's part of the action's end: the debt rows that changed.
    pub(crate) fn debts_done(&mut self) {
        if let Some(mut d) = self.debts.take() {
            d.write(self.w);
            self.debts = Some(d);
        }
    }

    /// Event 10's part: the sender's position is written where it
    /// changed, and said where it or its margin rows changed.
    pub(crate) fn position_done(&mut self) {
        let Some(g) = self.mg.take() else {
            return;
        };
        let held = [self.held(self.m.base), self.held(self.m.quote)];
        if g.pos != g.before {
            match (&g.pos, &g.before) {
                (Some(p), _) => self.w.put_position(p),
                (None, Some(old)) => self.w.del_position(old),
                (None, None) => {}
            }
        }
        if g.pos != g.before || held != g.held {
            self.w.emit(Event::PositionChanged {
                account: self.sender,
                market: self.m.id,
                held,
                pos: g.pos.clone(),
            });
        }
    }
}

/// The interest charged so far of a market's two tokens, whole atoms, from the rows.
pub fn earned_of<W: World>(w: &mut W, m: &MarketRow) -> (u64, u64) {
    if !two::is_open(w, two::part::MARGIN) {
        return (0, 0);
    }
    let of = |d: Option<DebtRow>| d.as_ref().map_or(0, earned);
    (of(w.debt(m.id, m.base)), of(w.debt(m.id, m.quote)))
}

/// `toMargin`, `toSpot`, `withdrawMargin`.
pub fn moved<W: World>(w: &mut W, which: Move, market: u32, token: u32, amount: u64) -> R<()> {
    if !two::is_open(w, two::part::MARGIN) {
        return Err(text::NOT_OPEN);
    }
    let mut act = Act::new(w, market)?;
    if token != act.m.base && token != act.m.quote {
        return Err(text::NOT_THIS_MARKET);
    }
    if amount == 0 {
        return Err("zero amount");
    }
    act.margin_enter()?;
    let (ex, sender) = (act.ex, act.sender);
    let (mine, row) = (spot(ex, sender), act.margin_at());
    let data = leg(model::transfer::MOVE.0, market);
    // The sender's line: what moved, under the token moved, and where to.
    act.line = crate::index::LINE_MOVED;
    act.paid = if token == act.m.base {
        (amount, 0)
    } else {
        (0, amount)
    };
    act.mg.as_mut().ok_or(BOOKS)?.to = match which {
        Move::ToMargin => crate::index::TO_MARGIN,
        Move::ToSpot => crate::index::TO_SPOT,
        Move::Withdraw => crate::index::TO_WALLET,
    };
    match which {
        Move::ToMargin => {
            if act.w.look(token, &mine).amount < amount {
                return Err(NO_FUNDS);
            }
            debit_spot(act.w, sender, token, &row, amount, TERMS_MARGIN, &data)?;
        }
        Move::ToSpot | Move::Withdraw => {
            if act.held(token) < amount {
                return Err(NO_FUNDS);
            }
            let (to, terms) = if which == Move::ToSpot {
                (mine, TERMS_SPOT)
            } else {
                (Address::own(sender), TERMS_OWN)
            };
            debit_margin(act.w, sender, market, token, &to, amount, terms, &data)?;
            let g = act.mg.as_mut().ok_or(BOOKS)?;
            (g.took_out, g.moved_out) = (true, true);
        }
    }
    act.margin_end()?;
    act.done()
}

/// An order row's kind read back: the kind as placed, and whether it was
/// placed from margin (the model's own reading).
pub fn placed_kind(row: u8) -> (u8, bool) {
    model::placed_kind(row)
}

/// Kept for the rules: an order of this kind or above is a margin order.
pub const KIND_ORDER: u8 = model::KIND_MARGIN;
