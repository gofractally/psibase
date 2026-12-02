//! The exchange's client plugin: `exchange`'s `/client-plugin.wasm`.
//!
//! What it holds: the markets it has read (table `Held`) and the book of
//! ONE market, the one a view opened (`BookLevel`, `BookSide`), each as of
//! the block it was read at. An answer of an earlier block never replaces
//! what is held (`stamp`). Executions, bars and the user's positions are
//! pages read from the node when asked for and not kept.
//!
//! Nothing here is live and nothing polls: the service streams no event
//! (see the README, "Gaps"). A read happens when a view opens a market,
//! asks for a page, or the user asks again (`refresh`).

pub use exchange_client_api as api;

pub mod logic;
pub mod query;

use api::{events, ApiHandler, Candle, Level, Loan, Market, Order, Share, Stop, Summary, Token, Trade};
use psibase_client_plugin::page::{Edge, PageInfo};
use psibase_client_plugin::{self as pcp, host, kind, stamp, table, Batch, Connection, Error, Notify, Page, Result, Table};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use query::Reach;
use serde_json::Value;
use std::cell::RefCell;

/// How much of each side of a book is read when a market is opened, and
/// with each page after.
pub const BOOK_ROWS: u32 = 50;

/// A market as last read, with the block it is as of.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Held {
    pub market: Market,
    pub stamp: Option<stamp::Stamp>,
}
table!(Held, transient, u64, |row| row.market.id);

/// One level of the opened market's book, in the order the node gave it
/// (the best price first).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct BookLevel {
    pub bid: bool,
    pub at: u32,
    pub price: u64,
    pub outgoing: u64,
    pub active: bool,
}
table!(BookLevel, transient, (u8, u32), |row| (row.bid as u8, row.at));

/// How far a side of the opened market's book was read.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct BookSide {
    pub bid: bool,
    pub market: u64,
    pub rows: u32,
    /// The node has more after `end`.
    pub more: bool,
    pub end: String,
    pub stamp: Option<stamp::Stamp>,
}
table!(BookSide, transient, u8, |row| row.bid as u8);

