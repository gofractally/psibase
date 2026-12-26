//! THE TRIAL COPY: a [`World`] that keeps an action's work in memory over
//! another world, can be copied and thrown away, and is written out once.
//!
//! WHY. The model makes a forced cover by TRYING: it runs the sender's
//! action on a copy of everything, looks at what the action would leave,
//! throws the copy away, covers a part, and tries again (`Run::clone` in
//! the model's `covers_first`, `least_fraction`, `collected`). A service
//! cannot undo half an action on the chain. So every action that names a
//! market runs here: what it writes, sends and says is kept in a
//! [`Layer`]; a copy of the layer is a copy of the action so far; and the
//! one layer that is kept is written to the chain when the action is done
//! ([`Trial::commit`]).
//!
//! WHAT IS KEPT. A row read is remembered as it was read (one read of the
//! chain a row, however often the action or its copies ask); a row written
//! or removed is remembered as the action leaves it. A row of the token
//! service is asked for once, and only where a rule looks at it or the
//! action takes funds out of it: what the action has moved in and out is
//! counted here. (A row `ex` only pays INTO is never asked for: a
//! person's own balance is not `ex`'s to read.) Transfers, events and
//! records for the index are kept IN THE ORDER THEY WERE MADE and sent in
//! that order; the events are said in the fixed order of one action's
//! events ([`in_order`]).
//!
//! WHAT IS READ THROUGH AN INDEX is answered from both: the chain's own
//! first row that this layer knows nothing of, and the layer's
//! ([`Trial::step_from`], [`Trial::best_from`], [`Trial::orders_of`]). No
//! scan. WHAT THE CHAIN'S INDEX ANSWERED IS KEPT TOO: "the first level
//! from this rank on is that one" also says that nothing lies between the
//! two, and the chain does not change while the action is tried. Without
//! it a take that empties level after level asked the chain again for
//! every level it had already emptied, each time it looked for the next
//! (measured: more than the whole take cost straight on the chain).
//!
//! A TRANSFER FROM A ROW THAT IS SHORT is answered `insufficient funds`
//! (the model's ledger says the same), so that whoever tried can drop the
//! copy; on the chain the token service would stop the action. THE ROW IS
//! HELD TO WHAT IT HOLDS WHERE THE ACTION HAS LOOKED AT IT: a rule that
//! must know what a row holds looks ([`World::look`]), and from then on
//! the layer counts the row to the atom. A row no rule looked at is not
//! asked for because funds leave it (a level's row pays what its
//! generation's books say, and asking the token service for each level
//! of a take cost more than the take): it is debited here unseen, and the
//! token service has the last word when the action is written out, as it
//! had before there was a trial copy.
//!
//! WHAT A DROPPED COPY LEAVES ITS MAKER: what it READ of the chain and
//! nothing else ([`Trial::learn`]). A cover is found by trying the same
//! action many times; each try would read the same rows of the chain and
//! ask the token service for the same rows again.
//!
//! NOT HERE: `createMarket` and `open` (they make a token and open rows of
//! the token service, and name no market that stands): they run on the
//! chain itself.

use crate::math::BID;
use crate::rules::{Event, Leg, Look, TokenInfo, World, NO_FUNDS, R};
use crate::tables::*;
use core::cell::RefCell;
use psibase::services::tokens::Address;
use psibase::AccountNumber;
use std::collections::BTreeMap;

/// A row as the world under the layer has it (`base`; none: no row) and as
/// the action leaves it (`now`).
#[derive(Clone)]
struct Cell<T> {
    base: Option<T>,
    now: Option<T>,
    dirty: bool,
}

/// The rows of one table that the action has read or written.
#[derive(Clone)]
struct Rows<K, T>(BTreeMap<K, Cell<T>>);

impl<K, T> Default for Rows<K, T> {
    fn default() -> Self {
        Rows(BTreeMap::new())
    }
}

impl<K: Ord + Clone, T: Clone> Rows<K, T> {
    /// The row's cell, read from under the layer the first time.
    fn cell(&mut self, key: &K, read: impl FnOnce() -> Option<T>) -> &mut Cell<T> {
        if !self.0.contains_key(key) {
            let base = read();
            self.0.insert(
                key.clone(),
                Cell {
                    now: base.clone(),
                    base,
                    dirty: false,
                },
            );
        }
        self.0.get_mut(key).unwrap()
    }
    fn get(&mut self, key: &K, read: impl FnOnce() -> Option<T>) -> Option<T> {
        self.cell(key, read).now.clone()
    }
    fn set(&mut self, key: &K, row: Option<T>, read: impl FnOnce() -> Option<T>) {
        let cell = self.cell(key, read);
        cell.now = row;
        cell.dirty = true;
    }
    /// What a dropped copy read of the rows this layer has not read: as
    /// they are under the layers.
    fn learn(&mut self, dropped: Rows<K, T>) {
        for (key, cell) in dropped.0 {
            self.0.entry(key).or_insert(Cell {
                now: cell.base.clone(),
                base: cell.base,
                dirty: false,
            });
        }
    }
    /// The rows that changed: as they were under the layer, and as they are.
    fn changed(&self) -> impl Iterator<Item = (&Option<T>, &Option<T>)> {
        self.0
            .values()
            .filter(|c| c.dirty)
            .map(|c| (&c.base, &c.now))
    }
}

