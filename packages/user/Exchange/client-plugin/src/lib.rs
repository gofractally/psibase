//! The exchange's client plugin: `exchange`'s `/client/client-plugin.wasm`.
//!
//! What it holds: the markets it has read (table `Held`) and the book of
//! ONE market, the one a view opened (`BookLevel`, `BookSide`), each as of
//! the block it was read at. An answer of an earlier block never replaces
//! what is held (`stamp`). Executions, bars and the user's positions are
//! pages read from the node when asked for and not kept.
//!
//! The opened market is FOLLOWED: opening it subscribes to the service
//! (`live`), and the market's relay and the book that is held are then
//! changed by the service's events, as are the trading balances that were
//! read (`Funds`). Nothing polls. The lists that are not kept say when
//! they changed (`executed`, `positions_changed`), and a read made after
//! an event is of at least that event's block.
//!
//! Every action of the exchange is a command here (`act`): one
//! transaction of the exchange's own service, or, for a deposit and a
//! withdrawal, one the wallet's plugin adds the transfer to. A ticket
//! (`ticket`) is a command as a person fills it in, amounts and prices as
//! text: `estimate` says what it would do, `place` sends it.

pub use exchange_client_api as api;

pub mod act;
pub mod grant;
pub mod live;
pub mod logic;
pub mod names;
pub mod own;
pub mod query;
pub mod ticket;

use api::{
    events, ApiHandler, Candle, Draft, Estimate, Funds, Level, Loan, Market, Order, Receipt,
    Settled, Share, Stop, Summary, Token, Trade, WalletBalance,
};
use psibase_client_plugin::page::{Edge, PageInfo};
use psibase_client_plugin::{
    self as pcp, host, kind, stamp, table, Batch, Connection, Error, Notify, Page, Result, Table,
};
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
table!(BookLevel, transient, (u8, u32), |row| (
    row.bid as u8,
    row.at
));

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

/// A trading balance that was read, kept current by `fundsMoved`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Balance {
    pub token: Token,
    pub held: u64,
    pub block: u32,
    /// There is a trading balance of the token (it may hold nothing).
    pub opened: bool,
    pub frozen: bool,
    /// What markets owe the user in it: kept to be paid, written down.
    pub owed: u64,
    pub short: u64,
}
table!(Balance, transient, u32, |row| row.token.id);

#[derive(Default)]
pub(crate) struct State {
    /// The market whose book is held; 0 for none.
    pub(crate) market: u64,
    pub(crate) block: u32,
    /// Which opening this is: a subscription of an earlier one stops.
    pub(crate) epoch: u64,
    /// The subscription of this opening was answered and has not ended.
    pub(crate) live: bool,
    /// The latest block an event or an own transaction was of: a read
    /// made after it must be of at least this block.
    pub(crate) floor: u32,
    /// The highest block heard of (a block notice, an answer's stamp).
    pub(crate) head: u32,
    /// The last block the subscription delivered: what is held is as of it.
    pub(crate) applied: u32,
    /// When the node was last heard from, by this device's clock (ms).
    pub(crate) heard_ms: u64,
    /// Nothing was heard for longer than `logic::STALL_MS`, and the views
    /// were told so.
    pub(crate) stalled: bool,
    /// The task that waits for a silence is running.
    pub(crate) watching: bool,
}

/// News of the chain: a block the subscription delivered (`applied`), or
/// the block an answer was of. The views are told when the head rose or
/// a silence ended; a silence is waited for by ONE sleeping task (a local
/// clock: nothing is asked of the node), which ends when it has told of
/// one and starts again with the next news.
pub(crate) fn heard(block: u32, applied: bool) {
    let (tell, watch, head) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let rose = block > s.head;
        s.head = s.head.max(block);
        if applied {
            s.applied = s.applied.max(block);
        }
        s.heard_ms = pcp::now_ms();
        let was_stalled = std::mem::take(&mut s.stalled);
        let watch = !s.watching && s.market != 0 && !host::user().is_empty();
        s.watching |= watch;
        (rose || was_stalled, watch, s.head)
    });
    if tell {
        emit().head_changed(head, false);
    }
    if watch {
        pcp::spawn(watch_for_silence());
    }
}

async fn watch_for_silence() -> Result<()> {
    loop {
        let quiet = STATE.with(|s| pcp::now_ms().saturating_sub(s.borrow().heard_ms));
        if quiet > logic::STALL_MS {
            let head = STATE.with(|s| {
                let mut s = s.borrow_mut();
                s.stalled = true;
                s.watching = false;
                s.head
            });
            emit().head_changed(head, true);
            return Ok(());
        }
        if let Err(error) = host::sleep((logic::STALL_MS - quiet + 100) as u32).await {
            pcp::log(&format!("the wait for a silence: {error}"));
            // A host without a clock to wait by: a view's own clock says.
            STATE.with(|s| s.borrow_mut().watching = false);
            return Ok(());
        }
    }
}

thread_local! {
    pub(crate) static STATE: RefCell<State> = RefCell::new(State::default());
}

struct Exchange;

pub(crate) fn emit() -> events::api::Proxy<Notify> {
    events::api::Proxy(Notify::views())
}

fn failed(text: String) -> Error {
    Error::new(text)
}

/// A read of the service: the answer's `data` and the block it is of.
/// (A client without stamped reads: the plain query, of no block.)
pub(crate) async fn read(text: String) -> Result<(Value, Option<stamp::Stamp>)> {
    // After an event or an own transaction of block N, a read is of at
    // least N (the client asks again while the node answers below it).
    let floor = STATE.with(|s| s.borrow().floor);
    let asked = if floor > 0 {
        host::read_at(text.clone(), floor).await
    } else {
        host::read(text.clone()).await
    };
    let answer = match asked {
        Ok(answer) => answer,
        Err(error) if error.is_unknown_method() || error.kind() == kind::HOST => stamp::Stamped {
            body: host::query(text).await?.into_bytes(),
            block: None,
        },
        Err(error) => return Err(error),
    };
    if let Some(block) = &answer.block {
        heard(block.number, false);
    }
    let body = String::from_utf8(answer.body)
        .map_err(|_| Error::new("the exchange's answer is not text"))?;
    let data = query::data(&body).map_err(failed)?;
    // How each token in the answer is called is the wallet's word: asked
    // here, once a token, before anything is made of the answer.
    names::learn(names::tokens_in(&data)).await;
    Ok((data, answer.block))
}

