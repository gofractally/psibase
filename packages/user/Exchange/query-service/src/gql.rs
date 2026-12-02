//! The exchange's queries as GraphQL (`/graphql`, text) and pql (`/pql`).
//!
//! Every list is a connection, read a page at a time in the order of its
//! key: `first` rows after `after`, or `last` rows before `before`, at
//! most [`MAX_ROWS`] of them. No list has a count (a count is a read of
//! every row): `pageInfo.hasNextPage` / `hasPreviousPage` say there is
//! more. A cursor is the row's key in its list, as text; one that is not
//! a key of the list is refused.
//!
//! What is public: markets, a book's aggregate levels, executions,
//! candles, a token's details. What is an account's own (its orders,
//! loans, lending and liquidity positions, stops) is answered to that
//! account only: the field names the account, and the request must be
//! that account's, made on the exchange's own host and not through
//! another app's.
//!
//! Amounts and ids that are 64 bits wide are decimal digits in a string:
//! a JSON number cannot hold them.

use async_graphql::connection::{Connection, Edge};
use async_graphql::{Object, OutputType, SimpleObject};
use core::ops::Bound;
use exchange::math::Q;
use exchange::tables::tables::*;
use psibase::{AccountNumber, Table};
use serde_json::Value;

/// The most rows one page has, whatever is asked for.
pub const MAX_ROWS: usize = 100;
/// The rows of a page of markets when no size is given.
pub const DEFAULT_MARKETS: i32 = 20;

/// A token's public details.
#[derive(SimpleObject, psio::GraphqlObject, Clone, Default)]
pub struct Token {
    pub id: u32,
    pub precision: u8,
    /// The symbol on the token; empty for none.
    pub symbol: String,
}

/// One book: its relay, its lending vaults, its terms.
#[derive(SimpleObject, psio::GraphqlObject)]
pub struct Market {
    pub id: String,
    pub base: u32,
    pub quote: u32,
    pub base_token: Token,
    pub quote_token: Token,
    /// The execution lot, in the base token's smallest unit.
    pub base_lot: String,
    /// What one price tick is worth per lot, in the quote token's smallest unit.
    pub quote_tick: String,
    /// The relay's reserves and protected product.
    pub x: String,
    pub y: String,
    pub k: String,
    pub lp_supply: String,
    pub vault_base: String,
    pub vault_quote: String,
    pub debt_base: String,
    pub debt_quote: String,
    pub lending_base: String,
    pub lending_quote: String,
    /// Seconds since 1970.
    pub maturity: String,
    pub margin_enabled: bool,
    /// A book from before per-book escrow: it takes no new funds.
    pub legacy_unsupported: bool,
    /// Whether what the book holds of each token is what it should hold.
    /// Answered by `market(id)` only; null in a list (`markets`), whose
    /// rows are made without reading the token service.
    pub base_funded: Option<bool>,
    pub quote_funded: Option<bool>,
}

/// One price of one side of a book: what all its makers offer together.
#[derive(SimpleObject, psio::GraphqlObject)]
pub struct Level {
    pub market: String,
    pub bid: bool,
    /// In ticks.
    pub price: String,
    /// What is offered: quote for a bid, base for an ask.
    pub outgoing: String,
    pub active: bool,
}

/// One execution: a taker's trade, a liquidation or a stop batch, as a whole.
#[derive(SimpleObject, psio::GraphqlObject)]
pub struct Trade {
    pub event_id: String,
    pub sell_base: bool,
    pub base_amount: String,
    pub quote_amount: String,
    /// Empty where the node no longer says.
    pub block_num: String,
    pub time: String,
    /// `trade`, `liquidation` or `stop`.
    pub kind: String,
}

/// One bar. Prices are quote units per base unit scaled by 10^18, exact
/// integers; their decimal places are the quote token's precision + 18
/// less the base token's.
#[derive(SimpleObject, psio::GraphqlObject)]
pub struct Candle {
    /// The bar's start, seconds since 1970.
    pub time: String,
    pub open: String,
    pub high: String,
    pub low: String,
    pub close: String,
    pub volume: String,
    pub quote_volume: String,
    pub trades: String,
    /// False for the bar that is still open.
    pub complete: bool,
}