/// A row of the token service: the token and the address.
type Held = (u32, u64, u64, u8, u64);

fn held(token: u32, at: &Address) -> Held {
    (
        token,
        at.trustee.value,
        at.beneficiary.value,
        at.kind.0,
        at.tag.0,
    )
}

/// A row of the token service as the action has it: what the world under
/// the layer said of it, where it was asked, and what the action has moved
/// in and out of it since.
#[derive(Clone, Copy, Default)]
struct Purse {
    seen: Option<Look>,
    plus: u128,
    minus: u128,
    opened: bool,
}

/// What the action did outside `ex`'s own rows, in the order it did it.
#[derive(Clone)]
enum Out {
    Transfer(u32, Address, Address, u64, u8, Leg),
    Open(u32, Address, u8),
    Mint(u32, u64),
    Burn(u32, u64),
    Said(Event),
    Indexed(crate::index::Record),
}

/// AN ACTION'S WORK SO FAR. A copy of it is a copy of the action so far.
#[derive(Clone, Default)]
pub struct Layer {
    config: Option<(ConfigRow, bool)>,
    config2: Option<(Config2Row, bool)>,
    /// The next `seq` as the world under the layer has it, and as the
    /// action leaves it (none: none was taken).
    seq_under: Option<u64>,
    seq: Option<u64>,
    markets: Rows<u32, MarketRow>,
    pools: Rows<u32, PoolRow>,
    params: Rows<u32, crate::MarginParams>,
    clocks: Rows<u32, ClockRow>,
    surcharges: Rows<u32, SurchargeRow>,
    positions: Rows<(u64, u32), PositionRow>,
    steps: Rows<(u32, u32, u32), StepRow>,
    debts: Rows<(u32, u32), DebtRow>,
    heads: Rows<(u32, u8, u32), LevelRow>,
    gens: Rows<(u32, u8, u32, u32), GenRow>,
    orders: Rows<u64, OrderRow>,
    /// Margin, part 3: the groups covered whole, the no-chase rows, what
    /// the covered have not handed over.
    closed: Rows<(u32, u32, u32, u32), ClosedRow>,
    chases: Rows<(u32, u32), ChaseRow>,
    owed: Rows<(u32, u32), OwedRow>,
    /// A level put in the book (true) or taken out of it.
    book: BTreeMap<(u32, u8, u32), bool>,
    /// What the world under the layer answered when asked for its best
    /// level from a rank on (none: no level from there on), by market,
    /// side and the rank asked.
    book_under: BTreeMap<(u32, u8, u32), Option<u32>>,
    /// The same of its first step from a rung on, by market, token and
    /// the rung asked. The row answered is in `steps`.
    steps_under: BTreeMap<(u32, u32, u32), Option<u32>>,
    /// An account's orders in a market as the world under the layer lists
    /// them, and how many were asked for.
    lists: BTreeMap<(u64, u32), (usize, Vec<OrderRow>)>,
    /// The block's time, asked once.
    now: core::cell::Cell<Option<u32>>,
    /// The token service's rows the action looked at or moved funds of.
    held: BTreeMap<Held, Purse>,
    out: Vec<Out>,
    /// What the action notes of its covers (`cover::Notes`).
    notes: crate::cover::Notes,
}

/// THE EVENTS OF ONE ACTION IN THEIR FIXED ORDER, in ONE place (the
/// model's `event_place`: 0, 16, 8, 7, 12, 1, 9, 11, 13, 2, 4, 18, 3, 15,
/// 10, 14, 5, 6, 17). An action with covers is several acts, and each says
/// the rows it changed. A row that is said whole (a pool, a market's pots,
/// its clock, a token's debt, a no-chase row, a generation of a level, a
/// position) is said ONCE, as the action leaves it, where it was first
/// said; a token's debt and a no-chase row in the order of their keys.
/// Everything else is said each time, in the order made.
fn in_order(said: Vec<Event>) -> Vec<Event> {
    use crate::ui;
    // An event's number, and the row it says whole (none: said each time).
    fn what(e: &Event) -> (u8, Option<[u64; 4]>) {
        let row = |a: u64, b: u64, c: u64, d: u64| Some([a, b, c, d]);
        match e {
            Event::MarketCreated(..) => (ui::MARKET_CREATED, None),
            Event::PoolChanged(p, _) => (ui::POOL_CHANGED, row(p.id as u64, 0, 0, 0)),
            Event::LevelChanged(g) => (
                ui::LEVEL_CHANGED,
                row(g.market as u64, g.side as u64, g.rank as u64, g.g as u64),
            ),
            Event::Traded { .. } => (ui::TRADED, None),
            Event::OrderChanged(..) => (ui::ORDER_CHANGED, None),
            Event::OrderUnpaid { .. } => (ui::ORDER_UNPAID, None),
            Event::ConfigChanged(..) => (ui::CONFIG_CHANGED, None),
            Event::ClockChanged(c) => (ui::CLOCK_CHANGED, row(c.market as u64, 0, 0, 0)),
            Event::SurchargeChanged(s) => (ui::SURCHARGE_CHANGED, row(s.market as u64, 0, 0, 0)),
            Event::ParamsChanged(..) => (ui::PARAMS_CHANGED, None),
            Event::OpenChanged(..) => (ui::OPEN_CHANGED, None),
            Event::PositionChanged {
                account, market, ..
            } => (
                ui::POSITION_CHANGED,
                row(account.value, *market as u64, 0, 0),
            ),
            Event::DebtChanged(d) => (ui::DEBT_CHANGED, row(d.market as u64, d.token as u64, 0, 0)),
            Event::ChaseChanged(c) => (
                ui::CHASE_CHANGED,
                row(c.market as u64, c.token as u64, 0, 0),
            ),
            Event::CoverMade { .. } => (ui::COVER_MADE, None),
            Event::Covered { .. } => (ui::COVERED, None),
        }
    }
    let mut kept: Vec<(u8, Option<[u64; 4]>, Event)> = Vec::new();
    for e in said {
        let (number, row) = what(&e);
        let first = match row {
            Some(_) => kept.iter_mut().find(|k| k.0 == number && k.1 == row),
            None => None,
        };
        match first {
            Some(slot) => slot.2 = e,
            None => kept.push((number, row, e)),
        }
    }
    let by_key = |n: u8| n == ui::DEBT_CHANGED || n == ui::CHASE_CHANGED;
    kept.sort_by_key(|(n, row, _)| {
        let place = ex_model::stage2::event_place(*n);
        (place, row.filter(|_| by_key(*n)))
    });
    kept.into_iter().map(|k| k.2).collect()
}

