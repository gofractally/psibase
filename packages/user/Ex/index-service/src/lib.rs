//! The exchange's index service, `ex+2` (`actions.md` section 5,
//! `service.schema`, `live.md`).
//!
//! The node calls `index` for every record `ex` hands over
//! (`ex::index::Record`), on an index thread, off the chain's thread. On
//! that thread this service's tables are in the thread's own database,
//! which `ex+1` reads for the queries (`trades`, `tradesAfter`,
//! `candles`, `poolPoints`, a market's `last`, `prevClose`, `day`, and
//! `indexBlock`).
//!
//! EVERYTHING IS BOUNDED PER MARKET, and every query is one seek and a
//! run of rows in key order (no query filters rows it has read).
//! Bytes are a row's key plus its packed value, as measured:
//!
//! | Table | Key | Kept per market | A trade writes |
//! |---|---|---|---|
//! | trades | (market, seq) | the newest 500 | 1 new row, 77 bytes; the oldest is removed when full |
//! | candles | (market, interval, start) | the newest 1,440 of each of 6 intervals | 6 rows of 120 bytes: 720, rewritten in place; a new row only when an interval starts |
//! | points | (market, interval, start) | the newest 1,440 of each of 6 intervals | 6 rows of 76 bytes: 456, likewise |
//! | markets | market | 1 | 1 row, 119 bytes, in place |
//! | head | (one row for the service) | 1 | 16 bytes, in place |
//!
//! A trade: 15 rows written, 1,388 bytes, of which 77 are new until the
//! tape is full and none after, but for the candle and the point of an
//! interval that starts (196 bytes each interval, until its 1,440 are
//! full). A pool change without a trade: 8 rows, 591 bytes (the points,
//! the market, the head). A market at its bounds holds 500 trades, 8,640
//! candles and 8,640 points: 1.73 MB, whatever is traded. The record `ex`
//! hands over is 79 bytes in the block.
//!
//! The gas of one record is `ex::index::GAS`. The worst record (a trade
//! that starts all six intervals with every list full: 15 rows written,
//! 13 removed) is run by the test
//! `only_the_newest_trades_candles_and_points_are_kept`.

/// The intervals of candles and points, in seconds.
pub const INTERVALS: [u32; 6] = [60, 300, 900, 3600, 14400, 86400];
/// The trades kept of one market.
pub const TRADES_KEPT: u32 = 500;
/// The candles, and the points, kept of one market and interval.
pub const KEPT: u32 = 1440;
/// The length of a day, for `prevClose` and `day`.
pub const DAY: u32 = 86400;

#[psibase::service_tables]
pub mod tables {
    use serde::{Deserialize, Serialize};

    /// A trade of the tape.
    #[table(name = "TradeTable", index = 0)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, Serialize, Deserialize)]
    pub struct TradeRow {
        pub market: u32,
        pub seq: u64,
        pub side: u8,
        pub base: u64,
        pub quote: u64,
        pub fee: u64,
        pub pool_base: u64,
        pub levels: u32,
        pub time: u32,
    }
    impl TradeRow {
        #[primary_key]
        fn pk(&self) -> (u32, u64) {
            (self.market, self.seq)
        }
    }

    /// A candle: open, high, low, close as the (quote, base) of the trade
    /// that set each.
    #[table(name = "CandleTable", index = 1)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, Serialize, Deserialize)]
    pub struct CandleRow {
        pub market: u32,
        pub interval: u32,
        pub start: u32,
        pub open_quote: u64,
        pub open_base: u64,
        pub high_quote: u64,
        pub high_base: u64,
        pub low_quote: u64,
        pub low_base: u64,
        pub close_quote: u64,
        pub close_base: u64,
        pub base: u64,
        pub quote: u64,
        pub trades: u32,
    }
    impl CandleRow {
        #[primary_key]
        fn pk(&self) -> (u32, u32, u32) {
            (self.market, self.interval, self.start)
        }
    }

    /// The pool at the close of an interval in which it changed, and the
    /// fees taken in the interval.
    #[table(name = "PointTable", index = 2)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, Serialize, Deserialize)]
    pub struct PointRow {
        pub market: u32,
        pub interval: u32,
        pub start: u32,
        pub base: u64,
        pub quote: u64,
        pub shares: u64,
        pub fee_base: u64,
        pub fee_quote: u64,
    }
    impl PointRow {
        #[primary_key]
        fn pk(&self) -> (u32, u32, u32) {
            (self.market, self.interval, self.start)
        }
    }

    /// What is kept once per market: how many rows of each bounded list
    /// it has, its last trade, and the last trade of the day before the
    /// last trade's day.
    #[table(name = "MarketTable", index = 3)]
    #[derive(Debug, Clone, PartialEq, Eq, Default, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, Serialize, Deserialize)]
    pub struct MarketRow {
        #[primary_key]
        pub market: u32,
        pub trades: u32,
        pub candles: Vec<u32>,
        pub points: Vec<u32>,
        /// The newest trade's (quote, base) and time; time 0: no trade yet.
        pub last_quote: u64,
        pub last_base: u64,
        pub last_time: u32,
        /// The last trade before the day of `last_time`; base 0: none.
        pub prev_quote: u64,
        pub prev_base: u64,
    }

    /// The last block a record of which was indexed.
    #[table(name = "HeadTable", index = 4)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, Serialize, Deserialize)]
    pub struct HeadRow {
        pub block: u32,
    }
    impl HeadRow {
        #[primary_key]
        fn pk(&self) {}
    }
}

