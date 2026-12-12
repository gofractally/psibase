//! Between `trade` and its index service `trade+2` (Amendment 6).
//!
//! ONE INDEX REQUEST PER ACTION that has an entry in its account's
//! history; a `take` that traded puts its `traded` record in the same
//! request. On the chain's thread that is one host call with at most 70
//! bytes built on the stack; nothing is written to the chain's tables for
//! history.
//!
//! The request: no key; the value is the `activity` record's fields
//! little-endian (57 bytes), then, for a take that traded, `side u8,
//! poolBase u64, legs u32` (13 bytes). Thread [`THREAD`], gas [`GAS`]
//! ([`GAS_TRADED`] with the take's record).
//!
//! The index service keeps two tables in its standard database (on an
//! index thread: that thread's `events` database), each row the packed
//! fields of a record that will not change, keyed so that the newest is
//! first:
//!
//! (the database is opened under the index service's own account, so every
//! row's whole key starts with it)
//!
//! | table | key after the table's byte               | value                                         |
//! |-------|------------------------------------------|-----------------------------------------------|
//! | HIST  | account u64, market u32, !seq u64        | kind u8, token u32, amount, base, quote, fee, order u64, time u32, block u32 |
//! | ALL   | account u64, !seq u64                    | market u32, then the HIST row (Amendment 16, R3: `activity`) |
//! | TRADES| market u32, !seq u64                     | side u8, base, quote, fee, poolBase u64, legs u32, time u32, block u32 |
//! | CANDLE| market u32, interval u8, !start u32      | a candle: 84 bytes (below)                    |
//! | NEWEST| market u32                               | the newest candle of each interval: 6 x (start u32, candle) |
//!
//! TIME (Amendment 12, D1). The last four bytes of a HIST and of a TRADES
//! row are the time of the request's block in whole seconds since 1970,
//! rounded down: the `blockTime` the node gives the index service with
//! the request (the last argument of `index`). The request does not carry
//! it and the action service knows nothing of it.
//!
//! CANDLES (Amendment 11). The request is not changed: the node gives the
//! index service the block's time with every request (`blockTime`, the
//! last argument of `index`). For a take that traded the index service
//! folds the trade into one CANDLE row for each of the six intervals
//! (Amendment 13, F1: 5 and 15 seconds beside the four of Amendment 11)
//! (`interval u8` is the interval's place in [`INTERVALS`]; `start` is the
//! block's time in whole seconds rounded down to the interval; newest
//! first). A candle: `openQuote, openBase, highQuote, highBase, lowQuote,
//! lowBase, closeQuote, closeBase, volumeBase, volumeQuote` (u64 each)
//! and `trades u32`, little-endian. NEWEST holds a copy of the six
//! candles a market's last trade wrote (528 bytes), so a trade costs one
//! read and seven writes instead of six reads and six writes. A cursor of
//! `candles` is the four bytes of `!start`.
//!
//! `seq` is the request's block number and its number in the block, which
//! the node gives the index service: no counter is read or written. A
//! cursor of `trades` or `history` is the eight bytes of `!seq`.

use psibase::AccountNumber;

/// The index service's account: `trade+2`.
pub const SERVICE: AccountNumber = AccountNumber::new(crate::SERVICE.value + 2);
pub const SERVICE_KEY: [u8; 8] = SERVICE.value.to_be_bytes();

/// The index thread: 2, one of the two for services whose events count
/// gas (thread 1 is for the services flagged as unable to fail).
pub const THREAD: u32 = 2;
/// The gas an index request states: the most its event may use, which
/// its sender is billed. An event's gas is counted, not timed: one for
/// each operator the index service runs, 500 a host call, 5,000 a
/// database call and one a byte; the same event uses the same gas on
/// every node. Measured by building with other figures (`TRADE_INDEX_GAS`)
/// and looking for the rows: an activity alone (two rows written: under
/// its market and, since Amendment 16, R3, under the account alone) uses
/// more than 20,500 and at most 20,750 (`bench_index_gas`). (With the one
/// row before Amendment 16: 14,000 to 15,500, and 20,000 was stated.)
pub const GAS: u64 = match option_env!("TRADE_INDEX_GAS") {
    Some(text) => parse(text),
    None => 26_000,
};
/// The same for a take that traded: ten rows written and one read (its
/// history entry twice, its trade, six candles and the market's newest
/// candles; Amendments 11, 13 and 16). The dearest case is a trade folded
/// into six candles that exist (two comparisons each).
/// New candles cost about 2,500 less, and sharing the block with other
/// events saves little. With 75,000 stated such events fail, with
/// 75,500 every one fits, alone in its block or eight in one, with new
/// highs and lows, amounts from 1,000 to 2^57 (`bench_candle_gas`).
/// Stated with a margin of 10,500 over the 75,500 that fits (13.9%).
/// (Before Amendment 16: 70,250 fitted and 80,000 was stated; with the
/// four series of Amendment 11: 57,500 and 64,000.)
pub const GAS_TRADED: u64 = match option_env!("TRADE_INDEX_GAS") {
    Some(text) => parse(text),
    None => 86_000,
};