#[derive(Default)]
struct State {
    /// The market whose book is held; 0 for none.
    market: u64,
    block: u32,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

struct Exchange;

fn emit() -> events::api::Proxy<Notify> {
    events::api::Proxy(Notify::views())
}

fn failed(text: String) -> Error {
    Error::new(text)
}

/// A read of the service: the answer's `data` and the block it is of.
/// (A client without stamped reads: the plain query, of no block.)
async fn read(text: String) -> Result<(Value, Option<stamp::Stamp>)> {
    let answer = match host::read(text.clone()).await {
        Ok(answer) => answer,
        Err(error) if error.is_unknown_method() || error.kind() == kind::HOST => {
            stamp::Stamped { body: host::query(text).await?.into_bytes(), block: None }
        }
        Err(error) => return Err(error),
    };
    let body = String::from_utf8(answer.body).map_err(|_| Error::new("the exchange's answer is not text"))?;
    Ok((query::data(&body).map_err(failed)?, answer.block))
}

fn number(block: &Option<stamp::Stamp>) -> u32 {
    block.as_ref().map_or(0, |b| b.number)
}

/// Keeps a market that was read, unless what is held is newer. What is
/// held afterwards.
async fn keep(market: Market, block: &Option<stamp::Stamp>) -> Result<Market> {
    let table = Table::<Held>::new();
    if let Some(held) = table.get(&market.id).await? {
        if stamp::order(held.stamp.as_ref(), block.as_ref()) == stamp::Order::Older {
            return Ok(held.market);
        }
        // What only the book's read says is kept across a read that does
        // not have it.
        let mut market = market;
        if market.spread.is_empty() && held.market.block == market.block {
            market.spread = held.market.spread.clone();
            market.spread_percent = held.market.spread_percent.clone();
        }
        table.put(&Held { market: market.clone(), stamp: block.clone() }).await?;
        return Ok(market);
    }
    table.put(&Held { market: market.clone(), stamp: block.clone() }).await?;
    Ok(market)
}

/// A market's details: what is held, or a read.
async fn market_of(id: u64) -> Result<Market> {
    if let Some(held) = Table::<Held>::new().get(&id).await? {
        return Ok(held.market);
    }
    let (data, block) = read(query::markets_by_id(&[id])).await?;
    let market = query::market_of(&data[format!("m{id}")], number(&block)).ok_or_else(|| Error::new(format!("there is no market {id}")))?;
    keep(market, &block).await
}

/// The details of the markets some rows name, with one read for those
/// not held.
async fn markets_of(ids: impl Iterator<Item = u64>) -> Result<std::collections::BTreeMap<u64, Market>> {
    let mut found = std::collections::BTreeMap::new();
    let mut missing = Vec::new();
    for id in ids {
        if found.contains_key(&id) || missing.contains(&id) {
            continue;
        }
        match Table::<Held>::new().get(&id).await? {
            Some(held) => {
                found.insert(id, held.market);
            }
            None => missing.push(id),
        }
    }
    if !missing.is_empty() {
        let (data, block) = read(query::markets_by_id(&missing)).await?;
        for id in missing {
            if let Some(market) = query::market_of(&data[format!("m{id}")], number(&block)) {
                found.insert(id, keep(market, &block).await?);
            }
        }
    }
    Ok(found)
}

async fn levels(bid: bool) -> Result<Vec<logic::RawLevel>> {
    let mut rows = Vec::new();
    let mut after: Option<String> = None;
    loop {
        let page = match &after {
            Some(cursor) => Page::after(pcp::page::MAX_PAGE, cursor.clone()),
            None => Page::first(pcp::page::MAX_PAGE),
        };
        let found = Table::<BookLevel>::new().range(page).await?;
        let more = found.page_info.has_next_page;
        after = Some(found.page_info.end_cursor.clone());
        rows.extend(found.edges.into_iter().map(|e| e.node).filter(|l| l.bid == bid).map(|l| logic::RawLevel { price: l.price, outgoing: l.outgoing, active: l.active }));
        if !more {
            return Ok(rows);
        }
    }
}

/// Writes one side's rows after what is held of it (`from` 0: in place of it).
async fn put_side(market: u64, bid: bool, from: u32, connection: &Value, block: &Option<stamp::Stamp>) -> Result<()> {
    let rows = query::rows(connection);
    let mut batch = Batch::new();
    if from == 0 {
        let held = Table::<BookSide>::new().get(&(bid as u8)).await?.map_or(0, |s| s.rows);
        for at in rows.rows.len() as u32..held {
            batch = batch.erase::<BookLevel>(&(bid as u8, at));
        }
    }
    for (i, (_, node)) in rows.rows.iter().enumerate() {
        let level = query::level_of(node);
        batch = batch.put(&BookLevel { bid, at: from + i as u32, price: level.price, outgoing: level.outgoing, active: level.active });
    }
    batch = batch.put(&BookSide {
        bid,
        market,
        rows: from + rows.rows.len() as u32,
        more: rows.more,
        end: rows.rows.last().map_or(String::new(), |(cursor, _)| cursor.to_string()),
        stamp: block.clone(),
    });
    batch.commit().await?;
    Ok(())
}

/// The market and the first rows of both sides of its book, read at one
/// block, in place of the book that was held.
async fn open_market(id: u64) -> Result<Market> {
    if id == 0 {
        return Err(Error::new("a market is its number"));
    }
    let (data, block) = read(query::open(id, BOOK_ROWS)).await?;
    let Some(market) = query::market_of(&data["market"], number(&block)) else {
        return Err(Error::new(format!("there is no market {id}")));
    };
    // An answer older than the book that is held of this market (one that
    // was on its way while a newer one arrived) changes nothing.
    let held = Table::<BookSide>::new().get(&1).await?;
    if let Some(side) = held.filter(|side| side.market == id) {
        if stamp::order(side.stamp.as_ref(), block.as_ref()) == stamp::Order::Older {
            return market_of(id).await;
        }
    }
    put_side(id, true, 0, &data["bids"], &block).await?;
    put_side(id, false, 0, &data["asks"], &block).await?;
    let best = |side: &Value| query::rows(side).rows.iter().map(|(_, node)| query::level_of(node)).find(|l| l.active && l.outgoing > 0).map(|l| l.price);
    let mut market = market;
    (market.spread, market.spread_percent) = logic::spread(best(&data["bids"]), best(&data["asks"]), &market);
    let market = keep(market, &block).await?;
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.market = id;
        s.block = number(&block);
    });
    emit().market_changed(id);
    emit().book_changed(id);
    Ok(market)
}