/// An account's limit order at one price of one side.
#[derive(SimpleObject, psio::GraphqlObject)]
pub struct Order {
    pub market: String,
    pub bid: bool,
    pub price: String,
    pub generation: String,
    pub shares: String,
    /// What is still offered: quote for a bid, base for an ask.
    pub remaining: String,
    pub remaining_base: String,
    pub remaining_quote: String,
    /// What fills have earned and `settle` or `cancel` pays out.
    pub proceeds: String,
    pub active: bool,
    /// `open`, `filled` or `remainder`.
    pub status: String,
}

/// An account's units of a loan cohort.
#[derive(SimpleObject, psio::GraphqlObject)]
pub struct LoanPosition {
    pub market: String,
    pub long: bool,
    pub price: String,
    pub generation: String,
    pub units: String,
    pub collateral_unit: String,
    pub face_unit: String,
    /// False once the cohort was liquidated: `claim` then pays the surplus.
    pub active: bool,
    pub claimable_surplus: String,
}

#[derive(SimpleObject, psio::GraphqlObject)]
pub struct LenderPosition {
    pub market: String,
    pub base: bool,
    pub shares: String,
}

#[derive(SimpleObject, psio::GraphqlObject)]
pub struct LiquidityPosition {
    pub market: String,
    pub shares: String,
}

/// An account's stop order.
#[derive(SimpleObject, psio::GraphqlObject)]
pub struct Stop {
    pub generation: String,
    pub market: String,
    pub sell_base: bool,
    pub trigger: String,
    /// `armed`, `filled`, `unfilled` or `partially_filled`.
    pub status: String,
    pub remaining: String,
    pub claimable_input: String,
    pub claimable_output: String,
    pub original_input: String,
}

