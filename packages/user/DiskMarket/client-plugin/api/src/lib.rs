//! The interface of the disk price market's client plugin
//! (`diskmarket`'s `/client-plugin.wasm`; `../../INTERFACE.md`).
//!
//! The market trades the future price of disk. A claim that gains when
//! disk gets dearer (LONG) and one that gains when it gets cheaper
//! (SHORT) are made in pairs against a cap in the billing token; a pool
//! sells and buys them; at the end of each period both are marked at
//! the index of the price of disk.
//!
//! Every value here is ready to show: an amount of tokens is a decimal
//! in the billing token's places, an amount of claims is in MB (a claim
//! on the price of one MB of disk), a price is tokens per MB.
//!
//! Who may call what:
//! - `market`, `quote`, `series`, `settlements`: public figures, any
//!   plugin's and this app's own view's.
//! - everything about the signed-in account (`position`, `history`,
//!   `fund_quote`, `withdraw_quote`) and everything that sends a
//!   transaction: this app's own view, and `vserver`'s plugin on a
//!   request `vserver`'s own view started (the status page is
//!   `vserver`'s). Anybody else is refused before the node is asked.

use psibase_client_plugin::{interface, Connection, Page};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "diskmarket";
/// The app whose status page shows the market.
pub const STATUS_APP: &str = "vserver";
/// The kind of an account's funds at the market: `{diskmarket, account, 16}`.
pub const KIND_FUNDS: u8 = 16;
/// Claim units in one MB of claim.
pub const UNIT: u64 = 1_000_000;

/// The side of a trade.
pub const LONG: &str = "long";
pub const SHORT: &str = "short";
/// What each side is, in words.
pub const LONG_WORDS: &str = "a claim that gains when disk gets dearer (LONG)";
pub const SHORT_WORDS: &str = "a claim that gains when disk gets cheaper (SHORT)";

/// The market now.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct MarketView {
    /// False until somebody has acted: there is no period and no pool yet.
    pub started: bool,
    /// The billing token's symbol in capitals, or `#<number>`.
    pub token: String,
    pub token_id: u32,
    pub token_places: u8,
    /// The head block the figures were read at.
    pub block: u32,
    /// The price of disk averaged over the index's window, per MB.
    pub index: String,
    /// The price of disk now, per MB.
    pub spot: String,
    /// The index's window, as a span of time ("1 day").
    pub index_window: String,
    /// The highest price the market can express this period, per MB.
    pub cap: String,
    pub period: u32,
    /// The period's last block, and how long until it ("12 days").
    pub period_end: u32,
    pub blocks_left: u32,
    pub ends_in: String,
    /// The period is over; the next action settles it.
    pub settlement_due: bool,
    /// The pool's price of the claim that gains when disk gets dearer (LONG), per MB.
    pub long_price: String,
    /// The price that follows for the claim that gains when disk gets cheaper (SHORT).
    pub short_price: String,
    /// The pool's size: its tokens and its claims at its own price.
    pub pool_value: String,
    pub pool_tokens: String,
    /// The pool's own claims, in MB.
    pub pool_long: String,
    pub pool_short: String,
    /// Claims held outside the pool, in MB.
    pub open_long: String,
    pub open_short: String,
    /// Fees the pool has kept: since the start, and in the last 30 days.
    pub fees_earned: String,
    pub fees_30d: String,
    /// The pool's fee on a trade ("3%"), and on making or unmaking a pair.
    pub fee: String,
    pub pair_fee: String,
    /// The index, the pool's price and the cap as whole numbers, for a chart's scale.
    pub index_units: u64,
    pub long_price_units: u64,
    pub cap_units: u64,
}

/// What a trade would take or pay now.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct QuoteView {
    pub possible: bool,
    /// Why not, in words.
    pub reason: String,
    /// The amount, in MB.
    pub amount: String,
    /// What the account pays (buying) or receives (selling).
    pub tokens: String,
    /// The pool's fee, within it.
    pub fee: String,
    /// The claim that gains when disk gets cheaper (SHORT) only: the collateral of the pairs made or unmade.
    pub collateral: String,
    /// `tokens` per MB.
    pub average_price: String,
    /// The pool's price of LONG before and after, and SHORT's.
    pub price_before: String,
    pub price_after: String,
    pub short_price_before: String,
    pub short_price_after: String,
    /// The whole of it in a sentence.
    pub sentence: String,
    /// `tokens` as a whole number of the token's smallest unit.
    pub tokens_units: u64,
}

/// A funder's share before and after putting tokens in.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct FundView {
    pub possible: bool,
    pub reason: String,
    pub amount: String,
    /// The account's part of the pool ("12.50%"), and what it is worth.
    pub part_before: String,
    pub part_after: String,
    pub value_before: String,
    pub value_after: String,
    /// The pairs the pool would make of it, in MB.
    pub pairs_made: String,
    pub sentence: String,
}

/// What taking a part of a share out would pay.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct WithdrawView {
    pub possible: bool,
    pub reason: String,
    pub tokens: String,
    /// What comes in kind, in MB, and what it is worth at the pool's price.
    pub long_in_kind: String,
    pub short_in_kind: String,
    pub in_kind_value: String,
    pub part_after: String,
    pub value_after: String,
    pub sentence: String,
}