/// A page of rows that are held in order, forward only: the cursor of a
/// row is `cursor(row)`.
fn forward<T: Clone>(rows: &[T], page: &Page, more_beyond: bool, cursor: impl Fn(&T) -> String) -> Result<Connection<T>> {
    let (size, from_front) = page.size()?;
    if !from_front || page.before.is_some() {
        return Err(Error::new("this list is read from its start: give `first` (and `after`)"));
    }
    let start = match page.after.as_deref().filter(|c| !c.is_empty()) {
        Some(after) => rows.iter().position(|row| cursor(row) == after).map(|at| at + 1).ok_or_else(|| Error::new("not a cursor of this list"))?,
        None => 0,
    };
    let taken: Vec<&T> = rows[start..].iter().take(size).collect();
    let edges: Vec<Edge<T>> = taken.iter().map(|row| Edge { node: (*row).clone(), cursor: cursor(row) }).collect();
    Ok(Connection {
        page_info: PageInfo {
            has_next_page: start + edges.len() < rows.len() || more_beyond,
            has_previous_page: start > 0,
            start_cursor: edges.first().map(|e| e.cursor.clone()).unwrap_or_default(),
            end_cursor: edges.last().map(|e| e.cursor.clone()).unwrap_or_default(),
        },
        edges,
        block: 0,
    })
}

/// What a forward page asks of the node: its size and where it starts.
fn reach(page: &Page) -> Result<(u32, Option<String>)> {
    let (size, from_front) = page.size()?;
    if !from_front || page.before.is_some() {
        return Err(Error::new("this list is read from its start: give `first` (and `after`)"));
    }
    Ok((size as u32, page.after.clone().filter(|c| !c.is_empty())))
}

/// A page of a list the node pages, as a connection of what `node` makes
/// of each row.
fn connection_of<T>(connection: &Value, block: u32, had_after: bool, mut node: impl FnMut(&Value) -> Option<T>) -> Connection<T> {
    let rows = query::rows(connection);
    let edges: Vec<Edge<T>> = rows.rows.iter().filter_map(|(cursor, value)| Some(Edge { node: node(value)?, cursor: cursor.to_string() })).collect();
    Connection {
        page_info: PageInfo {
            has_next_page: rows.more,
            has_previous_page: rows.more_before || had_after,
            start_cursor: rows.rows.first().map_or(String::new(), |(c, _)| c.to_string()),
            end_cursor: rows.rows.last().map_or(String::new(), |(c, _)| c.to_string()),
        },
        edges,
        block,
    }
}

fn signed_in() -> Result<String> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in to see what is yours"));
    }
    Ok(user)
}

/// The user's own lists are for this app's own view.
fn own_view() -> Result<String> {
    if host::origin() != host::service() || !pcp::envelope::is_view(&host::sender()) {
        return Err(Error::new("a user's positions are shown by the exchange's own view"));
    }
    signed_in()
}

/// One of the user's own lists: a page from the node, each row with its
/// market's details.
async fn own_list<T>(list: &str, market: u64, page: &Page, row: impl Fn(&Market, &Value) -> T) -> Result<Connection<T>> {
    let user = own_view()?;
    let (first, after) = reach(page)?;
    let text = query::own(list, &user, market, &Reach { first, after: after.as_deref() }).map_err(failed)?;
    let (data, block) = read(text).await?;
    let markets = markets_of(query::rows(&data[list]).rows.iter().map(|(_, node)| query::num(&node["market"]) as u64)).await?;
    Ok(connection_of(&data[list], number(&block), after.is_some(), |node| {
        markets.get(&(query::num(&node["market"]) as u64)).map(|market| row(market, node))
    }))
}

