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
/// this much, used or not); a record that needs more fails and leaves no
/// row. The worst record: a trade that starts all six intervals with every
/// list full, 15 rows written and 13 removed. 400,000 was too little for
/// it (trades were lost from the 1,441st on); the test of the bounds runs
/// it at this figure. NOT MEASURED: how much of this the worst record uses.
pub const GAS: u64 = 1_500_000;

pub const TRADED: u8 = 0;
pub const POOL: u8 = 1;

/// One record. `TRADED`: a trade (event 3) with the pool as the action
/// left it. `POOL`: a pool changed without a trade (event 1); `side`,
/// `traded_base`, `traded_quote`, `fee`, `pool_base`, `levels` and `seq`
/// are 0.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema)]
pub struct Record {
    pub kind: u8,
    /// `TRADED`: the trade says a price (`math::prints`). If not it is on
    /// the tape and in the volume, and sets no last price and no candle's
    /// open, high, low or close (list 12).
    pub priced: bool,
    pub market: u32,
    pub side: u8,
    pub traded_base: u64,
    pub traded_quote: u64,
    pub fee: u64,
    pub pool_base: u64,
    pub levels: u32,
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
