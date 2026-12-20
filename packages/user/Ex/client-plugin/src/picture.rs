//! THE PICTURE: what the plugin holds of the service's state, and how the
//! service's UI events are folded into it (`live.md`). Pure: no host, no
//! clock of its own, nothing read here.
//!
//! Three parts, each the answer of ONE subscription and then only events:
//!
//! - [`Base`]: the configuration and the pages of the market list held.
//! - [`Open`]: one market that a view has open: its pool, its book (the
//!   best levels a side), its tape, and the candle and pool-point series a
//!   view asked for.
//! - [`Mine`]: the person's orders in EVERY market. (Their balances are no
//!   part of the picture: the wallet says them, `seam_held`.)
//!
//! Every event carries new absolute values (R-A): applying one twice, or
//! without the one before it, leaves the fields it names right. The one
//! append, `traded`, is keyed by `seq`.

use ex_model::math::{ASK, BID};
use ex_model::wide::w;
use ex_model::Price;
use std::collections::BTreeMap;

pub type Rank = u32;

/// A UI event of `ex`, decoded (`wire::event`). Numbers as in live.md 4.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ev {
    MarketCreated {
        market: u32,
        base: u32,
        quote: u32,
        fee_ppm: u32,
        share_token: u32,
        base_precision: u8,
        side_pool_of: u32,
    },
    PoolChanged {
        market: u32,
        x: u64,
        y: u64,
        t: u64,
        fx: u64,
        fy: u64,
        time: u32,
    },
    LevelChanged {
        market: u32,
        side: u8,
        m: u16,
        x: i8,
        generation: u32,
        r: u64,
        s: u128,
        acc: u128,
        open: bool,
    },
    Traded {
        market: u32,
        side: u8,
        base: u64,
        quote: u64,
        fee: u64,
        pool_base: u64,
        levels: u32,
        px: Px,
        time: u32,
        seq: u64,
    },
    OrderChanged {
        /// The order's owner: the account's NUMBER, as the event has it.
        account: u64,
        order: u64,
        market: u32,
        side: u8,
        m: u16,
        x: i8,
        generation: u32,
        s: u128,
        acc0: u128,
        kind: u8,
        open: bool,
    },
    ConfigChanged {
        max_levels: u32,
    },
}

pub const DAY: u32 = 86_400;
pub const INTERVALS: [u32; 6] = [60, 300, 900, 3600, 14_400, 86_400];
/// The trades of a market the picture keeps. The device's own bound: the
/// node keeps fewer, one ring row a market (`ex_index::tape::TAPE`, list
/// (16)), and what the device has heard is its own (live.md 5, `trades`).
pub const TAPE_KEPT: usize = 500;
/// Candles and pool points kept per interval.
pub const SERIES_KEPT: usize = 1440;

/// A printed price (lists 13, 14): `m * 2^x` quote atoms per base atom,
/// `m`'s top bit set, so two prices compare by `x`, then `m`.
pub type Px = (u32, i8);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Candle {
    pub start: u32,
    /// The price reached (`px`) of the trade that set each.
    pub open: Px,
    pub high: Px,
    pub low: Px,
    pub close: Px,
    pub base: u64,
    pub quote: u64,
}

/// `a` is a higher price than `b`.
pub fn higher(a: Px, b: Px) -> bool {
    (a.1, a.0) > (b.1, b.0)
}

