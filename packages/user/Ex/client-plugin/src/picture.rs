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
//! - [`Mine`]: the person's orders in EVERY market, and what they owe in
//!   each. (Their balances, a margin account's too, are no part of the
//!   picture: the wallet says them, `seam_held`.)
//!
//! Every event carries new absolute values (R-A): applying one twice, or
//! without the one before it, leaves the fields it names right. The one
//! append, the tape (`traded` and `coverMade`), is keyed by `seq`.

use ex_model::cover::Chase;
use ex_model::fault::Faults;
use ex_model::margin::{placed_kind, Debt};
use ex_model::math::{ASK, BID};
use ex_model::params::MarginParams;
use ex_model::tape::Row;
use ex_model::wide::w;
use ex_model::wide::W;
use ex_model::Price;
use std::collections::{BTreeMap, BTreeSet};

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
        /// The short names the creator gave the two tokens; empty: none.
        base_name: String,
        quote_name: String,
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
        /// What the generation is still due, and how many orders it has.
        due: u64,
        n: u32,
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
    /// The whole configuration: the level limit and the least take.
    ConfigChanged { max_levels: u32, min_take: u64 },
    /// 8: a market's clock after its step (once a market and block time,
    /// before anything else of the first action that names the market).
    ClockChanged { market: u32, clock: Clock },
    /// 9: a market's two surcharge pots.
    SurchargeChanged { market: u32, base: u64, quote: u64 },
    /// 10, sent to its account alone: after an action of theirs, their
    /// margin account's two balances and what they owe (none: nothing).
    PositionChanged {
        account: u64,
        market: u32,
        held: [u64; 2],
        owes: Option<Owed>,
        /// The collateral a unit a forced cover in part wrote on the group
        /// the loan stands in; zero: none, the group's own figure stands.
        ratio: W,
    },
    /// 7: a market's no-chase row of a token, whole: written by a forced
    /// cover that bought that token from the pool.
    ChaseChanged {
        market: u32,
        token: u32,
        chase: Chase,
    },
    /// 11: a token's debt in a market, the row whole.
    DebtChanged { market: u32, token: u32, debt: Debt },
    /// 13 (part 3), to everybody: one purchase a forced cover made. What its
    /// row of the tape is made from, and nothing else of the event: the
    /// token owed (which was bought), the cover's own time, the two
    /// amounts, and its number on the tape.
    CoverMade {
        market: u32,
        token: u32,
        time: u32,
        bought: u64,
        sold: u64,
        seq: u64,
    },
    /// 15, sent to its account alone: THE HAND-OVER for the forced covers
    /// of that account's loan in `market`, in its own next action there or
    /// in anybody's that collects it: what left its margin account and what
    /// it owes less, for all the covers since its loan was last written.
    /// Its event 10 follows and says the loan after it.
    Covered {
        account: u64,
        market: u32,
        cover: Cover,
    },
    /// 18, sent to its account alone: what a claim left unpaid on an order
    /// of theirs; the absolute value.
    OrderUnpaid {
        account: u64,
        order: u64,
        unpaid: u64,
    },
    /// 16: a market's parameters, whole.
    ParamsChanged { market: u32, params: MarginParams },
    /// 17: the parts that are open.
    OpenChanged { open: u32 },
}

/// WHAT THE PERSON OWES IN A MARKET, AS IT TRULY IS NOW: what the service's
/// read `me.margin` answers (the loan's row brought to date against the
/// record of the group it stands in, forced covers in it) and what the
/// person's own event 10 says (the row as it was just written, which is to
/// date). `units`: its part of the token's debt; `principal`, `cost`: what
/// was borrowed and is not paid back, and what that was traded for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Owed {
    pub token: u32,
    pub step: i32,
    pub units: u128,
    pub principal: u64,
    pub cost: u64,
}

/// FORCED COVERS OF THE PERSON'S LOAN IN A MARKET, together: all of its
/// group since the loan's row was last written. As the read `me.margin`
/// says them while the margin account has not handed over for them, and as
/// event 15 says them when it does: the same figures.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cover {
    /// The token owed.
    pub token: u32,
    /// Atoms of the market's other token that leave the margin account for
    /// them, the charge in it (the read's `owes`, the event's `sold`).
    pub sold: u64,
    /// Atoms of the token owed that are owed less.
    pub repaid: u64,
    /// The person's part of the charge, atoms of the token sold.
    pub charge: u64,
    /// How many covers these are (at least 1).
    pub covers: u32,
    /// The last of them: its own second and its number on the tape.
    pub time: u32,
    pub seq: u64,
}