/// A world tried on: the layer, over the world it will be written to.
pub struct Trial<'a, W: World> {
    under: &'a RefCell<W>,
    l: Layer,
}

impl<W: World> Clone for Trial<'_, W> {
    fn clone(&self) -> Self {
        Trial {
            under: self.under,
            l: self.l.clone(),
        }
    }
}

impl<'a, W: World> Trial<'a, W> {
    pub fn new(under: &'a RefCell<W>) -> Trial<'a, W> {
        Trial {
            under,
            l: Layer::default(),
        }
    }

    /// THE ACTION IS DONE: its rows are written, then what it sent goes
    /// out in the order it was made, and what it said in the fixed order
    /// of one action's events.
    pub fn commit(self) -> R<()> {
        let Trial { under, l } = self;
        let mut guard = under.borrow_mut();
        let w = &mut *guard;
        if let Some((c, true)) = &l.config {
            w.put_config(c);
        }
        if let Some((c, true)) = &l.config2 {
            w.put_config2(c);
        }
        if let Some(next) = l.seq {
            w.put_seq(next);
        }
        // No action tried here removes a market, a pool, a figure, a
        // clock, a pot or a debt row: they are written where they changed.
        for (_, now) in l.markets.changed() {
            w.put_market(now.as_ref().ok_or(FAULT)?);
        }
        for (_, now) in l.pools.changed() {
            w.put_pool(now.as_ref().ok_or(FAULT)?);
        }
        for cell in l.params.0.iter().filter(|(_, c)| c.dirty) {
            w.put_params(*cell.0, cell.1.now.as_ref().ok_or(FAULT)?);
        }
        for (_, now) in l.clocks.changed() {
            w.put_clock(now.as_ref().ok_or(FAULT)?);
        }
        for (_, now) in l.surcharges.changed() {
            w.put_surcharge(now.as_ref().ok_or(FAULT)?);
        }
        for (_, now) in l.debts.changed() {
            w.put_debt(now.as_ref().ok_or(FAULT)?);
        }
        // A row removed is removed AS THE CHAIN HAS IT: a table takes its
        // second keys from the row it is handed.
        for (base, now) in l.positions.changed() {
            match (base, now) {
                (_, Some(p)) => w.put_position(p),
                (Some(old), None) => w.del_position(old),
                (None, None) => {}
            }
        }
        for (base, now) in l.steps.changed() {
            match (base, now) {
                (_, Some(s)) => w.put_step(s),
                (Some(old), None) => w.del_step(old),
                (None, None) => {}
            }
        }
        for (base, now) in l.heads.changed() {
            match (base, now) {
                (_, Some(h)) => w.put_head(h),
                (Some(old), None) => w.del_head(old.market, old.side, old.rank),
                (None, None) => {}
            }
        }
        for (base, now) in l.gens.changed() {
            match (base, now) {
                (_, Some(g)) => w.put_gen(g),
                (Some(old), None) => w.del_gen(old),
                (None, None) => {}
            }
        }
        for (base, now) in l.orders.changed() {
            match (base, now) {
                (_, Some(o)) => w.put_order(o),
                (Some(old), None) => w.del_order(old),
                (None, None) => {}
            }
        }
        for (base, now) in l.closed.changed() {
            match (base, now) {
                (_, Some(row)) => w.put_closed(row),
                (Some(old), None) => w.del_closed(old),
                (None, None) => {}
            }
        }
        for (_, now) in l.chases.changed() {
            w.put_chase(now.as_ref().ok_or(FAULT)?);
        }
        for (base, now) in l.owed.changed() {
            match (base, now) {
                (_, Some(row)) => w.put_owed(row),
                (Some(old), None) => w.del_owed(old),
                (None, None) => {}
            }
        }
        for (&(market, side, rank), on) in &l.book {
            if *on {
                w.book_add(market, side, rank);
            } else {
                w.book_del(market, side, rank);
            }
        }
        let mut said = Vec::new();
        for out in l.out {
            match out {
                Out::Transfer(token, from, to, amount, terms, leg) => {
                    w.transfer(token, &from, &to, amount, terms, &leg)?
                }
                Out::Open(token, at, terms) => w.open_row(token, &at, terms),
                Out::Mint(token, amount) => w.mint(token, amount),
                Out::Burn(token, amount) => w.burn(token, amount),
                Out::Said(e) => said.push(e),
                Out::Indexed(r) => w.index(r),
            }
        }
        for e in in_order(said) {
            w.emit(e);
        }
        Ok(())
    }

    /// What the action notes of its covers.
    pub fn notes(&mut self) -> &mut crate::cover::Notes {
        &mut self.l.notes
    }

    /// A position as it was BEFORE the action (as the world under the
    /// layer has it): one read, kept.
    pub fn position_before(&mut self, account: AccountNumber, market: u32) -> Option<PositionRow> {
        let under = self.under;
        let key = (account.value, market);
        let read = || under.borrow_mut().position(account, market);
        self.l.positions.cell(&key, read).base.clone()
    }

    /// A step's row as it was before the action: one read, kept.
    pub fn step_before(&mut self, market: u32, token: u32, step: i32) -> Option<StepRow> {
        let under = self.under;
        let key = (market, token, crate::margin::step_key(step));
        let read = || under.borrow_mut().step(market, token, step);
        self.l.steps.cell(&key, read).base.clone()
    }

    /// What a row of the token service held before the action, and what
    /// it holds now. None: the action neither looked at it nor moved
    /// anything of it (and the row is not asked for).
    pub fn held_moved(&mut self, token: u32, at: &Address) -> Option<(u64, u64)> {
        if !self.l.held.contains_key(&held(token, at)) {
            return None;
        }
        let now = self.look(token, at).amount;
        let before = self.purse(token, at).seen.map_or(0, |l| l.amount);
        Some((before, now))
    }

    /// A row of the token service in the layer; not asked for.
    fn purse(&mut self, token: u32, at: &Address) -> &mut Purse {
        self.l.held.entry(held(token, at)).or_default()
    }

    /// The best level of the world under the layer from a rank on. An
    /// answer says that no level lies between the rank asked and the
    /// level answered, so it answers every rank between the two as well:
    /// the world under the layer is asked once for each stretch.
    fn under_best(&mut self, market: u32, side: u8, rank: u32) -> Option<u32> {
        let known = if side == BID {
            let range = (market, side, rank)..=(market, side, u32::MAX);
            let asked = self.l.book_under.range(range).next();
            asked.filter(|(_, r)| r.is_none_or(|r| r <= rank))
        } else {
            let range = (market, side, 0)..=(market, side, rank);
            let asked = self.l.book_under.range(range).next_back();
            asked.filter(|(_, r)| r.is_none_or(|r| r >= rank))
        };
        if let Some((_, r)) = known {
            return *r;
        }
        let r = self.under.borrow_mut().best_from(market, side, rank);
        self.l.book_under.insert((market, side, rank), r);
        r
    }

    /// The first step of the world under the layer from a rung on, asked
    /// once for each stretch (as [`Trial::under_best`]). The row answered
    /// is the layer's read of that row.
    fn under_step(&mut self, market: u32, token: u32, rung: u32) -> Option<u32> {
        let range = (market, token, 0)..=(market, token, rung);
        let asked = self.l.steps_under.range(range).next_back();
        if let Some((_, r)) = asked.filter(|(_, r)| r.is_none_or(|r| r >= rung)) {
            return *r;
        }
        let row = self.under.borrow_mut().step_from(market, token, rung);
        let r = row.as_ref().map(|s| s.rung);
        if let (Some(s), Some(r)) = (row, r) {
            self.l.steps.0.entry((market, token, r)).or_insert(Cell {
                now: Some(s.clone()),
                base: Some(s),
                dirty: false,
            });
        }
        self.l.steps_under.insert((market, token, rung), r);
        r
    }

    /// The layer's own first step from a rung on.
    fn own_step(&self, market: u32, token: u32, rung: u32) -> Option<StepRow> {
        let range = (market, token, rung)..=(market, token, u32::MAX);
        self.l.steps.0.range(range).find_map(|(_, c)| c.now.clone())
    }

    /// A COPY OF THIS TRIAL IS DROPPED: what it read of the world under
    /// the layers and this trial has not read is kept (rows as they are
    /// there, what the token service's rows hold there, the next `seq`).
    /// Nothing the copy wrote, sent or said.
    pub fn learn(&mut self, dropped: Trial<'a, W>) {
        let (mine, theirs) = (&mut self.l, dropped.l);
        if mine.config.is_none() {
            mine.config = theirs.config.filter(|c| !c.1);
        }
        if mine.config2.is_none() {
            mine.config2 = theirs.config2.filter(|c| !c.1);
        }
        mine.seq_under = mine.seq_under.or(theirs.seq_under);
        mine.markets.learn(theirs.markets);
        mine.pools.learn(theirs.pools);
        mine.params.learn(theirs.params);
        mine.clocks.learn(theirs.clocks);
        mine.surcharges.learn(theirs.surcharges);
        mine.positions.learn(theirs.positions);
        mine.steps.learn(theirs.steps);
        mine.debts.learn(theirs.debts);
        mine.heads.learn(theirs.heads);
        mine.gens.learn(theirs.gens);
        mine.orders.learn(theirs.orders);
        mine.closed.learn(theirs.closed);
        mine.chases.learn(theirs.chases);
        mine.owed.learn(theirs.owed);
        for (key, purse) in theirs.held {
            let known = mine.held.entry(key).or_default();
            known.seen = known.seen.or(purse.seen);
        }
        for (key, answer) in theirs.book_under {
            mine.book_under.entry(key).or_insert(answer);
        }
        for (key, answer) in theirs.steps_under {
            mine.steps_under.entry(key).or_insert(answer);
        }
        for (key, list) in theirs.lists {
            mine.lists.entry(key).or_insert(list);
        }
        if mine.now.get().is_none() {
            mine.now.set(theirs.now.get());
        }
    }
}

/// The trial copy itself does not add up: never said by a rule.
const FAULT: &str = "fault: trial";

/// What only the chain itself can do: no action tried here asks for it.
fn not_here(what: &str) -> ! {
    panic!("the trial copy was asked for {what}")
}

impl<W: World> World for Trial<'_, W> {
    fn ex(&self) -> AccountNumber {
        self.under.borrow().ex()
    }
    fn sender(&self) -> AccountNumber {
        self.under.borrow().sender()
    }
    fn now(&self) -> u32 {
        if let Some(now) = self.l.now.get() {
            return now;
        }
        let now = self.under.borrow().now();
        self.l.now.set(Some(now));
        now
    }