impl Candle {
    fn of(start: u32, t: &Trade) -> Candle {
        Candle {
            start,
            open: t.px,
            high: t.px,
            low: t.px,
            close: t.px,
            base: t.base,
            quote: t.quote,
        }
    }
    fn add(&mut self, t: &Trade) {
        if higher(t.px, self.high) {
            self.high = t.px;
        }
        if higher(self.low, t.px) {
            self.low = t.px;
        }
        self.close = t.px;
        self.base = self.base.saturating_add(t.base);
        self.quote = self.quote.saturating_add(t.quote);
    }
    /// `t` into the candle of its interval in `series`.
    fn put(series: &mut BTreeMap<u32, Candle>, start: u32, t: &Trade) {
        match series.get_mut(&start) {
            Some(candle) => candle.add(t),
            None => {
                series.insert(start, Candle::of(start, t));
            }
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Trade {
    pub seq: u64,
    pub side: u8,
    pub base: u64,
    pub quote: u64,
    pub fee: u64,
    /// The price reached.
    pub px: Px,
    pub time: u32,
}

/// One interval of a pool: the closing reserves WITH their fee pots and the
/// shares (event 1), and the fees taken in the interval (event 3).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Point {
    pub start: u32,
    pub base: u64,
    pub quote: u64,
    pub shares: u64,
    pub fee_base: u64,
    pub fee_quote: u64,
}

/// A market: what never changes, its pool (event 1), and its last trade
/// and day (event 3).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MarketP {
    pub id: u32,
    pub base: u32,
    pub quote: u32,
    pub bp: u8,
    pub fee_ppm: u32,
    pub share_token: u32,
    /// 0: none.
    pub side_pool_of: u32,
    pub x: u64,
    pub y: u64,
    pub t: u64,
    pub fx: u64,
    pub fy: u64,
    pub last: Option<Px>,
    /// The seq of the trade `last` is of; 0: as the load said it.
    pub last_seq: u64,
    pub prev_close: Option<Px>,
    pub day: Option<Candle>,
    /// The values of the load: live only through an open book.
    pub best_bid: Option<Price>,
    pub best_ask: Option<Price>,
}

impl MarketP {
    pub fn created(e: &Ev) -> Option<MarketP> {
        match *e {
            Ev::MarketCreated {
                market,
                base,
                quote,
                fee_ppm,
                share_token,
                base_precision,
                side_pool_of,
            } => Some(MarketP {
                id: market,
                base,
                quote,
                bp: base_precision,
                fee_ppm,
                share_token,
                side_pool_of,
                ..MarketP::default()
            }),
            _ => None,
        }
    }

    /// Event 1.
    fn pool(&mut self, e: &Ev) {
        if let Ev::PoolChanged {
            market,
            x,
            y,
            t,
            fx,
            fy,
            ..
        } = *e
        {
            if market == self.id {
                (self.x, self.y, self.t, self.fx, self.fy) = (x, y, t, fx, fy);
            }
        }
    }

    /// The turn of the day, worked out when an event or a view comes after
    /// it: `prevClose` becomes `last` and `day` starts empty. No timer.
    pub fn roll(&mut self, now: u32) {
        let today = now - now % DAY;
        if self.day.is_some_and(|d| d.start < today) {
            self.prev_close = self.last;
            self.day = None;
        }
    }

    /// Event 3 (a trade newer than the one `last` is of).
    pub fn trade(&mut self, t: &Trade) {
        if t.seq <= self.last_seq {
            return;
        }
        self.roll(t.time);
        self.last_seq = t.seq;
        // Lists 13, 14: every trade says the price it reached; the amounts say none.
        self.last = Some(t.px);
        let start = t.time - t.time % DAY;
        match &mut self.day {
            Some(day) if day.start == start => day.add(t),
            _ => self.day = Some(Candle::of(start, t)),
        }
    }
}

fn trade_of(e: &Ev) -> Option<(u32, Trade)> {
    match *e {
        Ev::Traded {
            market,
            side,
            base,
            quote,
            fee,
            px,
            time,
            seq,
            ..
        } => Some((
            market,
            Trade {
                seq,
                side,
                base,
                quote,
                fee,
                px,
                time,
            },
        )),
        _ => None,
    }
}

/// The block a trade was made in.
pub fn block_of(seq: u64) -> u32 {
    (seq >> 32) as u32
}

// ------------------------------------------------------------------ Base

/// The configuration and the pages of the market list held.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Base {
    pub block: u32,
    /// The newest CHAIN time heard of (the time of a trade or a pool
    /// change; at the load, the start of the newest day held). The turn of
    /// the day goes by it, never by the device's clock. 0: none known.
    pub chain_time: u32,
    /// The block the answer was read at.
    pub loaded: u32,
    pub followed: bool,
    pub max_levels: u32,
    /// The last block whose trades the list rows' `last`, `prevClose` and
    /// `day` held at the load.
    pub index_block: u32,
    /// The index had not the load's block: ONE read brings the rows' last
    /// trades when a later block is heard of (live.md 2, item 4).
    pub behind: bool,
    /// The handover read was asked for (it is asked for once).
    pub handover_asked: bool,
    /// Trades heard while the index was behind: folded in after the
    /// handover read, which holds the ones before them.
    pub waiting: Vec<(u32, Trade)>,
    pub markets: BTreeMap<u32, MarketP>,
    /// Markets beyond the pages held exist.
    pub more: bool,
}