/// FORCED COVERS THE MARGIN ACCOUNT HAS NOT HANDED OVER FOR: the service's
/// read says the loan as it truly is, and the margin account's row still
/// holds `cover.sold` that is the pool's (it leaves with the person's next
/// action in the market, or with anybody's that collects it).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Behind {
    pub cover: Cover,
    /// What of the margin account's row of the collateral stays counted for
    /// the loan once that is handed over (the read's `keeps`).
    pub keeps: u64,
}

/// A market's clock: the time of its last step, its average, and the three
/// figures of its deviation (`ex_model::stage2::Market2`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Clock {
    pub slow: i64,
    pub time: u32,
    pub variance: u128,
    pub sample: i64,
    pub sum: i128,
}

/// What stage 2 adds to an open market: all a preview needs of it but the
/// exit queue (events 12 and 14 are not folded).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Two {
    /// The parts that are open (`ex_model::params::bit`).
    pub open: u32,
    /// None: the market has no stage 2 row.
    pub clock: Option<Clock>,
    pub params: Option<MarginParams>,
    /// The surcharge pots: base, quote.
    pub pot: [u64; 2],
    /// By token: the token's debt in this market.
    pub debts: BTreeMap<u32, Debt>,
    /// By token: the market's no-chase row of it (margin part 3). The token
    /// is the one a forced cover bought from the pool; a trade that hands
    /// the pool that token inside the market's `chaseWindow` pays more than
    /// the fee. A row is written over and never removed: one whose window
    /// has ended stands and says nothing.
    pub chases: BTreeMap<u32, Chase>,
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

/// A row of the tape, as the node's ring and the event that made it both
/// say it: a trade (event 3) or a forced cover (event 13). (Event 3's `fee`
/// is no part of it: no view shows a public trade's fee, and the open pool
/// point takes it from the event as it is heard.)
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Trade {
    pub seq: u64,
    pub side: u8,
    pub base: u64,
    pub quote: u64,
    /// A trade's: the price reached. A cover's: its own average, what was
    /// sold over what was bought as quote a base.
    pub px: Px,
    /// A trade's: its block's. A cover's: the cover's own second.
    pub time: u32,
    /// THE MARK: true, a forced cover's row; false, a trade's.
    pub cover: bool,
}

impl Trade {
    /// EVENT 13'S ROW, by the model's one function for it
    /// (`ex_model::tape::Row::of_cover`: the side and the two amounts by the
    /// token owed, the price, the cover's own time). None: one of the two
    /// amounts is 0, and the cover has its number and no row.
    fn of_cover(base_token: u32, e: &Ev) -> Option<Trade> {
        let Ev::CoverMade {
            token,
            time,
            bought,
            sold,
            seq,
            ..
        } = *e
        else {
            return None;
        };
        let row = Row::of_cover(base_token, token, time, bought, sold, seq, Faults::NONE)?;
        Some(Trade {
            seq: row.seq,
            side: row.side,
            base: row.base,
            quote: row.quote,
            px: (row.px.m, row.px.x),
            time: row.time,
            cover: row.cover,
        })
    }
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
    /// The kept product every pool leg is priced from (point 6, 2): the
    /// query's `product` at the load; after it, `x * y` of each event 1
    /// that changed the shares (the creation, an entry, an exit: the only
    /// things that set it), and unchanged by one that did not (a trade).
    pub k: u128,
    pub last: Option<Px>,
    pub prev_close: Option<Px>,
    pub day: Option<Candle>,
    /// The values of the load: live only through an open book.
    pub best_bid: Option<Price>,
    pub best_ask: Option<Price>,
    /// The short names the market's creator gave its two tokens, for this
    /// market; empty: none. No action changes them.
    pub base_name: String,
    pub quote_name: String,
}

