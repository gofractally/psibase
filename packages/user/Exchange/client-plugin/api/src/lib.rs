//! The interface of the exchange's client plugin (`exchange`'s
//! `/client-plugin.wasm`): what a view links.
//!
//! A view draws what these methods answer and holds no arithmetic of its
//! own: an amount comes with its text, a price with its text, a level
//! with its running totals. Amounts are in a token's smallest unit;
//! prices are in a market's ticks (one tick is `quote_tick` of the quote
//! token's smallest unit for each `base_lot` of the base token's).
//!
//! Every list is a connection (`Page` in, `Connection<T>` out, at most
//! 100 rows, "more" and never a count). Every answer that is of the chain
//! says the block it was read at.
//!
//! WHAT IS NOT LIVE, AND WHY. The exchange service streams no event today
//! (its events are stored history with no audience), so nothing here is
//! kept current by the chain: a market, its book, executions, bars and
//! positions are read when a view asks (`open`, a list's page) and again
//! when the user says so (`refresh`). Nothing polls. The events
//! `market_changed` and `book_changed` say that the PLUGIN's tables
//! changed (a read came back), which is what a view redraws on; when the
//! service emits events they will be raised by those and no view changes.

use psibase_client_plugin::{interface, Connection, Page};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "exchange";

/// The lengths of a bar the service keeps, in seconds.
pub const INTERVALS: [u32; 5] = [5, 15, 60, 3600, 86400];

/// A token's public details.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Token {
    pub id: u32,
    /// Its symbol in capitals, or `#<id>` where it has none.
    pub symbol: String,
    pub precision: u8,
}

/// One book.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Market {
    pub id: u64,
    pub base: Token,
    pub quote: Token,
    /// `BASE/QUOTE`.
    pub pair: String,
    /// The execution lot, in the base token's smallest unit, and as text.
    pub base_lot: u64,
    pub min_size: String,
    /// One tick, in the quote token's smallest unit per lot, and what one
    /// tick is as a price.
    pub quote_tick: u64,
    pub price_step: String,
    /// The relay's reserves, with their texts, and its protected product.
    pub x: u64,
    pub y: u64,
    pub base_liquidity: String,
    pub quote_liquidity: String,
    pub k: String,
    pub lp_supply: u64,
    /// The relay's price: quote per base.
    pub price: String,
    /// The same price in ticks, rounded down (0 where a tick is more).
    pub price_ticks: u64,
    pub vault_base: u64,
    pub vault_quote: u64,
    pub debt_base: u64,
    pub debt_quote: u64,
    pub lending_base: u64,
    pub lending_quote: u64,
    /// When the lending term ends: seconds since 1970.
    pub maturity: u64,
    pub margin_enabled: bool,
    /// New funds are not taken: the book's backing is not what it should
    /// be, or the book is of a kind no longer supported.
    pub funding_paused: bool,
    /// `Margin enabled`, `Spot only` or `Funding paused`.
    pub mode: String,
    /// The decimal places of a bar's prices (the quote token's precision
    /// + 18 less the base token's).
    pub price_precision: u8,
    /// The best bid and ask less each other, as a price and in percent of
    /// their middle; empty until both sides of the book were read, or
    /// where a side is empty.
    pub spread: String,
    pub spread_percent: String,
    /// The block this was read at.
    pub block: u32,
}

/// One price of one side of a book: what all its makers offer together.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Level {
    pub market: u64,
    pub bid: bool,
    pub price_ticks: u64,
    pub price: String,
    /// What can be executed, in whole lots of the base token, and its text.
    pub size: u64,
    pub size_text: String,
    /// From the best price through this one: base and quote.
    pub total_base: u64,
    pub total_base_text: String,
    pub total_quote_text: String,
}

/// One execution: a taker's trade, a liquidation or a stop batch.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Trade {
    pub id: u64,
    /// The taker sold the base token.
    pub sell: bool,
    /// What it averaged: quote per base.
    pub price: String,
    pub size: String,
    /// `HH:MM:SS` (UTC) of its block; empty where the node no longer says.
    pub time: String,
    /// `trade`, `liquidation` or `stop`.
    pub kind: String,
}

/// One bar. The four prices are exact integers as digits, with
/// [`Market::price_precision`] decimal places; `*_text` is the close as
/// a price.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Candle {
    /// Its start: seconds since 1970.
    pub time: u64,
    pub open: String,
    pub high: String,
    pub low: String,
    pub close: String,
    pub close_text: String,
    /// In the base token's smallest unit, and as text.
    pub volume: String,
    pub volume_text: String,
    pub trades: u64,
    /// False for the bar that is still open.
    pub complete: bool,
    /// The time between this bar and the one before it in the page had no
    /// trades: no bar exists for it.
    pub gap: bool,
    /// Its start as people read it (UTC).
    pub label: String,
}