impl Base {
    pub fn apply(&mut self, block: u32, e: &Ev) {
        self.block = self.block.max(block);
        match e {
            Ev::MarketCreated { market, .. } => {
                // A new market arrives whole, where the pages held reach the end of the list.
                if !self.more
                    || self
                        .markets
                        .keys()
                        .next_back()
                        .is_some_and(|last| market <= last)
                {
                    self.markets
                        .entry(*market)
                        .or_insert_with(|| MarketP::created(e).expect("event 0"));
                }
            }
            Ev::PoolChanged { market, time, .. } => {
                self.chain_time = self.chain_time.max(*time);
                if let Some(m) = self.markets.get_mut(market) {
                    m.pool(e);
                }
            }
            Ev::Traded { market, time, .. } => {
                self.chain_time = self.chain_time.max(*time);
                let (_, t) = trade_of(e).expect("event 3");
                if self.behind {
                    self.waiting.push((*market, t));
                } else if let Some(m) = self.markets.get_mut(market) {
                    m.trade(&t);
                }
            }
            Ev::ConfigChanged { max_levels } => self.max_levels = *max_levels,
            _ => {}
        }
    }
}

impl Base {
    /// A later block was heard of while the index was behind the load:
    /// the one handover read of the list is due.
    pub fn handover_due(&self) -> bool {
        self.behind && !self.handover_asked && self.block > self.loaded
    }

    /// The handover read's rows, the index now holding every block up to
    /// `index_block`: their last trade and day replace the load's, and the
    /// trades heard since that the index has not yet follow, by seq.
    pub fn caught(&mut self, rows: Vec<MarketP>, index_block: u32) {
        let through = ((index_block as u64) << 32) | 0xffff_ffff;
        for row in rows {
            if let Some(held) = self.markets.get_mut(&row.id) {
                (held.last, held.prev_close, held.day, held.last_seq) =
                    (row.last, row.prev_close, row.day, through);
            }
        }
        self.behind = false;
        for (market, t) in std::mem::take(&mut self.waiting) {
            if let Some(m) = self.markets.get_mut(&market) {
                m.trade(&t);
            }
        }
    }
}

// ------------------------------------------------------------------ Open

/// The open generation of one price level: what `book` lists.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Gen {
    pub generation: u32,
    pub r: u64,
    pub s: u128,
    pub acc: u128,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Side {
    /// By rank. Bids: the best is the highest; asks: the lowest.
    pub levels: BTreeMap<Rank, Gen>,
    /// The last page said there are levels beyond the ones held.
    pub more: bool,
}

/// How many levels a side the picture holds at least while more exist.
pub fn book_kept(max_levels: u32) -> usize {
    max_levels.max(100) as usize
}

impl Side {
    /// The rank is beyond the worst level held (and so not pictured while `more`).
    fn beyond(&self, side: u8, rank: Rank) -> bool {
        match side {
            BID => self.levels.keys().next().is_none_or(|worst| rank < *worst),
            _ => self
                .levels
                .keys()
                .next_back()
                .is_none_or(|worst| rank > *worst),
        }
    }

