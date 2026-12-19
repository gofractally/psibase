//! A TRIAL (`actions-2.md` K1b, K3, K5 and K6 as the service has them):
//! the rules run to their end on a COPY of the rows they touch. A trial
//! is a [`World`] over another: every read goes to the world beneath
//! unless the trial has written the row, every write stays in memory, no
//! transfer is sent (a balance is counted here), no event and no record
//! leave. Dropped, it leaves the world beneath exactly as it was.
//!
//! So "the action's own legs as a trial" is the action's own code, not a
//! second arithmetic: what the trial answers is what the action will do.
//!
//! The world beneath is reached through `dyn World`, so a trial inside a
//! trial (K3's search inside K1b's) is the same type and the code is not
//! multiplied.

use super::*;
use std::collections::BTreeMap;

pub struct Trial<'a> {
    base: &'a mut dyn World,
    config: Option<ConfigRow>,
    config2: Option<Config2Row>,
    markets: BTreeMap<u32, MarketRow>,
    pools: BTreeMap<u32, PoolRow>,
    heads: BTreeMap<(u32, u8, u32), Option<LevelRow>>,
    gens: BTreeMap<(u32, u8, u32, u32), Option<GenRow>>,
    /// A level put in the book (true) or taken out of it.
    book: BTreeMap<(u32, u8, u32), bool>,
    orders: BTreeMap<u64, Option<OrderRow>>,
    params: BTreeMap<u32, MarginParams>,
    clocks: BTreeMap<u32, ClockRow>,
    positions: BTreeMap<(u64, u32), Option<PositionRow>>,
    debts: BTreeMap<(u32, u8), DebtRow>,
    lends: BTreeMap<(u32, u8, u32, u32), Option<LendGenRow>>,
    lend_orders: BTreeMap<u64, Option<LendOrderRow>>,
    queues: BTreeMap<u32, QueueRow>,
    qgens: BTreeMap<(u32, u32), Option<QGenRow>>,
    exits: BTreeMap<(u64, u32), Option<ExitRow>>,
    /// The rows of the token service the trial has read or moved.
    rows: Vec<(u32, Address, Look)>,
    seq: u64,
}

impl<'a> Trial<'a> {
    pub fn new(base: &'a mut dyn World) -> Trial<'a> {
        Trial {
            base,
            config: None,
            config2: None,
            markets: BTreeMap::new(),
            pools: BTreeMap::new(),
            heads: BTreeMap::new(),
            gens: BTreeMap::new(),
            book: BTreeMap::new(),
            orders: BTreeMap::new(),
            params: BTreeMap::new(),
            clocks: BTreeMap::new(),
            positions: BTreeMap::new(),
            debts: BTreeMap::new(),
            lends: BTreeMap::new(),
            lend_orders: BTreeMap::new(),
            queues: BTreeMap::new(),
            qgens: BTreeMap::new(),
            exits: BTreeMap::new(),
            rows: Vec::new(),
            seq: 0,
        }
    }

    /// The trial's copy of a row of the token service.
    fn row(&mut self, token: u32, at: &Address) -> &mut Look {
        let found = self
            .rows
            .iter()
            .position(|(t, a, _)| *t == token && a == at);
        let i = match found {
            Some(i) => i,
            None => {
                let look = self.base.look(token, at);
                self.rows.push((token, *at, look));
                self.rows.len() - 1
            }
        };
        &mut self.rows[i].2
    }
}

/// A position's place in the weakest index: (the token it owes, its key, its account).
fn place(row: &PositionRow) -> (u8, u128, u64) {
    let (t, key) =
        crate::debt::weak_key([row.held_base, row.held_quote], [row.ds_base, row.ds_quote]);
    (t, key, row.account.value)
}

impl World for Trial<'_> {
    fn ex(&self) -> AccountNumber {
        self.base.ex()
    }
    fn sender(&self) -> AccountNumber {
        self.base.sender()
    }
    fn now(&self) -> u32 {
        self.base.now()
    }