/// `a / b > c / d` for prices as (quote, base) pairs, exactly.
pub fn higher(a: (u64, u64), b: (u64, u64)) -> bool {
    (a.0 as u128) * (b.1 as u128) > (b.0 as u128) * (a.1 as u128)
}

#[psibase::service(name = "ex+2", tables = "tables")]
#[allow(non_snake_case)]
pub mod service {
    use crate::tables::*;
    use crate::{higher, DAY, INTERVALS, KEPT, TRADES_KEPT};
    use ex::index::{Record, POOL, TRADED};
    use psibase::*;

    /// One record of `ex`.
    #[action]
    #[allow(clippy::too_many_arguments, unused_variables)]
    fn index(emitter: AccountNumber, key: Vec<u8>, value: Option<Vec<u8>>, eventNum: u32, gas: u64, blockNum: u32, blockTime: BlockTime) {
        // Anybody can make a request to this service: only `ex`'s count.
        if emitter != ex::Wrapper::SERVICE {
            abort_message("not ex");
        }
        let Some(value) = value else { abort_message("no value") };
        let Ok(r) = psio::from_pssz::<Record>(&value) else { abort_message("not a record") };
        if r.kind != TRADED && r.kind != POOL {
            abort_message("not a record");
        }
        // The time `ex` put in its events (list 11), not this thread's own.
        let now = r.time;
        let markets = MarketTable::new();
        let mut m = markets.get_index_pk().get(&r.market).unwrap_or(MarketRow { market: r.market, candles: vec![0; INTERVALS.len()], points: vec![0; INTERVALS.len()], ..Default::default() });

        if r.kind == TRADED {
            // The tape: the newest TRADES_KEPT.
            let trades = TradeTable::new();
            trades.put(&TradeRow { market: r.market, seq: r.seq, side: r.side, base: r.traded_base, quote: r.traded_quote, fee: r.fee, pool_base: r.pool_base, levels: r.levels, time: now }).unwrap();
            m.trades += 1;
            if m.trades > TRADES_KEPT {
                if let Some(oldest) = trades.get_index_pk().range((r.market, 0)..=(r.market, u64::MAX)).next() {
                    trades.remove(&oldest);
                    m.trades -= 1;
                }
            }
            // The candles.
            let price = (r.traded_quote, r.traded_base);
            let candles = CandleTable::new();
            for (i, interval) in INTERVALS.iter().enumerate() {
                let start = now - now % interval;
                let candle = match candles.get_index_pk().get(&(r.market, *interval, start)) {
                    Some(mut c) => {
                        if r.priced {
                            if higher(price, (c.high_quote, c.high_base)) {
                                (c.high_quote, c.high_base) = price;
                            }
                            if higher((c.low_quote, c.low_base), price) {
                                (c.low_quote, c.low_base) = price;
                            }
                            (c.close_quote, c.close_base) = price;
                        }
                        c.base = c.base.saturating_add(r.traded_base);
                        c.quote = c.quote.saturating_add(r.traded_quote);
                        c.trades += 1;
                        c
                    }
                    None => {
                        // A trade that says no price (list 12) opens a
                        // candle at the last price there is, for its
                        // volume; with none yet, no candle.
                        let price = if r.priced {
                            price
                        } else if m.last_time != 0 {
                            (m.last_quote, m.last_base)
                        } else {
                            continue;
                        };
                        m.candles[i] += 1;
                        if m.candles[i] > KEPT {
                            if let Some(oldest) = candles.get_index_pk().range((r.market, *interval, 0)..=(r.market, *interval, u32::MAX)).next() {
                                candles.remove(&oldest);
                                m.candles[i] -= 1;
                            }
                        }
                        CandleRow {
                            market: r.market,
                            interval: *interval,
                            start,
                            open_quote: price.0,
                            open_base: price.1,
                            high_quote: price.0,
                            high_base: price.1,
                            low_quote: price.0,
                            low_base: price.1,
                            close_quote: price.0,
                            close_base: price.1,
                            base: r.traded_base,
                            quote: r.traded_quote,
                            trades: 1,
                        }
                    }
                };
                candles.put(&candle).unwrap();
            }
            // The last trade, and the close of the day before its day.
            if r.priced {
                if m.last_time != 0 && m.last_time / DAY != now / DAY {
                    (m.prev_quote, m.prev_base) = (m.last_quote, m.last_base);
                }
                (m.last_quote, m.last_base, m.last_time) = (price.0, price.1, now);
            }
        }

        // The pool's points: the pool as this action left it, and the fee
        // of a trade in the token it was taken in (quote for a buy).
        let points = PointTable::new();
        for (i, interval) in INTERVALS.iter().enumerate() {
            let start = now - now % interval;
            let mut point = match points.get_index_pk().get(&(r.market, *interval, start)) {
                Some(p) => p,
                None => {
                    m.points[i] += 1;
                    if m.points[i] > KEPT {
                        if let Some(oldest) = points.get_index_pk().range((r.market, *interval, 0)..=(r.market, *interval, u32::MAX)).next() {
                            points.remove(&oldest);
                            m.points[i] -= 1;
                        }
                    }
                    PointRow { market: r.market, interval: *interval, start, base: 0, quote: 0, shares: 0, fee_base: 0, fee_quote: 0 }
                }
            };
            (point.base, point.quote, point.shares) = (r.base, r.quote, r.shares);
            if r.kind == TRADED {
                if r.side == 0 {
                    point.fee_quote = point.fee_quote.saturating_add(r.fee);
                } else {
                    point.fee_base = point.fee_base.saturating_add(r.fee);
                }
            }
            points.put(&point).unwrap();
        }
        markets.put(&m).unwrap();
        HeadTable::new().put(&HeadRow { block: blockNum }).unwrap();
    }
}