    fn config(&mut self) -> ConfigRow {
        let under = self.under;
        self.l
            .config
            .get_or_insert_with(|| (under.borrow_mut().config(), false))
            .0
            .clone()
    }
    fn put_config(&mut self, c: &ConfigRow) {
        self.l.config = Some((c.clone(), true));
    }
    fn market(&mut self, id: u32) -> Option<MarketRow> {
        let under = self.under;
        self.l.markets.get(&id, || under.borrow_mut().market(id))
    }
    fn put_market(&mut self, m: &MarketRow) {
        let under = self.under;
        self.l
            .markets
            .set(&m.id, Some(m.clone()), || under.borrow_mut().market(m.id));
    }
    fn market_of_pair(&mut self, lo: u32, hi: u32, fee_ppm: u32) -> bool {
        // No market is made here.
        self.under.borrow_mut().market_of_pair(lo, hi, fee_ppm)
    }
    fn pool(&mut self, id: u32) -> Option<PoolRow> {
        let under = self.under;
        self.l.pools.get(&id, || under.borrow_mut().pool(id))
    }
    fn put_pool(&mut self, p: &PoolRow) {
        let under = self.under;
        self.l
            .pools
            .set(&p.id, Some(p.clone()), || under.borrow_mut().pool(p.id));
    }
    fn accepted(&mut self, token: u32) -> bool {
        self.under.borrow_mut().accepted(token)
    }
    fn set_accepted(&mut self, _: u32, _: u32) {
        not_here("set_accepted")
    }
    fn share_of(&mut self, token: u32) -> u32 {
        self.under.borrow_mut().share_of(token)
    }
    fn seq(&mut self) -> u64 {
        let under = self.under;
        match self.l.seq {
            Some(next) => next,
            None => *self
                .l
                .seq_under
                .get_or_insert_with(|| under.borrow_mut().seq()),
        }
    }
    fn put_seq(&mut self, next: u64) {
        self.l.seq = Some(next);
    }

