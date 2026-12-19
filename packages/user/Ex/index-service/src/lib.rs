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
//! EVERYTHING IS BOUNDED PER MARKET. The tape is ONE row a market, a
//! ring of its newest 194 trades ([`tape`]; actions.md list (16)): the
//! queries of it read that one row. Every other list is one seek and a run
//! of rows in key order (no query filters rows it has read). Bytes are a
//! row's key plus its packed value, as measured (the lines `MEASURE` of
//! the test of the bounds):
//!
//! | Table | Key | Kept per market | A trade writes |
//! |---|---|---|---|
//! | tape | market | 1 row: the ring, 194 records of 42 bytes | the row, 8,177 bytes (15 + 8,162), one record of it changed; it is made, whole, by the market's first trade |
//! | candles | (market, interval, start) | the newest 1,440 of each of 6 intervals | 6 rows of 84 bytes: 504, rewritten in place; a new row only when an interval starts |
//! | points | (market, interval, start) | the newest 1,440 of each of 6 intervals | 6 rows of 76 bytes: 456, likewise |
//! | markets | market | 1 | 1 row, 111 bytes, in place |
//! | head | (one row for the service) | 1 | 16 bytes, in place |
//!
//! A trade: 15 rows written, 9,264 bytes, none of them new after the
//! market's first trade but for the candle and the point of an interval
//! that starts (160 bytes each interval, until its 1,440 are full). A pool
//! change without a trade: 8 rows, 583 bytes (the points, the market, the
//! head). A market at its bounds holds its ring, 8,640 candles and 8,640
//! points: 1.39 MB, whatever is traded. The record `ex` hands over is 74
//! bytes in the block (it was 86 with `poolBase` and `levels`, which the
//! index no longer keeps).
//!
//! THE WORK OF ONE RECORD IS FIXED: at most 15 rows written and 12 removed,
//! each of a fixed size, whatever the record holds and however many trades
//! the ring holds (a trade overwrites one record of the row where it lies;
//! none is unpacked). Its gas limit, `ex::index::GAS`, is derived from the
//! measured worst record, which the test
//! `only_the_newest_trades_candles_and_points_are_kept` runs.

pub mod tape;
pub use tape::TAPE;

/// The intervals of candles and points, in seconds.
pub const INTERVALS: [u32; 6] = [60, 300, 900, 3600, 14400, 86400];
/// The candles, and the points, kept of one market and interval.
pub const KEPT: u32 = 1440;
/// The length of a day, for `prevClose` and `day`.
pub const DAY: u32 = 86400;

#[psibase::service_tables]
pub mod tables {
    use ex::Px;
    use serde::{Deserialize, Serialize};

    /// The tape of one market: a ring of its newest trades in ONE row
    /// ([`crate::tape`] has the layout, the ring and the row's size).
    ///
    /// Table 0 was the tape as one row a trade (`TradeTable`, key (market,
    /// seq)), removed by list (16); the table macro allows no gap in the
    /// numbers, so the ring has its number. A ring's key (market) is no
    /// key of the old table, and nothing reads a range of this one.
    #[table(name = "TapeTable", index = 0)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
    )]
    pub struct TapeRow {
        #[primary_key]
        pub market: u32,
        /// The trades of this market ever written: trade `k` (from 0) is
        /// in slot `k mod TAPE`.
        pub written: u64,
        pub ring: [crate::tape::TapeTrade; crate::tape::TAPE],
    }

    /// A candle: open, high, low, close as the price reached (`px`) of the
    /// trade that set each.
    #[table(name = "CandleTable", index = 1)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        Serialize,
        Deserialize,
    )]
    pub struct CandleRow {
        pub market: u32,
        pub interval: u32,
        pub start: u32,
        pub open: Px,
        pub high: Px,
        pub low: Px,
        pub close: Px,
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
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        Serialize,
        Deserialize,
    )]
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
    /// it has (the tape is no list of rows: its count is in its own row),
    /// its last trade, and the last trade of the day before the last
    /// trade's day.
    #[table(name = "MarketTable", index = 3)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        Serialize,
        Deserialize,
    )]
    pub struct MarketRow {
        #[primary_key]
        pub market: u32,
        pub candles: Vec<u32>,
        pub points: Vec<u32>,
        /// The records of this market indexed: `ex` counts those it handed
        /// over (`PoolRow.handed`).
        pub records: u64,
        /// The newest trade's `px` and time; time 0: no trade yet.
        pub last: Px,
        pub last_time: u32,
        /// The last trade's `px` before the day of `last_time`; m 0: none.
        pub prev: Px,
    }

    /// The last block a record of which was indexed.
    #[table(name = "HeadTable", index = 4)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        Serialize,
        Deserialize,
    )]
    pub struct HeadRow {
        pub block: u32,
    }
    impl HeadRow {
        #[primary_key]
        fn pk(&self) {}
    }
}

