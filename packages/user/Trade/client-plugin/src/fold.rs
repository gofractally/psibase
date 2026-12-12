//! What the plugin holds, and how an event changes it. Nothing here
//! touches the host: answers come in as values, events as records, and
//! what a view is to be told goes out as a `Delta`.
//!
//! THE COST OF AN EVENT (the owner asked):
//! - `poolChanged`, `balanceChanged`, `poolShareChanged`, `marketCreated`,
//!   `traded`, `activity`: one map entry written, one row in the delta.
//! - `levelChanged`: a binary search in the held side of the book (at
//!   most a few hundred rows) and one row moved in or out; then ONLY the
//!   user's orders resting in that very generation of that level are
//!   looked up (a hash of generation -> order ids) and their two figures
//!   worked out again. An order elsewhere is not looked at. With no order
//!   of the user's at the level nothing more is done.
//! - `orderChanged`: one map entry.
//! The events of one message are applied as a SET and the orders derived
//! after the last (Amendment 1, A10: the order of events inside an action
//! is not part of the standard).

use crate::api::{Activity, Balance, Delta, Level, Market, Order, Share, TokenInfo, Trade};
use crate::math;
use crate::wire::{self, Event};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

/// A price as one number that sorts by value: `m` is always 512..=1023,
/// so the exponent decides first.
pub fn price_key(m: u16, x: i8) -> u32 {
    (((x as i32 + 64) as u32) << 10) | (m as u32 & 1023)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GenKey {
    pub market: u32,
    pub side: u8,
    pub price: u32,
    pub generation: u32,
}

/// A generation's figures, as last said.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Gen {
    pub r: u64,
    pub s: u128,
    pub acc: u128,
    pub open: bool,
}

/// A level of the held book: its open generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BookRow {
    pub m: u16,
    pub x: i8,
    pub generation: u32,
    pub gen: Gen,
}