pub(crate) fn number(block: &Option<stamp::Stamp>) -> u32 {
    block.as_ref().map_or(0, |b| b.number)
}

/// Keeps a market that was read, unless what is held is newer. What is
/// held afterwards.
pub(crate) async fn keep(market: Market, block: &Option<stamp::Stamp>) -> Result<Market> {
    let table = Table::<Held>::new();
    if let Some(held) = table.get(&market.id).await? {
        if stamp::order(held.stamp.as_ref(), block.as_ref()) == stamp::Order::Older {
            return Ok(held.market);
        }
        // What only the book's read says is kept across a read that does
        // not have it.
        let mut market = market;
        if market.spread.is_empty() && held.market.block == market.block {
            logic::set_spread(
                &mut market,
                held.market.spread.clone(),
                held.market.spread_percent.clone(),
            );
        }
        table
            .put(&Held {
                market: market.clone(),
                stamp: block.clone(),
            })
            .await?;
        return Ok(market);
    }
    table
        .put(&Held {
            market: market.clone(),
            stamp: block.clone(),
        })
        .await?;
    Ok(market)
}

/// A market's details: what is held, or a read.
pub(crate) async fn market_of(id: u64) -> Result<Market> {
    if let Some(held) = Table::<Held>::new().get(&id).await? {
        return Ok(held.market);
    }
    let (data, block) = read(query::markets_by_id(&[id])).await?;
    let market = query::market_of(&data[format!("m{id}")], number(&block))
        .ok_or_else(|| Error::new(format!("there is no market {id}")))?;
    keep(market, &block).await
}

/// The details of the markets some rows name, with one read for those
/// not held.
async fn markets_of(
    ids: impl Iterator<Item = u64>,
) -> Result<std::collections::BTreeMap<u64, Market>> {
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

pub(crate) async fn levels(bid: bool) -> Result<Vec<logic::RawLevel>> {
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
        rows.extend(
            found
                .edges
                .into_iter()
                .map(|e| e.node)
                .filter(|l| l.bid == bid)
                .map(|l| logic::RawLevel {
                    price: l.price,
                    outgoing: l.outgoing,
                    active: l.active,
                }),
        );
        if !more {
            return Ok(rows);
        }
    }
}

/// Writes one side's rows after what is held of it (`from` 0: in place of it).
async fn put_side(
    market: u64,
    bid: bool,
    from: u32,
    connection: &Value,
    block: &Option<stamp::Stamp>,
) -> Result<()> {
    let rows = query::rows(connection);
    let mut batch = Batch::new();
    if from == 0 {
        let held = Table::<BookSide>::new()
            .get(&(bid as u8))
            .await?
            .map_or(0, |s| s.rows);
        for at in rows.rows.len() as u32..held {
            batch = batch.erase::<BookLevel>(&(bid as u8, at));
        }
    }
    for (i, (_, node)) in rows.rows.iter().enumerate() {
        let level = query::level_of(node);
        batch = batch.put(&BookLevel {
            bid,
            at: from + i as u32,
            price: level.price,
            outgoing: level.outgoing,
            active: level.active,
        });
    }
    batch = batch.put(&BookSide {
        bid,
        market,
        rows: from + rows.rows.len() as u32,
        more: rows.more,
        end: rows
            .rows
            .last()
            .map_or(String::new(), |(cursor, _)| cursor.to_string()),
        stamp: block.clone(),
    });
    batch.commit().await?;
    Ok(())
}

/// What `open`'s query answered, into the tables: the market and the
/// first rows of both sides of its book, unless what is held of this
/// market is of a later block.
pub(crate) async fn take_open(
    id: u64,
    data: &Value,
    block: &Option<stamp::Stamp>,
) -> Result<(Market, bool)> {
    let Some(market) = query::market_of(&data["market"], number(block)) else {
        return Err(Error::new(format!("there is no market {id}")));
    };
    // An answer older than the book that is held of this market (one that
    // was on its way while a newer one arrived) changes nothing.
    let held = Table::<BookSide>::new().get(&1).await?;
    if let Some(side) = held.filter(|side| side.market == id) {
        if stamp::order(side.stamp.as_ref(), block.as_ref()) == stamp::Order::Older {
            return Ok((market_of(id).await?, false));
        }
    }
    put_side(id, true, 0, &data["bids"], block).await?;
    put_side(id, false, 0, &data["asks"], block).await?;
    let best = |side: &Value| {
        query::rows(side)
            .rows
            .iter()
            .map(|(_, node)| query::level_of(node))
            .find(|l| l.active && l.outgoing > 0)
            .map(|l| l.price)
    };
    let mut market = market;
    let (spread, percent) = logic::spread(best(&data["bids"]), best(&data["asks"]), &market);
    logic::set_spread(&mut market, spread, percent);
    Ok((keep(market, block).await?, true))
}

/// The market and the first rows of both sides of its book, read at one
/// block, in place of the book that was held.
async fn open_market(id: u64) -> Result<Market> {
    if id == 0 {
        return Err(Error::new("a market is its number"));
    }
    let (data, block) = read(query::open(id, BOOK_ROWS)).await?;
    opened(id, &data, &block).await
}

/// `open`'s answer (the market and both sides of its book, of one block)
/// taken and, from here on, followed.
async fn opened(id: u64, data: &Value, block: &Option<stamp::Stamp>) -> Result<Market> {
    let (market, taken) = take_open(id, data, block).await?;
    if !taken {
        return Ok(market);
    }
    let follow = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let another = s.market != id || !s.live;
        s.market = id;
        s.block = number(block);
        if another {
            s.epoch += 1;
            s.live = false;
            // Another subscription: events may be missed between the two.
            own::OWN.with(|o| o.borrow_mut().held = false);
        }
        another.then_some(s.epoch)
    });
    emit().market_changed(id);
    emit().book_changed(id);
    // From here on the market is followed: one subscription for the
    // market that is open, replaced when another is opened.
    if let Some(epoch) = follow {
        pcp::spawn(live::keep_following(id, epoch));
    }
    Ok(market)
}