/// Whether the price `a` is over `b`: by `x`, then `m` (list 14: a `Px`
/// is normalised, so this is exact).
pub fn higher(a: ex::Px, b: ex::Px) -> bool {
    (a.x, a.m) > (b.x, b.m)
}

#[psibase::service(name = "ex+2", tables = "tables")]
#[allow(non_snake_case)]
pub mod service {
    use crate::tables::*;
    use crate::{higher, tape, DAY, INTERVALS, KEPT};
    use ex::index::{Record, POOL, TRADED};
    use psibase::*;

    /// One record of `ex`.
    #[action]
    #[allow(clippy::too_many_arguments, unused_variables)]
    fn index(
        emitter: AccountNumber,
        key: Vec<u8>,
        value: Option<Vec<u8>>,
        eventNum: u32,
        gas: u64,
        blockNum: u32,
        blockTime: BlockTime,
    ) {
        // Anybody can make a request to this service: only `ex`'s count.
        if emitter != ex::Wrapper::SERVICE {
            abort_message("not ex");
        }
        let Some(value) = value else {
            abort_message("no value")
        };
        let Ok(r) = psio::from_pssz::<Record>(&value) else {
            abort_message("not a record")
        };
        if r.kind != TRADED && r.kind != POOL {
            abort_message("not a record");
        }
        // The time `ex` put in its events (list 11), not this thread's own.
        let now = r.time;
        let markets = MarketTable::new();
        let mut m = markets.get_index_pk().get(&r.market).unwrap_or(MarketRow {
            market: r.market,
            candles: vec![0; INTERVALS.len()],
            points: vec![0; INTERVALS.len()],
            ..Default::default()
        });

        if r.kind == TRADED {
            // The tape: the market's one row, read as bytes, the next slot
            // of its ring written in place, and put back (`tape::write`).
            // A market's row is made by its first trade, with every slot.
            let rows = TapeTable::new();
            let key = rows.serialize_key(0, &r.market).data;
            let mut row = kv_get_bytes(rows.handle(), &key)
                .unwrap_or_else(|| psio::to_pssz(&TapeRow::empty(r.market)));
            tape::write(
                &mut row,
                &tape::TapeTrade {
                    seq: r.seq,
                    time: now,
                    side: r.side,
                    base: r.traded_base,
                    quote: r.traded_quote,
                    fee: r.fee,
                    px: r.px.into(),
                },
            );
            kv_put_bytes(rows.handle(), &key, &row);
            // The candles.
            let px = r.px;
            let candles = CandleTable::new();
            for (i, interval) in INTERVALS.iter().enumerate() {
                let start = now - now % interval;
                let candle = match candles.get_index_pk().get(&(r.market, *interval, start)) {
                    Some(mut c) => {
                        if higher(px, c.high) {
                            c.high = px;
                        }
                        if higher(c.low, px) {
                            c.low = px;
                        }
                        c.close = px;
                        c.base = c.base.saturating_add(r.traded_base);
                        c.quote = c.quote.saturating_add(r.traded_quote);
                        c.trades += 1;
                        c
                    }
                    None => {
                        m.candles[i] += 1;
                        if m.candles[i] > KEPT {
                            if let Some(oldest) = candles
                                .get_index_pk()
                                .range((r.market, *interval, 0)..=(r.market, *interval, u32::MAX))
                                .next()
                            {
                                candles.remove(&oldest);
                                m.candles[i] -= 1;
                            }
                        }
                        CandleRow {
                            market: r.market,
                            interval: *interval,
                            start,
                            open: px,
                            high: px,
                            low: px,
                            close: px,
                            base: r.traded_base,
                            quote: r.traded_quote,
                            trades: 1,
                        }
                    }
                };
                candles.put(&candle).unwrap();
            }
            // The last price, and the close of the day before its day.
            if m.last_time != 0 && m.last_time / DAY != now / DAY {
                m.prev = m.last;
            }
            (m.last, m.last_time) = (px, now);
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
                        if let Some(oldest) = points
                            .get_index_pk()
                            .range((r.market, *interval, 0)..=(r.market, *interval, u32::MAX))
                            .next()
                        {
                            points.remove(&oldest);
                            m.points[i] -= 1;
                        }
                    }
                    PointRow {
                        market: r.market,
                        interval: *interval,
                        start,
                        base: 0,
                        quote: 0,
                        shares: 0,
                        fee_base: 0,
                        fee_quote: 0,
                    }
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
        m.records += 1;
        markets.put(&m).unwrap();
        HeadTable::new().put(&HeadRow { block: blockNum }).unwrap();
    }
}
