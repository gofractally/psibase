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
    /// The orders of EVERY market are held and followed (read at once
    /// from a build with Amendment 16, R1, or market by market).
    pub all: bool,
    /// Markets other than `market` whose orders are held too, each with
    /// the block its orders were read at.
    pub others: BTreeMap<u32, u32>,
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
    /// The service settles an account's orders by itself where an action
    /// needs it (Amendment 15): nothing is put in front of an action.
    /// Learned from the account's first read (`Order.page`).
    pub collects: bool,
    /// Each market's best bid and best ask as far as known (Amendment 16,
    /// R4): read by `spreads`, then kept by `levelChanged` where that
    /// suffices (a better level is the new best; the best level going
    /// leaves the side not known until it is read again).
    pub best: BTreeMap<u32, [Best; 2]>,
    /// The block the best prices were read at: a `levelChanged` of a
    /// later block changes them.
    pub best_as_of: u32,
}

/// A side's best price: not known, known to be empty, or the price.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Best {
    #[default]
    Unknown,
    Empty,
    At(u16, i8),
}

pub fn market_row(id: u32, base: u32, quote: u32, pool: [u64; 5]) -> Market {
    let [pool_base, pool_quote, shares, fee_base, fee_quote] = pool.map(|v| v.to_string());
    Market { id, base, quote, pool_base, pool_quote, shares, fee_base, fee_quote, ..Market::default() }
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
    /// A market's row as a view is told it: with its best prices as far as known.
    pub fn with_best(&self, mut row: Market) -> Market {
        let [bid, ask] = self.best.get(&row.id).copied().unwrap_or_default();
        (row.bid_m, row.bid_x, row.bid_known) = match bid {
            Best::Unknown => (0, 0, false),
            Best::Empty => (0, 0, true),
            Best::At(m, x) => (m, x, true),
        };
        (row.ask_m, row.ask_x, row.ask_known) = match ask {
            Best::Unknown => (0, 0, false),
            Best::Empty => (0, 0, true),
            Best::At(m, x) => (m, x, true),
        };
        row
    }

    /// The markets as a view is told them.
    pub fn market_rows(&self) -> Vec<Market> {
        self.markets.values().map(|row| self.with_best(row.clone())).collect()
    }

    /// A `levelChanged` of any market against what is known of that
    /// market's best prices. True: the best of its side changed.
    fn best_changed(&mut self, e: &wire::LevelChanged) -> bool {
        let side = e.side as usize & 1;
        let Some(best) = self.best.get_mut(&e.market) else { return false };
        let offers = e.open && e.remaining > 0;
        let price = price_key(e.m, e.x);
        let next = match (best[side], offers) {
            (Best::Unknown, _) => Best::Unknown,
            (Best::Empty, true) => Best::At(e.m, e.x),
            (Best::Empty, false) => Best::Empty,
            (Best::At(m, x), true) => {
                let held = price_key(m, x);
                // A bid is better higher, an ask lower.
                if if side == 0 { price > held } else { price < held } { Best::At(e.m, e.x) } else { Best::At(m, x) }
            }
            // The best level itself offers nothing any more: the next one is not known here.
            (Best::At(m, x), false) => if price_key(m, x) == price { Best::Unknown } else { Best::At(m, x) },
        };
        std::mem::replace(&mut best[side], next) != next
    }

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
        if block > self.best_as_of && self.best_changed(e) {
            if let Some(row) = self.markets.get(&e.market) {
                let row = self.with_best(row.clone());
                delta.markets.retain(|m| m.id != e.market);
                delta.markets.push(row);
            }
        }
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
        if e.account != self.user || !self.own.loaded {
            return;
        }
        // The open market's orders, and those of every market where they are held; each from the block it was read at.
        let as_of = if e.market == self.own.market || (self.own.all && !self.own.others.contains_key(&e.market)) {
            self.own.as_of
        } else {
            match self.own.others.get(&e.market) {
                Some(as_of) => *as_of,
                None => return,
            }
        };
        if block <= as_of {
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
                    let row = row.clone();
                    delta.markets.retain(|m| m.id != e.market);
                    delta.markets.push(self.with_best(row));
                }
            }
            Event::MarketCreated(e) => {
                if block <= self.markets_as_of {
                    return;
                }
                let row = self.markets.entry(e.market).or_insert_with(|| market_row(e.market, e.base, e.quote, [0; 5])).clone();
                // (A market made after the best prices were read has no order yet: both sides are known to be empty.)
                if !self.best.is_empty() {
                    self.best.entry(e.market).or_insert([Best::Empty; 2]);
                }
                if !delta.markets.iter().any(|m| m.id == e.market) {
                    delta.markets.push(self.with_best(row));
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
                    delta.activity.push(Self::activity_row(block, e));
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

    fn activity_row(block: u32, e: &wire::Activity) -> Activity {
        Activity { market: e.market, kind: e.kind, token: e.token, amount: e.amount.to_string(), base: e.base.to_string(), quote: e.quote.to_string(), fee: e.fee.to_string(), order: e.order, time: 0, block }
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

    /// The same for the user's own history of `market` (none: of every market).
    pub fn recent_activity(&self, market: Option<u32>, from: u32) -> Vec<Activity> {
        let mut out = Vec::new();
        for (block, event) in self.backlog.iter().rev() {
            if let Event::Activity(e) = event {
                if e.account == self.user && market.is_none_or(|m| e.market == m) && *block >= from {
                    out.push(Self::activity_row(*block, e));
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
    Activity { time: 0, block: 0, ..a.clone() } == Activity { time: 0, block: 0, ..b.clone() }
}

/// Whether a refusal of the account's first read names `activity`
/// (Amendment 16, R3) and not an order's `page` (Amendment 15, P9) as the
/// field the build lacks: a build with 15 and without 16.
pub fn lacks_only_activity(refusal: &str) -> bool {
    refusal.contains("activity") && !refusal.contains("page")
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

// ---- what an action needs, and the orders that are settled in front of it ----
//
// THE ONE BALANCE (the owner, 2026-12-12): a person sees ONE figure for a
// token: what the service holds for them PLUS what their orders have
// earned and not yet been paid (and, for an order whose price level has
// ended, what it still offered, which comes back with it). Nothing asks
// the person to collect anything.
//
// So that the figure can be SPENT as shown, a build of the service that
// does not settle an account's orders by itself is helped here, out of
// sight: an action that spends a token (place, take, withdraw, join) is
// sent with `claim` actions of the account's own orders IN FRONT of it,
// in the same transaction. THE RULE:
// - only if the stored balance does not cover what the action needs;
// - only orders that would pay the token needed (proceeds, or what comes
//   back from an ended level), the one that pays most first (the lower id
//   on a tie), until stored + chosen covers the need;
// - at most `MOST_CLAIMS` (16) claims in one transaction, over all the
//   tokens the action needs.
// This is the one place that decides it (`State::collects`): a build that
// settles what an action needs by itself (Amendment 15) gets nothing in
// front, and "cancel all" is its one action `cancelAll`.
//
// HOW A BUILD IS KNOWN TO HAVE THE RULE (asked once, with no action of
// the user's): Amendment 15, P9 gives an order the field `page`. The
// account's first read asks it; a build that answers it has Amendment 15
// (P3 and `cancelAll` came with it), a build that refuses the field has
// not, and is asked once more without it (SPEC-PROBLEMS P20).

/// The most `claim` actions put in front of one action, and the most
/// `cancel` actions of one "cancel all" transaction.
pub const MOST_CLAIMS: usize = 16;

/// How much of a token an action needs: `None` where the plugin cannot
/// say (a buy with no limit): then everything the orders would pay of it.
pub type Need = (u32, Option<u64>);

impl State {
    /// What settling an order now would pay: (the token it earns, its
    /// proceeds not yet paid) and (the token it offers, what comes back:
    /// only where its level has ended).
    pub fn pays(&self, held: &Held) -> [(u32, u64); 2] {
        let Some(market) = self.markets.get(&held.market) else { return [(0, 0); 2] };
        let (offered, earned) = if held.side & 1 == 0 { (market.quote, market.base) } else { (market.base, market.quote) };
        let closed = held.said_closed || self.closed(&held.gen_key());
        [(earned, held.earned.saturating_sub(held.taken)), (offered, if closed { held.remaining } else { 0 })]
    }

    /// The orders to claim in front of an action that needs `needs`, by
    /// the rule above. Empty where the stored balances cover it.
    pub fn claims_for(&self, needs: &[Need]) -> Vec<u64> {
        let mut chosen: Vec<u64> = Vec::new();
        if self.collects {
            return chosen;
        }
        // (What the orders already chosen pay, of every token: a claim pays up to two.)
        let mut coming: BTreeMap<u32, u64> = BTreeMap::new();
        for (token, need) in needs {
            let have = self.own.balances.get(token).copied().unwrap_or(0).saturating_add(coming.get(token).copied().unwrap_or(0));
            let mut short = match need {
                Some(need) if *need <= have => continue,
                Some(need) => Some(need - have),
                None => None,
            };
            let mut paying: Vec<(u64, u64)> = self
                .own
                .orders
                .values()
                .filter(|held| !chosen.contains(&held.id))
                .filter_map(|held| {
                    let pays: u64 = self.pays(held).iter().filter(|(t, _)| t == token).map(|(_, amount)| *amount).sum();
                    (pays > 0).then_some((pays, held.id))
                })
                .collect();
            paying.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
            for (pays, id) in paying {
                if chosen.len() >= MOST_CLAIMS || short == Some(0) {
                    break;
                }
                chosen.push(id);
                if let Some(held) = self.own.orders.get(&id) {
                    for (t, amount) in self.pays(held) {
                        *coming.entry(t).or_default() += amount;
                    }
                }
                short = short.map(|s| s.saturating_sub(pays));
            }
        }
        chosen
    }

    /// The first orders of "cancel all": the account's orders held in
    /// `market` (0: in every market), oldest first, at most
    /// `MOST_CLAIMS`; and how many are left after them.
    pub fn cancels(&self, market: u32) -> (Vec<u64>, u32) {
        let all: Vec<u64> = self.own.orders.values().filter(|held| market == 0 || held.market == market).map(|held| held.id).collect();
        let ids: Vec<u64> = all.iter().copied().take(MOST_CLAIMS).collect();
        let left = (all.len() - ids.len()) as u32;
        (ids, left)
    }

    /// What `join(market, shares)` takes of the two tokens (A1: each part
    /// of the reserves and of the fee pot, rounded up). None: no such market.
    pub fn join_needs(&self, market: u32, shares: u64) -> Option<[Need; 2]> {
        let m = self.markets.get(&market)?;
        let n = |text: &str| text.parse::<u128>().unwrap_or(0);
        let total = n(&m.shares);
        if total == 0 {
            return None;
        }
        let part = |v: u128| (v * shares as u128).div_ceil(total);
        let cap = |v: u128| v.min(u64::MAX as u128) as u64;
        Some([(m.base, Some(cap(part(n(&m.pool_base)) + part(n(&m.fee_base))))), (m.quote, Some(cap(part(n(&m.pool_quote)) + part(n(&m.fee_quote)))))])
    }
}

/// Whether a refusal may be of a claim (or a cancel) that this plugin put
/// into the transaction from a view of the orders that was a moment old
/// (the same account settled the order from another tab or device): the
/// orders are then read again and the transaction is made and sent ONCE
/// more.
pub fn stale_refusal(text: &str) -> bool {
    text.contains("nothing done") || text.contains("no order")
}
