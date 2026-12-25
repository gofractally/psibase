//! The exchange's index service, `ex+2` (`actions.md` section 5,
//! `service.schema`, `live.md`).
//!
//! The node calls `index` for every record `ex` hands over
//! (`ex::index::Record`), on an index thread, off the chain's thread. On
//! that thread this service's tables are in the thread's own database,
//! which `ex+1` reads for the queries (`trades`, `candles`,
//! `poolPoints`, a market's `last`, `prevClose`, `day`).
//!
//! EVERYTHING IS BOUNDED PER MARKET. The tape is ONE row a market, a
//! ring of its newest 240 trades ([`tape`]; actions.md list (16)): the
//! queries of it read that one row. Every other list is one seek and a run
//! of rows in key order (no query filters rows it has read). Bytes are a
//! row's key plus its packed value, as measured (the lines `MEASURE` of
//! the test of the bounds):
//!
//! | Table | Key | Kept per market | A trade writes |
//! |---|---|---|---|
//! | tape | market | 1 row: the ring, 240 records of 34 bytes | the row, 8,189 bytes (15 + 8,174), one record of it changed; it is made, whole, by the market's first trade |
//! | candles | (market, interval, start) | the newest 1,440 of each of 6 intervals | 6 rows of 84 bytes: 504, rewritten in place; a new row only when an interval starts |
//! | points | (market, interval, start) | the newest 1,440 of each of 6 intervals | 6 rows of 76 bytes: 456, likewise |
//! | markets | market | 1 | 1 row, 111 bytes, in place |
//! | people | account | (per account) 1 head row for an account that took, was paid, or entered or left a pool ([`person`]) | the SENDER's head where the record carries their line: 36 bytes (19 + 17) |
//! | lines | (account, slot) | (per account) its newest 148 lines, a row a line | ONE row, the sender's line: 87 bytes (21 + 66); a new row only for an account's first 148 lines |
//!
//! A trade: 16 rows written, 9,383 bytes (the taker's head and line row
//! among them: 123), none of them new after the market's first trade but
//! for the candle and the point of an interval that starts (160 bytes each
//! interval, until its 1,440 are full) and for the taker's line (their
//! head once; a line row for each of their first 148 lines). A pool change
//! without a trade: 7 rows, 567 bytes (the points, the market); 9 rows,
//! 690 bytes where it is an entry or an exit (the sender's head and line
//! row with them). A record
//! handed for the sender's line alone (proceeds paid to them): 3 rows, 234
//! bytes (the market, the sender's head and line row).
//! A market at its bounds holds its ring, 8,640 candles and 8,640 points:
//! 1.39 MB, whatever is traded. A person holds 123 bytes at one line and
//! 12,912 at 148, and never more. The record `ex` hands over is 91 bytes
//! in the block (74 before it named its sender, their line and the order),
//! and 109 where it says what was pooled (an entry, an exit).
//!
//! THE WORK OF ONE RECORD IS FIXED: at most 16 rows written and 12 removed,
//! each of a fixed size, whatever the record holds, however many trades
//! the ring holds (a trade overwrites one record of the row where it lies;
//! none is unpacked) and however many lines the sender has (one row put
//! where it lies). Its gas limit, `ex::index::GAS` (`GAS_PAID` for a
//! record handed for a line alone), is derived from the measured worst
//! record, which the test
//! `only_the_newest_trades_candles_and_points_are_kept` runs.