    /// Best first.
    pub fn best_first(&self, side: u8) -> Box<dyn Iterator<Item = (&Rank, &Gen)> + '_> {
        match side {
            BID => Box::new(self.levels.iter().rev()),
            _ => Box::new(self.levels.iter()),
        }
    }

    /// The worst level held: where a deeper page starts.
    pub fn worst(&self, side: u8) -> Option<Rank> {
        match side {
            BID => self.levels.keys().next().copied(),
            _ => self.levels.keys().next_back().copied(),
        }
    }

    /// Event 2 for this side. A level beyond the ones held, while more
    /// exist there, is not pictured: a deeper page brings it when the
    /// levels held run dry.
    #[allow(clippy::too_many_arguments)]
    fn level(
        &mut self,
        side: u8,
        rank: Rank,
        generation: u32,
        r: u64,
        s: u128,
        acc: u128,
        open: bool,
    ) {
        if self.more && self.beyond(side, rank) {
            return;
        }
        match (open && r > 0).then_some(Gen {
            generation,
            r,
            s,
            acc,
        }) {
            // A newer generation, or new figures of the one held.
            Some(gen) => {
                if self
                    .levels
                    .get(&rank)
                    .is_none_or(|held| held.generation <= generation)
                {
                    self.levels.insert(rank, gen);
                }
            }
            // The generation held is empty or closed: the level leaves the
            // picture. (An older generation's event says nothing of the one held.)
            None => {
                if self
                    .levels
                    .get(&rank)
                    .is_some_and(|held| held.generation <= generation)
                {
                    self.levels.remove(&rank);
                }
            }
        }
    }

    /// Events have removed levels and fewer than `max_levels` are held
    /// while the last page said there were more: ONE more page is read.
    pub fn runs_dry(&self, max_levels: u32) -> bool {
        self.more && self.levels.len() < max_levels as usize
    }

    /// The deeper page (read at the block of the last event heard, or
    /// later): its levels join the ones held.
    pub fn page(&mut self, levels: Vec<(Rank, Gen)>, more: bool) {
        for (rank, gen) in levels {
            self.levels.entry(rank).or_insert(gen);
        }
        self.more = more;
    }
}

/// One market a view has open.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Open {
    pub block: u32,
    /// The newest CHAIN time heard of: the time of the newest trade or
    /// pool change. 0: none known.
    pub chain_time: u32,
    /// The time of the last pool change HEARD (event 1). 0: none since the load.
    pub pool_time: u32,
    /// The block the answer was read at.
    pub loaded: u32,
    pub followed: bool,
    pub market: MarketP,
    pub max_levels: u32,
    /// [bids, asks].
    pub sides: [Side; 2],
    /// By seq; the newest [`TAPE_KEPT`].
    pub tape: BTreeMap<u64, Trade>,
    /// The last block whose trades the load held. While it is behind the
    /// load's block, the trades between are asked for once
    /// (`tradesAfter`), and nothing derived from trades moves until then.
    pub index_block: u32,
    pub caught_up: bool,
    /// Trades up to this seq are in `market.last`, `day` and every series.
    pub folded: u64,
    /// By interval: loaded when a view asks (a navigation), then kept by
    /// events. Closed intervals never change.
    pub candles: BTreeMap<u32, BTreeMap<u32, Candle>>,
    pub points: BTreeMap<u32, BTreeMap<u32, Point>>,
}

fn keep<T>(series: &mut BTreeMap<u32, T>) {
    while series.len() > SERIES_KEPT {
        series.pop_first();
    }
}