    fn config2(&mut self) -> Config2Row {
        let under = self.under;
        self.l
            .config2
            .get_or_insert_with(|| (under.borrow_mut().config2(), false))
            .0
            .clone()
    }
    fn put_config2(&mut self, c: &Config2Row) {
        self.l.config2 = Some((c.clone(), true));
    }
    fn params(&mut self, market: u32) -> Option<crate::MarginParams> {
        let under = self.under;
        self.l
            .params
            .get(&market, || under.borrow_mut().params(market))
    }
    fn put_params(&mut self, market: u32, p: &crate::MarginParams) {
        let under = self.under;
        self.l
            .params
            .set(&market, Some(*p), || under.borrow_mut().params(market));
    }
    fn clock(&mut self, market: u32) -> Option<ClockRow> {
        let under = self.under;
        self.l
            .clocks
            .get(&market, || under.borrow_mut().clock(market))
    }
    fn put_clock(&mut self, c: &ClockRow) {
        let under = self.under;
        self.l.clocks.set(&c.market, Some(c.clone()), || {
            under.borrow_mut().clock(c.market)
        });
    }
    fn surcharge(&mut self, market: u32) -> Option<SurchargeRow> {
        let under = self.under;
        self.l
            .surcharges
            .get(&market, || under.borrow_mut().surcharge(market))
    }
    fn put_surcharge(&mut self, s: &SurchargeRow) {
        let under = self.under;
        self.l.surcharges.set(&s.market, Some(*s), || {
            under.borrow_mut().surcharge(s.market)
        });
    }