impl ApiHandler for Exchange {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn card(&self) -> Result<pcp::card::Card> {
        if !pcp::card::for_this_caller() {
            return Err(Error::new("a card is for the landing page"));
        }
        // From what is held: no request to the node for a card.
        let mut card = pcp::card::Card { title: "Exchange".to_string(), ..Default::default() };
        let market = STATE.with(|s| s.borrow().market);
        match Table::<Held>::new().get(&market).await? {
            Some(held) if market != 0 => {
                card.lines.push(format!("{}  {}", held.market.pair, held.market.price));
                card.lines.push(format!("as of block {}", held.market.block));
            }
            _ => card.lines.push("Order books, a relay and margin".to_string()),
        }
        Ok(card)
    }

    async fn summary(&self) -> Result<Summary> {
        let (market, block) = STATE.with(|s| {
            let s = s.borrow();
            (s.market, s.block)
        });
        Ok(Summary { user: host::user(), market, block, live: false })
    }

    async fn markets(&self, page: Page) -> Result<Connection<Market>> {
        let (first, after) = reach(&page)?;
        let (data, block) = read(query::markets(&Reach { first, after: after.as_deref() }).map_err(failed)?).await?;
        let mut found = Vec::new();
        for (_, node) in query::rows(&data["markets"]).rows {
            if let Some(market) = query::market_of(node, number(&block)) {
                found.push(keep(market, &block).await?);
            }
        }
        let mut found = found.into_iter();
        Ok(connection_of(&data["markets"], number(&block), after.is_some(), |_| found.next()))
    }

    async fn open(&self, market: u64) -> Result<Market> {
        open_market(market).await
    }

    async fn market(&self, id: u64) -> Result<Market> {
        market_of(id).await
    }

    async fn refresh(&self) -> Result<Market> {
        let market = STATE.with(|s| s.borrow().market);
        if market == 0 {
            return Err(Error::new("no market is open"));
        }
        open_market(market).await
    }

    async fn book(&self, market: u64, bid: bool, page: Page) -> Result<Connection<Level>> {
        if STATE.with(|s| s.borrow().market) != market || market == 0 {
            return Err(Error::new("open the market first: the plugin holds one market's book"));
        }
        let details = market_of(market).await?;
        let (size, _) = page.size()?;
        // What the page needs past what is held is read from the node,
        // one query a call.
        let side = Table::<BookSide>::new().get(&(bid as u8)).await?.unwrap_or_default();
        let mut held = logic::depth(&levels(bid).await?, &details, bid);
        let cursor = |level: &Level| level.price_ticks.to_string();
        let start = match page.after.as_deref().filter(|c| !c.is_empty()) {
            Some(after) => held.iter().position(|level| cursor(level) == after).map(|at| at + 1),
            None => Some(0),
        };
        if side.more && start.map_or(true, |start| start + size > held.len()) {
            let text = query::book(market, bid, &Reach { first: BOOK_ROWS, after: Some(&side.end) }).map_err(failed)?;
            let (data, block) = read(text).await?;
            // The same side of the same market, still: another task may
            // have opened another one while this waited.
            let now = Table::<BookSide>::new().get(&(bid as u8)).await?.unwrap_or_default();
            if now == side {
                // Rows read at a later block continue the list where it
                // was: the side is as of its first page until read again.
                put_side(market, bid, side.rows, &data["book"], &side.stamp.clone().or(block)).await?;
                held = logic::depth(&levels(bid).await?, &details, bid);
                emit().book_changed(market);
            }
        }
        let more = Table::<BookSide>::new().get(&(bid as u8)).await?.is_some_and(|s| s.more);
        let block = Table::<BookSide>::new().get(&(bid as u8)).await?.map_or(0, |s| number(&s.stamp));
        Ok(forward(&held, &page, more, cursor)?.at_block(block))
    }

    async fn trades(&self, market: u64, page: Page) -> Result<Connection<Trade>> {
        let details = market_of(market).await?;
        let (first, after) = reach(&page)?;
        let (data, block) = read(query::trades(market, &Reach { first, after: after.as_deref() }).map_err(failed)?).await?;
        Ok(connection_of(&data["trades"], number(&block), after.is_some(), |node| {
            Some(logic::trade(
                query::num(&node["eventId"]) as u64,
                node["sellBase"] == true,
                query::num(&node["baseAmount"]),
                query::num(&node["quoteAmount"]),
                node["time"].as_str().unwrap_or(""),
                node["kind"].as_str().unwrap_or(""),
                &details,
            ))
        }))
    }