impl Open {
    /// Events 1 and 3 carry the block's time: a pool point and a candle
    /// are of the interval that time is in. No clock of the device.
    pub fn apply(&mut self, block: u32, e: &Ev) {
        self.block = self.block.max(block);
        match e {
            Ev::PoolChanged {
                market,
                x,
                y,
                t,
                fx,
                fy,
                time,
            } if *market == self.market.id => {
                self.market.pool(e);
                self.chain_time = self.chain_time.max(*time);
                self.pool_time = *time;
                for (interval, series) in &mut self.points {
                    let start = time - time % interval;
                    let point = series.entry(start).or_insert(Point {
                        start,
                        ..Point::default()
                    });
                    (point.base, point.quote, point.shares) =
                        (x.saturating_add(*fx), y.saturating_add(*fy), *t);
                    keep(series);
                }
            }
            Ev::LevelChanged {
                market,
                side,
                m,
                x,
                generation,
                r,
                s,
                acc,
                open,
            } if *market == self.market.id && *side <= ASK => {
                let rank = Price { m: *m, x: *x }.rank();
                self.sides[*side as usize].level(*side, rank, *generation, *r, *s, *acc, *open);
            }
            Ev::Traded { market, .. } if *market == self.market.id => {
                let (_, trade) = trade_of(e).expect("event 3");
                self.chain_time = self.chain_time.max(trade.time);
                self.tape.entry(trade.seq).or_insert(trade);
                while self.tape.len() > TAPE_KEPT {
                    self.tape.pop_first();
                }
                if self.caught_up {
                    self.fold();
                }
            }
            Ev::ConfigChanged { max_levels } => self.max_levels = *max_levels,
            _ => {}
        }
    }

    /// The trades not yet in what is derived from trades, oldest first.
    fn fold(&mut self) {
        let fresh: Vec<Trade> = self
            .tape
            .range(self.folded + 1..)
            .map(|(_, t)| *t)
            .collect();
        for t in fresh {
            self.market.trade(&t);
            for (interval, series) in &mut self.candles {
                let start = t.time - t.time % interval;
                Candle::put(series, start, &t);
                keep(series);
            }
            for (interval, series) in &mut self.points {
                let start = t.time - t.time % interval;
                // The fees of an interval with no pool change are in no point (live.md 5).
                if let Some(point) = series.get_mut(&start) {
                    match t.side {
                        0 => point.fee_quote = point.fee_quote.saturating_add(t.fee),
                        _ => point.fee_base = point.fee_base.saturating_add(t.fee),
                    }
                }
            }
            self.folded = t.seq;
        }
    }

    /// The handover read's answer (`tradesAfter`): the trades the index had
    /// not at the load. Merged by seq; then everything derived follows.
    pub fn caught(&mut self, rows: Vec<Trade>) {
        for t in rows {
            self.tape.entry(t.seq).or_insert(t);
        }
        while self.tape.len() > TAPE_KEPT {
            self.tape.pop_first();
        }
        self.caught_up = true;
        self.fold();
    }

    /// A later block was heard of while the index was behind the load:
    /// the one handover read is due.
    pub fn handover_due(&self) -> bool {
        !self.caught_up && self.block > self.loaded
    }

    /// A series a view asked for, as the node holds it at `index_block`
    /// (candles: newest first or in any order). The trades held that are
    /// newer are added on top.
    pub fn candles_read(&mut self, interval: u32, index_block: u32, rows: Vec<Candle>) {
        let mut series: BTreeMap<u32, Candle> = rows.into_iter().map(|c| (c.start, c)).collect();
        for t in self
            .tape
            .values()
            .filter(|t| block_of(t.seq) > index_block && t.seq <= self.folded)
        {
            let start = t.time - t.time % interval;
            Candle::put(&mut series, start, t);
        }
        keep(&mut series);
        self.candles.insert(interval, series);
    }