impl MarketP {
    pub fn created(e: &Ev) -> Option<MarketP> {
        match e {
            Ev::MarketCreated {
                market,
                base,
                quote,
                fee_ppm,
                share_token,
                base_precision,
                side_pool_of,
                base_name,
                quote_name,
            } => Some(MarketP {
                id: *market,
                base: *base,
                quote: *quote,
                bp: *base_precision,
                fee_ppm: *fee_ppm,
                share_token: *share_token,
                side_pool_of: *side_pool_of,
                base_name: base_name.clone(),
                quote_name: quote_name.clone(),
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
                if t != self.t {
                    self.k = x as u128 * y as u128;
                }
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
        self.roll(t.time);
        // Lists 13, 14: every trade says the price it reached; the amounts say none.
        self.last = Some(t.px);
        let start = t.time - t.time % DAY;
        match &mut self.day {
            Some(day) if day.start == start => day.add(t),
            _ => self.day = Some(Candle::of(start, t)),
        }
    }
}

/// Event 3: its market, the trade, and the fee it took.
fn trade_of(e: &Ev) -> Option<(u32, Trade, u64)> {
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
                px,
                time,
                cover: false,
            },
            fee,
        )),
        _ => None,
    }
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
    pub followed: bool,
    pub max_levels: u32,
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
                let (_, t, _) = trade_of(e).expect("event 3");
                if let Some(m) = self.markets.get_mut(market) {
                    m.trade(&t);
                }
            }
            Ev::ConfigChanged { max_levels, .. } => self.max_levels = *max_levels,
            // (A clock's time is the time of the block its step was made in.)
            Ev::ClockChanged { clock, .. } => self.chain_time = self.chain_time.max(clock.time),
            _ => {}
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
    /// The newest CHAIN time heard of: the time of the newest trade, pool
    /// change or step of the market's clock. 0: none known.
    pub chain_time: u32,
    /// The time of the last pool change HEARD (event 1). 0: none since the load.
    pub pool_time: u32,
    pub followed: bool,
    /// A SUBSCRIPTION'S ANSWER MADE THIS MARKET AND NO BLOCK HAS FOLLOWED IT
    /// YET (`lib.rs::take`). Until one does, `followed` is the host
    /// library's word alone: a node that answers and does not follow ends
    /// the stream right after its answer. With the first block that follows
    /// the picture HAS BECOME LIVE ([`Open::live`]).
    pub awaits_block: bool,
    pub market: MarketP,
    pub max_levels: u32,
    /// The least take, atoms (`ex_model::math::least_take`), and the quote
    /// token's precision as the market's row keeps it (a buy's least take
    /// is held to one whole quote token): what a take is previewed by.
    pub min_take: u64,
    pub qp: u8,
    /// [bids, asks].
    pub sides: [Side; 2],
    /// By seq; the newest [`TAPE_KEPT`].
    pub tape: BTreeMap<u64, Trade>,
    /// By interval: loaded when a view asks (a navigation), then kept by
    /// events. Closed intervals never change.
    pub candles: BTreeMap<u32, BTreeMap<u32, Candle>>,
    pub points: BTreeMap<u32, BTreeMap<u32, Point>>,
    /// THE BLOCK EACH SERIES WAS READ AT, by interval: its answer's own
    /// (0: the node said none). An answer holds every trade and pool
    /// change up to its block, so the series is JOINED there: an event of
    /// that block or an earlier one is not folded onto it again, whenever
    /// it is heard, and an event of a later block is folded onto it once.
    pub candles_at: BTreeMap<u32, u32>,
    pub points_at: BTreeMap<u32, u32>,
    /// The series reads that are out (asked, not answered), and this
    /// market's trades and pool changes heard since the first of them went
    /// out, each with its block: what an answer of an earlier block does
    /// not hold. Kept only while a read is out; empty otherwise.
    pub reads_out: u32,
    pub heard: Vec<(u32, Ev)>,
    /// Which answer made this market, as the module counts them
    /// (`lib.rs::opened`): a series read asked of one market is not taken
    /// by the one that took its place.
    pub made: u64,
    /// Stage 2: the parts open, the clock, the parameters, the surcharge
    /// pots and the debts.
    pub two: Two,
}

/// One event of a market onto one series of its candles: a trade into the
/// candle of its interval.
fn onto_candles(series: &mut BTreeMap<u32, Candle>, interval: u32, e: &Ev) {
    if let Some((_, t, _)) = trade_of(e) {
        Candle::put(series, t.time - t.time % interval, &t);
        keep(series);
    }
}