/// A page of rows that are held in order, forward only: the cursor of a
/// row is `cursor(row)`.
fn forward<T: Clone>(
    rows: &[T],
    page: &Page,
    more_beyond: bool,
    cursor: impl Fn(&T) -> String,
) -> Result<Connection<T>> {
    let (size, from_front) = page.size()?;
    if !from_front || page.before.is_some() {
        return Err(Error::new(
            "this list is read from its start: give `first` (and `after`)",
        ));
    }
    let start = match page.after.as_deref().filter(|c| !c.is_empty()) {
        Some(after) => rows
            .iter()
            .position(|row| cursor(row) == after)
            .map(|at| at + 1)
            .ok_or_else(|| Error::new("not a cursor of this list"))?,
        None => 0,
    };
    let taken: Vec<&T> = rows[start..].iter().take(size).collect();
    let edges: Vec<Edge<T>> = taken
        .iter()
        .map(|row| Edge {
            node: (*row).clone(),
            cursor: cursor(row),
        })
        .collect();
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
        return Err(Error::new(
            "this list is read from its start: give `first` (and `after`)",
        ));
    }
    Ok((size as u32, page.after.clone().filter(|c| !c.is_empty())))
}

/// A page of a list the node pages, as a connection of what `node` makes
/// of each row.
fn connection_of<T>(
    connection: &Value,
    block: u32,
    had_after: bool,
    mut node: impl FnMut(&Value) -> Option<T>,
) -> Connection<T> {
    let rows = query::rows(connection);
    let edges: Vec<Edge<T>> = rows
        .rows
        .iter()
        .filter_map(|(cursor, value)| {
            Some(Edge {
                node: node(value)?,
                cursor: cursor.to_string(),
            })
        })
        .collect();
    Connection {
        page_info: PageInfo {
            has_next_page: rows.more,
            has_previous_page: rows.more_before || had_after,
            start_cursor: rows
                .rows
                .first()
                .map_or(String::new(), |(c, _)| c.to_string()),
            end_cursor: rows
                .rows
                .last()
                .map_or(String::new(), |(c, _)| c.to_string()),
        },
        edges,
        block,
    }
}

pub(crate) fn signed_in() -> Result<String> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(
            kind::NOT_SIGNED_IN,
            "sign in to see what is yours",
        ));
    }
    Ok(user)
}

/// The user's own lists are for this app's own view.
pub(crate) fn own_view() -> Result<String> {
    if !own_caller() {
        return Err(Error::new(
            "a user's positions are shown by the exchange's own view",
        ));
    }
    signed_in()
}

/// The caller is this app's own view, with no other app in the chain of
/// calls: the only caller that is told anything of the user's (who they
/// are, what they hold, what a ticket would be for THEM).
fn own_caller() -> bool {
    host::origin() == host::service() && pcp::envelope::is_view(&host::sender())
}

/// The user's lists as held and kept by events: read first where they
/// are not. False where they cannot be held (no market is followed, or
/// the client's reads say no block): the lists are then pages read from
/// the node.
async fn held_lists(user: &str) -> Result<bool> {
    for _ in 0..3 {
        if !STATE.with(|s| s.borrow().live) {
            return Ok(false);
        }
        let (ready, seen) = own::OWN.with(|o| {
            let o = o.borrow();
            (o.held && !o.stale, o.seen)
        });
        if ready {
            return Ok(true);
        }
        let (data, block) = read(query::own_all(user, own::HELD_ROWS).map_err(failed)?).await?;
        let block = number(&block);
        // An event that came while the read was on its way is not in it
        // for certain: asked again (at that event's block or later).
        let taken = own::OWN.with(|o| {
            let mut o = o.borrow_mut();
            if o.seen != seen || block == 0 || !STATE.with(|s| s.borrow().live) {
                o.held = false;
                return false;
            }
            o.take(&data, block);
            true
        });
        if taken {
            return Ok(true);
        }
        if block == 0 {
            return Ok(false);
        }
    }
    Ok(false)
}

/// One of the user's lists from what is held, where it is: a page of its
/// rows, of one market or of all.
async fn held_list<T: Clone>(
    kind: usize,
    market: u64,
    page: &Page,
    rows: impl Fn(&own::Own, &std::collections::BTreeMap<u64, Market>) -> Option<Vec<(String, T)>>,
    market_of_row: impl Fn(&T) -> u64,
) -> Result<Option<Connection<T>>> {
    let user = own_view()?;
    if !held_lists(&user).await? || !own::OWN.with(|o| o.borrow().whole[kind]) {
        return Ok(None);
    }
    let named = own::OWN.with(|o| o.borrow().markets(kind));
    let markets = markets_of(named.into_iter()).await?;
    let (found, block) = own::OWN.with(|o| {
        let mut o = o.borrow_mut();
        let found = rows(&o, &markets);
        if found.is_none() {
            // A row whose figures are not all held: read again.
            o.stale = true;
        }
        (found, o.as_of)
    });
    let Some(found) = found else { return Ok(None) };
    let found: Vec<(String, T)> = found
        .into_iter()
        .filter(|(_, row)| market == 0 || market_of_row(row) == market)
        .collect();
    let page = forward(&found, page, false, |row| row.0.clone())?;
    Ok(Some(Connection {
        page_info: page.page_info,
        edges: page
            .edges
            .into_iter()
            .map(|e| Edge {
                node: e.node.1,
                cursor: e.cursor,
            })
            .collect(),
        block,
    }))
}

thread_local! {
    /// Tokens' details that were read: a token's precision does not change.
    static TOKENS: RefCell<std::collections::BTreeMap<u32, Token>> = RefCell::new(Default::default());
}