impl BookRow {
    pub fn key(&self) -> u32 {
        price_key(self.m, self.x)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Side {
    /// Best first: a bid's highest price, an ask's lowest.
    pub rows: Vec<BookRow>,
    /// The node has levels past the last one held.
    pub more: bool,
    pub cursor: String,
    pub as_of: u32,
    pub loaded: bool,
}

/// One of the user's orders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Held {
    pub id: u64,
    pub market: u32,
    pub side: u8,
    pub m: u16,
    pub x: i8,
    pub generation: u32,
    pub s: u128,
    pub acc0: u128,
    pub taken: u64,
    pub remaining: u64,
    /// `claimable + taken`: kept so that a claim can be applied where the
    /// generation's own figures were never said (an order read by query
    /// whose level has not changed since).
    pub earned: u64,
    /// The query said the order's generation is closed (`open: false`).
    pub said_closed: bool,
}

impl Held {
    pub fn gen_key(&self) -> GenKey {
        GenKey { market: self.market, side: self.side, price: price_key(self.m, self.x), generation: self.generation }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Own {
    pub loaded: bool,
    pub as_of: u32,
    pub market: u32,
    pub balances: BTreeMap<u32, u64>,
    pub shares: BTreeMap<u32, u64>,
    pub orders: BTreeMap<u64, Held>,
    pub more_orders: bool,
    pub orders_cursor: String,
    /// Generation -> the user's orders in it.
    pub by_gen: HashMap<GenKey, Vec<u64>>,
}

/// Events kept for a while: a read that was on its way when they came is
/// brought up to date from them when its answer is in.
pub const BACKLOG: usize = 4096;

#[derive(Debug, Default)]
pub struct State {
    /// This service's account and the signed-in user's, as numbers (0: nobody).
    pub service: u64,
    pub user: u64,
    /// The highest block an event message named.
    pub head: u32,
    pub markets: BTreeMap<u32, Market>,
    pub more_markets: bool,
    pub markets_as_of: u32,
    /// The open market; 0: none.
    pub market: u32,
    pub market_as_of: u32,
    pub book: [Side; 2],
    pub own: Own,
    /// Figures of the generations the user has orders in, and of those
    /// said in the newest block (an order of that block may follow in the
    /// next message).
    pub gens: HashMap<GenKey, Gen>,
    pub recent: Vec<GenKey>,
    pub recent_block: u32,
    pub backlog: VecDeque<(u32, Event)>,
}

pub fn market_row(id: u32, base: u32, quote: u32, pool: [u64; 5]) -> Market {
    let [pool_base, pool_quote, shares, fee_base, fee_quote] = pool.map(|v| v.to_string());
    Market { id, base, quote, pool_base, pool_quote, shares, fee_base, fee_quote }
}

fn level_row(market: u32, side: u8, row: &BookRow, gone: bool) -> Level {
    Level { market, side, m: row.m, x: row.x, generation: row.generation, remaining: row.gen.r.to_string(), gone }
}

/// What is touched while a message's events are applied; the orders are
/// derived from it after the last.
#[derive(Default)]
pub struct Touched {
    gens: Vec<GenKey>,
    orders: Vec<u64>,
    gone: Vec<Order>,
}

impl State {
    pub fn levels(&self, side: u8) -> Vec<Level> {
        self.book[side as usize & 1].rows.iter().map(|row| level_row(self.market, side, row, false)).collect()
    }

    fn gen_of(&self, key: &GenKey) -> Option<Gen> {
        if let Some(gen) = self.gens.get(key) {
            return Some(*gen);
        }
        // The held book has the open generation of its levels.
        let side = &self.book[key.side as usize & 1];
        if key.market != self.market || !side.loaded {
            return None;
        }
        self.find(key.side, key.price).ok().map(|at| side.rows[at]).filter(|row| row.generation == key.generation).map(|row| row.gen)
    }

    /// Whether the generation is known to be closed: said so, or its
    /// level is held under a later generation.
    fn closed(&self, key: &GenKey) -> bool {
        if let Some(gen) = self.gens.get(key) {
            return !gen.open;
        }
        let side = &self.book[key.side as usize & 1];
        key.market == self.market && side.loaded && self.find(key.side, key.price).ok().is_some_and(|at| side.rows[at].generation > key.generation)
    }

    /// Where a price is in a side (best first), or where it would go.
    fn find(&self, side: u8, price: u32) -> Result<usize, usize> {
        let rows = &self.book[side as usize & 1].rows;
        if side == 0 {
            rows.binary_search_by(|row| price.cmp(&row.key()))
        } else {
            rows.binary_search_by(|row| row.key().cmp(&price))
        }
    }

    pub fn order_row(&self, held: &Held) -> Order {
        Order {
            id: held.id,
            market: held.market,
            side: held.side,
            m: held.m,
            x: held.x,
            generation: held.generation,
            taken: held.taken.to_string(),
            remaining: held.remaining.to_string(),
            claimable: held.earned.saturating_sub(held.taken).to_string(),
            closed: held.said_closed || self.closed(&held.gen_key()),
            gone: false,
        }
    }

    /// Puts an order among those held (from a query's answer or an event).
    pub fn hold(&mut self, held: Held) {
        let key = held.gen_key();
        if let Some(old) = self.own.orders.insert(held.id, held) {
            if old.gen_key() != key {
                self.unlink(old.id, &old.gen_key());
            }
        }
        let ids = self.own.by_gen.entry(key).or_default();
        if !ids.contains(&held.id) {
            ids.push(held.id);
        }
        if !self.gens.contains_key(&key) {
            if let Some(gen) = self.gen_of(&key) {
                self.gens.insert(key, gen);
            }
        }
    }

    fn unlink(&mut self, id: u64, key: &GenKey) {
        if let Some(ids) = self.own.by_gen.get_mut(key) {
            ids.retain(|held| *held != id);
            if ids.is_empty() {
                self.own.by_gen.remove(key);
                if !self.recent.contains(key) {
                    self.gens.remove(key);
                }
            }
        }
    }

    /// An order's two figures from its generation's, where they are known.
    fn derive(&mut self, id: u64) {
        let Some(held) = self.own.orders.get(&id).copied() else { return };
        let Some(gen) = self.gen_of(&held.gen_key()) else { return };
        let remaining = math::remaining(held.s, gen.r, gen.s);
        let earned = math::earned(held.s, gen.acc, held.acc0);
        if let Some(held) = self.own.orders.get_mut(&id) {
            held.remaining = remaining;
            held.earned = earned.max(held.taken);
        }
    }

    fn level_changed(&mut self, block: u32, e: &wire::LevelChanged, delta: &mut Delta, touched: &mut Touched) {
        let key = GenKey { market: e.market, side: e.side & 1, price: price_key(e.m, e.x), generation: e.generation };
        let gen = Gen { r: e.remaining, s: e.shares, acc: e.acc, open: e.open };
        // Kept for the user's orders in it, and for the rest of this block.
        if self.recent_block != block {
            let old = std::mem::take(&mut self.recent);
            for key in old {
                if !self.own.by_gen.contains_key(&key) {
                    self.gens.remove(&key);
                }
            }
            self.recent_block = block;
        }
        self.gens.insert(key, gen);
        self.recent.push(key);
        touched.gens.push(key);
        if e.market != self.market {
            return;
        }
        let side = e.side as usize & 1;
        if !self.book[side].loaded || block <= self.book[side].as_of {
            return;
        }
        let offers = e.open && e.remaining > 0;
        let row = BookRow { m: e.m, x: e.x, generation: e.generation, gen };
        match (self.find(e.side & 1, key.price), offers) {
            (Ok(at), true) => {
                // A closed generation said after its successor changes nothing.
                if self.book[side].rows[at].generation <= e.generation {
                    self.book[side].rows[at] = row;
                    delta.levels.push(level_row(e.market, e.side & 1, &row, false));
                }
            }
            (Ok(at), false) => {
                if self.book[side].rows[at].generation == e.generation {
                    self.book[side].rows.remove(at);
                    delta.levels.push(level_row(e.market, e.side & 1, &row, true));
                }
            }
            (Err(at), true) => {
                // Past the last level held of a side that has more: on a page not read.
                if at == self.book[side].rows.len() && self.book[side].more {
                    return;
                }
                self.book[side].rows.insert(at, row);
                delta.levels.push(level_row(e.market, e.side & 1, &row, false));
            }
            (Err(_), false) => {}
        }
    }

    fn order_changed(&mut self, block: u32, e: &wire::OrderChanged, touched: &mut Touched) {
        if e.account != self.user || !self.own.loaded || e.market != self.own.market || block <= self.own.as_of {
            return;
        }
        if !e.open {
            if let Some(old) = self.own.orders.remove(&e.order) {
                self.unlink(old.id, &old.gen_key());
            }
            touched.gone.push(Order { id: e.order, market: e.market, side: e.side & 1, m: e.m, x: e.x, generation: e.generation, taken: e.taken.to_string(), remaining: "0".into(), claimable: "0".into(), closed: true, gone: true });
            return;
        }
        let before = self.own.orders.get(&e.order).copied();
        let held = Held {
            id: e.order,
            market: e.market,
            side: e.side & 1,
            m: e.m,
            x: e.x,
            generation: e.generation,
            s: e.shares,
            acc0: e.acc0,
            taken: e.taken,
            remaining: before.map_or(0, |b| b.remaining),
            earned: before.map_or(e.taken, |b| b.earned.max(e.taken)),
            said_closed: before.is_some_and(|b| b.said_closed),
        };
        self.hold(held);
        touched.orders.push(e.order);
    }

    /// One event. `delta` collects what a view is told.
    pub fn apply(&mut self, block: u32, event: &Event, delta: &mut Delta, touched: &mut Touched) {
        match event {
            Event::PoolChanged(e) => {
                if block <= self.markets_as_of {
                    return;
                }
                if let Some(row) = self.markets.get_mut(&e.market) {
                    *row = market_row(e.market, row.base, row.quote, [e.pool_base, e.pool_quote, e.shares, e.fee_base, e.fee_quote]);
                    delta.markets.retain(|m| m.id != e.market);
                    delta.markets.push(row.clone());
                }
            }
            Event::MarketCreated(e) => {
                if block <= self.markets_as_of {
                    return;
                }
                let row = self.markets.entry(e.market).or_insert_with(|| market_row(e.market, e.base, e.quote, [0; 5])).clone();
                if !delta.markets.iter().any(|m| m.id == e.market) {
                    delta.markets.push(row);
                }
            }
            Event::LevelChanged(e) => self.level_changed(block, e, delta, touched),
            Event::Traded(e) => {
                if e.market == self.market && block > self.market_as_of {
                    delta.trades.push(Self::trade_row(block, e));
                }
            }
            Event::BalanceChanged(e) => {
                if e.account == self.user && self.own.loaded && block > self.own.as_of {
                    self.own.balances.insert(e.token, e.amount);
                    delta.balances.retain(|b| b.token != e.token);
                    delta.balances.push(Balance { token: e.token, amount: e.amount.to_string() });
                }
            }
            Event::PoolShareChanged(e) => {
                if e.account == self.user && self.own.loaded && block > self.own.as_of {
                    self.own.shares.insert(e.market, e.shares);
                    delta.shares.retain(|s| s.market != e.market);
                    delta.shares.push(Share { market: e.market, shares: e.shares.to_string() });
                }
            }
            Event::OrderChanged(e) => self.order_changed(block, e, touched),
            Event::Activity(e) => {
                if e.account == self.user && self.own.loaded && block > self.own.as_of {
                    delta.activity.push(Self::activity_row(e));
                }
            }
        }
    }

    /// After a message's last event: the orders of every generation that
    /// was said, and every order that was said, each once.
    pub fn finish(&mut self, touched: Touched, delta: &mut Delta) {
        let mut ids: Vec<u64> = touched.orders;
        for key in &touched.gens {
            if let Some(held) = self.own.by_gen.get(key) {
                ids.extend(held.iter().copied());
            }
        }
        let mut seen = HashSet::new();
        for id in ids {
            if !seen.insert(id) {
                continue;
            }
            self.derive(id);
            if let Some(held) = self.own.orders.get(&id) {
                delta.orders.push(self.order_row(held));
            }
        }
        for gone in touched.gone {
            if !self.own.orders.contains_key(&gone.id) {
                delta.orders.retain(|o| o.id != gone.id);
                delta.orders.push(gone);
            }
        }
    }

    /// One message of the event stream: its events applied as a set.
    pub fn apply_message(&mut self, block: u32, events: &[Event]) -> Delta {
        let mut delta = Delta { block, ..Delta::default() };
        let mut touched = Touched::default();
        self.head = self.head.max(block);
        // (A new market first: its pool's figures may stand before it in the message.)
        for event in events.iter().filter(|e| matches!(e, Event::MarketCreated(_))) {
            self.apply(block, event, &mut delta, &mut touched);
        }
        for event in events {
            if !matches!(event, Event::MarketCreated(_)) {
                self.apply(block, event, &mut delta, &mut touched);
            }
            if self.backlog.len() == BACKLOG {
                self.backlog.pop_front();
            }
            self.backlog.push_back((block, event.clone()));
        }
        self.finish(touched, &mut delta);
        delta
    }

    /// After an answer read at an earlier block was put in: the events
    /// that came while it was on its way are applied to it. (`apply`
    /// passes over what is not later than the part it concerns.)
    pub fn catch_up(&mut self) -> Delta {
        let kept: Vec<(u32, Event)> = self.backlog.iter().cloned().collect();
        let mut delta = Delta::default();
        let mut at = 0;
        while at < kept.len() {
            let block = kept[at].0;
            let mut touched = Touched::default();
            let from = at;
            while at < kept.len() && kept[at].0 == block {
                at += 1;
            }
            for (_, event) in kept[from..at].iter().filter(|(_, e)| matches!(e, Event::MarketCreated(_))) {
                self.apply(block, event, &mut delta, &mut touched);
            }
            for (_, event) in kept[from..at].iter().filter(|(_, e)| !matches!(e, Event::MarketCreated(_))) {
                self.apply(block, event, &mut delta, &mut touched);
            }
            self.finish(touched, &mut delta);
        }
        delta
    }

    fn trade_row(block: u32, e: &wire::Traded) -> Trade {
        Trade { market: e.market, side: e.side, base: e.base.to_string(), quote: e.quote.to_string(), fee: e.fee.to_string(), pool_base: e.pool_base.to_string(), legs: e.legs, block, time: 0 }
    }

    fn activity_row(e: &wire::Activity) -> Activity {
        Activity { market: e.market, kind: e.kind, token: e.token, amount: e.amount.to_string(), base: e.base.to_string(), quote: e.quote.to_string(), fee: e.fee.to_string(), order: e.order, time: 0 }
    }

    /// The trades of `market` that came by events in block `from` or
    /// later, newest first. For [`joined`].
    pub fn recent_trades(&self, market: u32, from: u32) -> Vec<Trade> {
        let mut out = Vec::new();
        for (block, event) in self.backlog.iter().rev() {
            if let Event::Traded(e) = event {
                if e.market == market && *block >= from {
                    out.push(Self::trade_row(*block, e));
                }
            }
        }
        out
    }

    /// The same for the user's own history of `market`.
    pub fn recent_activity(&self, market: u32, from: u32) -> Vec<Activity> {
        let mut out = Vec::new();
        for (block, event) in self.backlog.iter().rev() {
            if let Event::Activity(e) = event {
                if e.account == self.user && e.market == market && *block >= from {
                    out.push(Self::activity_row(e));
                }
            }
        }
        out
    }

    pub fn is_empty(delta: &Delta) -> bool {
        delta.time == 0 && delta.markets.is_empty() && delta.levels.is_empty() && delta.trades.is_empty() && delta.balances.is_empty() && delta.shares.is_empty() && delta.orders.is_empty() && delta.activity.is_empty()
    }
}

/// How many blocks before an answer's own block the events are looked
/// at again: the index answers one block late (the note to Amendment 6:
/// an event of block N is seen by a query once block N + 1 stands), and
/// one more is allowed for.
pub const INDEX_LAG: u32 = 2;

/// A list read by query (newest first) with the rows that came by events
/// put before it, none lost and none twice (Amendment 6, I4: `trades` and
/// `history` are answered from an index that trails the events by about
/// a block).
///
/// `recent` are the events of the last blocks up to and after the
/// answer's own, newest first. The older of them are already in the
/// answer, as its first rows in the same order; the newer are not. So
/// the LONGEST run of the oldest events that equals the answer's first
/// rows is taken as already there, and the rest go before the answer.
/// (The text gives a trade and a history entry no key of its own: this
/// is by content and position. SPEC-PROBLEMS P14.)
pub fn joined<T>(answer: Vec<T>, recent: Vec<T>, same: impl Fn(&T, &T) -> bool) -> Vec<T> {
    let n = recent.len();
    let within = within(&answer, &recent, same);
    let mut out: Vec<T> = recent.into_iter().take(n - within).collect();
    out.extend(answer);
    out
}

/// How many of `recent` (events of the last blocks, newest first) are
/// already in `answer` (a list read from the index, newest first): the
/// longest run of the oldest of them that equals the answer's first
/// rows. The other `recent.len() - within` came after the index's
/// answer: for a list they go before it ([`joined`]); for the candles
/// they are the trades a view folds onto the answer.
pub fn within<T>(answer: &[T], recent: &[T], same: impl Fn(&T, &T) -> bool) -> usize {
    let n = recent.len();
    (0..=n.min(answer.len())).rev().find(|k| recent[n - k..].iter().zip(answer.iter()).all(|(a, b)| same(a, b))).unwrap_or(0)
}

/// Whether a trade read from the list and one that came by its event are
/// the same record: every field of `traded` (the event has no time, and
/// the list no block).
pub fn same_trade(a: &Trade, b: &Trade) -> bool {
    Trade { block: 0, time: 0, ..a.clone() } == Trade { block: 0, time: 0, ..b.clone() }
}

/// The same for a history entry: every field of `activity`.
pub fn same_activity(a: &Activity, b: &Activity) -> bool {
    Activity { time: 0, ..a.clone() } == Activity { time: 0, ..b.clone() }
}

/// Whether the wallet's plugin is asked how a token is written: only for
/// an account. (`user`: the host's word for who is signed in; empty for a
/// visitor.) The wallet reads a host that is not public.
pub fn asks_the_wallet(user: &str) -> bool {
    !user.is_empty()
}

/// Whether the service's events are followed: only for an account (the
/// node gives a guest's connection the blocks and no service's events).
pub fn follows(user: &str) -> bool {
    !user.is_empty()
}

/// A token nothing is known of but its number: no name, and its decimal
/// places not known (amounts of it are in its smallest unit).
pub fn unknown_token(id: u32) -> TokenInfo {
    TokenInfo { id, precision: 0, label: format!("Token {id}"), known: false }
}
