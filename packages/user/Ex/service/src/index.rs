//! What `ex` hands to its index service `ex+2` (`actions.md` section 5:
//! events 1 and 3 are "also handed to the index service"): one record per
//! action that traded or changed a pool, as an index request
//! (`psibase::index_event`). The index service keeps the tape, the
//! candles and the pool's points from them; `ex` itself stores none.

use psibase::AccountNumber;

/// The index service's account.
pub const SERVICE: AccountNumber = AccountNumber::new(psibase::account_raw!("ex+2"));

/// The index thread the requests name (one of `psibase::INDEX_THREADS`).
pub const THREAD: u32 = 2;

/// The most gas the indexing of one record may use (the sender is billed
/// this much, used or not).
///
/// MEASURED (build/runs/gas.py, by bisection on the two tests named), with
/// the tape as one ring row a market (list (16)):
/// the worst record is recorded at 678,750 gas and lost at 677,500. It is
/// a trade that starts a new candle and a new point in all six intervals
/// with all twelve lists full: 15 rows written and 12 removed, the ring's
/// 8 KB row read and put back with one record changed (the test of the
/// bounds, `only_the_newest_trades_candles_and_points_are_kept`). The
/// other dear record, a market's first trade, which packs its ring row
/// whole, with its six lists of points full, is recorded at 615,078 and
/// lost at 611,406 (`a_markets_first_trade_makes_its_ring_when_its_points_are_full`).
/// With one row a trade the worst was 691,250. The work is a fixed number
/// of rows of fixed size: nothing a record holds (amounts, the market, the
/// time) and nothing the ring holds adds to it; a record only chooses
/// between the branches, and these take the dearest of each. The limit is
/// the measured figure and 47%: the count is the compiled code's, so a new
/// compiler or library moves it, and the two tests fail if it ever passes
/// the limit.
pub const GAS: u64 = 1_000_000;

pub const TRADED: u8 = 0;
pub const POOL: u8 = 1;

/// One record. `TRADED`: a trade (event 3, but `poolBase` and `levels`,
/// which the index does not keep: list (16)) with the pool as the action
/// left it. `POOL`: a pool changed without a trade (event 1); `side`,
/// `traded_base`, `traded_quote`, `fee` and `seq` are 0.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
)]
pub struct Record {
    pub kind: u8,
    /// `TRADED`: the price the trade reached (event 3's `px`): the last
    /// price, and what a candle's open, high, low and close are set from.
    pub px: crate::Px,
    pub market: u32,
    pub side: u8,
    pub traded_base: u64,
    pub traded_quote: u64,
    pub fee: u64,
    pub seq: u64,
    /// The pool's rows after the action: reserve plus pot of each token
    /// (X + FX, Y + FY), and the shares T.
    pub base: u64,
    pub quote: u64,
    pub shares: u64,
    /// The block's time, seconds: what `poolChanged` and `traded` say.
    /// The index service takes every interval from this, and reads no clock.
    pub time: u32,
}