const fn parse(text: &str) -> u64 {
    let b = text.as_bytes();
    let mut v = 0u64;
    let mut i = 0;
    while i < b.len() {
        v = v * 10 + (b[i] - b'0') as u64;
        i += 1;
    }
    v
}

pub const HIST: u8 = 0;
pub const TRADES: u8 = 1;

pub const ACTIVITY_SIZE: usize = 57;
pub const TRADED_EXTRA: usize = 13;
/// What HIST keeps of an activity: all but the account and the market
/// (45 bytes), then the block's time (4) and its number (4; Amendment 16, R2).
pub const HIST_VALUE: usize = 53;
/// What TRADES keeps of a take that traded (37 bytes), then the block's
/// time (4) and its number (4).
pub const TRADES_VALUE: usize = 45;
/// The bytes of a row before its time.
pub const HIST_TIME: usize = HIST_VALUE - 8;
pub const TRADES_TIME: usize = TRADES_VALUE - 8;
/// What ALL keeps: the market (4), then the HIST row.
pub const ALL_VALUE: usize = 4 + HIST_VALUE;

/// Asks the index service to keep an action's entry (and, with `trade`,
/// the take's `traded` record: the taker's side, the pool's base, the legs).
#[allow(clippy::too_many_arguments)]
pub fn request(account: u64, market: u32, kind: u8, token: u32, amount: u64, base: u64, quote: u64, fee: u64, order: u64, trade: Option<(u8, u64, u32)>) {
    let mut v = [0u8; ACTIVITY_SIZE + TRADED_EXTRA];
    v[0..8].copy_from_slice(&account.to_le_bytes());
    v[8..12].copy_from_slice(&market.to_le_bytes());
    v[12] = kind;
    v[13..17].copy_from_slice(&token.to_le_bytes());
    v[17..25].copy_from_slice(&amount.to_le_bytes());
    v[25..33].copy_from_slice(&base.to_le_bytes());
    v[33..41].copy_from_slice(&quote.to_le_bytes());
    v[41..49].copy_from_slice(&fee.to_le_bytes());
    v[49..57].copy_from_slice(&order.to_le_bytes());
    let mut len = ACTIVITY_SIZE;
    if let Some((side, pool_base, legs)) = trade {
        v[57] = side;
        v[58..66].copy_from_slice(&pool_base.to_le_bytes());
        v[66..70].copy_from_slice(&legs.to_le_bytes());
        len += TRADED_EXTRA;
    }
    let gas = if trade.is_some() { GAS_TRADED } else { GAS };
    psibase::index_event(gas, THREAD, SERVICE, &[], &v[..len]);
}

/// `!seq` of a request: newest first.
pub fn inverted(block: u32, event: u32) -> u64 {
    !((block as u64) << 32 | event as u64)
}

/// The key of a HIST row (after the account the database is opened
/// under), and its length; `seq` absent: the prefix.
pub fn hist_key(account: u64, market: u32, seq: Option<u64>) -> ([u8; 21], usize) {
    let mut k = [0u8; 21];
    k[0] = HIST;
    k[1..9].copy_from_slice(&account.to_be_bytes());
    k[9..13].copy_from_slice(&market.to_be_bytes());
    match seq {
        Some(seq) => {
            k[13..21].copy_from_slice(&seq.to_be_bytes());
            (k, 21)
        }
        None => (k, 13),
    }
}

pub fn trades_key(market: u32, seq: Option<u64>) -> ([u8; 13], usize) {
    let mut k = [0u8; 13];
    k[0] = TRADES;
    k[1..5].copy_from_slice(&market.to_be_bytes());
    match seq {
        Some(seq) => {
            k[5..13].copy_from_slice(&seq.to_be_bytes());
            (k, 13)
        }
        None => (k, 5),
    }
}