/// Claims of one side an account holds.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct ClaimView {
    /// In MB.
    pub amount: String,
    /// What they cost, per MB, and in all.
    pub average_cost: String,
    pub cost: String,
    /// What they are worth at the pool's price, and at the index.
    pub value: String,
    pub value_at_index: String,
    /// `value` less `cost`, with its sign ("+1.2000", "-0.3000").
    pub gain: String,
    pub held: bool,
}

/// What the signed-in account holds at the market.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct PositionView {
    pub signed_in: bool,
    /// Tokens the market holds for the account, to spend here or take out.
    pub funds: String,
    /// The claim that gains when disk gets dearer (LONG).
    pub long: ClaimView,
    /// The claim that gains when disk gets cheaper (SHORT).
    pub short: ClaimView,
    /// The account's part of the pool ("12.50%"), what it is worth, what
    /// was paid for it, and the difference with its sign: the gain so far.
    pub part: String,
    pub share_value: String,
    pub share_cost: String,
    pub share_gain: String,
    pub funds_the_pool: bool,
    /// Settlements not collected yet, and what collecting pays.
    pub unsettled: u32,
    pub settlement_payment: String,
    /// False: the account has more history than was read; the costs are of the part read.
    pub cost_known: bool,
    /// The account's shares, as digits.
    pub shares: String,
}

/// A point of the chart.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Point {
    /// Seconds.
    pub time: u32,
    pub block: u32,
    pub period: u32,
    pub index: String,
    pub cap: String,
    pub long_price: String,
    pub short_price: String,
    /// The same as whole numbers, for plotting.
    pub index_units: u64,
    pub cap_units: u64,
    pub long_price_units: u64,
    pub pool_value_units: u64,
    pub fees_units: u64,
}

/// One movement of the account's.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Entry {
    pub id: String,
    /// `make`, `buyLong`, ... (INTERFACE.md).
    pub kind: String,
    /// What happened, as a sentence.
    pub sentence: String,
    pub tokens: String,
    pub fee: String,
    /// The pool's price of LONG after it, per MB.
    pub price: String,
    pub period: u32,
    pub block: u32,
    pub time: u32,
}

/// A period that ended.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct SettlementView {
    pub period: u32,
    pub block: u32,
    /// Seconds: where the mark goes on the chart.
    pub time: u32,
    pub index: String,
    pub cap: String,
    pub cap_next: String,
    /// What each claim was worth, per MB.
    pub long_worth: String,
    pub short_worth: String,
    /// The part of every holding held on ("77.77%"), and what the rest was paid, per MB.
    pub kept: String,
    pub long_paid: String,
    pub short_paid: String,
    pub sentence: String,
    pub index_units: u64,
}

/// A transaction that was applied.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Receipt {
    /// The transaction's id.
    pub id: String,
    pub sentence: String,
}

interface! {
    pub trait Api = "diskmarket" {
        fn login(user: String, service: String, chain: String);

        // ---- public figures ----
        fn market() -> MarketView;
        /// `side`: `long` (gains when disk gets dearer) or `short`
        /// (gains when it gets cheaper). `amount`: MB, as typed ("1.5").
        fn quote(side: String, buy: bool, amount: String) -> QuoteView;
        /// The chart: the newest `first` points, oldest first, one for
        /// each `seconds` of time (86400: a day; 0: every change).
        fn series(seconds: u32, first: u32) -> Vec<Point>;
        /// The newest settlements, newest first.
        fn settlements(first: u32) -> Vec<SettlementView>;

        // ---- the signed-in account's: this app's view and vserver's plugin ----
        fn position() -> PositionView;
        fn history(page: Page) -> Connection<Entry>;
        /// `amount`: tokens, as typed.
        fn fund_quote(amount: String) -> FundView;
        /// `part`: percent of the account's share, as typed ("50"), or "all".
        fn withdraw_quote(part: String) -> WithdrawView;

        // ---- transactions: the same callers ----
        /// Buys or sells. What the trade needs and the account's funds
        /// at the market lack is deposited from its balance in the same
        /// transaction (the wallet's plugin adds that). `limit`: the
        /// most to pay or the least to receive, in tokens as typed;
        /// empty for the quote's figure with 1% of room.
        fn trade(side: String, buy: bool, amount: String, limit: String) -> Receipt;
        /// Makes `amount` MB of pairs for the cap, or unmakes them.
        fn make(amount: String) -> Receipt;
        fn unmake(amount: String) -> Receipt;
        /// Puts `amount` tokens into the pool for a share of it.
        fn fund(amount: String) -> Receipt;
        /// Takes `part` of the account's share out.
        fn withdraw(part: String) -> Receipt;
        /// Collects what settlements paid the account.
        fn collect() -> Receipt;
        /// The account's funds at the market back to its balance:
        /// `amount` tokens as typed, or empty for all.
        fn take_out(amount: String) -> Receipt;
    }
}