pub(crate) async fn token_of(id: u32) -> Result<Option<Token>> {
    if let Some(token) = TOKENS.with(|t| t.borrow().get(&id).cloned()) {
        return Ok(Some(token));
    }
    let (data, _) = read(query::token(id)).await?;
    let token = data["token"]
        .is_object()
        .then(|| query::token_of(&data["token"]));
    if let Some(token) = &token {
        TOKENS.with(|t| t.borrow_mut().insert(id, token.clone()));
    }
    Ok(token)
}

/// What a ticket is read against, gathered: the market, the tokens it
/// names, the trading balance it would spend from, the user's stops.
struct Gathered {
    market: Option<Market>,
    token: Option<Token>,
    other: Option<Token>,
    available: Option<u128>,
    joins_a_stop: bool,
    gate: Option<act::Gate>,
    wallet: Option<u128>,
}

/// A draft with the tokens it names as numbers: what was typed is read
/// where no number was given.
fn named(draft: &Draft) -> std::result::Result<Draft, String> {
    let mut draft = draft.clone();
    if draft.token == 0 && !draft.token_text.trim().is_empty() {
        draft.token = logic::typed_number(&draft.token_text, "token", u32::MAX as u64)? as u32;
    }
    if draft.other == 0 && !draft.other_text.trim().is_empty() {
        draft.other = logic::typed_number(&draft.other_text, "token", u32::MAX as u64)? as u32;
    }
    Ok(draft)
}

async fn gather(draft: &Draft) -> Result<Gathered> {
    let market = if draft.market > 0 {
        Some(market_of(draft.market).await?)
    } else {
        None
    };
    let (mut token, mut other) = (None, None);
    match draft.kind.as_str() {
        "create_market" => {
            token = if draft.token > 0 {
                token_of(draft.token).await?
            } else {
                None
            };
            other = if draft.other > 0 {
                token_of(draft.other).await?
            } else {
                None
            };
        }
        "deposit" | "withdraw" => {
            token = if draft.token > 0 {
                token_of(draft.token).await?
            } else {
                None
            }
        }
        _ => {}
    }
    // The balance a ticket spends from, where somebody is signed in: what
    // is held of it, or one read (it is then kept by events).
    let spent = ticket::spends(draft, market.as_ref())
        .cloned()
        .or(if draft.kind == "withdraw" {
            token.clone()
        } else {
            None
        });
    // A ticket of a token whose terms the user has not accepted is not
    // read any further: it is the terms' link.
    let gate = act::gate(&draft.kind, market.as_ref(), token.as_ref(), other.as_ref()).await;
    let held_back = gate
        .as_ref()
        .is_some_and(|g| matches!(g.seen, grant::Seen::NotAccepted | grant::Seen::Rejected));
    let mut available = None;
    if let (Some(spent), Ok(_), false) = (&spent, own_view(), held_back) {
        available = match Table::<Balance>::new().get(&spent.id).await? {
            Some(held) => Some(held.held as u128),
            None => act::funds(vec![spent.id])
                .await
                .ok()
                .and_then(|found| found.first().map(|f| f.held as u128)),
        };
    }
    // Whether the user already has a stop there changes the minimum: it is
    // the user's position, so it is looked at for this app's own view
    // only. To any other caller a ticket is read as for somebody with no
    // position and no balance: what it answers says nothing of the user
    // (asked a stop at each trigger, another app would otherwise learn
    // where the user's stops are, one answer at a time).
    let joins_a_stop = match (&market, draft.kind.as_str()) {
        (Some(m), "stop") if own_caller() => {
            let trigger = if draft.ticks > 0 {
                Some(draft.ticks)
            } else {
                ticket::price_ticks(&draft.price, m).ok()
            };
            trigger.is_some_and(|trigger| {
                own::OWN.with(|o| o.borrow().joins_a_stop(m.id, !draft.side, trigger))
            })
        }
        _ => false,
    };
    // What the wallet holds of the token a deposit takes or an order
    // spends, where the user lets the exchange read it: for this app's own
    // view, on the device (`grant`).
    let wallet = match (
        own_view(),
        if draft.kind == "deposit" {
            token.as_ref()
        } else {
            spent.as_ref()
        },
    ) {
        (Ok(_), Some(of)) if !held_back && draft.kind != "withdraw" => {
            grant::balance(of.id).await.map(u128::from)
        }
        _ => None,
    };
    Ok(Gathered {
        market,
        token,
        other,
        available,
        joins_a_stop,
        gate,
        wallet,
    })
}

/// A page of markets as the node gave it, for this app's own view: the
/// user's markets first and each marked, WORKED OUT HERE from what the user
/// lets the exchange read (`grant::mark`). The node is asked nothing more.
async fn yours_first(mut page: Connection<Market>) -> Connection<Market> {
    if own_view().is_err() {
        return page;
    }
    let mut trading = std::collections::BTreeSet::new();
    for edge in &page.edges {
        for token in [edge.node.base.id, edge.node.quote.id] {
            if let Ok(Some(held)) = Table::<Balance>::new().get(&token).await {
                if held.held > 0 {
                    trading.insert(token);
                }
            }
        }
    }
    let mut markets: Vec<Market> = page.edges.iter().map(|e| e.node.clone()).collect();
    grant::mark(&mut markets, &|token| trading.contains(&token)).await;
    // (Each row keeps its own cursor: a row is still found by its market.)
    let cursors: std::collections::BTreeMap<u64, String> = page
        .edges
        .iter()
        .map(|e| (e.node.id, e.cursor.clone()))
        .collect();
    page.edges = markets
        .into_iter()
        .map(|node| pcp::Edge {
            cursor: cursors.get(&node.id).cloned().unwrap_or_default(),
            node,
        })
        .collect();
    page
}

impl Gathered {
    fn context(&self) -> ticket::Context<'_> {
        ticket::Context {
            market: self.market.as_ref(),
            available: self.available,
            token: self.token.as_ref(),
            other: self.other.as_ref(),
            joins_a_stop: self.joins_a_stop,
            gate: self.gate.as_ref().map(|g| (&g.token, g.seen)),
            wallet: self.wallet,
        }
    }
}