/// One event of a market onto one series of its pool points: a pool change
/// is the close of the point of its interval; a trade adds its fee to the
/// point of its interval.
fn onto_points(series: &mut BTreeMap<u32, Point>, interval: u32, e: &Ev) {
    match *e {
        Ev::PoolChanged {
            x,
            y,
            t,
            fx,
            fy,
            time,
            ..
        } => {
            let start = time - time % interval;
            let point = series.entry(start).or_insert(Point {
                start,
                ..Point::default()
            });
            (point.base, point.quote, point.shares) =
                (x.saturating_add(fx), y.saturating_add(fy), t);
            keep(series);
        }
        Ev::Traded {
            side, fee, time, ..
        } => {
            // The fees of an interval with no pool change are in no point (live.md 5).
            if let Some(point) = series.get_mut(&(time - time % interval)) {
                match side {
                    0 => point.fee_quote = point.fee_quote.saturating_add(fee),
                    _ => point.fee_base = point.fee_base.saturating_add(fee),
                }
            }
        }
        _ => {}
    }
}

/// Whether an event of `block` is news to the series of `interval` read at
/// the block `at` says (none: never read; it holds nothing to add to).
fn news(at: &BTreeMap<u32, u32>, interval: u32, block: u32) -> bool {
    at.get(&interval).is_none_or(|read_at| block > *read_at)
}

fn keep<T>(series: &mut BTreeMap<u32, T>) {
    while series.len() > SERIES_KEPT {
        series.pop_first();
    }
}

impl Open {
    /// LIVE, AS A STOP GOES BY IT: the node follows the market, and a block
    /// has followed the answer that made this picture of it. (What a view
    /// says "not live" from is `followed` alone.)
    pub fn live(&self) -> bool {
        self.followed && !self.awaits_block
    }

