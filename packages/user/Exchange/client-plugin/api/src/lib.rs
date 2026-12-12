//! The interface of the exchange's client plugin (`exchange`'s
//! `/client/client-plugin.wasm`): what a view links.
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
//! WHAT IS LIVE. Opening a market subscribes to it: the market's relay
//! and both sides of its book are then kept current by the service's
//! events, and the user's trading balances the plugin has read are kept
//! current by what the exchange moves (`funds_changed`). Executions, bars
//! and the user's position lists are pages read from the node when asked
//! for; the plugin says when they changed (`executed`,
//! `positions_changed`) and a view asks again then, never on a timer.
//!
//! COMMANDS. Every action of the exchange is a method here, one
//! transaction each, for the app's own view (and `clpsi call`). Amounts
//! are in a token's smallest unit and prices in ticks, as the service
//! takes them. A deposit and a withdrawal move funds between the user's
//! wallet and what the exchange holds for them: the wallet's plugin adds
//! that transfer when the user allowed it: the wallet decides, and asks them in
//! its own view where it must (its `request_payment`).

use psibase_client_plugin::{interface, Connection, Page};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "exchange";

/// The lengths of a bar the service keeps, in seconds.
pub const INTERVALS: [u32; 5] = [5, 15, 60, 3600, 86400];

/// A token's public details.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Token {
    pub id: u32,
    /// How it is called: the wallet's plugin's label of it (its one rule
    /// for every view), asked of the wallet; where the wallet cannot be
    /// asked, its symbol in capitals or `#<id>`.
    pub symbol: String,
    pub precision: u8,
    /// The account that issues it; its site has the token's terms.
    pub issuer: String,
    /// Its issuer gave up taking from any address, freezing and
    /// cancelling, and it may proxy nothing: nobody but the parties of an
    /// address can change what is at it.
    pub firm: bool,
    /// Why the exchange does not take this token up (it is cancelled);
    /// empty: it does.
    pub refused: String,
    /// WHAT ITS ISSUER HAS A SAY OVER, in words, for whoever trades it:
    /// taking, freezing, cancelling, reading, and what its contract
    /// answers for. The exchange states it and does not judge it.
    pub say: String,
    /// The address of the token's terms on its issuer's site
    /// (`https://<issuer>.<network>/token/<symbol|number>/terms`); where
    /// the plugin was not told the network (`at`), the site and the path.
    pub terms_url: String,
    /// The issuer's contract answers for its transfers, or may come to:
    /// what the exchange pays of it is paid in a transaction of its own.
    pub proxied: bool,
    /// What the wallet says stands beside `symbol` on request (the (i)):
    /// the issuer's name of the token where it is shown by a registered
    /// symbol; empty otherwise. The wallet's word, like `symbol`.
    pub note: String,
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
    /// The cash of the two lending vaults, with tokens, and the day the
    /// lending term ends (UTC; empty where there is none).
    pub vault_base_text: String,
    pub vault_quote_text: String,
    pub maturity_text: String,
    /// The spread as a view shows it: `0.02 USD · 0.03%`, or `—`.
    pub spread_text: String,
    /// `Min 0.0001 BTC · price step 0.01 USD`.
    pub rules_text: String,
    /// The relay's reserves, each with its token.
    pub base_reserve_text: String,
    pub quote_reserve_text: String,
    /// Why the market takes no new margin loan or lending; empty: it does.
    pub no_credit: String,
    /// Worked out on the device from what the user let the exchange read
    /// of their wallet, and never sent anywhere: the user owns or accepted
    /// one of the market's tokens, or has a trading balance of one (such
    /// markets lead a list); and what a row says of it: `Your market`,
    /// `You rejected USD's terms`, or nothing.
    pub yours: bool,
    pub mark: String,
}

/// Whether the exchange reads the user's wallet balances and acceptances
/// ON THIS DEVICE (the wallet's plugin answers them once the user
/// consented there; nothing of it is ever sent to a server).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Access {
    /// `none`: not asked yet; `granted`; `refused` (for this visit); `off`:
    /// the wallet does not offer it, or nobody is signed in.
    pub state: String,
    /// With `none`: one line a view shows, unobtrusively, with a button
    /// that says `button` and calls `grant`. Empty otherwise.
    pub text: String,
    pub button: String,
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
    /// `HH:MM:SS` (UTC) of its block; `#<id>` where the node no longer says.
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
    /// The other three prices as prices (as `close_text` is).
    pub open_text: String,
    pub high_text: String,
    pub low_text: String,
}


