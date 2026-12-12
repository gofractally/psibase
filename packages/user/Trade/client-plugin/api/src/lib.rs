//! The interface of the trade app's client plugin (`trade`'s
//! `/client/client-plugin.wasm`). ONE plugin and one page for two builds
//! of the service (Rust and C++), which answer the same queries and emit
//! the same events (`trade-spec-stage1.md` with its amendments).
//!
//! WHAT A VIEW DOES WITH IT
//! - `enter(market)`: what everybody may see: the markets, one market's
//!   pool, the first levels of both sides of its book, its newest trades.
//!   Asked by a visitor and by a signed-in user alike, with the same
//!   queries.
//! - `mine(market)`: what is the signed-in user's own: balances, pool
//!   shares, the orders in that market. Never asked for a visitor.
//! - Then `block(delta)`: ONE event for each message of the node's event
//!   stream, carrying only the rows that changed, each whole. A view
//!   puts each row over the one it holds under the same key. An order's
//!   `remaining` and `claimable` are worked out HERE, from the public
//!   `levelChanged` of its level, for the orders of that level only.
//! - `reset()`: what was followed can no longer be continued; the view
//!   asks `enter` and `mine` again.
//!
//! AMOUNTS are atoms (a token's smallest unit) as decimal text, so that
//! no view loses digits above 2^53. A PRICE is the pair (m, x) of the
//! service's grid: `m * 2^x` quote atoms for one base atom. A view turns
//! both into words with the tokens' precisions (`TokenInfo`).
//!
//! SIDES: of a level and an order 0 = bid, 1 = ask; of a take and a trade
//! 0 = buy, 1 = sell.

use psibase_client_plugin::interface;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "trade";

/// How a token is written: the wallet's word for it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct TokenInfo {
    pub id: u32,
    pub precision: u8,
    pub label: String,
    /// False: the wallet did not answer; the label is the token's number
    /// and the precision is not known (0).
    pub known: bool,
}

/// A market and its pool: the reserves, the pool's shares, and the fee
/// pot that belongs to the shares.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Market {
    pub id: u32,
    pub base: u32,
    pub quote: u32,
    pub pool_base: String,
    pub pool_quote: String,
    pub shares: String,
    pub fee_base: String,
    pub fee_quote: String,
    /// The best buyer's and the best seller's price (Amendment 16, R4), as
    /// the grid's (m, x). `*_known` false: not known (a build without
    /// the fields, or the best level went and no read was made since).
    /// Known with `m` 0: the side is empty.
    pub bid_m: u16,
    pub bid_x: i8,
    pub bid_known: bool,
    pub ask_m: u16,
    pub ask_x: i8,
    pub ask_known: bool,
}

/// One price level of the book, as it is now. `gone`: it offers nothing
/// any more and leaves the book. `remaining` is of the asset the side offers (a
/// bid's quote, an ask's base).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Level {
    pub market: u32,
    pub side: u8,
    pub m: u16,
    pub x: i8,
    pub generation: u32,
    pub remaining: String,
    pub gone: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Trade {
    pub market: u32,
    pub side: u8,
    pub base: String,
    pub quote: String,
    pub fee: String,
    pub pool_base: String,
    pub legs: u32,
    /// The block it came in by its event, or the block the service's
    /// list says (Amendment 16, R2); 0: not known.
    pub block: u32,
    /// The time of its block, whole seconds since 1970 (Amendment 12,
    /// D1): what the service's list says. 0: not known (a trade that came
    /// by its event: its block's time follows in a `block` of its own,
    /// `Delta::time`; or a build from before the amendment).
    pub time: u32,
}

/// A candle of one interval (the standard's Amendment 11, C1). Each of
/// the four prices is the (quote, base) pair of the trade that set it: a
/// price is `quote / base`, compared by cross-multiplication. `start`:
/// seconds since 1970, a multiple of the interval.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Candle {
    pub start: u32,
    pub open_quote: String,
    pub open_base: String,
    pub high_quote: String,
    pub high_base: String,
    pub low_quote: String,
    pub low_base: String,
    pub close_quote: String,
    pub close_base: String,
    pub volume_base: String,
    pub volume_quote: String,
    pub trades: u32,
}