    fn config(&mut self) -> ConfigRow {
        match &self.config {
            Some(c) => c.clone(),
            None => self.base.config(),
        }
    }
    fn put_config(&mut self, c: &ConfigRow) {
        self.config = Some(c.clone());
    }
    fn market(&mut self, id: u32) -> Option<MarketRow> {
        match self.markets.get(&id) {
            Some(m) => Some(m.clone()),
            None => self.base.market(id),
        }
    }
    fn put_market(&mut self, m: &MarketRow) {
        self.markets.insert(m.id, m.clone());
    }
    fn market_of_pair(&mut self, lo: u32, hi: u32, fee_ppm: u32) -> bool {
        self.base.market_of_pair(lo, hi, fee_ppm)
    }
    fn pool(&mut self, id: u32) -> Option<PoolRow> {
        match self.pools.get(&id) {
            Some(p) => Some(p.clone()),
            None => self.base.pool(id),
        }
    }
    fn put_pool(&mut self, p: &PoolRow) {
        self.pools.insert(p.id, p.clone());
    }
    fn accepted(&mut self, token: u32) -> bool {
        self.base.accepted(token)
    }
    fn set_accepted(&mut self, _: u32, _: u32) {}
    fn share_of(&mut self, token: u32) -> u32 {
        self.base.share_of(token)
    }
    /// A trial names no trade: its transfers and its tape are not sent.
    fn next_seq(&mut self) -> u64 {
        self.seq += 1;
        self.seq
    }