/// One thing that can be done to a row of the user's own: what its button
/// says and the ticket that does it. Where `form` is false the draft is
/// complete: `place(draft)` sends it. Where it is true a figure is asked
/// first: `form(draft)` says what to ask.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct RowAction {
    pub label: String,
    /// The one a view puts forward (a filled order's proceeds).
    pub primary: bool,
    pub form: bool,
    pub draft: Draft,
}

/// A row of the user's own as a view shows it: every word is here, so
/// that every view says the same of the same row.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Shown {
    /// `Buy BTC`, `Long BTC`, `USD lending`, `Market making`.
    pub what: String,
    /// `Limit`, `Stop market · at or below`, `Margin loan`; may be empty.
    pub detail: String,
    /// The row's figures in one line: `0.5 BTC remaining · earned 10 USD`.
    pub amount: String,
    /// `Open`, `Filled`, `Partially filled`, `Liquidated`; may be empty.
    pub status: String,
    /// What can be done to it now (a filled order cannot be cancelled).
    pub actions: Vec<RowAction>,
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
    /// What this row keeps committed, in the smallest unit of the token
    /// `reserved_token` (0 units: nothing).
    pub reserved: u64,
    pub reserved_token: u32,
    pub shown: Shown,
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
    /// What this row keeps committed, in the smallest unit of the token
    /// `reserved_token` (0 units: nothing).
    pub reserved: u64,
    pub reserved_token: u32,
    pub shown: Shown,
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
    /// What this row keeps committed, in the smallest unit of the token
    /// `reserved_token` (0 units: nothing).
    pub reserved: u64,
    pub reserved_token: u32,
    pub shown: Shown,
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
    pub shown: Shown,
}

/// What a view asks first, answered by one read: the first page of the
/// markets and one market opened.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Entered {
    pub markets: Connection<Market>,
    /// The market that is now open (as `open` answers it); none where
    /// there is no such market.
    pub opened: Option<Market>,
}

/// Who, where, and as of when.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Summary {
    /// Empty: nobody is signed in (public reads work), or the caller is
    /// not this app's own view (who is signed in is not said to another
    /// app).
    pub user: String,
    /// The market the plugin holds a book of; 0 for none.
    pub market: u64,
    /// The block the held market and book were read at.
    pub block: u32,
    /// The held market and its book are followed by events (false until
    /// a market is opened and the node has answered, and after the
    /// subscription ended until it is answered again).
    pub live: bool,
}

/// What the exchange holds for the user in one token: the trading
/// balance. What the exchange pays lands here, not in the wallet.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Funds {
    pub token: Token,
    pub held: u64,
    /// With its token; `0 USD` for nothing.
    pub held_text: String,
    /// The block this is as of.
    pub block: u32,
    /// The user has a trading balance of the token (it may hold nothing):
    /// they deposited it once, or were paid it here.
    pub opened: bool,
    /// The token's issuer has frozen it: nothing goes in or comes out
    /// until the issuer unfreezes it.
    pub frozen: bool,
    /// What markets owe the user in this token and have not paid: `owed`,
    /// kept until it can be paid (Collect proceeds); `short`, a claim
    /// against the token's issuer, which took it from a market's funds.
    /// Both are said in `held_text`.
    pub owed: u64,
    pub short: u64,
}

/// A transaction that was applied: its id and the block it is in.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Receipt {
    pub id: String,
    /// 0 where the node did not say.
    pub block: u32,
    /// What a view says of it: `Buy BTC · applied in block 12` (what was
    /// done, where a ticket was placed), with `note` after it.
    pub text: String,
    /// What else is to be known of it; empty for nothing. A token whose
    /// issuer's contract answers for its transfers is paid by the exchange
    /// in a transaction of its own, sent right after: whether that was
    /// applied, or refused and the amount kept for the user.
    pub note: String,
}

/// What one call of `settle_all` did.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Settled {
    /// How many of the user's rows it looked at, and how many it claimed
    /// (the ones that paid something), in one transaction.
    pub looked_at: u32,
    pub claimed: u32,
    /// Where the next call continues; empty when the list was read to its end.
    pub next: String,
    /// The transaction, if anything was claimed.
    pub receipt: Option<Receipt>,
    /// What a view says of the collecting so far (this call and the ones
    /// it continued, where `cursor` was the `next` of the call before).
    pub text: String,
}