/// A page of candles, newest first, as of `block`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Candles {
    pub block: u32,
    pub rows: Vec<Candle>,
    /// The cursor to ask older candles with; empty: there are none.
    pub next: String,
    /// Of the newest page only: how many of the newest trades that came
    /// by events are NOT in these candles yet (the index trails the
    /// events by a block). The view folds those onto the answer.
    pub pending: u32,
    /// This build of the service has no `candles` query.
    pub unavailable: bool,
}

/// What the service holds for the user of one token. "0": none.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Balance {
    pub token: u32,
    pub amount: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Share {
    pub market: u32,
    pub shares: String,
}

/// One of the user's own orders. `remaining`: what it still offers (of
/// the asset its side offers). `claimable`: proceeds not yet paid out (of
/// the other asset). `gone`: the order is no more.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Order {
    pub id: u64,
    pub market: u32,
    pub side: u8,
    pub m: u16,
    pub x: i8,
    pub generation: u32,
    pub taken: String,
    pub remaining: String,
    pub claimable: String,
    /// Its level's generation is known to be closed: nothing more will
    /// be filled, and a claim clears the order.
    pub closed: bool,
    pub gone: bool,
}

/// A line of the user's own history. `kind`: 0 deposit, 1 withdraw,
/// 2 create, 3 join, 4 leave, 5 place, 6 cancel, 7 claim, 8 a take that
/// BOUGHT base, 9 a take that SOLD base (Amendment 17, U1: the kind says
/// a take's side; a build from before it writes 8 for every take). The
/// kind is passed on as the service wrote it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Activity {
    pub market: u32,
    pub kind: u8,
    pub token: u32,
    pub amount: String,
    pub base: String,
    pub quote: String,
    pub fee: String,
    pub order: u64,
    /// The time of its block, whole seconds since 1970 (Amendment 12,
    /// D1); 0: not known (it came by its event, or a build without it).
    pub time: u32,
    /// Its block (Amendment 16, R2; or the block its event came in);
    /// 0: not known (a build without it).
    pub block: u32,
}

/// What everybody may see, as of `block`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Entered {
    pub block: u32,
    pub markets: Vec<Market>,
    pub more_markets: bool,
    /// The market shown: the one asked for, or the first. 0: there is none.
    pub market: u32,
    pub tokens: Vec<TokenInfo>,
    /// Best first.
    pub bids: Vec<Level>,
    pub more_bids: bool,
    pub asks: Vec<Level>,
    pub more_asks: bool,
    /// Newest first.
    pub trades: Vec<Trade>,
}

/// What is the signed-in user's own, as of `block`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Mine {
    pub block: u32,
    pub user: String,
    pub market: u32,
    pub balances: Vec<Balance>,
    pub shares: Vec<Share>,
    /// Oldest first.
    pub orders: Vec<Order>,
    pub more_orders: bool,
    pub tokens: Vec<TokenInfo>,
    /// The orders are the account's of EVERY market (Amendment 16, R1).
    /// False: of `market` only; `other_orders` reads the rest.
    pub all_orders: bool,
    /// The service settles an account's orders by itself (Amendment 15).
    pub collects: bool,
}

/// The rows that changed, each whole. Rows of the market that is open
/// and of the signed-in user only.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Delta {
    pub block: u32,
    /// The time of block `block`, whole seconds since 1970, where the
    /// host said it: on the block's own notice, which follows the
    /// block's events (the rows of such a `block` are empty). 0: not said.
    pub time: u32,
    pub markets: Vec<Market>,
    pub levels: Vec<Level>,
    pub trades: Vec<Trade>,
    pub balances: Vec<Balance>,
    pub shares: Vec<Share>,
    pub orders: Vec<Order>,
    pub activity: Vec<Activity>,
}