    /// Events 1 and 3 carry the block's time: a pool point and a candle
    /// are of the interval that time is in. No clock of the device.
    pub fn apply(&mut self, block: u32, e: &Ev) {
        self.block = self.block.max(block);
        match e {
            Ev::PoolChanged { market, time, .. } if *market == self.market.id => {
                self.market.pool(e);
                self.chain_time = self.chain_time.max(*time);
                self.pool_time = *time;
                self.hear(block, e);
                for (interval, series) in &mut self.points {
                    if news(&self.points_at, *interval, block) {
                        onto_points(series, *interval, e);
                    }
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
                ..
            } if *market == self.market.id && *side <= ASK => {
                let rank = Price { m: *m, x: *x }.rank();
                self.sides[*side as usize].level(*side, rank, *generation, *r, *s, *acc, *open);
            }
            Ev::Traded { market, .. } if *market == self.market.id => {
                let (_, trade, _) = trade_of(e).expect("event 3");
                self.chain_time = self.chain_time.max(trade.time);
                self.tape.insert(trade.seq, trade);
                while self.tape.len() > TAPE_KEPT {
                    self.tape.pop_first();
                }
                self.market.trade(&trade);
                self.hear(block, e);
                for (interval, series) in &mut self.candles {
                    if news(&self.candles_at, *interval, block) {
                        onto_candles(series, *interval, e);
                    }
                }
                for (interval, series) in &mut self.points {
                    if news(&self.points_at, *interval, block) {
                        onto_points(series, *interval, e);
                    }
                }
            }
            // A FORCED COVER IS A ROW OF THE TAPE, under its own number, and feeds nothing else: not the last
            // price, not the day's figures, not a candle, not a pool point (the pool's own event says what the
            // cover did to the pool).
            Ev::CoverMade { market, .. } if *market == self.market.id => {
                if let Some(row) = Trade::of_cover(self.market.base, e) {
                    self.tape.insert(row.seq, row);
                    while self.tape.len() > TAPE_KEPT {
                        self.tape.pop_first();
                    }
                }
            }
            Ev::ConfigChanged {
                max_levels,
                min_take,
            } => {
                self.max_levels = *max_levels;
                self.min_take = *min_take;
            }
            Ev::ClockChanged { market, clock } if *market == self.market.id => {
                self.chain_time = self.chain_time.max(clock.time);
                self.two.clock = Some(*clock);
            }
            Ev::SurchargeChanged {
                market,
                base,
                quote,
            } if *market == self.market.id => self.two.pot = [*base, *quote],
            Ev::DebtChanged {
                market,
                token,
                debt,
            } if *market == self.market.id => {
                self.two.debts.insert(*token, debt.clone());
            }
            Ev::ChaseChanged {
                market,
                token,
                chase,
            } if *market == self.market.id => {
                self.two.chases.insert(*token, *chase);
            }
            Ev::ParamsChanged { market, params } if *market == self.market.id => {
                self.two.params = Some(*params);
            }
            Ev::OpenChanged { open } => self.two.open = *open,
            _ => {}
        }
    }

    /// While a series read is out, what is heard of this market is kept
    /// for its answer.
    fn hear(&mut self, block: u32, e: &Ev) {
        if self.reads_out > 0 {
            self.heard.push((block, e.clone()));
        }
    }

    /// A series read goes out.
    pub fn series_asked(&mut self) {
        self.reads_out += 1;
    }

    /// A series read is over, however it ended (answered, failed, or let
    /// go of by the view that asked): with the last one out, what was kept
    /// goes.
    pub fn series_over(&mut self) {
        self.reads_out = self.reads_out.saturating_sub(1);
        if self.reads_out == 0 {
            self.heard = Vec::new();
        }
    }

    /// What was heard, while a series read was out, of a block AFTER the
    /// one its answer is of. (An answer that says no block, 0, is older
    /// than anything that says one, as everywhere:
    /// `psibase_client_plugin::stamp`.)
    fn heard_after(&self, block: u32) -> impl Iterator<Item = &Ev> {
        self.heard
            .iter()
            .filter(move |(at, _)| *at > block)
            .map(|(_, e)| e)
    }

    /// A series a view asked for, as the node holds it AS OF `block`
    /// (candles: newest first or in any order): it replaces the one held
    /// and is joined at that block. What was heard of a later block while
    /// the read was out is folded onto it here, once, in the order it was
    /// heard; from now on only an event of a later block is.
    pub fn candles_read(&mut self, interval: u32, rows: Vec<Candle>, block: u32) {
        let mut series: BTreeMap<u32, Candle> = rows.into_iter().map(|c| (c.start, c)).collect();
        for e in self.heard_after(block) {
            onto_candles(&mut series, interval, e);
        }
        keep(&mut series);
        self.candles.insert(interval, series);
        self.candles_at.insert(interval, block);
    }

    /// As [`Open::candles_read`]: the fee sums of a point are of the
    /// answer and of the trades of later blocks, and the close of the open
    /// point is the pool as the last pool change of a later block left it
    /// (the pool this market holds, where it heard one).
    pub fn points_read(&mut self, interval: u32, rows: Vec<Point>, block: u32) {
        let mut series: BTreeMap<u32, Point> = rows.into_iter().map(|p| (p.start, p)).collect();
        for e in self.heard_after(block) {
            onto_points(&mut series, interval, e);
        }
        keep(&mut series);
        self.points.insert(interval, series);
        self.points_at.insert(interval, block);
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
    /// Its kind AS IT WAS PLACED (0 STANDARD, 1 POST_ONLY), and ...
    pub kind: u8,
    /// ... whether it was placed from the person's margin account of its
    /// market: the two an order's row says in one number, read back by the
    /// model's `placed_kind` where the row's number arrives (the order's
    /// event), and said apart by the read.
    pub margin: bool,
    pub remaining: u64,
    /// What it can collect, which is what a claim PAYS it: ALONE in its generation, all the
    /// generation is due; sharing it, `floor(s * (acc - acc0) / 2^64)`, what it earned since it joined
    /// or was last paid, and `unpaid`.
    pub earned: u64,
    /// What a claim could not pay of what the order had earned up to `acc0` (the row the orders
    /// are paid from did not hold it, covered borrowers not having handed over): its next claim
    /// pays it first. As the load or the person's own event 18 said; 0 for every order but such
    /// a one.
    pub unpaid: u64,
    pub open: bool,
}

impl MyOrder {
    pub fn claimable(&self) -> u64 {
        self.earned
    }
    /// An order of the person's margin account of its market.
    pub fn margin(&self) -> bool {
        self.margin
    }
    fn at(&self) -> (u32, u8, u16, i8, u32) {
        (self.market, self.side, self.m, self.x, self.generation)
    }
    /// live.md section 3, from the figures of a `levelChanged`. SHOWN = PAID: an order alone in its
    /// generation (`n` = 1) is paid all of `due` by a claim or a cancel, and that is what it shows; the
    /// figure by its shares can be an atom under it.
    pub fn follow(&mut self, (r, s_all, acc, open, due, n): Level) {
        self.remaining = match s_all {
            0 => 0,
            _ => w(self.s)
                .mul(w(r))
                .div_floor(w(s_all))
                .to_u64()
                .unwrap_or(u64::MAX),
        };
        self.earned = if n == 1 {
            due
        } else {
            w(self.s)
                .mul(w(acc.saturating_sub(self.acc0)))
                .shr(64)
                .to_u64()
                .unwrap_or(u64::MAX)
                .saturating_add(self.unpaid)
        };
        self.open = open;
    }
}

/// A generation as its `levelChanged` says it: (R, S, acc, open, due, n).
pub type Level = (u64, u128, u128, bool, u64, u32);

/// The person's orders in every market, and what they owe.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mine {
    pub block: u32,
    pub followed: bool,
    /// Whose orders: the account's NUMBER.
    pub user: u64,
    /// By id. Written through [`Mine::put`] and [`Mine::drop_order`] alone,
    /// which keep `by_market` with it.
    pub orders: BTreeMap<u64, MyOrder>,
    /// THE INDEX of the orders by (market, id): the orders of one market
    /// are a range of it, never a scan of them all.
    pub by_market: BTreeSet<(u32, u64)>,
    /// By market: what the person owes there, AS IT TRULY IS NOW (no row:
    /// nothing). One loan a market. As a read of `me.margin` (the load;
    /// and the read that follows event 13, see `stale`) or the person's own
    /// event 10 said.
    pub owes: BTreeMap<u32, Owed>,
    /// By market: THE FORCED COVERS THE MARGIN ACCOUNT HAS NOT HANDED OVER
    /// FOR (no row: none). As a read of `me.margin` said; the person's own
    /// events 15 and 10 (the hand-over) end it.
    pub behind: BTreeMap<u32, Behind>,
    /// The markets whose row of `owes` IS TO BE READ AGAIN, each with the
    /// number of the newest forced cover that made it so: a cover of the
    /// token owed there was heard of (event 13, which names no account and
    /// no group), and no hand-over of the person's own that reached that
    /// cover has followed it. A cover writes its group's record and no
    /// loan's row, so no event says what the loan now is: the read does
    /// (`me.margin`), once after the block that brought such an event, and
    /// nothing is worked out here. While a market stands here nothing is
    /// said of the loan in it.
    pub stale: BTreeMap<u32, u64>,
    /// By market: the number of the newest cover the person's own event 15
    /// of the action being heard said its hand-over reached. Kept from an
    /// event 15 to the event 10 that follows it, and no longer.
    pub reached: BTreeMap<u32, u64>,
    /// By market: the collateral a unit that a forced cover in part wrote
    /// on the group the person's loan stands in (no row: none was written,
    /// the group's own figure stands). As the load or event 10 said.
    pub ratio: BTreeMap<u32, W>,
    /// By market: THE MARGIN ACCOUNT'S TWO ROWS (base, quote) AS THE
    /// EXCHANGE'S OWN EVENT 10 LAST SAID THEM, and the block it said them
    /// in. NOBODY IS SHOWN THIS FIGURE (the wallet's is the one shown,
    /// `seam_held`): it is what the wallet's reading is held against
    /// before the two are joined (`query::World::one_block`). The
    /// exchange sends event 10 for every action of its own that moved a
    /// row of the account or changed its loan, so this is the account
    /// after the exchange's last doing there. No row: no event 10 of the
    /// market was heard since the part was read (the read says what is
    /// owed and not the rows).
    pub rows: BTreeMap<u32, (u32, [u64; 2])>,
    /// The `levelChanged` of the block being heard: an order placed in an
    /// action finds its generation's figures here (levels come before
    /// orders within an action).
    pub recent: (u32, Vec<((u32, u8, u16, i8, u32), Level)>),
    /// Orders whose generation's figures were not known when they arrived:
    /// none in a stream that keeps the contract's order of events.
    pub unknown: u32,
}

impl Mine {
    /// An order is held (or held anew).
    pub fn put(&mut self, order: MyOrder) {
        self.by_market.insert((order.market, order.id));
        self.orders.insert(order.id, order);
    }