    pub fn points_read(&mut self, interval: u32, index_block: u32, rows: Vec<Point>) {
        let mut series: BTreeMap<u32, Point> = rows.into_iter().map(|p| (p.start, p)).collect();
        let now = self.pool_time;
        // A pool change heard that the index has not yet: its point, at its own time.
        if self.block > index_block && now > 0 {
            let start = now - now % interval;
            let m = &self.market;
            let point = series.entry(start).or_insert(Point {
                start,
                ..Point::default()
            });
            (point.base, point.quote, point.shares) =
                (m.x.saturating_add(m.fx), m.y.saturating_add(m.fy), m.t);
        }
        for t in self
            .tape
            .values()
            .filter(|t| block_of(t.seq) > index_block && t.seq <= self.folded)
        {
            if let Some(point) = series.get_mut(&(t.time - t.time % interval)) {
                match t.side {
                    0 => point.fee_quote = point.fee_quote.saturating_add(t.fee),
                    _ => point.fee_base = point.fee_base.saturating_add(t.fee),
                }
            }
        }
        keep(&mut series);
        self.points.insert(interval, series);
    }

    pub fn best(&self, side: u8) -> Option<Price> {
        self.sides[side as usize]
            .best_first(side)
            .next()
            .map(|(rank, _)| Price::from_rank(*rank))
    }
}

// ------------------------------------------------------------------ Mine

/// One of the person's orders: what `orderChanged` or the load said, and
/// what follows from the public figures of its generation (live.md 3).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MyOrder {
    pub id: u64,
    pub market: u32,
    pub side: u8,
    pub m: u16,
    pub x: i8,
    pub generation: u32,
    pub s: u128,
    /// The level's `acc` when the order joined or was last paid.
    pub acc0: u128,
    pub kind: u8,
    pub remaining: u64,
    /// `floor(s * (acc - acc0) / 2^64)`: what it earned since it joined or was last paid, which is
    /// what it can claim.
    pub earned: u64,
    pub open: bool,
}

impl MyOrder {
    pub fn claimable(&self) -> u64 {
        self.earned
    }
    fn at(&self) -> (u32, u8, u16, i8, u32) {
        (self.market, self.side, self.m, self.x, self.generation)
    }
    /// live.md section 3, from the figures of a `levelChanged`.
    pub fn follow(&mut self, r: u64, s_all: u128, acc: u128, open: bool) {
        self.remaining = match s_all {
            0 => 0,
            _ => w(self.s)
                .mul(w(r))
                .div_floor(w(s_all))
                .to_u64()
                .unwrap_or(u64::MAX),
        };
        self.earned = w(self.s)
            .mul(w(acc.saturating_sub(self.acc0)))
            .shr(64)
            .to_u64()
            .unwrap_or(u64::MAX);
        self.open = open;
    }
}

/// The person's orders in every market.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mine {
    pub block: u32,
    pub followed: bool,
    /// Whose orders: the account's NUMBER.
    pub user: u64,
    pub orders: BTreeMap<u64, MyOrder>,
    /// The `levelChanged` of the block being heard: an order placed in an
    /// action finds its generation's figures here (levels come before
    /// orders within an action).
    pub recent: (u32, Vec<((u32, u8, u16, i8, u32), (u64, u128, u128, bool))>),
    /// Orders whose generation's figures were not known when they arrived:
    /// none in a stream that keeps the contract's order of events.
    pub unknown: u32,
}