/// One of the user's own lists: a page from the node, each row with its
/// market's details.
async fn own_list<T>(
    list: &str,
    market: u64,
    page: &Page,
    row: impl Fn(&Market, &Value) -> T,
) -> Result<Connection<T>> {
    let user = own_view()?;
    let (first, after) = reach(page)?;
    let text = query::own(
        list,
        &user,
        market,
        &Reach {
            first,
            after: after.as_deref(),
        },
    )
    .map_err(failed)?;
    let (data, block) = read(text).await?;
    let markets = markets_of(
        query::rows(&data[list])
            .rows
            .iter()
            .map(|(_, node)| query::num(&node["market"]) as u64),
    )
    .await?;
    Ok(connection_of(
        &data[list],
        number(&block),
        after.is_some(),
        |node| {
            markets
                .get(&(query::num(&node["market"]) as u64))
                .map(|market| row(market, node))
        },
    ))
}

impl ApiHandler for Exchange {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn access(&self) -> Result<api::Access> {
        own_view()?;
        Ok(grant::access().await)
    }
    async fn grant(&self) -> Result<api::Access> {
        own_view()?;
        // (`needs-user`: the user has not decided yet, in the wallet. It
        // is the view's answer as the wallet said it; nothing changed.)
        let access = grant::ask().await?;
        emit().access_changed();
        Ok(access)
    }
    async fn at(&self, origin: String) -> Result<()> {
        logic::set_origin(&origin);
        // (Tokens answered before were given the site and the path.)
        TOKENS.with(|t| t.borrow_mut().clear());
        Ok(())
    }

    async fn card(&self) -> Result<pcp::card::Card> {
        if !pcp::card::for_this_caller() {
            return Err(Error::new("a card is for the landing page"));
        }
        // From what is held: no request to the node for a card.
        let mut card = pcp::card::Card {
            title: "Exchange".to_string(),
            ..Default::default()
        };
        let market = STATE.with(|s| s.borrow().market);
        match Table::<Held>::new().get(&market).await? {
            Some(held) if market != 0 => {
                card.lines
                    .push(format!("{}  {}", held.market.pair, held.market.price));
                card.lines
                    .push(format!("as of block {}", held.market.block));
            }
            _ => card
                .lines
                .push("Order books, a relay and margin".to_string()),
        }
        Ok(card)
    }

    async fn summary(&self) -> Result<Summary> {
        let (market, block) = STATE.with(|s| {
            let s = s.borrow();
            (s.market, s.block)
        });
        // Who is signed in is said to this app's own view, and to no other
        // app that calls this plugin.
        let user = if own_caller() {
            host::user()
        } else {
            String::new()
        };
        Ok(Summary {
            user,
            market,
            block,
            live: STATE.with(|s| s.borrow().live),
        })
    }

    async fn markets(&self, page: Page) -> Result<Connection<Market>> {
        let (first, after) = reach(&page)?;
        let (data, block) = read(
            query::markets(&Reach {
                first,
                after: after.as_deref(),
            })
            .map_err(failed)?,
        )
        .await?;
        let mut found = Vec::new();
        for (_, node) in query::rows(&data["markets"]).rows {
            if let Some(market) = query::market_of(node, number(&block)) {
                found.push(keep(market, &block).await?);
            }
        }
        let mut found = found.into_iter();
        Ok(yours_first(connection_of(
            &data["markets"],
            number(&block),
            after.is_some(),
            |_| found.next(),
        ))
        .await)
    }

    async fn enter(&self, market: u64, page: Page) -> Result<api::Entered> {
        let (first, after) = reach(&page)?;
        if after.is_some() {
            return Err(Error::new(
                "a view enters at the list's start: give `first` only",
            ));
        }
        // Markets are numbered from 1 as they are made, and listed by
        // number: where there is any market, the first is 1.
        let wanted = if market == 0 { 1 } else { market };
        let (data, block) = read(query::enter(wanted, BOOK_ROWS, first)).await?;
        let mut found = Vec::new();
        for (_, node) in query::rows(&data["markets"]).rows {
            if let Some(market) = query::market_of(node, number(&block)) {
                found.push(keep(market, &block).await?);
            }
        }
        let mut found = found.into_iter();
        let markets = yours_first(connection_of(
            &data["markets"],
            number(&block),
            false,
            |_| found.next(),
        ))
        .await;
        let opened = if data["market"].is_object() {
            Some(opened(wanted, &data, &block).await?)
        } else {
            None
        };
        Ok(api::Entered { markets, opened })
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
        // The user asked: what is theirs is read again too.
        own::OWN.with(|o| o.borrow_mut().held = false);
        open_market(market).await
    }

    async fn book(&self, market: u64, bid: bool, page: Page) -> Result<Connection<Level>> {
        if STATE.with(|s| s.borrow().market) != market || market == 0 {
            return Err(Error::new(
                "open the market first: the plugin holds one market's book",
            ));
        }
        let details = market_of(market).await?;
        let (size, _) = page.size()?;
        // What the page needs past what is held is read from the node,
        // one query a call.
        let side = Table::<BookSide>::new()
            .get(&(bid as u8))
            .await?
            .unwrap_or_default();
        let mut held = logic::depth(&levels(bid).await?, &details, bid);
        let cursor = |level: &Level| level.price_ticks.to_string();
        let start = match page.after.as_deref().filter(|c| !c.is_empty()) {
            Some(after) => held
                .iter()
                .position(|level| cursor(level) == after)
                .map(|at| at + 1),
            None => Some(0),
        };
        if side.more && start.map_or(true, |start| start + size > held.len()) {
            let text = query::book(
                market,
                bid,
                &Reach {
                    first: BOOK_ROWS,
                    after: Some(&side.end),
                },
            )
            .map_err(failed)?;
            let (data, block) = read(text).await?;
            // The same side of the same market, still: another task may
            // have opened another one while this waited.
            let now = Table::<BookSide>::new()
                .get(&(bid as u8))
                .await?
                .unwrap_or_default();
            if now == side {
                // Rows read at a later block continue the list where it
                // was: the side is as of its first page until read again.
                put_side(
                    market,
                    bid,
                    side.rows,
                    &data["book"],
                    &side.stamp.clone().or(block),
                )
                .await?;
                held = logic::depth(&levels(bid).await?, &details, bid);
                emit().book_changed(market);
            }
        }
        let more = Table::<BookSide>::new()
            .get(&(bid as u8))
            .await?
            .is_some_and(|s| s.more);
        let block = Table::<BookSide>::new()
            .get(&(bid as u8))
            .await?
            .map_or(0, |s| number(&s.stamp));
        Ok(forward(&held, &page, more, cursor)?.at_block(block))
    }