/// More rows of a list, and whether there are more still.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct MoreLevels {
    pub levels: Vec<Level>,
    pub more: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct MoreOrders {
    pub orders: Vec<Order>,
    pub more: bool,
    /// Of `other_orders`: every order of the account in every market is
    /// now held. False: there are too many markets to ask each.
    pub whole: bool,
}

/// The markets with their best prices, as of `block`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Spreads {
    pub block: u32,
    pub markets: Vec<Market>,
    pub more_markets: bool,
    /// This build of the service does not say a market's best prices.
    pub unavailable: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct History {
    pub rows: Vec<Activity>,
    /// The cursor to ask the next page with; empty: there is none.
    pub next: String,
    /// Of `activity`: this build has no history over every market
    /// (Amendment 16, R3); `history` of each market is what there is.
    pub unavailable: bool,
}

/// A withdrawal that waits in the token service for the user to collect
/// it (the user has not accepted deposits of the token).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Waiting {
    pub tag: String,
    pub amount: String,
}

/// The user's side of a token in the WALLET (the token service), as the
/// wallet's plugin lets this app read it. `state`: "granted" (the
/// figures are the wallet's), "ask" (the user has not let Trade read the
/// wallet: `grant_wallet` asks), "off" (the wallet does not answer).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Wallet {
    pub token: u32,
    pub state: String,
    /// Atoms in the user's own balance.
    pub balance: String,
    pub waiting: Vec<Waiting>,
}

/// A token the user holds in the wallet, as a form that picks a token
/// shows it: the wallet's word for it, and the user's own balance there
/// in the token's smallest unit.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Holding {
    pub token: u32,
    pub precision: u8,
    pub label: String,
    /// The issuer's name of the token, whole ("alice.GOLD"); empty where
    /// the wallet did not say it.
    pub issuer_name: String,
    pub wallet: String,
}

/// The tokens in the user's wallet. `state`: "granted", "ask" (the user
/// has not let Trade read the wallet: `grant_wallet` asks) or "off".
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Holdings {
    pub state: String,
    pub rows: Vec<Holding>,
    /// The wallet has more than the first hundred.
    pub more: bool,
}

/// A command's transaction was applied, in this block.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Receipt {
    pub block: u32,
}

/// What "cancel all" did in one transaction, and how many of the
/// account's orders in the open market are left after it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct CancelledAll {
    pub block: u32,
    pub cancelled: u32,
    pub left: u32,
}

interface! {
    pub trait Api = "trade" {
        fn login(user: String, service: String, chain: String);

        // ---- public: the same for everybody ----

        /// The markets and one market's pool, book and trades (`market`
        /// 0: the first there is). Follows that market from then on.
        fn enter(market: u32) -> Entered;
        /// How a token is written: the wallet's word (for a ticket that
        /// names a token no market on screen has).
        fn token(id: u32) -> TokenInfo;
        /// The next levels of a side of the open market (0 bid, 1 ask).
        fn more_levels(side: u8) -> MoreLevels;
        /// Candles of a market at an interval of 60, 300, 3600 or 86400
        /// seconds, newest first: at most `first` (1 to 100) after the
        /// cursor `after` (empty: the newest). Asked once for a series;
        /// the view then folds each trade of `block(delta)` itself.
        fn candles(market: u32, interval: u32, first: u32, after: String) -> Candles;
        /// Every market with its pool and its best buyer's and seller's
        /// price, read now (one public request). Asked when a view of all
        /// markets is opened; after it a market's row comes in
        /// `block(delta)` when its pool or its best price changes.
        fn spreads() -> Spreads;

        // ---- personal: the signed-in user's own ----

        /// The user's balances, pool shares and orders in `market`.
        fn mine(market: u32) -> Mine;
        fn more_orders() -> MoreOrders;
        /// For a build that lists an account's orders one market at a
        /// time (`Mine::all_orders` false): the orders in every OTHER
        /// market, one personal request for each market, at most 8
        /// markets. After it the orders of every market are followed.
        fn other_orders() -> MoreOrders;
        /// The user's history in `market` (0: deposits and withdrawals),
        /// newest first; `after` empty: from the newest.
        fn history(market: u32, after: String) -> History;
        /// The user's history over every market, newest first
        /// (Amendment 16, R3). `unavailable`: a build without it.
        fn activity(after: String) -> History;