    fn head(&mut self, market: u32, side: u8, rank: u32) -> Option<LevelRow> {
        match self.heads.get(&(market, side, rank)) {
            Some(h) => h.clone(),
            None => self.base.head(market, side, rank),
        }
    }
    fn put_head(&mut self, h: &LevelRow) {
        self.heads
            .insert((h.market, h.side, h.rank), Some(h.clone()));
    }
    fn del_head(&mut self, market: u32, side: u8, rank: u32) {
        self.heads.insert((market, side, rank), None);
    }
    fn gen(&mut self, market: u32, side: u8, rank: u32, g: u32) -> Option<GenRow> {
        match self.gens.get(&(market, side, rank, g)) {
            Some(row) => row.clone(),
            None => self.base.gen(market, side, rank, g),
        }
    }
    fn put_gen(&mut self, g: &GenRow) {
        self.gens
            .insert((g.market, g.side, g.rank, g.g), Some(g.clone()));
    }
    fn del_gen(&mut self, g: &GenRow) {
        self.gens.insert((g.market, g.side, g.rank, g.g), None);
    }
    fn book_add(&mut self, market: u32, side: u8, rank: u32) {
        self.book.insert((market, side, rank), true);
    }
    fn book_del(&mut self, market: u32, side: u8, rank: u32) {
        self.book.insert((market, side, rank), false);
    }
    fn best(&mut self, market: u32, side: u8) -> Option<u32> {
        // The best of the world beneath that the trial has not taken away.
        let mut stored = self.base.best(market, side);
        while let Some(rank) = stored {
            if self.book.get(&(market, side, rank)) == Some(&false) {
                stored = self.base.best_beyond(market, side, rank);
            } else {
                break;
            }
        }
        let added = self
            .book
            .range((market, side, 0)..=(market, side, u32::MAX))
            .filter(|(_, on)| **on)
            .map(|(k, _)| k.2);
        if side == math::BID {
            stored.max(added.max())
        } else {
            match (stored, added.min()) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            }
        }
    }
    fn best_beyond(&mut self, market: u32, side: u8, rank: u32) -> Option<u32> {
        let mut stored = self.base.best_beyond(market, side, rank);
        while let Some(r) = stored {
            if self.book.get(&(market, side, r)) == Some(&false) {
                stored = self.base.best_beyond(market, side, r);
            } else {
                break;
            }
        }
        let added = self
            .book
            .range((market, side, 0)..=(market, side, u32::MAX))
            .filter(|(_, on)| **on)
            .map(|(k, _)| k.2);
        if side == math::BID {
            stored.max(added.filter(|r| *r < rank).max())
        } else {
            match (stored, added.filter(|r| *r > rank).min()) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            }
        }
    }

    fn order(&mut self, id: u64) -> Option<OrderRow> {
        match self.orders.get(&id) {
            Some(o) => o.clone(),
            None => self.base.order(id),
        }
    }
    fn put_order(&mut self, o: &OrderRow) {
        self.orders.insert(o.id, Some(o.clone()));
    }
    fn del_order(&mut self, o: &OrderRow) {
        self.orders.insert(o.id, None);
    }
    /// (No action that is tried lists a person's orders.)
    fn orders_of(&mut self, owner: AccountNumber, market: u32, limit: usize) -> Vec<OrderRow> {
        self.base.orders_of(owner, market, limit)
    }

    fn config2(&mut self) -> Config2Row {
        match &self.config2 {
            Some(c) => c.clone(),
            None => self.base.config2(),
        }
    }
    fn put_config2(&mut self, c: &Config2Row) {
        self.config2 = Some(c.clone());
    }
    fn params(&mut self, market: u32) -> Option<MarginParams> {
        match self.params.get(&market) {
            Some(p) => Some(*p),
            None => self.base.params(market),
        }
    }
    fn put_params(&mut self, market: u32, p: &MarginParams) {
        self.params.insert(market, *p);
    }
    fn clock(&mut self, market: u32) -> Option<ClockRow> {
        match self.clocks.get(&market) {
            Some(c) => Some(c.clone()),
            None => self.base.clock(market),
        }
    }
    fn put_clock(&mut self, c: &ClockRow) {
        self.clocks.insert(c.market, c.clone());
    }
    fn position(&mut self, account: AccountNumber, market: u32) -> Option<PositionRow> {
        match self.positions.get(&(account.value, market)) {
            Some(p) => p.clone(),
            None => self.base.position(account, market),
        }
    }
    fn put_position(&mut self, p: &PositionRow) {
        self.positions
            .insert((p.account.value, p.market), Some(p.clone()));
    }
    fn del_position(&mut self, account: AccountNumber, market: u32) {
        self.positions.insert((account.value, market), None);
    }
    /// The index beneath, without the positions the trial has written,
    /// and the trial's own positions, each in its place.
    fn weak(&mut self, market: u32, t: u8, skip: u32) -> Option<PositionRow> {
        let mut mine: Vec<&PositionRow> = self
            .positions
            .iter()
            .filter(|((_, mk), _)| *mk == market)
            .filter_map(|(_, row)| row.as_ref())
            .filter(|row| place(row).0 == t)
            .collect();
        mine.sort_by_key(|row| place(row));
        let mut mine = mine.into_iter().cloned().peekable();
        let (mut read, mut left) = (0u32, skip);
        let mut stored: Option<PositionRow> = None;
        loop {
            while stored.is_none() {
                let Some(row) = self.base.weak(market, t, read) else {
                    break;
                };
                read += 1;
                if !self.positions.contains_key(&(row.account.value, market)) {
                    stored = Some(row);
                }
            }
            let first_is_mine = match (mine.peek(), &stored) {
                (None, None) => return None,
                (Some(_), None) => true,
                (None, Some(_)) => false,
                (Some(m), Some(s)) => place(m) < place(s),
            };
            let row = if first_is_mine {
                mine.next()
            } else {
                stored.take()
            };
            if left == 0 {
                return row;
            }
            left -= 1;
        }
    }
    fn debt(&mut self, market: u32, t: u8) -> Option<DebtRow> {
        match self.debts.get(&(market, t)) {
            Some(d) => Some(d.clone()),
            None => self.base.debt(market, t),
        }
    }
    fn put_debt(&mut self, d: &DebtRow) {
        self.debts.insert((d.market, d.t), d.clone());
    }
    fn lend_gen(&mut self, market: u32, side: u8, rank: u32, g: u32) -> Option<LendGenRow> {
        match self.lends.get(&(market, side, rank, g)) {
            Some(l) => l.clone(),
            None => self.base.lend_gen(market, side, rank, g),
        }
    }
    fn put_lend_gen(&mut self, l: &LendGenRow) {
        self.lends
            .insert((l.market, l.side, l.rank, l.g), Some(l.clone()));
    }
    fn del_lend_gen(&mut self, l: &LendGenRow) {
        self.lends.insert((l.market, l.side, l.rank, l.g), None);
    }
    /// The index beneath, without the generations the trial has written,
    /// and the trial's own with `SL > 0`, each in its place.
    fn lend_levels(
        &mut self,
        market: u32,
        side: u8,
        lo: u32,
        hi: u32,
        best_first: bool,
        limit: u32,
    ) -> Vec<LendGenRow> {
        if lo > hi {
            return Vec::new();
        }
        let mine: Vec<LendGenRow> = self
            .lends
            .range((market, side, lo, 0)..=(market, side, hi, u32::MAX))
            .filter_map(|(_, l)| l.clone())
            .filter(|l| l.sl > 0)
            .collect();
        // What the trial has written of this side hides as many rows beneath, at most.
        let written = self
            .lends
            .range((market, side, 0, 0)..=(market, side, u32::MAX, u32::MAX))
            .count() as u32;
        let mut all: Vec<LendGenRow> = self
            .base
            .lend_levels(
                market,
                side,
                lo,
                hi,
                best_first,
                limit.saturating_add(written),
            )
            .into_iter()
            .filter(|l| !self.lends.contains_key(&(l.market, l.side, l.rank, l.g)))
            .chain(mine)
            .collect();
        all.sort_by_key(|l| (l.rank, l.g));
        if best_first == (side == math::BID) {
            all.reverse();
        }
        all.truncate(limit as usize);
        all
    }
    fn lend_order(&mut self, id: u64) -> Option<LendOrderRow> {
        match self.lend_orders.get(&id) {
            Some(o) => o.clone(),
            None => self.base.lend_order(id),
        }
    }
    fn put_lend_order(&mut self, o: &LendOrderRow) {
        self.lend_orders.insert(o.id, Some(o.clone()));
    }
    fn del_lend_order(&mut self, o: &LendOrderRow) {
        self.lend_orders.insert(o.id, None);
    }

    fn queue(&mut self, market: u32) -> Option<QueueRow> {
        match self.queues.get(&market) {
            Some(q) => Some(q.clone()),
            None => self.base.queue(market),
        }
    }
    fn put_queue(&mut self, q: &QueueRow) {
        self.queues.insert(q.market, q.clone());
    }
    fn qgen(&mut self, market: u32, g: u32) -> Option<QGenRow> {
        match self.qgens.get(&(market, g)) {
            Some(row) => row.clone(),
            None => self.base.qgen(market, g),
        }
    }
    fn put_qgen(&mut self, g: &QGenRow) {
        self.qgens.insert((g.market, g.g), Some(g.clone()));
    }
    fn del_qgen(&mut self, g: &QGenRow) {
        self.qgens.insert((g.market, g.g), None);
    }
    /// (Read only to say event 12, which a trial does not send.)
    fn newest_qgen(&mut self, market: u32) -> Option<u32> {
        let mine = self
            .qgens
            .range((market, 0)..=(market, u32::MAX))
            .filter(|(_, row)| row.is_some())
            .map(|(k, _)| k.1)
            .max();
        self.base.newest_qgen(market).max(mine)
    }
    fn exit(&mut self, account: AccountNumber, market: u32) -> Option<ExitRow> {
        match self.exits.get(&(account.value, market)) {
            Some(e) => e.clone(),
            None => self.base.exit(account, market),
        }
    }
    fn put_exit(&mut self, e: &ExitRow) {
        self.exits
            .insert((e.account.value, e.market), Some(e.clone()));
    }
    fn del_exit(&mut self, e: &ExitRow) {
        self.exits.insert((e.account.value, e.market), None);
    }

    fn token(&mut self, id: u32) -> Option<TokenInfo> {
        self.base.token(id)
    }
    fn accept(&mut self, _: u32) {}
    fn look(&mut self, token: u32, at: &Address) -> Look {
        *self.row(token, at)
    }
    /// Counted, not sent. (The rules ask for the funds before they take
    /// them, so a trial never counts a row under nothing.)
    fn transfer(&mut self, token: u32, from: &Address, to: &Address, amount: u64, _: u8, _: &Leg) {
        let row = self.row(token, from);
        row.amount = row.amount.saturating_sub(amount);
        let row = self.row(token, to);
        row.amount = row.amount.saturating_add(amount);
        row.exists = true;
    }
    fn open_row(&mut self, token: u32, at: &Address, _: u8) {
        self.row(token, at).exists = true;
    }
    /// (No action that is tried makes a market.)
    fn new_share_token(&mut self, _: u8) -> u32 {
        0
    }
    fn mint(&mut self, _: u32, _: u64) {}
    fn burn(&mut self, _: u32, _: u64) {}

    fn emit(&mut self, _: Event) {}
    fn index(&mut self, _: crate::index::Record) {}
}