    async fn trades(&self, market: u64, page: Page) -> Result<Connection<Trade>> {
        let details = market_of(market).await?;
        let (first, after) = reach(&page)?;
        let (data, block) = read(
            query::trades(
                market,
                &Reach {
                    first,
                    after: after.as_deref(),
                },
            )
            .map_err(failed)?,
        )
        .await?;
        Ok(connection_of(
            &data["trades"],
            number(&block),
            after.is_some(),
            |node| {
                Some(logic::trade(
                    query::num(&node["eventId"]) as u64,
                    node["sellBase"] == true,
                    query::num(&node["baseAmount"]),
                    query::num(&node["quoteAmount"]),
                    node["time"].as_str().unwrap_or(""),
                    node["kind"].as_str().unwrap_or(""),
                    &details,
                ))
            },
        ))
    }

    async fn candles(&self, market: u64, interval: u32, page: Page) -> Result<Connection<Candle>> {
        if !api::INTERVALS.contains(&interval) {
            return Err(Error::new("a bar is 5, 15, 60, 3600 or 86400 seconds"));
        }
        // In the order of time, read from the newest: `last` rows before
        // `before`. The node's list runs the other way (newest first).
        let (size, from_front) = page.size()?;
        if from_front || page.after.is_some() {
            return Err(Error::new(
                "bars are read from the newest: give `last` (and `before`)",
            ));
        }
        let details = market_of(market).await?;
        let before = page.before.clone().filter(|c| !c.is_empty());
        let text = query::candles(
            market,
            interval,
            &Reach {
                first: size as u32,
                after: before.as_deref(),
            },
        )
        .map_err(failed)?;
        let (data, block) = read(text).await?;
        let rows = query::rows(&data["candles"]);
        let bars = logic::candles(
            rows.rows
                .iter()
                .map(|(_, node)| query::candle_of(node))
                .collect(),
            interval,
            &details,
        )
        .map_err(failed)?;
        // A bar's cursor is the node's for it: found again by its time.
        let cursor_of = |time: u64| {
            rows.rows
                .iter()
                .find(|(_, node)| query::num(&node["time"]) as u64 == time)
                .map_or(String::new(), |(c, _)| c.to_string())
        };
        let edges: Vec<Edge<Candle>> = bars
            .into_iter()
            .map(|bar| Edge {
                cursor: cursor_of(bar.time),
                node: bar,
            })
            .collect();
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
        token_of(id).await
    }

    async fn orders(&self, market: u64, page: Page) -> Result<Connection<Order>> {
        if let Some(held) = held_list(
            0,
            market,
            &page,
            |own, markets| own.order_rows(markets),
            |row| row.market,
        )
        .await?
        {
            return Ok(held);
        }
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
        if let Some(held) = held_list(
            1,
            0,
            &page,
            |own, markets| Some(own.stop_rows(markets)),
            |row| row.market,
        )
        .await?
        {
            return Ok(held);
        }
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
        if let Some(held) = held_list(
            2,
            market,
            &page,
            |own, markets| Some(own.loan_rows(markets)),
            |row| row.market,
        )
        .await?
        {
            return Ok(held);
        }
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
        if let Some(held) = held_list(
            3,
            market,
            &page,
            |own, markets| Some(own.lender_rows(markets)),
            |row| row.market,
        )
        .await?
        {
            return Ok(held);
        }
        own_list("lenders", market, &page, |market, node| {
            logic::lending(
                market,
                node["base"] == true,
                query::num(&node["shares"]) as u64,
            )
        })
        .await
    }

    async fn liquidity(&self, market: u64, page: Page) -> Result<Connection<Share>> {
        if let Some(held) = held_list(
            4,
            market,
            &page,
            |own, markets| Some(own.liquidity_rows(markets)),
            |row| row.market,
        )
        .await?
        {
            return Ok(held);
        }
        own_list("liquidity", market, &page, |market, node| {
            logic::liquidity(market, query::num(&node["shares"]) as u64)
        })
        .await
    }