fn digits(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

fn token_of(v: &Value) -> Token {
    Token {
        id: v["id"].as_u64().unwrap_or(0) as u32,
        precision: v["precision"].as_u64().unwrap_or(0) as u8,
        symbol: v["symbol"].as_str().unwrap_or("").to_string(),
    }
}

/// A token's details, as the service's own read gives them: two reads.
fn token_details(id: u32) -> Token {
    if id > 0 {
        if let Ok(answer) = serde_json::from_str::<Value>(&exchange::snapshot::token_catalog(id - 1, 1)) {
            if let Some(found) = answer["tokens"].as_array().and_then(|tokens| tokens.iter().find(|t| t["id"].as_u64() == Some(id as u64))) {
                return token_of(found);
            }
        }
    }
    Token { id, ..Token::default() }
}

/// One market with its two tokens. THE READS OF ONE NODE: the market's
/// row and, for each of its two tokens, the token's row and its symbol
/// (five point reads). With `backing`, also whether what the book holds
/// of each token is what it should hold: the book's cached total and its
/// balance at the token service, for each token (four more, two of them
/// of another service's tables). A list's rows are made without it.
fn market_of(id: u64, backing: bool) -> Option<Market> {
    let m = MarketTable::with_service(exchange::SERVICE).get_index_pk().get(&id)?;
    let point = if backing { exchange::pages::market_point(id, true).ok() } else { None };
    let funded = |side: &str| point.as_ref().map(|point| point["market"][side]["funded"] == true);
    Some(Market {
        id: id.to_string(),
        base: m.base,
        quote: m.quote,
        base_token: token_details(m.base),
        quote_token: token_details(m.quote),
        base_lot: m.base_lot.to_string(),
        quote_tick: m.quote_tick.to_string(),
        x: m.x.to_string(),
        y: m.y.to_string(),
        k: m.k.get().to_string(),
        lp_supply: m.lp_supply.to_string(),
        vault_base: m.vault_base.to_string(),
        vault_quote: m.vault_quote.to_string(),
        debt_base: m.debt_base.to_string(),
        debt_quote: m.debt_quote.to_string(),
        lending_base: m.lending_base.to_string(),
        lending_quote: m.lending_quote.to_string(),
        maturity: m.maturity.to_string(),
        margin_enabled: m.margin_enabled == Some(true),
        legacy_unsupported: m.margin_enabled.is_none(),
        base_funded: funded("escrow_base"),
        quote_funded: funded("escrow_quote"),
    })
}

fn order_of(p: &Maker) -> Option<Order> {
    let g = PoolTable::with_service(exchange::SERVICE).get_index_pk().get(&p.generation)?;
    let m = MarketTable::with_service(exchange::SERVICE).get_index_pk().get(&p.market)?;
    if g.shares == 0 {
        return None;
    }
    let remaining = p.shares as u128 * g.outgoing as u128 / g.shares as u128;
    let proceeds = (p.shares as u128 * g.index.get()).checked_sub(p.debt.get())? / Q;
    let per_lot = p.price as u128 * m.quote_tick as u128;
    let (base, quote) = if p.bid {
        (remaining * m.base_lot as u128 / per_lot, remaining)
    } else {
        (remaining, remaining * per_lot / m.base_lot as u128)
    };
    Some(Order {
        market: p.market.to_string(),
        bid: p.bid,
        price: p.price.to_string(),
        generation: p.generation.to_string(),
        shares: p.shares.to_string(),
        remaining: remaining.to_string(),
        remaining_base: base.to_string(),
        remaining_quote: quote.to_string(),
        proceeds: proceeds.to_string(),
        active: g.active,
        status: if g.active {
            "open"
        } else if g.outgoing == 0 {
            "filled"
        } else {
            "remainder"
        }
        .to_string(),
    })
}

fn loan_of(p: &Borrower) -> Option<LoanPosition> {
    let g = LoanTable::with_service(exchange::SERVICE).get_index_pk().get(&p.generation)?;
    let claim = if g.active || g.original_units == 0 {
        0
    } else {
        p.units as u128 * g.original_surplus as u128 / g.original_units as u128
    };
    Some(LoanPosition {
        market: p.market.to_string(),
        long: p.long,
        price: p.price.to_string(),
        generation: p.generation.to_string(),
        units: p.units.to_string(),
        collateral_unit: g.collateral_unit.to_string(),
        face_unit: g.face_unit.to_string(),
        active: g.active,
        claimable_surplus: claim.to_string(),
    })
}

fn stop_of(p: &StopPosition) -> Option<Stop> {
    let pool = StopPoolTable::with_service(exchange::SERVICE).get_index_pk().get(&p.generation)?;
    let batch = match pool.batch {
        Some(id) => Some(StopBatchTable::with_service(exchange::SERVICE).get_index_pk().get(&id)?),
        None => None,
    };
    let (remaining, refund, output, status) = match &batch {
        Some(b) if b.input_total > 0 => {
            let refund = p.shares as u128 * b.refund_total as u128 / b.input_total as u128;
            let output = p.shares as u128 * b.output_total as u128 / b.input_total as u128;
            let status = if refund == 0 {
                "filled"
            } else if output == 0 {
                "unfilled"
            } else {
                "partially_filled"
            };
            (0, refund, output, status)
        }
        Some(_) => return None,
        None => (p.shares as u128, 0, 0, "armed"),
    };
    Some(Stop {
        generation: p.generation.to_string(),
        market: pool.market.to_string(),
        sell_base: pool.sell_base,
        trigger: pool.trigger.to_string(),
        status: status.to_string(),
        remaining: remaining.to_string(),
        claimable_input: refund.to_string(),
        claimable_output: output.to_string(),
        original_input: p.shares.to_string(),
    })
}

/// How many rows were asked for, and from which end.
pub fn page_size(first: Option<i32>, last: Option<i32>) -> Result<(usize, bool), &'static str> {
    let rows = |asked: i32| (asked.max(0) as usize).min(MAX_ROWS);
    match (first, last) {
        (Some(_), Some(_)) => Err("give `first` or `last`, not both"),
        (_, Some(last)) => Ok((rows(last), true)),
        (Some(first), None) => Ok((rows(first), false)),
        (None, None) => Ok((MAX_ROWS, false)),
    }
}