    fn position(&mut self, account: AccountNumber, market: u32) -> Option<PositionRow> {
        let under = self.under;
        self.l.positions.get(&(account.value, market), || {
            under.borrow_mut().position(account, market)
        })
    }
    fn put_position(&mut self, p: &PositionRow) {
        let under = self.under;
        self.l
            .positions
            .set(&(p.account.value, p.market), Some(p.clone()), || {
                under.borrow_mut().position(p.account, p.market)
            });
    }
    fn del_position(&mut self, p: &PositionRow) {
        let under = self.under;
        self.l
            .positions
            .set(&(p.account.value, p.market), None, || {
                under.borrow_mut().position(p.account, p.market)
            });
    }
    fn step(&mut self, market: u32, token: u32, step: i32) -> Option<StepRow> {
        let under = self.under;
        let key = (market, token, crate::margin::step_key(step));
        self.l
            .steps
            .get(&key, || under.borrow_mut().step(market, token, step))
    }
    fn put_step(&mut self, s: &StepRow) {
        let under = self.under;
        let step = crate::margin::step_of(s);
        self.l
            .steps
            .set(&(s.market, s.token, s.rung), Some(s.clone()), || {
                under.borrow_mut().step(s.market, s.token, step)
            });
    }
    fn del_step(&mut self, s: &StepRow) {
        let under = self.under;
        let step = crate::margin::step_of(s);
        self.l.steps.set(&(s.market, s.token, s.rung), None, || {
            under.borrow_mut().step(s.market, s.token, step)
        });
    }
    fn step_from(&mut self, market: u32, token: u32, rung: u32) -> Option<StepRow> {
        // The steps of the world under the layer are read into the layer
        // one after the other, until none lies before the layer's own
        // first: that one is the answer.
        let mut from = rung;
        loop {
            let mine = self.own_step(market, token, rung);
            if mine.as_ref().is_some_and(|s| from > s.rung) {
                return mine;
            }
            let Some(next) = self.under_step(market, token, from) else {
                return mine;
            };
            match next.checked_add(1) {
                Some(next) => from = next,
                None => return self.own_step(market, token, rung),
            }
        }
    }
    fn closed(&mut self, market: u32, token: u32, rung: u32, round: u32) -> Option<ClosedRow> {
        let under = self.under;
        let key = (market, token, rung, round);
        let read = || under.borrow_mut().closed(market, token, rung, round);
        self.l.closed.get(&key, read)
    }
    fn put_closed(&mut self, c: &ClosedRow) {
        let under = self.under;
        let key = (c.market, c.token, c.rung, c.round);
        let read = || under.borrow_mut().closed(key.0, key.1, key.2, key.3);
        self.l.closed.set(&key, Some(c.clone()), read);
    }
    fn del_closed(&mut self, c: &ClosedRow) {
        let under = self.under;
        let key = (c.market, c.token, c.rung, c.round);
        let read = || under.borrow_mut().closed(key.0, key.1, key.2, key.3);
        self.l.closed.set(&key, None, read);
    }
    fn closed_from(&mut self, market: u32, token: u32, rung: u32, round: u32) -> Option<ClosedRow> {
        // The rows of the world under the layer are read into the layer
        // one after the other, until none lies before the layer's own
        // first: that one is the answer.
        let start = (market, token, rung, round);
        let end = (market, u32::MAX, u32::MAX, u32::MAX);
        let mut from = Some(start);
        loop {
            let mut rows = self.l.closed.0.range(start..=end);
            let mine = rows.find_map(|(k, c)| c.now.clone().map(|row| (*k, row)));
            let Some(at) = from else {
                return mine.map(|m| m.1);
            };
            if mine.as_ref().is_some_and(|(k, _)| *k < at) {
                return mine.map(|m| m.1);
            }
            let next = self.under.borrow_mut().closed_from(at.0, at.1, at.2, at.3);
            let Some(row) = next else {
                return mine.map(|m| m.1);
            };
            let key = (row.market, row.token, row.rung, row.round);
            self.l.closed.cell(&key, || Some(row));
            // The key after it, within the market.
            from = match (
                key.3.checked_add(1),
                key.2.checked_add(1),
                key.1.checked_add(1),
            ) {
                (Some(round), _, _) => Some((market, key.1, key.2, round)),
                (None, Some(rung), _) => Some((market, key.1, rung, 0)),
                (None, None, Some(token)) => Some((market, token, 0, 0)),
                (None, None, None) => None,
            };
        }
    }
    fn closed_back(&mut self, market: u32, token: u32, rung: u32, round: u32) -> Option<ClosedRow> {
        // The same from the end of the step's stretch, downward.
        let start = (market, token, rung, 0);
        let mut from = Some(round);
        loop {
            let rows = self.l.closed.0.range(start..=(market, token, rung, round));
            let mine = rows
                .rev()
                .find_map(|(k, c)| c.now.clone().map(|row| (k.3, row)));
            let Some(at) = from else {
                return mine.map(|m| m.1);
            };
            if mine.as_ref().is_some_and(|(k, _)| *k > at) {
                return mine.map(|m| m.1);
            }
            let next = self.under.borrow_mut().closed_back(market, token, rung, at);
            let Some(row) = next else {
                return mine.map(|m| m.1);
            };
            let key = (row.market, row.token, row.rung, row.round);
            self.l.closed.cell(&key, || Some(row));
            from = key.3.checked_sub(1);
        }
    }
    fn chase(&mut self, market: u32, token: u32) -> Option<ChaseRow> {
        let under = self.under;
        let read = || under.borrow_mut().chase(market, token);
        self.l.chases.get(&(market, token), read)
    }
    fn put_chase(&mut self, c: &ChaseRow) {
        let under = self.under;
        let read = || under.borrow_mut().chase(c.market, c.token);
        self.l
            .chases
            .set(&(c.market, c.token), Some(c.clone()), read);
    }
    fn owed(&mut self, market: u32, token: u32) -> Option<OwedRow> {
        let under = self.under;
        let read = || under.borrow_mut().owed(market, token);
        self.l.owed.get(&(market, token), read)
    }
    fn put_owed(&mut self, o: &OwedRow) {
        let under = self.under;
        let read = || under.borrow_mut().owed(o.market, o.token);
        self.l.owed.set(&(o.market, o.token), Some(o.clone()), read);
    }
    fn del_owed(&mut self, o: &OwedRow) {
        let under = self.under;
        let read = || under.borrow_mut().owed(o.market, o.token);
        self.l.owed.set(&(o.market, o.token), None, read);
    }
    fn member_from(
        &mut self,
        group: (u32, u32, i32, u32),
        seen: u32,
        account: AccountNumber,
    ) -> Option<PositionRow> {
        // The members the world under the layer lists are read into the
        // layer one after the other (a position the layer has already is
        // the layer's: it may stand elsewhere now, or be gone), until none
        // lies before the layer's own first: that one is the answer.
        let start = (seen, account.value);
        let mut from = Some(start);
        loop {
            let live = self.l.positions.0.values().filter_map(|c| c.now.as_ref());
            let mine = live
                .filter(|p| (p.market, p.token, p.step, p.round) == group)
                .filter(|p| (p.seen, p.account.value) >= start)
                .min_by_key(|p| (p.seen, p.account.value))
                .cloned();
            let Some(at) = from else {
                return mine;
            };
            if mine
                .as_ref()
                .is_some_and(|p| (p.seen, p.account.value) < at)
            {
                return mine;
            }
            let asked = AccountNumber::new(at.1);
            let next = self.under.borrow_mut().member_from(group, at.0, asked);
            let Some(row) = next else {
                return mine;
            };
            let key = (row.seen, row.account.value);
            self.l
                .positions
                .cell(&(row.account.value, row.market), || Some(row));
            from = match key.1.checked_add(1) {
                Some(account) => Some((key.0, account)),
                None => key.0.checked_add(1).map(|seen| (seen, 0)),
            };
        }
    }
    fn cover_notes(&mut self) -> Option<&mut crate::cover::Notes> {
        Some(&mut self.l.notes)
    }
    fn debt(&mut self, market: u32, token: u32) -> Option<DebtRow> {
        let under = self.under;
        self.l
            .debts
            .get(&(market, token), || under.borrow_mut().debt(market, token))
    }
    fn put_debt(&mut self, d: &DebtRow) {
        let under = self.under;
        self.l.debts.set(&(d.market, d.token), Some(d.clone()), || {
            under.borrow_mut().debt(d.market, d.token)
        });
    }