        /// The user's own balance of a token in the wallet, and
        /// withdrawals that wait there. The wallet's plugin answers it.
        fn wallet(token: u32) -> Wallet;
        /// Asks the user, in the wallet's own view, to let Trade read
        /// their wallet balances. Fails `needs-user` until they decided.
        fn grant_wallet() -> bool;
        /// The tokens the user holds in the wallet (the first hundred),
        /// each with its balance there: what a form that picks a token
        /// offers. The wallet's plugin answers, under the user's grant.
        fn holdings() -> Holdings;

        // ---- commands: one transaction each. Amounts are atoms as text ----
        //
        // ONE BALANCE: a view shows, for a token, the stored balance plus
        // what the account's orders have earned and not been paid. So
        // that it can be spent as shown, `place`, `take`, `withdraw` and
        // `join` are sent with `claim`s of the account's own orders in
        // front, in the same transaction, where the stored balance does
        // not cover them: enough to cover, at most 16 (the plugin's
        // `fold.rs` has the rule). A view does nothing for it.

        /// ONE transaction of two plugins (Amendment 3, T2 and T3): the
        /// wallet's plugin is asked for the user's transfer into the
        /// set-aside {user, trade, 16} (it asks the user in its own view
        /// where it must; until then this fails `needs-user`); then this
        /// plugin adds `trade.deposit`. `back`: the path on this
        /// app's origin the user returns to.
        fn deposit(token: u32, amount: String, back: String) -> Receipt;
        /// `trade.withdraw` alone. The amount lands in the user's own
        /// balance, or waits in the token service (`wallet().waiting`).
        fn withdraw(token: u32, amount: String) -> Receipt;
        /// Brings a waiting withdrawal into the user's balance: the
        /// wallet's plugin is asked for the transfer, as for a deposit.
        fn collect(token: u32, tag: String, amount: String, back: String) -> Receipt;
        /// A new market, FUNDED IN THE SAME TRANSACTION: `deposit_base`
        /// and `deposit_quote` (atoms; "0" for none) are first moved from
        /// the user's wallet as a deposit is (the wallet's plugin is asked
        /// for each transfer and adds its own action; until the user
        /// allowed it there this fails `needs-user`), then deposited, then
        /// `trade.create`. All of it or nothing. A view passes what the
        /// user's balance here does not cover.
        fn create(base: u32, quote: u32, x0: String, y0: String, deposit_base: String, deposit_quote: String, back: String) -> Receipt;
        /// The same for `trade.join`: what the balance does not cover of
        /// the two tokens is deposited in the same transaction.
        fn join(market: u32, shares: String, deposit_base: String, deposit_quote: String, back: String) -> Receipt;
        fn leave(market: u32, shares: String) -> Receipt;
        /// A resting order: `amount` of the asset the side offers.
        fn place(market: u32, side: u8, m: u16, x: i8, amount: String) -> Receipt;
        fn cancel(order: u64) -> Receipt;
        /// Cancels the account's orders in `market` (0: in every market
        /// held). A build with Amendment 15: its one action. A build from
        /// before: the cancels, oldest first, at most 16 in one
        /// transaction; `left` not 0: call again.
        fn cancel_all(market: u32) -> CancelledAll;
        fn claim(order: u64) -> Receipt;
        /// `amount` of base, bought (0) or sold (1). `limit_m` 0: no
        /// limit. `rest`: what is left rests at the limit.
        fn take(market: u32, side: u8, amount: String, limit_m: u16, limit_x: i8, rest: bool) -> Receipt;
    }
}

pub mod events {
    use super::*;
    interface! {
        pub trait Api = "trade.events" {
            /// The rows a message of the node's event stream changed.
            fn block(delta: Delta);
            /// What was followed cannot be continued: ask `enter` and
            /// `mine` again.
            fn reset();
        }
    }
}