/// A page of a stretch of a list, taken from either end, as a connection.
/// `rows` is the stretch in the list's order, already cut by the cursors.
/// A row whose node cannot be made (its generation is gone) is left out.
pub fn page<R, N: OutputType>(
    rows: impl DoubleEndedIterator<Item = R>,
    first: Option<i32>,
    last: Option<i32>,
    had_after: bool,
    had_before: bool,
    cursor: impl Fn(&R) -> String,
    node: impl Fn(&R) -> Option<N>,
) -> async_graphql::Result<Connection<String, N>> {
    let (limit, from_end) = page_size(first, last)?;
    let mut taken: Vec<R> = if from_end {
        rows.rev().take(limit + 1).collect()
    } else {
        rows.take(limit + 1).collect()
    };
    let more = taken.len() > limit;
    taken.truncate(limit);
    if from_end {
        taken.reverse();
    }
    let (previous, next) = if from_end { (more, had_before) } else { (had_after, more) };
    let mut connection = Connection::new(previous, next);
    connection
        .edges
        .extend(taken.iter().filter_map(|row| Some(Edge::new(cursor(row), node(row)?))));
    Ok(connection)
}

fn number(text: &str) -> Option<u64> {
    if text.is_empty() || text.len() > 20 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// A cursor a caller gave, read with `read`: one that is not a key of the
/// list is refused, not taken for the list's start.
pub fn cursor<K>(given: &Option<String>, read: impl Fn(&str) -> Option<K>) -> Result<Option<K>, &'static str> {
    match given {
        None => Ok(None),
        Some(text) => read(text).map(Some).ok_or("not a cursor of this list"),
    }
}

/// `market/side/price`: an order's or a loan's key in its owner's list.
fn side_cursor(market: u64, side: bool, price: u64) -> String {
    format!("{market}/{}/{price}", side as u8)
}

fn side_from_cursor(text: &str) -> Option<(u64, bool, u64)> {
    let mut parts = text.split('/');
    let key = (
        number(parts.next()?)?,
        match parts.next()? {
            "0" => false,
            "1" => true,
            _ => return None,
        },
        number(parts.next()?)?,
    );
    parts.next().is_none().then_some(key)
}

fn lender_from_cursor(text: &str) -> Option<(u64, bool)> {
    let (market, side) = text.split_once('/')?;
    Some((
        number(market)?,
        match side {
            "0" => false,
            "1" => true,
            _ => return None,
        },
    ))
}

fn lower<K>(after: Option<K>, start: K) -> Bound<K> {
    after.map_or(Bound::Included(start), Bound::Excluded)
}

fn upper<K>(before: Option<K>, end: K) -> Bound<K> {
    before.map_or(Bound::Included(end), Bound::Excluded)
}

pub struct Query {
    /// Who asks, where the request is one the account's own queries are
    /// answered to; nobody otherwise.
    pub user: Option<AccountNumber>,
}

impl Query {
    fn own(&self, user: AccountNumber) -> async_graphql::Result<()> {
        if self.user != Some(user) {
            return Err(async_graphql::Error::new(format!(
                "permission denied: these are {user}'s own, answered to {user} on the exchange's own host"
            )));
        }
        Ok(())
    }
}

/// The market a number in a query names: markets are numbered from 1.
fn market_id(id: u64) -> async_graphql::Result<u64> {
    if id == 0 {
        return Err(async_graphql::Error::new("there is no market 0"));
    }
    Ok(id)
}

// Both engines read this one block: async-graphql for a query sent as
// text (`/graphql`), psio for one sent as pql (`/pql`). psio's attribute
// is outermost, since it reads the block as written.
#[psio::graphql_object]
#[Object]
impl Query {
    /// One market by its number; null if there is none.
    async fn market(&self, id: u64) -> async_graphql::Result<Option<Market>> {
        Ok(market_of(market_id(id)?, true))
    }

    /// The markets, by number. A cursor is a market's number. A page is
    /// 20 rows where no size is given and never more than 100; a row is
    /// five point reads (see `market_of`), so a full page is at most 500.
    async fn markets(
        &self,
        first: Option<i32>,
        last: Option<i32>,
        before: Option<String>,
        after: Option<String>,
    ) -> async_graphql::Result<Connection<String, Market>> {
        let (after, before) = (cursor(&after, number)?, cursor(&before, number)?);
        let table = MarketTable::with_service(exchange::SERVICE);
        let index = table.get_index_pk();
        let rows = index.range((lower(after, 0), upper(before, u64::MAX)));
        // A small page where no size is given.
        let first = if first.is_none() && last.is_none() { Some(DEFAULT_MARKETS) } else { first };
        page(rows, first, last, after.is_some(), before.is_some(), |m| m.id.to_string(), |m| market_of(m.id, false))
    }