    fn head(&mut self, market: u32, side: u8, rank: u32) -> Option<LevelRow> {
        let under = self.under;
        self.l.heads.get(&(market, side, rank), || {
            under.borrow_mut().head(market, side, rank)
        })
    }
    fn put_head(&mut self, h: &LevelRow) {
        let under = self.under;
        self.l
            .heads
            .set(&(h.market, h.side, h.rank), Some(h.clone()), || {
                under.borrow_mut().head(h.market, h.side, h.rank)
            });
    }
    fn del_head(&mut self, market: u32, side: u8, rank: u32) {
        let under = self.under;
        self.l.heads.set(&(market, side, rank), None, || {
            under.borrow_mut().head(market, side, rank)
        });
    }
    fn gen(&mut self, market: u32, side: u8, rank: u32, g: u32) -> Option<GenRow> {
        let under = self.under;
        self.l.gens.get(&(market, side, rank, g), || {
            under.borrow_mut().gen(market, side, rank, g)
        })
    }
    fn put_gen(&mut self, g: &GenRow) {
        let under = self.under;
        self.l
            .gens
            .set(&(g.market, g.side, g.rank, g.g), Some(g.clone()), || {
                under.borrow_mut().gen(g.market, g.side, g.rank, g.g)
            });
    }
    fn del_gen(&mut self, g: &GenRow) {
        let under = self.under;
        self.l.gens.set(&(g.market, g.side, g.rank, g.g), None, || {
            under.borrow_mut().gen(g.market, g.side, g.rank, g.g)
        });
    }
    fn book_add(&mut self, market: u32, side: u8, rank: u32) {
        self.l.book.insert((market, side, rank), true);
    }
    fn book_del(&mut self, market: u32, side: u8, rank: u32) {
        self.l.book.insert((market, side, rank), false);
    }
    fn best_from(&mut self, market: u32, side: u8, rank: u32) -> Option<u32> {
        let bid = side == BID;
        // The layer's own best from the rank on.
        let on = |(k, on): (&(u32, u8, u32), &bool)| on.then_some(k.2);
        let mine = if bid {
            let range = (market, side, 0)..=(market, side, rank);
            self.l.book.range(range).rev().find_map(on)
        } else {
            let range = (market, side, rank)..=(market, side, u32::MAX);
            self.l.book.range(range).find_map(on)
        };
        // The chain's best that the layer knows nothing of, no further
        // than the layer's own.
        let mut from = rank;
        let stored = loop {
            if mine.is_some_and(|m| if bid { from < m } else { from > m }) {
                break None;
            }
            let Some(r) = self.under_best(market, side, from) else {
                break None;
            };
            if !self.l.book.contains_key(&(market, side, r)) {
                break Some(r);
            }
            let next = if bid {
                r.checked_sub(1)
            } else {
                r.checked_add(1)
            };
            match next {
                Some(next) => from = next,
                None => break None,
            }
        };
        match (mine, stored) {
            (Some(a), Some(b)) => Some(if bid { a.max(b) } else { a.min(b) }),
            (a, b) => a.or(b),
        }
    }