impl Mine {
    pub fn apply(&mut self, block: u32, e: &Ev) {
        self.block = self.block.max(block);
        if self.recent.0 != block {
            self.recent = (block, Vec::new());
        }
        match e {
            Ev::LevelChanged {
                market,
                side,
                m,
                x,
                generation,
                r,
                s,
                acc,
                open,
            } => {
                let at = (*market, *side, *m, *x, *generation);
                for order in self.orders.values_mut().filter(|o| o.at() == at) {
                    order.follow(*r, *s, *acc, *open);
                }
                self.recent.1.retain(|(key, _)| *key != at);
                self.recent.1.push((at, (*r, *s, *acc, *open)));
            }
            Ev::OrderChanged {
                account,
                order,
                market,
                side,
                m,
                x,
                generation,
                s,
                acc0,
                kind,
                open,
            } if *account == self.user => {
                // `open` false: the order is gone (the model and the service
                // send its last `s` with it, not 0: CONTRACT-NOTES).
                if !*open {
                    self.orders.remove(order);
                    return;
                }
                match self
                    .orders
                    .get_mut(order)
                    .filter(|held| held.s == *s && held.generation == *generation)
                {
                    // The same shares of the same generation: the order was PAID (a claim of an open
                    // generation, which sends no `levelChanged`). Rule 8's last line: it stands at its
                    // level's `acc` from then on, so it has earned nothing since; what rests is as held.
                    // (Whether its generation is open is the level's to say.)
                    Some(held) => {
                        if held.acc0 != *acc0 {
                            held.acc0 = *acc0;
                            held.earned = 0;
                        }
                    }
                    None => {
                        let mut new = MyOrder {
                            id: *order,
                            market: *market,
                            side: *side,
                            m: *m,
                            x: *x,
                            generation: *generation,
                            s: *s,
                            acc0: *acc0,
                            kind: *kind,
                            remaining: 0,
                            earned: 0,
                            open: true,
                        };
                        match self.recent.1.iter().find(|(key, _)| *key == new.at()) {
                            Some((_, (r, s_all, acc, open))) => new.follow(*r, *s_all, *acc, *open),
                            None => self.unknown += 1,
                        }
                        self.orders.insert(*order, new);
                    }
                }
            }
            _ => {}
        }
    }

    /// Per token: what the person's open orders hold (in the token each
    /// offers) and what they can collect (in the token each receives).
    pub fn in_orders(
        &self,
        markets: &dyn Fn(u32) -> Option<(u32, u32)>,
    ) -> BTreeMap<u32, (u64, u64)> {
        let mut out: BTreeMap<u32, (u64, u64)> = BTreeMap::new();
        for o in self.orders.values() {
            let Some((base, quote)) = markets(o.market) else {
                continue;
            };
            let (offers, receives) = if o.side == BID {
                (quote, base)
            } else {
                (base, quote)
            };
            let held = out.entry(offers).or_default();
            held.0 = held.0.saturating_add(o.remaining);
            let due = out.entry(receives).or_default();
            due.1 = due.1.saturating_add(o.claimable());
        }
        out
    }
}

// --------------------------------------------------------------- Picture

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Picture {
    pub base: Option<Base>,
    pub open: BTreeMap<u32, Open>,
    pub mine: Option<Mine>,
}

impl Picture {
    /// A market as the picture has it: the open one first (its book is live).
    pub fn market(&self, id: u32) -> Option<&MarketP> {
        self.open
            .get(&id)
            .map(|o| &o.market)
            .or_else(|| self.base.as_ref().and_then(|b| b.markets.get(&id)))
    }

    pub fn max_levels(&self) -> u32 {
        self.base
            .as_ref()
            .map(|b| b.max_levels)
            .or_else(|| self.open.values().next().map(|o| o.max_levels))
            .unwrap_or(ex_model::math::MAX_LEVELS_DEFAULT)
    }

    /// The block of the last event or answer of any part.
    pub fn block(&self) -> u32 {
        let parts = self
            .base
            .iter()
            .map(|b| b.block)
            .chain(self.open.values().map(|o| o.block))
            .chain(self.mine.iter().map(|m| m.block));
        parts.max().unwrap_or(0)
    }

    /// Every part held is followed (the node sends this plugin its events).
    pub fn followed(&self) -> bool {
        self.base.as_ref().is_none_or(|b| b.followed)
            && self.open.values().all(|o| o.followed)
            && self.mine.as_ref().is_none_or(|m| m.followed)
    }

    /// The newest chain time any part heard of. 0: none.
    pub fn chain_time(&self) -> u32 {
        self.base
            .iter()
            .map(|b| b.chain_time)
            .chain(self.open.values().map(|o| o.chain_time))
            .max()
            .unwrap_or(0)
    }

    /// The turn of the day for every market held, by the chain's time.
    pub fn roll(&mut self, now: u32) {
        if let Some(base) = &mut self.base {
            base.markets.values_mut().for_each(|m| m.roll(now));
        }
        self.open.values_mut().for_each(|o| o.market.roll(now));
    }
}