    /// One side of a market's book, the best price first: what all makers
    /// at a price offer together, never whose it is.
    async fn book(
        &self,
        market: u64,
        bid: bool,
        first: Option<i32>,
        last: Option<i32>,
        before: Option<String>,
        after: Option<String>,
    ) -> async_graphql::Result<Connection<String, Level>> {
        let id = market_id(market)?;
        // A level's place in its side is its priority, which is its cursor.
        let (after, before) = (cursor(&after, number)?, cursor(&before, number)?);
        let table = BookTable::with_service(exchange::SERVICE);
        let index = table.get_index_pk();
        let rows = index.range((
            lower(after.map(|p| (id, bid, p)), (id, bid, 0)),
            upper(before.map(|p| (id, bid, p)), (id, bid, u64::MAX)),
        ));
        page(
            rows,
            first,
            last,
            after.is_some(),
            before.is_some(),
            |b| b.priority.to_string(),
            |b| {
                let p = PoolTable::with_service(exchange::SERVICE).get_index_pk().get(&b.generation)?;
                Some(Level {
                    market: p.market.to_string(),
                    bid: p.bid,
                    price: p.price.to_string(),
                    outgoing: p.outgoing.to_string(),
                    active: p.active,
                })
            },
        )
    }

    /// INTERIM: this and `candles` read the node's history through
    /// r-events' `sqlQuery` and the events service's index rows
    /// (`exchange::trades`, `exchange::candles`), the path the REST
    /// endpoints used. It is replaced when the events' typed history can
    /// be read over pql. Until then the only paging promised is what any
    /// history reader can keep: newest first, older rows after a cursor.
    ///
    /// A market's executions, the newest first, from the node's history
    /// (which a node may prune). `first` rows after `after` are older
    /// ones; with `before`, only those newer than that cursor. This list
    /// is read from its newest end only: `last` is refused.
    async fn trades(
        &self,
        market: u64,
        first: Option<i32>,
        last: Option<i32>,
        before: Option<String>,
        after: Option<String>,
    ) -> async_graphql::Result<Connection<String, Trade>> {
        let id = market_id(market)?;
        if last.is_some() {
            return Err("executions are read from the newest: give `first`".into());
        }
        let (limit, _) = page_size(first, None)?;
        let (after, before) = (cursor(&after, number)?, cursor(&before, number)?);
        let mut connection = Connection::new(after.is_some(), false);
        if limit == 0 {
            return Ok(connection);
        }
        // The service's read: newest first, strictly older than its
        // `before` and strictly newer than its `after`.
        let text = exchange::trades::read(id, limit as u32, after, before).map_err(async_graphql::Error::new)?;
        let answer: Value = serde_json::from_str(&text).map_err(|_| "the history's answer is not JSON")?;
        connection.has_next_page = !answer["next_before"].is_null();
        for row in answer["trades"].as_array().into_iter().flatten() {
            let event_id = digits(&row["event_id"]);
            connection.edges.push(Edge::new(
                event_id.clone(),
                Trade {
                    event_id,
                    sell_base: row["sell_base"] == true,
                    base_amount: digits(&row["base_amount"]),
                    quote_amount: digits(&row["quote_amount"]),
                    block_num: digits(&row["block_num"]),
                    time: digits(&row["time"]),
                    kind: digits(&row["kind"]),
                },
            ));
        }
        Ok(connection)
    }