    async fn candles(&self, market: u64, interval: u32, page: Page) -> Result<Connection<Candle>> {
        if !api::INTERVALS.contains(&interval) {
            return Err(Error::new("a bar is 5, 15, 60, 3600 or 86400 seconds"));
        }
        // In the order of time, read from the newest: `last` rows before
        // `before`. The node's list runs the other way (newest first).
        let (size, from_front) = page.size()?;
        if from_front || page.after.is_some() {
            return Err(Error::new("bars are read from the newest: give `last` (and `before`)"));
        }
        let details = market_of(market).await?;
        let before = page.before.clone().filter(|c| !c.is_empty());
        let text = query::candles(market, interval, &Reach { first: size as u32, after: before.as_deref() }).map_err(failed)?;
        let (data, block) = read(text).await?;
        let rows = query::rows(&data["candles"]);
        let bars = logic::candles(rows.rows.iter().map(|(_, node)| query::candle_of(node)).collect(), interval, &details).map_err(failed)?;
        // A bar's cursor is the node's for it: found again by its time.
        let cursor_of = |time: u64| rows.rows.iter().find(|(_, node)| query::num(&node["time"]) as u64 == time).map_or(String::new(), |(c, _)| c.to_string());
        let edges: Vec<Edge<Candle>> = bars.into_iter().map(|bar| Edge { cursor: cursor_of(bar.time), node: bar }).collect();
        Ok(Connection {
            page_info: PageInfo {
                has_next_page: before.is_some(),
                has_previous_page: rows.more,
                start_cursor: edges.first().map(|e| e.cursor.clone()).unwrap_or_default(),
                end_cursor: edges.last().map(|e| e.cursor.clone()).unwrap_or_default(),
            },
            edges,
            block: number(&block),
        })
    }

    async fn token(&self, id: u32) -> Result<Option<Token>> {
        let (data, _) = read(query::token(id)).await?;
        Ok(data["token"].is_object().then(|| query::token_of(&data["token"])))
    }

    async fn orders(&self, market: u64, page: Page) -> Result<Connection<Order>> {
        own_list("orders", market, &page, |market, node| {
            logic::order(
                market,
                node["bid"] == true,
                query::num(&node["price"]) as u64,
                query::num(&node["remaining"]),
                query::num(&node["remainingBase"]),
                query::num(&node["proceeds"]),
                node["status"].as_str().unwrap_or(""),
            )
        })
        .await
    }

    async fn stops(&self, page: Page) -> Result<Connection<Stop>> {
        own_list("stops", 0, &page, |market, node| {
            logic::stop(
                market,
                query::num(&node["generation"]) as u64,
                node["sellBase"] == true,
                query::num(&node["trigger"]) as u64,
                node["status"].as_str().unwrap_or(""),
                query::num(&node["remaining"]),
                query::num(&node["claimableInput"]),
                query::num(&node["claimableOutput"]),
            )
        })
        .await
    }

    async fn loans(&self, market: u64, page: Page) -> Result<Connection<Loan>> {
        own_list("loans", market, &page, |market, node| {
            logic::loan(
                market,
                node["long"] == true,
                query::num(&node["price"]) as u64,
                query::num(&node["units"]) as u64,
                query::num(&node["collateralUnit"]) as u64,
                query::num(&node["faceUnit"]) as u64,
                node["active"] == true,
                query::num(&node["claimableSurplus"]),
            )
        })
        .await
    }

    async fn lending(&self, market: u64, page: Page) -> Result<Connection<Share>> {
        own_list("lenders", market, &page, |market, node| logic::lending(market, node["base"] == true, query::num(&node["shares"]) as u64)).await
    }

    async fn liquidity(&self, market: u64, page: Page) -> Result<Connection<Share>> {
        own_list("liquidity", market, &page, |market, node| logic::liquidity(market, query::num(&node["shares"]) as u64)).await
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag, api::events::api::Tag],
    tables: [Held, BookLevel, BookSide],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Exchange, &m.method, &m.body).await
    },
}