/// What the user's open orders, armed stops and loans' collateral in one
/// market keep committed, in one token.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Reserved {
    pub token: Token,
    pub units: u64,
    pub text: String,
    /// One of the three lists has more rows than were added up (100 of
    /// each): the sum is of those read, and there is more.
    pub more: bool,
}

/// One of the user's wallet balances, as the wallet's plugin tells it
/// (with the user's permission).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct WalletBalance {
    pub units: u64,
    pub text: String,
}

/// A ticket as a person fills it in: amounts and prices as text. `kind`
/// says which, and with it what the other members mean:
///
/// | kind | side (true) | price | amount | second |
/// |---|---|---|---|---|
/// | `market` | buy | | to sell (base), or to spend (quote) | slippage, percent |
/// | `limit` | buy | the limit | the size, in base | |
/// | `stop` | buy | the trigger | to sell (base), or to spend (quote) | |
/// | `borrow` | long | where it is liquidated | the collateral | |
/// | `repay` | long | the loan's (or `ticks`) | what to repay; empty: all (`owned` units) | |
/// | `lend` | the base token's vault | | to lend | |
/// | `unlend` | the base token's vault | | to take back; empty: all (`owned` shares) | |
/// | `add_liquidity` | | | of the base token | |
/// | `remove_liquidity` | | | percent of `owned` shares | |
/// | `create_market` | | the price step | the base reserve | the quote reserve (`token`, `other`: base and quote; `lot`: the smallest order) |
/// | `deposit`, `withdraw` | | | of `token` | |
/// | `cancel`, `settle` | a bid | the order's (`ticks`) | | |
/// | `cancel_stop`, `claim_stop` | | | | (`owned`: the stop's generation) |
/// | `claim` | long | the loan's (`ticks`) | | |
/// | `liquidate`, `process`, `renew` | | | | |
///
/// An amount may be a percentage of what is available (`50%`), where the
/// plugin holds what is available.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Draft {
    pub kind: String,
    pub market: u64,
    pub side: bool,
    pub price: String,
    /// The price in ticks, where a row gave it; 0: `price` is read.
    pub ticks: u64,
    pub amount: String,
    pub second: String,
    /// The units or shares of the row the ticket is about.
    pub owned: u64,
    pub token: u32,
    pub other: u32,
    pub lot: String,
    /// `token` and `other` as typed, read where the number is 0.
    pub token_text: String,
    pub other_text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Line {
    pub label: String,
    pub text: String,
}

/// What a ticket would do, said before it is sent. An estimate is of what
/// the plugin holds now; nothing here is a result.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Estimate {
    pub lines: Vec<Line>,
    /// Why it cannot be sent as it is; empty: it can.
    pub problem: String,
    /// The trading balance it would spend from, with its token; empty
    /// where the plugin does not hold it (or nobody is signed in).
    pub available: String,
    /// The amount as it was understood, written plainly (a percentage
    /// resolved); empty while there is a problem with it.
    pub amount: String,
    /// What the ticket's button says.
    pub action: String,
}


/// One thing a ticket asks for.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Field {
    /// The member of `Draft` what is typed goes to: `price`, `amount`,
    /// `second`, `lot`, `token` (`token_text`) or `other` (`other_text`).
    pub name: String,
    pub label: String,
    /// The token or sign after the figure; may be empty.
    pub unit: String,
    /// What it opens with: a default a person can change.
    pub value: String,
    /// What an empty field stands for (`all of it`); may be empty.
    pub placeholder: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Choice {
    pub kind: String,
    pub label: String,
}

/// A ticket as a view lays it out: every view asks the same things in the
/// same words, with the same defaults.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Form {
    pub kind: String,
    pub title: String,
    /// The two sides, where the ticket has sides: the first is `side` true.
    pub sides: Vec<String>,
    /// The kinds that can be chosen among in place (market, limit, stop).
    pub kinds: Vec<Choice>,
    pub fields: Vec<Field>,
    /// The parts of what is available that can be asked for: a view asks
    /// `estimate` with the amount `50%` and writes its `amount` in the field.
    pub parts: Vec<u32>,
    /// What the ticket is, in a sentence or two.
    pub note: String,
    /// Why this ticket cannot be filled in at all (nobody is signed in,
    /// the market takes no credit); empty: it can. A view shows it in
    /// place of the fields.
    pub problem: String,
    /// The draft the fields are typed into: what was asked, completed
    /// (`ticks` where a row or a level gave the price).
    pub draft: Draft,
    /// With a `problem` that the user ends somewhere else (a token's terms
    /// are to be accepted on its issuer's site): where, and what the link
    /// says. Both empty otherwise. With a `problem` it is the ticket's
    /// only action.
    pub link: String,
    pub link_text: String,
    /// Something to know that holds nothing back (the exchange cannot see
    /// whether the user accepted a token's terms: the `link` is to them);
    /// shown above the fields. With it `ask` may name a button that calls
    /// `grant` (the form is then asked for again).
    pub notice: String,
    pub ask: String,
}