/// The user's limit order at one price.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Order {
    pub market: u64,
    pub pair: String,
    pub bid: bool,
    pub price_ticks: u64,
    pub price: String,
    /// What is still offered, in the base token.
    pub remaining: String,
    /// What fills have earned and is not yet paid out, with its token.
    pub proceeds: String,
    /// `open`, `filled` or `remainder`.
    pub status: String,
}

/// The user's stop order.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Stop {
    pub generation: u64,
    pub market: u64,
    pub pair: String,
    pub sell: bool,
    pub trigger_ticks: u64,
    pub trigger: String,
    /// `armed`, `filled`, `unfilled` or `partially_filled`.
    pub status: String,
    /// What is still armed, with its token; empty once it triggered.
    pub remaining: String,
    /// What a claim pays: bought, and returned unspent; each with its
    /// token, empty for nothing.
    pub received: String,
    pub returned: String,
}

/// The user's units of a loan.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Loan {
    pub market: u64,
    pub pair: String,
    pub long: bool,
    pub price_ticks: u64,
    /// The price at which it is liquidated.
    pub price: String,
    pub units: u64,
    /// What is owed and what is pledged, each with its token; for a loan
    /// that was liquidated, `owed` is empty and `surplus` is what a claim pays.
    pub owed: String,
    pub collateral: String,
    pub surplus: String,
    pub active: bool,
}

/// What the user lent to one of a market's two vaults, or supplied to
/// its relay (`kind`: `lending` or `liquidity`).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Share {
    pub market: u64,
    pub pair: String,
    pub kind: String,
    /// For lending: the base token's vault.
    pub base: bool,
    pub shares: u64,
    /// What the shares are worth now, with tokens.
    pub worth: String,
}

/// Who, where, and as of when.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Summary {
    /// Empty: nobody is signed in (public reads work).
    pub user: String,
    /// The market the plugin holds a book of; 0 for none.
    pub market: u64,
    /// The block the held market and book were read at.
    pub block: u32,
    /// Always false today: see the head of this file.
    pub live: bool,
}

interface! {
    pub trait Api = "exchange" {
        fn login(user: String, service: String, chain: String);
        /// What the app says of itself on the landing page: for this
        /// app's own view and the landing page's plugin.
        fn card() -> psibase_client_plugin::card::Card;
        fn summary() -> Summary;

        /// The markets, by number: a page read from the node now.
        /// Forward only (`first`, `after`).
        fn markets(page: Page) -> Connection<Market>;
        /// One market and the first rows of both sides of its book, read
        /// at ONE block; the plugin then holds that book (and only that
        /// one). Fails where there is no such market.
        fn open(market: u64) -> Market;
        /// A market's details: what the plugin holds of it, or a read.
        fn market(id: u64) -> Market;
        /// `open`, again, for the market that is held: the user asked.
        fn refresh() -> Market;
        /// One side of the held market's book from the best price, with
        /// running totals. Forward only; a page past what is held is read
        /// from the node, one query a call.
        fn book(market: u64, bid: bool, page: Page) -> Connection<Level>;
        /// A market's executions, the newest first: read from the node's
        /// history now. Forward only (older with `after`).
        fn trades(market: u64, page: Page) -> Connection<Trade>;
        /// A market's bars of `interval` seconds, in the order of time:
        /// `last` (+ `before`) reads the latest (or the ones before a
        /// cursor). Backward only: bars are read from the newest.
        fn candles(market: u64, interval: u32, page: Page) -> Connection<Candle>;
        /// A token's details by its number.
        fn token(id: u32) -> Option<Token>;

        // ---- the signed-in user's own; `market` 0: every market ----
        fn orders(market: u64, page: Page) -> Connection<Order>;
        /// The newest first, in every market.
        fn stops(page: Page) -> Connection<Stop>;
        fn loans(market: u64, page: Page) -> Connection<Loan>;
        fn lending(market: u64, page: Page) -> Connection<Share>;
        fn liquidity(market: u64, page: Page) -> Connection<Share>;
    }
}

pub mod events {
    use psibase_client_plugin::interface;
    interface! {
        pub trait Api = "exchange.events" {
            /// What the plugin holds of this market changed.
            fn market_changed(market: u64);
            /// What the plugin holds of this market's book changed.
            fn book_changed(market: u64);
        }
    }
}