    /// An order is gone.
    pub fn drop_order(&mut self, id: u64) {
        if let Some(order) = self.orders.remove(&id) {
            self.by_market.remove(&(order.market, id));
        }
    }

    /// One market's row of a read of `me.margin` is held (or held anew):
    /// what is owed there, what a cover wrote on its group, and the covers
    /// not handed over for.
    pub fn owed(&mut self, (market, owed, ratio, behind): (u32, Option<Owed>, W, Option<Behind>)) {
        if owed.is_some() && !ratio.is_zero() {
            self.ratio.insert(market, ratio);
        } else {
            self.ratio.remove(&market);
        }
        match owed {
            Some(owed) => self.owes.insert(market, owed),
            None => self.owes.remove(&market),
        };
        match behind {
            Some(behind) => self.behind.insert(market, behind),
            None => self.behind.remove(&market),
        };
    }

    /// THE READ THAT FOLLOWED A FORCED COVER came: of every market that
    /// was to be read again, what it says is held, and a market it has no
    /// row of owes nothing.
    pub fn read_again(&mut self, rows: Vec<(u32, Option<Owed>, W, Option<Behind>)>) {
        for market in std::mem::take(&mut self.stale).into_keys() {
            match rows.iter().find(|row| row.0 == market) {
                Some(row) => self.owed(*row),
                None => self.owed((market, None, W::default(), None)),
            }
        }
    }