pub mod person;
pub mod tape;
pub use person::LINES;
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

    /// A person's head: how many lines of the account were ever written
    /// ([`crate::person`] has the layout). Written only from a record of
    /// the account's OWN action (`ex::index::Record.sender`), and read by
    /// `ex+1` for that account alone (`me.history`).
    #[table(name = "PersonTable", index = 4)]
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
    pub struct PersonRow {
        #[primary_key]
        pub account: psibase::AccountNumber,
        /// The lines of this account ever written: line `k` (from 0) is
        /// the row of slot `k mod LINES`.
        pub written: u64,
    }

    /// One line of a person, in the slot of its number
    /// ([`crate::person::slot`]). Written and read as [`PersonRow`] is.
    #[table(name = "LineTable", index = 5)]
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
    pub struct LineRow {
        pub account: psibase::AccountNumber,
        pub slot: u16,
        pub line: crate::person::Line,
    }
    impl LineRow {
        #[primary_key]
        fn pk(&self) -> (psibase::AccountNumber, u16) {
            (self.account, self.slot)
        }
    }

    /// THE MARGIN PART OF A LINE (`ex::index::Loan`), under the line's own
    /// key. A ROW OF ITS OWN, because a line's row is as the first
    /// installed package declared it and a chain that holds such rows
    /// takes no other size of them (`Packages::setSchema`). Written only
    /// with a line that has a margin part; `n` is that line's number. A
    /// slot is used again every [`crate::person::LINES`] lines, and a line
    /// without a margin part leaves the slot's old row here as it lies: the
    /// row belongs to the line in its slot ONLY WHERE `n` IS THAT LINE'S
    /// NUMBER. So nothing is ever removed, and an account holds at most
    /// 148 of these rows. Written and read as [`PersonRow`] is.
    #[table(name = "LoanTable", index = 6)]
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
    pub struct LoanRow {
        pub account: psibase::AccountNumber,
        pub slot: u16,
        /// The number of the line this row is of.
        pub n: u64,
        pub borrowed: u64,
        pub repaid: u64,
        pub interest: u64,
        /// The token of the loan; 0: the action neither borrowed nor paid back.
        pub token: u32,
        /// `ex::index::TO_MARGIN`, `TO_SPOT`, `TO_WALLET`; 0: no move.
        pub to: u8,
    }
    impl LoanRow {
        #[primary_key]
        fn pk(&self) -> (psibase::AccountNumber, u16) {
            (self.account, self.slot)
        }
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
    use crate::{higher, person, tape, DAY, INTERVALS, KEPT};
    use ex::index::{
        Record, COVER, LINE_BORROWED, LINE_ENTERED, LINE_EXITED, LINE_MOVED, LINE_NONE, PAID,
        TRADED,
    };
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
        // (What was pooled comes with a pool line, and with no other.)
        let pool_line = r.line == LINE_ENTERED || r.line == LINE_EXITED;
        // (A line that only borrowed, and a move, come with their margin part.)
        let loan_line = r.line == LINE_BORROWED || r.line == LINE_MOVED;
        if r.kind > COVER
            || r.line > LINE_MOVED
            || r.pooled.is_some() != pool_line
            || (loan_line && r.loan.is_none())
            || (r.line == LINE_NONE && r.loan.is_some())
            // (A cover's row is nobody's line.)
            || (r.kind == COVER && r.line != LINE_NONE)
        {
            abort_message("not a record");
        }
        // What a row of the tape is of: a trade's side, or a cover's.
        let taped = match r.kind {
            TRADED | COVER => match tape::TapeSide::of(r.side, r.kind == COVER) {
                Some(side) => Some(side),
                None => abort_message("not a record"),
            },
            _ => None,
        };
        // The time `ex` put in its events (list 11), not this thread's own.
        let now = r.time;
        let markets = MarketTable::new();
        let mut m = markets.get_index_pk().get(&r.market).unwrap_or(MarketRow {
            market: r.market,
            candles: vec![0; INTERVALS.len()],
            points: vec![0; INTERVALS.len()],
            ..Default::default()
        });

        if let Some(side) = taped {
            // The tape: the market's one row, read as bytes, the next slot
            // of its ring written in place, and put back (`tape::write`).
            // A market's row is made by its first trade, with every slot.
            // A FORCED COVER'S ROW is written as a trade's is, and nothing
            // else is fed by a cover.
            let rows = TapeTable::new();
            let key = rows.serialize_key(0, &r.market).data;
            let mut row = kv_get_bytes(rows.handle(), &key)
                .unwrap_or_else(|| psio::to_pssz(&TapeRow::empty(r.market)));
            tape::write(
                &mut row,
                &tape::TapeTrade {
                    seq: r.seq,
                    time: now,
                    side,
                    base: r.traded_base,
                    quote: r.traded_quote,
                    px: r.px.into(),
                },
            );
            kv_put_bytes(rows.handle(), &key, &row);
        }
        if r.kind == TRADED {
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
        // of a trade in the token it was taken in (quote for a buy). (A
        // record handed for the sender's line alone changed no pool.)
        let points = PointTable::new();
        let intervals = if r.kind == PAID || r.kind == COVER {
            &[][..]
        } else {
            &INTERVALS[..]
        };
        for (i, interval) in intervals.iter().enumerate() {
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
        // The sender's own line: their head read, ONE line row put in the
        // slot of the line's number, the head put. Nobody else's rows are
        // touched: a fill's makers are in no record.
        if r.line != LINE_NONE {
            let who = r.sender;
            let people = PersonTable::new();
            let mut head = people.get_index_pk().get(&who).unwrap_or(PersonRow {
                account: who,
                written: 0,
            });
            let line = match r.pooled {
                // An entry or an exit: what was pooled, and nothing of the
                // trade an entry's conversion made (that is the tape's).
                Some(pooled) => person::Line {
                    time: now,
                    kind: r.line,
                    market: r.market,
                    base: pooled.base,
                    quote: pooled.quote,
                    ..Default::default()
                },
                None => person::Line {
                    seq: r.seq,
                    time: now,
                    kind: r.line,
                    market: r.market,
                    side: r.side,
                    px: if r.kind == TRADED {
                        r.px.into()
                    } else {
                        tape::TapePx::default()
                    },
                    base: r.traded_base,
                    quote: r.traded_quote,
                    fee: r.fee,
                    order: r.order,
                },
            };
            // The line's margin part: a row of its own, in the line's slot,
            // with the line's number.
            if let Some(loan) = r.loan {
                LoanTable::new()
                    .put(&LoanRow {
                        account: who,
                        slot: person::slot(head.written),
                        n: head.written,
                        borrowed: loan.borrowed,
                        repaid: loan.repaid,
                        interest: loan.interest,
                        token: loan.token,
                        to: loan.to,
                    })
                    .unwrap();
            }
            LineTable::new()
                .put(&LineRow {
                    account: who,
                    slot: person::slot(head.written),
                    line,
                })
                .unwrap();
            head.written += 1;
            people.put(&head).unwrap();
        }
        m.records += 1;
        markets.put(&m).unwrap();
    }
}