    /// A market's bars of `interval` seconds (5, 15, 60, 3600 or 86400),
    /// the newest first: the bar that is still open (cursor `open`), then
    /// completed ones from the node's history. `first` rows after `after`
    /// are older ones. Read from its newest end only: `last` and `before`
    /// are refused. No bar is made up for a time without trades.
    async fn candles(
        &self,
        market: u64,
        interval: u32,
        first: Option<i32>,
        last: Option<i32>,
        before: Option<String>,
        after: Option<String>,
    ) -> async_graphql::Result<Connection<String, Candle>> {
        let id = market_id(market)?;
        if last.is_some() || before.is_some() {
            return Err("bars are read from the newest: give `first` and `after`".into());
        }
        if !exchange::candles::INTERVALS.contains(&interval) {
            return Err("a bar is 5, 15, 60, 3600 or 86400 seconds".into());
        }
        let (limit, _) = page_size(first, None)?;
        // After the open bar: every completed one, from the newest.
        let after_open = after.as_deref() == Some("open");
        let older_than = if after_open { None } else { cursor(&after, number)? };
        let mut connection = Connection::new(after.is_some(), false);
        if limit == 0 {
            return Ok(connection);
        }
        // The service's read puts the open bar first on its newest page
        // and counts it in the page: one more is asked for where it is
        // then left out.
        let asked = (limit as u32 + after_open as u32).min(exchange::candles::MAX_PAGE);
        let text = exchange::candles::read(id, interval, asked, older_than).map_err(async_graphql::Error::new)?;
        let answer: Value = serde_json::from_str(&text).map_err(|_| "the history's answer is not JSON")?;
        connection.has_next_page = !answer["next_before"].is_null();
        for row in answer["candles"].as_array().into_iter().flatten() {
            let complete = row["complete"] == true;
            if !complete && after_open {
                continue;
            }
            if connection.edges.len() == limit {
                connection.has_next_page = true;
                break;
            }
            let at = if complete { digits(&row["event_id"]) } else { "open".to_string() };
            connection.edges.push(Edge::new(
                at,
                Candle {
                    time: digits(&row["time"]),
                    open: digits(&row["open"]),
                    high: digits(&row["high"]),
                    low: digits(&row["low"]),
                    close: digits(&row["close"]),
                    volume: digits(&row["volume"]),
                    quote_volume: digits(&row["quote_volume"]),
                    trades: digits(&row["trades"]),
                    complete,
                },
            ));
        }
        Ok(connection)
    }

    /// A token's details by its number; null if there is none.
    async fn token(&self, id: u32) -> async_graphql::Result<Option<Token>> {
        if id == 0 {
            return Ok(None);
        }
        let answer: Value = serde_json::from_str(&exchange::snapshot::token_catalog(id - 1, 1))
            .map_err(|_| "the token's details are not JSON")?;
        Ok(answer["tokens"]
            .as_array()
            .and_then(|tokens| tokens.iter().find(|t| t["id"].as_u64() == Some(id as u64)))
            .map(token_of))
    }

    /// `user`'s limit orders, by market, side and price; with `market`,
    /// that market's only. The user only.
    async fn orders(
        &self,
        user: AccountNumber,
        market: Option<u64>,
        first: Option<i32>,
        last: Option<i32>,
        before: Option<String>,
        after: Option<String>,
    ) -> async_graphql::Result<Connection<String, Order>> {
        self.own(user)?;
        let within = market.map(market_id).transpose()?;
        let (after, before) = (cursor(&after, side_from_cursor)?, cursor(&before, side_from_cursor)?);
        let (low, high) = within.map_or((0, u64::MAX), |m| (m, m));
        let table = MakerTable::with_service(exchange::SERVICE);
        let index = table.get_index_pk();
        let rows = index.range((
            lower(after.map(|(m, s, p)| (user, m, s, p)), (user, low, false, 0)),
            upper(before.map(|(m, s, p)| (user, m, s, p)), (user, high, true, u64::MAX)),
        ));
        page(
            rows.filter(|r| within.map_or(true, |m| r.market == m)),
            first,
            last,
            after.is_some(),
            before.is_some(),
            |r| side_cursor(r.market, r.bid, r.price),
            order_of,
        )
    }

    /// One of `user`'s orders by its key; null if there is none. The user only.
    async fn order(&self, user: AccountNumber, market: u64, bid: bool, price: u64) -> async_graphql::Result<Option<Order>> {
        self.own(user)?;
        let key = (user, market_id(market)?, bid, price);
        Ok(MakerTable::with_service(exchange::SERVICE).get_index_pk().get(&key).and_then(|p| order_of(&p)))
    }