/// One row of the user's history at the exchange: one thing they did
/// here, as the service recorded it (its stored `activity` event), with
/// the texts a view shows. What a row's kind is: `exchange-core`'s
/// `events::activity`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct HistoryRow {
    /// The stored event's number: the row's cursor. Newer rows have
    /// greater ones.
    pub id: String,
    pub market: u64,
    /// `BASE/QUOTE`.
    pub pair: String,
    pub kind: u8,
    /// What was done, in a few words: `Bought`, `Limit sell placed`.
    pub title: String,
    /// An execution of the user's: as a taker (a market order, the part
    /// of a limit order that crossed, a stop that triggered) or as a
    /// maker (the fills of a resting order, recorded when their proceeds
    /// are collected).
    pub trade: bool,
    /// `taker`, `maker`, or empty for a row that is not an execution.
    pub role: String,
    /// The price: an execution's average, an order's limit, a stop's
    /// trigger, a loan's liquidation price; empty where there is none.
    pub price: String,
    /// What left the trading balance and what came into it, each with its
    /// token (two tokens joined by ` + `); empty for nothing.
    pub paid: String,
    pub received: String,
    /// What else there is to say; may be empty.
    pub note: String,
    /// The block's time: seconds since 1970, and `YYYY-MM-DD HH:MM:SS` (UTC).
    pub time: u64,
    pub when: String,
    /// 0 where the node no longer says.
    pub block: u32,
}

/// A transaction the signed-in user sent through this plugin on this
/// device, as a view lists it. Kept by the host (the plugin's own
/// persistent table), not by any view.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Sent {
    /// What was said of it when it was applied: `Buy BTC: applied in block 12`.
    pub text: String,
    /// The transaction's id.
    pub id: String,
    /// When this device was told it was applied: milliseconds since
    /// 1970, and `YYYY-MM-DD HH:MM:SS` (UTC).
    pub time: u64,
    pub when: String,
}

/// One of the escrow types the exchange holds funds under in the token
/// ledger, for whoever shows them (the wallet).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct AccountKind {
    pub kind: u8,
    /// What an account of this type is called.
    pub name: String,
    /// False for a type that is never a user's: the exchange's own.
    pub users: bool,
    pub about: String,
}

/// Whether news of the chain is arriving. Every figure is from what the
/// host delivered (the subscription's block notices, the blocks answers
/// and receipts were of): nothing is asked of the node for this.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Liveness {
    /// The highest block heard of; 0: none yet.
    pub head: u32,
    /// The block what the plugin holds is as of: the last block the
    /// subscription delivered (with or without events of it).
    pub block: u32,
    /// How long ago the node was last heard from (a block notice or an
    /// answer), in milliseconds, when this was answered.
    pub quiet_ms: u64,
    /// When it was last heard from: `HH:MM:SS` (UTC) by this device's
    /// clock. NOT the block's own time, which no notice carries.
    pub heard: String,
    /// `fresh`, `behind` (what is held is more than a few blocks below
    /// the head heard of), `stalled` (nothing heard for longer than
    /// `stall_ms`), or `off` (nothing is followed: no market is open, or
    /// nobody is signed in).
    pub state: String,
    /// The subscription is answered and has not ended. False with
    /// `stalled`: this connection's stream ended and is being asked for
    /// again; true with `stalled`: the stream is open and silent (the
    /// chain stopped, or the connection hangs: the two look the same
    /// from here).
    pub live: bool,
    pub stall_ms: u64,
    /// How many blocks behind the head is `behind`.
    pub behind_blocks: u32,
    /// The line a view shows, as of this answer: `Head block 12 · heard
    /// 10:00:01 UTC · data at block 12`. It says WHEN, and does not
    /// count: a view with a clock may add how long ago that is.
    pub text: String,
}