    async fn funds(&self, tokens: Vec<u32>) -> Result<Vec<Funds>> {
        act::funds(tokens).await
    }
    async fn wallet_balance(&self, token: u32) -> Result<WalletBalance> {
        act::wallet_balance(token).await
    }
    async fn wallet_tokens(&self) -> Result<Vec<Token>> {
        own_view()?;
        let mut found = Vec::new();
        for id in grant::held(act::MAX_FUNDS).await {
            if let Some(token) = token_of(id).await? {
                found.push(token);
            }
        }
        Ok(found)
    }
    async fn deposit(&self, token: u32, amount: u64, memo: String) -> Result<Receipt> {
        act::deposit(token, amount, memo).await
    }
    async fn withdraw(&self, token: u32, amount: u64, memo: String) -> Result<Receipt> {
        act::withdraw(token, amount, memo).await
    }
    async fn create_market(
        &self,
        base: u32,
        quote: u32,
        base_amount: u64,
        quote_amount: u64,
        base_lot: u64,
        quote_tick: u64,
    ) -> Result<Receipt> {
        act::one(
            "create",
            psio::to_pssz(&(base, quote, base_amount, quote_amount, base_lot, quote_tick)),
        )
        .await
    }
    async fn trade(
        &self,
        market: u64,
        sell_base: bool,
        amount: u64,
        min_output: u64,
        max_events: u32,
    ) -> Result<Receipt> {
        act::in_market(
            market_of(market).await.ok().as_ref(),
            "trade",
            psio::to_pssz(&(market, sell_base, amount, min_output, max_events)),
        )
        .await
    }
    async fn limit(&self, market: u64, bid: bool, price: u64, amount: u64) -> Result<Receipt> {
        act::in_market(
            market_of(market).await.ok().as_ref(),
            "limit",
            psio::to_pssz(&(market, bid, price, amount)),
        )
        .await
    }
    async fn cancel(&self, market: u64, bid: bool, price: u64) -> Result<Receipt> {
        act::in_market(
            market_of(market).await.ok().as_ref(),
            "cancel",
            psio::to_pssz(&(market, bid, price)),
        )
        .await
    }
    async fn settle(&self, market: u64, bid: bool, price: u64) -> Result<Receipt> {
        act::in_market(
            market_of(market).await.ok().as_ref(),
            "settle",
            psio::to_pssz(&(market, bid, price)),
        )
        .await
    }
    async fn stop(
        &self,
        market: u64,
        sell_base: bool,
        trigger: u64,
        amount: u64,
    ) -> Result<Receipt> {
        act::in_market(
            market_of(market).await.ok().as_ref(),
            "stop",
            psio::to_pssz(&(market, sell_base, trigger, amount)),
        )
        .await
    }
    async fn cancel_stop(&self, generation: u64) -> Result<Receipt> {
        act::one("cancelstop", psio::to_pssz(&(generation,))).await
    }
    async fn claim_stop(&self, generation: u64) -> Result<Receipt> {
        act::one("claimstop", psio::to_pssz(&(generation,))).await
    }
    async fn borrow(&self, market: u64, long: bool, price: u64, units: u64) -> Result<Receipt> {
        act::in_market(
            market_of(market).await.ok().as_ref(),
            "borrow",
            psio::to_pssz(&(market, long, price, units)),
        )
        .await
    }
    async fn repay(&self, market: u64, long: bool, price: u64, units: u64) -> Result<Receipt> {
        act::in_market(
            market_of(market).await.ok().as_ref(),
            "repay",
            psio::to_pssz(&(market, long, price, units)),
        )
        .await
    }
    async fn claim(&self, market: u64, long: bool, price: u64) -> Result<Receipt> {
        act::in_market(
            market_of(market).await.ok().as_ref(),
            "claim",
            psio::to_pssz(&(market, long, price)),
        )
        .await
    }
    async fn lend(&self, market: u64, base: bool, amount: u64) -> Result<Receipt> {
        act::in_market(
            market_of(market).await.ok().as_ref(),
            "lend",
            psio::to_pssz(&(market, base, amount)),
        )
        .await
    }
    async fn unlend(&self, market: u64, base: bool, shares: u64) -> Result<Receipt> {
        act::in_market(
            market_of(market).await.ok().as_ref(),
            "unlend",
            psio::to_pssz(&(market, base, shares)),
        )
        .await
    }
    async fn add_liquidity(&self, market: u64, shares: u64) -> Result<Receipt> {
        act::in_market(
            market_of(market).await.ok().as_ref(),
            "addliq",
            psio::to_pssz(&(market, shares)),
        )
        .await
    }
    async fn remove_liquidity(&self, market: u64, shares: u64) -> Result<Receipt> {
        act::in_market(
            market_of(market).await.ok().as_ref(),
            "remliq",
            psio::to_pssz(&(market, shares)),
        )
        .await
    }
    async fn liquidate(&self, market: u64, max_events: u32) -> Result<Receipt> {
        act::in_market(
            market_of(market).await.ok().as_ref(),
            "liquidate",
            psio::to_pssz(&(market, max_events)),
        )
        .await
    }
    async fn renew(&self, market: u64) -> Result<Receipt> {
        act::in_market(
            market_of(market).await.ok().as_ref(),
            "renew",
            psio::to_pssz(&(market,)),
        )
        .await
    }
    async fn process(&self, market: u64) -> Result<Receipt> {
        act::in_market(
            market_of(market).await.ok().as_ref(),
            "process",
            psio::to_pssz(&(market,)),
        )
        .await
    }
    async fn estimate(&self, draft: Draft) -> Result<Estimate> {
        let draft = match named(&draft) {
            Ok(draft) => draft,
            Err(problem) => {
                return Ok(Estimate {
                    problem,
                    action: ticket::action(&draft, None),
                    ..Estimate::default()
                })
            }
        };
        let gathered = gather(&draft).await?;
        Ok(ticket::estimate(&draft, &gathered.context()))
    }
    async fn place(&self, draft: Draft) -> Result<Receipt> {
        own_view()?;
        let draft = named(&draft).map_err(Error::new)?;
        let gathered = gather(&draft).await?;
        let plan = ticket::plan(&draft, &gathered.context()).map_err(Error::new)?;
        let mut receipt = match plan.send {
            ticket::Send::Action(method, args) => {
                act::in_market(gathered.market.as_ref(), method, args).await
            }
            ticket::Send::Deposit { token, units } => {
                act::deposit(token, units, String::new()).await
            }
            ticket::Send::Withdraw { token, units } => {
                act::withdraw(token, units, String::new()).await
            }
        }?;
        // The receipt names what the ticket's button said.
        receipt.text = logic::receipt_text(&plan.action, receipt.block) + &receipt.note;
        act::sent(&receipt.text, &receipt.id).await;
        Ok(receipt)
    }
    async fn form(&self, draft: Draft) -> Result<api::Form> {
        // What was typed for a token that is no number is the estimate's to refuse.
        let draft = named(&draft).unwrap_or(draft);
        // A ticket of no market, or of a market or token there is not: its
        // layout all the same (the estimate says what is wrong).
        let market = if draft.market > 0 {
            market_of(draft.market).await.ok()
        } else {
            None
        };
        let (mut token, mut other) = (None, None);
        if matches!(
            draft.kind.as_str(),
            "create_market" | "deposit" | "withdraw"
        ) {
            let (base, quote) = match (&market, draft.kind.as_str()) {
                (Some(m), "create_market") => (
                    if draft.token > 0 {
                        draft.token
                    } else {
                        m.base.id
                    },
                    if draft.other > 0 {
                        draft.other
                    } else {
                        m.quote.id
                    },
                ),
                (Some(m), _) => (
                    if draft.token > 0 {
                        draft.token
                    } else {
                        m.quote.id
                    },
                    0,
                ),
                (None, _) => (draft.token, draft.other),
            };
            token = if base > 0 {
                token_of(base).await.ok().flatten()
            } else {
                None
            };
            other = if quote > 0 {
                token_of(quote).await.ok().flatten()
            } else {
                None
            };
        }
        let gate = act::gate(&draft.kind, market.as_ref(), token.as_ref(), other.as_ref()).await;
        let wallet = match (own_view(), draft.kind.as_str(), &token) {
            (Ok(_), "deposit", Some(of)) => grant::balance(of.id).await.map(u128::from),
            _ => None,
        };
        let context = ticket::Context {
            market: market.as_ref(),
            token: token.as_ref(),
            other: other.as_ref(),
            gate: gate.as_ref().map(|g| (&g.token, g.seen)),
            wallet,
            ..Default::default()
        };
        // Whether somebody is signed in is said to this app's own view only.
        Ok(ticket::form(
            &draft,
            &context,
            !own_caller() || !host::user().is_empty(),
        ))
    }
    async fn market_typed(&self, market: String) -> Result<Market> {
        market_of(logic::typed_number(&market, "market", u64::MAX).map_err(Error::new)?).await
    }
    async fn token_typed(&self, id: String) -> Result<Token> {
        let id = logic::typed_number(&id, "token", u32::MAX as u64).map_err(Error::new)? as u32;
        token_of(id)
            .await?
            .ok_or_else(|| Error::new(format!("There is no token with the number {id}.")))
    }
    async fn settle_all(&self, cursor: String) -> Result<Settled> {
        act::settle_all(cursor).await
    }
    async fn reserved(&self, market: u64) -> Result<Vec<api::Reserved>> {
        own_view()?;
        let details = market_of(market).await?;
        let page = || Page::first(pcp::page::MAX_PAGE);
        let (orders, stops, loans) = (
            self.orders(market, page()).await?,
            self.stops(page()).await?,
            self.loans(market, page()).await?,
        );
        let more = orders.page_info.has_next_page
            || stops.page_info.has_next_page
            || loans.page_info.has_next_page;
        let rows = orders
            .edges
            .iter()
            .map(|e| (e.node.reserved_token, e.node.reserved))
            .chain(
                stops
                    .edges
                    .iter()
                    .filter(|e| e.node.market == market)
                    .map(|e| (e.node.reserved_token, e.node.reserved)),
            )
            .chain(
                loans
                    .edges
                    .iter()
                    .map(|e| (e.node.reserved_token, e.node.reserved)),
            );
        Ok(logic::reserved(&details, rows, more))
    }
    async fn offered(&self, token: u32) -> Result<bool> {
        let (data, _) = read(query::token_offered(token)).await?;
        if !data["token"].is_object() {
            return Err(Error::new(format!("there is no token {token}")));
        }
        Ok(data["tokenOffered"] == true)
    }
    async fn offer(&self, token: u32) -> Result<Receipt> {
        let mut receipt = act::one("offer", psio::to_pssz(&(token,))).await?;
        let symbol = token_of(token)
            .await
            .ok()
            .flatten()
            .map_or("this token".to_string(), |t| t.symbol);
        receipt.text =
            logic::receipt_text(&format!("Have the exchange hold {symbol}"), receipt.block);
        act::sent(&receipt.text, &receipt.id).await;
        Ok(receipt)
    }
    async fn recent(&self, page: Page) -> Result<Connection<api::Sent>> {
        act::recent(page).await
    }