    /// `user`'s loans, by market, direction and price; with `market`,
    /// that market's only. The user only.
    async fn loans(
        &self,
        user: AccountNumber,
        market: Option<u64>,
        first: Option<i32>,
        last: Option<i32>,
        before: Option<String>,
        after: Option<String>,
    ) -> async_graphql::Result<Connection<String, LoanPosition>> {
        self.own(user)?;
        let within = market.map(market_id).transpose()?;
        let (after, before) = (cursor(&after, side_from_cursor)?, cursor(&before, side_from_cursor)?);
        let (low, high) = within.map_or((0, u64::MAX), |m| (m, m));
        let table = BorrowerTable::with_service(exchange::SERVICE);
        let index = table.get_index_pk();
        let rows = index.range((
            lower(after.map(|(m, s, p)| (user, m, s, p)), (user, low, false, 0)),
            upper(before.map(|(m, s, p)| (user, m, s, p)), (user, high, true, u64::MAX)),
        ));
        page(
            rows.filter(|r| within.map_or(true, |m| r.market == m)),
            first,
            last,
            after.is_some(),
            before.is_some(),
            |r| side_cursor(r.market, r.long, r.price),
            loan_of,
        )
    }

    /// One of `user`'s loans by its key; null if there is none. The user only.
    async fn loan(&self, user: AccountNumber, market: u64, long: bool, price: u64) -> async_graphql::Result<Option<LoanPosition>> {
        self.own(user)?;
        let key = (user, market_id(market)?, long, price);
        Ok(BorrowerTable::with_service(exchange::SERVICE).get_index_pk().get(&key).and_then(|p| loan_of(&p)))
    }

    /// What `user` lent, by market and token side; with `market`, that
    /// market's only. The user only.
    async fn lenders(
        &self,
        user: AccountNumber,
        market: Option<u64>,
        first: Option<i32>,
        last: Option<i32>,
        before: Option<String>,
        after: Option<String>,
    ) -> async_graphql::Result<Connection<String, LenderPosition>> {
        self.own(user)?;
        let within = market.map(market_id).transpose()?;
        let (after, before) = (cursor(&after, lender_from_cursor)?, cursor(&before, lender_from_cursor)?);
        let (low, high) = within.map_or((0, u64::MAX), |m| (m, m));
        let table = LenderTable::with_service(exchange::SERVICE);
        let index = table.get_index_pk();
        let rows = index.range((
            lower(after.map(|(m, s)| (user, m, s)), (user, low, false)),
            upper(before.map(|(m, s)| (user, m, s)), (user, high, true)),
        ));
        page(
            rows.filter(|r| r.shares > 0),
            first,
            last,
            after.is_some(),
            before.is_some(),
            |r| format!("{}/{}", r.market, r.base as u8),
            |r| Some(LenderPosition { market: r.market.to_string(), base: r.base, shares: r.shares.to_string() }),
        )
    }

    /// `user`'s shares of relays, by market; with `market`, that market's
    /// only. The user only.
    async fn liquidity(
        &self,
        user: AccountNumber,
        market: Option<u64>,
        first: Option<i32>,
        last: Option<i32>,
        before: Option<String>,
        after: Option<String>,
    ) -> async_graphql::Result<Connection<String, LiquidityPosition>> {
        self.own(user)?;
        let within = market.map(market_id).transpose()?;
        let (after, before) = (cursor(&after, number)?, cursor(&before, number)?);
        let (low, high) = within.map_or((0, u64::MAX), |m| (m, m));
        let table = LiquidityTable::with_service(exchange::SERVICE);
        let index = table.get_index_pk();
        let rows = index.range((lower(after.map(|m| (user, m)), (user, low)), upper(before.map(|m| (user, m)), (user, high))));
        page(
            rows.filter(|r| r.shares > 0),
            first,
            last,
            after.is_some(),
            before.is_some(),
            |r| r.market.to_string(),
            |r| Some(LiquidityPosition { market: r.market.to_string(), shares: r.shares.to_string() }),
        )
    }