    fn order(&mut self, id: u64) -> Option<OrderRow> {
        let under = self.under;
        self.l.orders.get(&id, || under.borrow_mut().order(id))
    }
    fn put_order(&mut self, o: &OrderRow) {
        let under = self.under;
        self.l
            .orders
            .set(&o.id, Some(o.clone()), || under.borrow_mut().order(o.id));
    }
    fn del_order(&mut self, o: &OrderRow) {
        let under = self.under;
        self.l
            .orders
            .set(&o.id, None, || under.borrow_mut().order(o.id));
    }
    fn orders_of(&mut self, owner: AccountNumber, market: u32, limit: usize) -> Vec<OrderRow> {
        let is = |o: &OrderRow| o.owner == owner && o.market == market;
        // The chain's list may name orders the layer has changed or
        // removed: that many more are asked for, and the layer answers
        // for those.
        let known = self
            .l
            .orders
            .0
            .values()
            .filter(|c| c.base.as_ref().is_some_and(is))
            .count();
        // The chain's list is asked for once, unless more is wanted than
        // was asked for and the list did not end.
        let want = limit.saturating_add(known);
        let under = self.under;
        let listed = self.l.lists.entry((owner.value, market));
        let listed = listed.or_insert_with(|| (0, Vec::new()));
        if listed.0 < want && listed.1.len() >= listed.0 {
            *listed = (want, under.borrow_mut().orders_of(owner, market, want));
        }
        let mut list: Vec<OrderRow> = listed.1.iter().take(want).cloned().collect();
        list.retain(|o| !self.l.orders.0.contains_key(&o.id));
        list.extend(
            self.l
                .orders
                .0
                .values()
                .filter_map(|c| c.now.clone().filter(is)),
        );
        list.sort_by_key(|o| o.id);
        list.truncate(limit);
        list
    }

    fn token(&mut self, id: u32) -> Option<TokenInfo> {
        self.under.borrow_mut().token(id)
    }
    fn accept(&mut self, _: u32) {
        not_here("accept")
    }
    fn look(&mut self, token: u32, at: &Address) -> Look {
        let under = self.under;
        let p = self.purse(token, at);
        let seen = *p
            .seen
            .get_or_insert_with(|| under.borrow_mut().look(token, at));
        let amount = (seen.amount as u128 + p.plus).saturating_sub(p.minus);
        Look {
            amount: u64::try_from(amount).unwrap_or(u64::MAX),
            exists: seen.exists || p.plus > 0 || p.opened,
            frozen: seen.frozen,
        }
    }
    fn transfer(
        &mut self,
        token: u32,
        from: &Address,
        to: &Address,
        amount: u64,
        terms: u8,
        leg: &Leg,
    ) -> R<()> {
        // A row the action has looked at is held to what it holds.
        if self.purse(token, from).seen.is_some() && self.look(token, from).amount < amount {
            return Err(NO_FUNDS);
        }
        self.purse(token, from).minus += amount as u128;
        self.purse(token, to).plus += amount as u128;
        self.l
            .out
            .push(Out::Transfer(token, *from, *to, amount, terms, *leg));
        Ok(())
    }
    fn open_row(&mut self, token: u32, at: &Address, terms: u8) {
        self.purse(token, at).opened = true;
        self.l.out.push(Out::Open(token, *at, terms));
    }
    fn new_share_token(&mut self, _: u8) -> u32 {
        not_here("new_share_token")
    }
    fn mint(&mut self, token: u32, amount: u64) {
        let own = Address::own(self.ex());
        self.purse(token, &own).plus += amount as u128;
        self.l.out.push(Out::Mint(token, amount));
    }
    fn burn(&mut self, token: u32, amount: u64) {
        let own = Address::own(self.ex());
        if self.look(token, &own).amount < amount {
            not_here("a burn of more than `ex` holds")
        }
        self.purse(token, &own).minus += amount as u128;
        self.l.out.push(Out::Burn(token, amount));
    }

    fn emit(&mut self, e: Event) {
        self.l.out.push(Out::Said(e));
    }
    fn index(&mut self, r: crate::index::Record) {
        self.l.out.push(Out::Indexed(r));
    }
}