    async fn history(&self, market: u64, page: Page) -> Result<Connection<api::HistoryRow>> {
        let user = own_view()?;
        let (first, after) = reach(&page)?;
        let text = query::history(
            &user,
            market,
            &Reach {
                first,
                after: after.as_deref(),
            },
        )
        .map_err(failed)?;
        let (data, block) = read(text).await?;
        let markets = markets_of(
            query::rows(&data["history"])
                .rows
                .iter()
                .map(|(_, node)| query::num(&node["market"]) as u64),
        )
        .await?;
        Ok(connection_of(
            &data["history"],
            number(&block),
            after.is_some(),
            |node| {
                markets
                    .get(&(query::num(&node["market"]) as u64))
                    .map(|market| logic::history_row(market, &query::activity_of(node)))
            },
        ))
    }

    async fn account_kinds(&self) -> Result<Vec<api::AccountKind>> {
        Ok(logic::account_kinds())
    }

    async fn liveness(&self) -> Result<api::Liveness> {
        Ok(STATE.with(|s| {
            let s = s.borrow();
            let quiet_ms = if s.heard_ms == 0 {
                0
            } else {
                pcp::now_ms().saturating_sub(s.heard_ms)
            };
            api::Liveness {
                head: s.head,
                block: s.applied,
                quiet_ms,
                heard: if s.heard_ms == 0 {
                    String::new()
                } else {
                    logic::clock_of_ms(s.heard_ms)
                },
                state: logic::liveness_state(
                    s.market != 0 && !host::user().is_empty(),
                    s.head,
                    s.applied,
                    quiet_ms,
                )
                .to_string(),
                live: s.live,
                stall_ms: logic::STALL_MS,
                behind_blocks: logic::BEHIND_BLOCKS,
                text: String::new(),
            }
        }))
        .map(|mut l: api::Liveness| {
            l.text = logic::liveness_text(&l.state, l.head, l.block, &l.heard, l.live);
            l
        })
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag, api::events::api::Tag],
    tables: [Held, BookLevel, BookSide, Balance, act::SentRow],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Exchange, &m.method, &m.body).await
    },
}