    /// `user`'s stop orders, the newest first, in every market (they are
    /// kept by the account, not by market). A cursor is a stop's number.
    /// The user only.
    async fn stops(
        &self,
        user: AccountNumber,
        first: Option<i32>,
        last: Option<i32>,
        before: Option<String>,
        after: Option<String>,
    ) -> async_graphql::Result<Connection<String, Stop>> {
        self.own(user)?;
        let (after, before) = (cursor(&after, number)?, cursor(&before, number)?);
        let table = StopPositionTable::with_service(exchange::SERVICE);
        let index = table.get_index_pk();
        // The list runs from the highest number down: what is after a
        // cursor in it is below that number in the table.
        let rows = index
            .range((lower(before.map(|g| (user, g)), (user, 0)), upper(after.map(|g| (user, g)), (user, u64::MAX))))
            .rev();
        page(rows, first, last, after.is_some(), before.is_some(), |r| r.generation.to_string(), stop_of)
    }

    /// One of `user`'s stops by its number; null if there is none. The user only.
    async fn stop(&self, user: AccountNumber, generation: u64) -> async_graphql::Result<Option<Stop>> {
        self.own(user)?;
        let key = (user, generation);
        Ok(StopPositionTable::with_service(exchange::SERVICE).get_index_pk().get(&key).and_then(|p| stop_of(&p)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(SimpleObject)]
    struct N {
        n: u32,
    }

    fn numbers(c: &Connection<String, N>) -> Vec<u32> {
        c.edges.iter().map(|e| e.node.n).collect()
    }

    fn of(rows: std::ops::Range<u32>, first: Option<i32>, last: Option<i32>, after: bool, before: bool) -> Connection<String, N> {
        page(rows, first, last, after, before, |n| n.to_string(), |n| Some(N { n: *n })).unwrap()
    }

    #[test]
    fn a_page_is_taken_from_either_end_in_the_lists_order_and_says_whether_there_is_more() {
        let c = of(0..7, Some(3), None, false, false);
        assert_eq!(numbers(&c), [0, 1, 2]);
        assert!(c.has_next_page && !c.has_previous_page);
        let c = of(3..7, Some(10), None, true, false);
        assert_eq!(numbers(&c), [3, 4, 5, 6]);
        assert!(!c.has_next_page && c.has_previous_page);
        let c = of(0..7, None, Some(2), false, false);
        assert_eq!(numbers(&c), [5, 6]);
        assert!(c.has_previous_page && !c.has_next_page);
        let c = of(0..5, None, Some(10), false, true);
        assert_eq!(numbers(&c), [0, 1, 2, 3, 4]);
        assert!(!c.has_previous_page && c.has_next_page);
        assert_eq!(c.edges[4].cursor, "4");
    }

    #[test]
    fn no_page_is_longer_than_the_cap_and_a_size_is_one_end() {
        assert_eq!(page_size(Some(100_000), None), Ok((MAX_ROWS, false)));
        assert_eq!(page_size(Some(-5), None), Ok((0, false)));
        assert_eq!(page_size(None, Some(7)), Ok((7, true)));
        assert_eq!(page_size(None, None), Ok((MAX_ROWS, false)));
        assert!(page_size(Some(1), Some(1)).is_err());
        assert_eq!(numbers(&of(0..500, Some(1000), None, false, false)).len(), MAX_ROWS);
    }

    #[test]
    fn a_cursor_is_the_rows_key_and_what_is_not_a_key_is_refused() {
        assert_eq!(side_from_cursor(&side_cursor(7, true, 99)), Some((7, true, 99)));
        assert_eq!(side_from_cursor("7/0/1"), Some((7, false, 1)));
        for bad in ["", "7", "7/2/1", "7/1", "7/1/1/1", "-7/1/1", "+7/1/1", "7/1/x", "999999999999999999999/1/1"] {
            assert_eq!(side_from_cursor(bad), None, "{bad}");
        }
        assert_eq!(lender_from_cursor("3/1"), Some((3, true)));
        assert_eq!(lender_from_cursor("3/2"), None);
        assert_eq!(number("+1"), None);
        assert_eq!(cursor(&Some("nope".to_string()), number), Err("not a cursor of this list"));
        assert_eq!(cursor(&None, number), Ok(None));
    }
}