    /// The orders of one market, by id: a range of the index.
    pub fn of_market(&self, market: u32) -> impl Iterator<Item = &MyOrder> {
        self.by_market
            .range((market, 0)..=(market, u64::MAX))
            .filter_map(|(_, id)| self.orders.get(id))
    }

    /// What the person's MARGIN orders of one market hold and can collect:
    /// ((base, quote) resting, (base, quote) to collect).
    pub fn margin_orders(&self, market: u32) -> ((u64, u64), (u64, u64)) {
        let (mut rests, mut due) = ((0u64, 0u64), (0u64, 0u64));
        for o in self.of_market(market).filter(|o| o.margin()) {
            if o.side == BID {
                rests.1 = rests.1.saturating_add(o.remaining);
                due.0 = due.0.saturating_add(o.claimable());
            } else {
                rests.0 = rests.0.saturating_add(o.remaining);
                due.1 = due.1.saturating_add(o.claimable());
            }
        }
        (rests, due)
    }

    /// WHAT THE PERSON'S WAITING MARGIN ORDERS OF ONE MARKET HOLD AND WILL
    /// FETCH, the bids' and then the asks': what they hold of the token
    /// they pay with (a bid: quote; an ask: base), and what that will fetch
    /// of the other token at each order's own price, rounded down, as the
    /// service counts a loan that rests into what the loan cost
    /// (`margin::fetched_at`; an amount past 64 bits fetches nothing here).
    pub fn margin_waits(&self, market: u32) -> [(u64, u64); 2] {
        let mut waits = [(0u64, 0u64); 2];
        for o in self.of_market(market).filter(|o| o.margin()) {
            let at = Price { m: o.m, x: o.x };
            let fetches = ex_model::margin::fetched_at(o.remaining, o.side, at, Faults::NONE);
            let side = &mut waits[(o.side == ASK) as usize];
            side.0 = side.0.saturating_add(o.remaining);
            side.1 = side.1.saturating_add(fetches.unwrap_or(0));
        }
        waits
    }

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
                due,
                n,
            } => {
                let at = (*market, *side, *m, *x, *generation);
                let level = (*r, *s, *acc, *open, *due, *n);
                for order in self.orders.values_mut().filter(|o| o.at() == at) {
                    order.follow(level);
                }
                self.recent.1.retain(|(key, _)| *key != at);
                self.recent.1.push((at, level));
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
                    self.drop_order(*order);
                    return;
                }
                match self
                    .orders
                    .get_mut(order)
                    .filter(|held| held.s == *s && held.generation == *generation)
                {
                    // The same shares of the same generation: the order was PAID (a claim of an open
                    // generation). Rule 8's last line: it stands at its level's `acc` from then on, and
                    // alone it was paid all its generation was due: either way nothing is left for it to
                    // collect; what rests is as held. (Whether its generation is open is the level's to
                    // say. A lone order that stood at `acc` already and collects the atom the others'
                    // rounding left has NO event of its own: its generation's `levelChanged` says due 0.)
                    Some(held) => {
                        if held.acc0 != *acc0 {
                            held.acc0 = *acc0;
                            // (A claim that the row it is paid from could not pay whole leaves the rest
                            // to collect: the generation's own event of this action says what is due, and
                            // event 18, which follows, what stays unpaid on the order.)
                            let at = held.at();
                            match self.recent.1.iter().find(|(key, _)| *key == at) {
                                Some((_, level)) => held.follow(*level),
                                None => held.earned = held.unpaid,
                            }
                        }
                    }
                    None => {
                        // The event has the row's number: the model reads it back.
                        let (kind, margin) = placed_kind(*kind);
                        let mut new = MyOrder {
                            id: *order,
                            market: *market,
                            side: *side,
                            m: *m,
                            x: *x,
                            generation: *generation,
                            s: *s,
                            acc0: *acc0,
                            kind,
                            margin,
                            remaining: 0,
                            earned: 0,
                            unpaid: 0,
                            open: true,
                        };
                        match self.recent.1.iter().find(|(key, _)| *key == new.at()) {
                            Some((_, level)) => new.follow(*level),
                            None => self.unknown += 1,
                        }
                        self.put(new);
                    }
                }
            }
            // The person's own (the node sends it to nobody else; one that
            // names another account is not theirs whoever sent it).
            Ev::PositionChanged {
                account,
                market,
                held,
                owes,
                ratio,
            } if *account == self.user => {
                self.rows.insert(*market, (block, *held));
                match owes {
                    Some(position) => {
                        self.owes.insert(*market, position.clone());
                    }
                    None => {
                        self.owes.remove(market);
                    }
                }
                if owes.is_some() && !ratio.is_zero() {
                    self.ratio.insert(*market, *ratio);
                } else {
                    self.ratio.remove(market);
                }
                // The loan's row was just written, and its margin account has handed over for the
                // covers that hand-over reached. An action's events come by their kind, not in
                // the order it made them: a cover it made AFTER this hand-over (its event 13 is
                // heard before this one) is not in the row. So the row is to date only where the
                // hand-over reached the newest cover heard of; else it is read.
                self.behind.remove(market);
                let reached = self.reached.remove(market);
                if self
                    .stale
                    .get(market)
                    .is_some_and(|made| reached.is_some_and(|reached| reached >= *made))
                {
                    self.stale.remove(market);
                }
            }
            // The person's own hand-over: the covers it reached.
            Ev::Covered {
                account,
                market,
                cover,
            } if *account == self.user => {
                let reached = self.reached.entry(*market).or_default();
                *reached = (*reached).max(cover.seq);
            }
            // A forced cover bought the token the person owes in the market: of their group or
            // of another, which nobody is told. The loan is read again.
            Ev::CoverMade {
                market, token, seq, ..
            } if self.owes.get(market).is_some_and(|o| o.token == *token) => {
                let made = self.stale.entry(*market).or_default();
                *made = (*made).max(*seq);
            }
            Ev::OrderUnpaid {
                account,
                order,
                unpaid,
            } if *account == self.user => {
                let level = |at| {
                    self.recent
                        .1
                        .iter()
                        .find(|(key, _)| *key == at)
                        .map(|l| l.1)
                };
                if let Some((at, was)) = self.orders.get(order).map(|o| (o.at(), o.unpaid)) {
                    let level = level(at);
                    let held = self.orders.get_mut(order).expect("it was there");
                    held.unpaid = *unpaid;
                    match level {
                        Some(level) => held.follow(level),
                        None => {
                            held.earned = held.earned.saturating_sub(was).saturating_add(*unpaid)
                        }
                    }
                }
            }
            _ => {}
        }
    }

    /// Per token: what the person's open SPOT orders hold (in the token
    /// each offers) and what they can collect (in the token each
    /// receives). (A margin order's are its margin account's:
    /// [`Mine::margin_orders`].)
    pub fn in_orders(
        &self,
        markets: &dyn Fn(u32) -> Option<(u32, u32)>,
    ) -> BTreeMap<u32, (u64, u64)> {
        let mut out: BTreeMap<u32, (u64, u64)> = BTreeMap::new();
        for o in self.orders.values().filter(|o| !o.margin()) {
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