pub const CANDLE: u8 = 2;
pub const NEWEST: u8 = 3;
/// An account's entries of every market, newest first (Amendment 16, R3).
pub const ALL: u8 = 4;

/// The key of an ALL row; `seq` absent: the prefix of an account's.
pub fn all_key(account: u64, seq: Option<u64>) -> ([u8; 17], usize) {
    let mut k = [0u8; 17];
    k[0] = ALL;
    k[1..9].copy_from_slice(&account.to_be_bytes());
    match seq {
        Some(seq) => {
            k[9..17].copy_from_slice(&seq.to_be_bytes());
            (k, 17)
        }
        None => (k, 9),
    }
}

/// The intervals of the candles, in seconds (Amendment 11, C1, as
/// Amendment 13, F1 has them).
pub const INTERVALS: [u32; 6] = [5, 15, 60, 300, 3600, 86400];
pub const CANDLE_VALUE: usize = 84;
/// One interval's part of a NEWEST row: `start u32`, then the candle.
pub const NEWEST_PART: usize = 4 + CANDLE_VALUE;
pub const NEWEST_VALUE: usize = INTERVALS.len() * NEWEST_PART;

/// The key of a CANDLE row; `start` absent: the prefix of an interval's series.
pub fn candle_key(market: u32, interval: u8, start: Option<u32>) -> ([u8; 10], usize) {
    let mut k = [0u8; 10];
    k[0] = CANDLE;
    k[1..5].copy_from_slice(&market.to_be_bytes());
    k[5] = interval;
    match start {
        Some(start) => {
            k[6..10].copy_from_slice(&(!start).to_be_bytes());
            (k, 10)
        }
        None => (k, 6),
    }
}

pub fn newest_key(market: u32) -> [u8; 5] {
    let mut k = [0u8; 5];
    k[0] = NEWEST;
    k[1..5].copy_from_slice(&market.to_be_bytes());
    k
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3], b[at + 4], b[at + 5], b[at + 6], b[at + 7]])
}

/// A candle whose only trade is `(quote, base)`.
pub fn candle_of(c: &mut [u8], quote: u64, base: u64) {
    let (q, b) = (quote.to_le_bytes(), base.to_le_bytes());
    for i in 0..4 {
        c[i * 16..i * 16 + 8].copy_from_slice(&q);
        c[i * 16 + 8..i * 16 + 16].copy_from_slice(&b);
    }
    c[64..72].copy_from_slice(&b);
    c[72..80].copy_from_slice(&q);
    c[80..84].copy_from_slice(&1u32.to_le_bytes());
}

/// Folds a later trade `(quote, base)` into a candle. A price is
/// `quote / base`; two are compared by cross-multiplication, exact in 128
/// bits (both factors are below 2^64). On equal prices the earlier trade
/// keeps high and low. The volumes and the count hold at their maximum.
pub fn candle_fold(c: &mut [u8], quote: u64, base: u64) {
    let (q, b) = (quote.to_le_bytes(), base.to_le_bytes());
    let ours = |their_quote: u64, their_base: u64| (quote as u128 * their_base as u128, their_quote as u128 * base as u128);
    let (new, high) = ours(u64_at(c, 16), u64_at(c, 24));
    if new > high {
        c[16..24].copy_from_slice(&q);
        c[24..32].copy_from_slice(&b);
    }
    let (new, low) = ours(u64_at(c, 32), u64_at(c, 40));
    if new < low {
        c[32..40].copy_from_slice(&q);
        c[40..48].copy_from_slice(&b);
    }
    c[48..56].copy_from_slice(&q);
    c[56..64].copy_from_slice(&b);
    let (volume_base, volume_quote) = (u64_at(c, 64).saturating_add(base), u64_at(c, 72).saturating_add(quote));
    c[64..72].copy_from_slice(&volume_base.to_le_bytes());
    c[72..80].copy_from_slice(&volume_quote.to_le_bytes());
    let trades = u32::from_le_bytes([c[80], c[81], c[82], c[83]]).saturating_add(1);
    c[80..84].copy_from_slice(&trades.to_le_bytes());
}

/// A block's time in whole seconds (the candles' clock).
pub fn seconds(ticks: i64) -> u32 {
    ticks.div_euclid(1_000_000) as u32
}