interface! {
    pub trait Api = "exchange" {
        fn login(user: String, service: String, chain: String);
        /// A view that knows its own address says it (a page: its
        /// origin, `https://exchange.<network>`), so that the links the
        /// plugin answers (a token's terms on its issuer's site) are whole
        /// addresses. A view that does not is answered the site and path.
        fn at(origin: String);
        /// Whether the exchange reads the user's balances on this device,
        /// and the line that asks where it does not; `grant`: the user
        /// pressed its button (asked in the wallet's own view). Both for
        /// this app's own view only. `grant` fails `needs-user` (the
        /// wallet's own failure, with the wallet and the request's id)
        /// where the user has not decided and the wallet's view could not
        /// be shown from here: the view sends the user to the wallet's
        /// approval page and calls `grant` again afterwards.
        fn access() -> Access;
        fn grant() -> Access;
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
        /// `markets(page)` and `open(market)` in ONE read, at one block:
        /// what a view asks when it starts, so that its first price does
        /// not wait for two answers one after the other. `market` 0: the
        /// first market there is (markets are numbered from 1 as they are
        /// made and listed by number, so that is market 1). Where there is
        /// no such market the list is answered and nothing is opened.
        /// `page` is of the list's start (`first`, no `after`).
        fn enter(market: u64, page: Page) -> Entered;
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
        /// A market's details by its number as it was typed (it is not
        /// opened). Fails, in words, where that is not a market's number
        /// or there is no such market.
        fn market_typed(market: String) -> Market;
        /// A token's details by its number as it was typed. Fails, in
        /// words, where that is not a number or there is no such token.
        fn token_typed(id: String) -> Token;

        // ---- the signed-in user's own; `market` 0: every market ----
        fn orders(market: u64, page: Page) -> Connection<Order>;
        /// The newest first, in every market.
        fn stops(page: Page) -> Connection<Stop>;
        fn loans(market: u64, page: Page) -> Connection<Loan>;
        fn lending(market: u64, page: Page) -> Connection<Share>;
        fn liquidity(market: u64, page: Page) -> Connection<Share>;
        /// The user's trading balance in each of the tokens named (at
        /// most 16): read from the node, then kept current by what the
        /// exchange moves. A deposit or withdrawal made elsewhere is seen
        /// when this is asked again.
        fn funds(tokens: Vec<u32>) -> Vec<Funds>;
        /// The user's WALLET balance of a token, from the wallet's plugin,
        /// under the read grant (`grant`). Nobody is asked here: without
        /// the grant it fails, the text beginning `not-granted: `.
        fn wallet_balance(token: u32) -> WalletBalance;
        /// The tokens the user's WALLET holds something of, each with its
        /// details: what a view offers to deposit where the user has not
        /// traded yet (no market's tokens to go by). Under the read grant
        /// (`grant`), used on the device; nobody is asked here, and
        /// without the grant the list is empty. At most 16.
        fn wallet_tokens() -> Vec<Token>;

        // ---- commands: one transaction each, for the signed-in user ----
        /// Moves `amount` of the user's wallet balance into what the
        /// exchange holds for them (and first has the exchange offer the
        /// token, where it has not yet). The wallet asks the user where it
        /// must: until they decided this fails `needs-user`, as the wallet said it.
        fn deposit(token: u32, amount: u64, memo: String) -> Receipt;
        /// Moves `amount` of what the exchange holds for the user back to
        /// their wallet balance. Asked of the wallet as a deposit is.
        fn withdraw(token: u32, amount: u64, memo: String) -> Receipt;
        /// A new market, funded from the user's trading balances.
        fn create_market(base: u32, quote: u32, base_amount: u64, quote_amount: u64, base_lot: u64, quote_tick: u64) -> Receipt;
        /// A market order: sells `amount` of base (or of quote, to buy).
        fn trade(market: u64, sell_base: bool, amount: u64, min_output: u64, max_events: u32) -> Receipt;
        fn limit(market: u64, bid: bool, price: u64, amount: u64) -> Receipt;
        fn cancel(market: u64, bid: bool, price: u64) -> Receipt;
        fn settle(market: u64, bid: bool, price: u64) -> Receipt;
        fn stop(market: u64, sell_base: bool, trigger: u64, amount: u64) -> Receipt;
        fn cancel_stop(generation: u64) -> Receipt;
        fn claim_stop(generation: u64) -> Receipt;
        fn borrow(market: u64, long: bool, price: u64, units: u64) -> Receipt;
        fn repay(market: u64, long: bool, price: u64, units: u64) -> Receipt;
        fn claim(market: u64, long: bool, price: u64) -> Receipt;
        fn lend(market: u64, base: bool, amount: u64) -> Receipt;
        fn unlend(market: u64, base: bool, shares: u64) -> Receipt;
        fn add_liquidity(market: u64, shares: u64) -> Receipt;
        fn remove_liquidity(market: u64, shares: u64) -> Receipt;
        fn liquidate(market: u64, max_events: u32) -> Receipt;
        fn renew(market: u64) -> Receipt;
        fn process(market: u64) -> Receipt;
        /// What a ticket would do: its figures, or why it cannot be sent.
        /// Nothing is sent and nothing is asked of the node that the
        /// plugin already holds. For this app's own view it is read
        /// against the user's balance and positions; for any other
        /// caller it is the same answer whoever is signed in and whatever
        /// they hold (the market's figures only).
        fn estimate(draft: Draft) -> Estimate;
        /// Sends a ticket: the command its kind names, with the figures
        /// `estimate` showed. Fails with the estimate's problem.
        fn place(draft: Draft) -> Receipt;
        /// How the ticket of `draft.kind` is laid out for `draft.market`
        /// and `draft.side`: its title, sides, fields with their labels
        /// and defaults. `draft.ticks`: the price a row or a level gave.
        /// Nothing is asked of the node that the plugin holds.
        fn form(draft: Draft) -> Form;
        /// Claims what the user's orders, liquidated loans and triggered
        /// stops would pay, a bounded stretch a call: it looks at up to 16
        /// of the user's rows after `cursor` (empty: from the start) and
        /// claims those that pay something, in one transaction. Call
        /// again with `next` until it is empty. Nothing is claimed that
        /// was not asked for.
        fn settle_all(cursor: String) -> Settled;
        /// What the user's orders, stops and loans in `market` keep
        /// committed, for each of its two tokens: the first hundred rows of
        /// each list added up (`more` where a list has more).
        fn reserved(market: u64) -> Vec<Reserved>;
        /// Whether the exchange takes deposits of this token: it has made
        /// its offer for it in the token service.
        fn offered(token: u32) -> bool;
        /// Has the exchange make its offer for a token (anybody may ask;
        /// asking twice changes nothing). A deposit made by this plugin
        /// does it by itself; a deposit made in the wallet's own page needs
        /// it made first.
        fn offer(token: u32) -> Receipt;
        /// What the user did at the exchange, the newest first: their
        /// executions as a taker and as a maker, orders, stops, lending,
        /// loans, liquidity. `market` 0: in every market. Forward only
        /// (`first`, at most 100; older with `after`). For this app's own
        /// view. A new row is told by `history_added`, whole: a view puts
        /// it on top and reads nothing again. (Deposits and withdrawals
        /// are the user's own transfers in the wallet and are in the
        /// wallet's history: the exchange is not told of them.)
        fn history(market: u64, page: Page) -> Connection<HistoryRow>;
        /// What the signed-in user sent through this plugin on this
        /// device, the newest first (at most the last 100 are kept, for
        /// every account that used the device together): tickets placed,
        /// collectings that claimed something, a token offered. It is
        /// the plugin's own record, kept by the host for the device: a
        /// view keeps none. For this app's own view. Forward only.
        fn recent(page: Page) -> Connection<Sent>;
        /// The escrow types the exchange holds funds under, named: for
        /// any caller (it says nothing of anybody).
        fn account_kinds() -> Vec<AccountKind>;
        /// Whether news of the chain is arriving, from what was heard.
        fn liveness() -> Liveness;
    }
}

pub mod events {
    use psibase_client_plugin::interface;
    interface! {
        pub trait Api = "exchange.events" {
            /// What the plugin holds of this market changed.
            fn market_changed(market: u64);
            /// What the user lets the exchange read changed: lists and
            /// tickets are to be asked for again.
            fn access_changed();
            /// What the plugin holds of this market's book changed.
            fn book_changed(market: u64);
            /// Something executed in this market: its executions and bars
            /// are to be asked for again.
            fn executed(market: u64);
            /// One of the user's own positions changed: its lists are to
            /// be asked for again.
            fn positions_changed();
            /// A trading balance the plugin holds changed.
            fn funds_changed(token: u32);
            /// The user did something at the exchange: the new row of
            /// their history, whole. Sent to this app's own views.
            fn history_added(row: crate::HistoryRow);
            /// News of the chain: a block was heard of (`liveness` says
            /// which), or news stopped (`stalled` true) or came back.
            fn head_changed(head: u32, stalled: bool);
        }
    }
}
