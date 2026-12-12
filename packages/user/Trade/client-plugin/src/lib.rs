//! The trade app's client plugin: see the interface (`trade-client-api`).
//!
//! It speaks ONLY the text's queries (section 4, Amendment 2 W2), its
//! events (section 5, W3) and its actions (W1), so that it works
//! unchanged against either build of the service.
//!
//! WHICH REQUEST CARRIES WHAT (public and personal are never mixed):
//! - PUBLIC, the subscription: `public { markets }`, once when the plugin
//!   starts and once more whenever the stream had to be opened again.
//!   The service's events follow it.
//! - PUBLIC, when a market is opened: `public { market levels(bids)
//!   trades }` and `public { levels(asks) }`, once each. More depth: one
//!   `public { levels(after) }` for each press.
//! - PERSONAL, only with a user signed in, when a market is opened:
//!   `me(user) { balances poolShares orders(market) }`, once. More
//!   orders or the history: one request for each press.
//! - PUBLIC, when the price chart is shown or its interval changed:
//!   `public { candles trades }`, once; older candles one
//!   `public { candles(after) }` for each page the chart is moved back;
//!   and the view asks the newest two again shortly after an interval's
//!   boundary if a trade came in it (SPEC-PROBLEMS P18).
//! After those nothing is asked again: every later change comes by an
//! event and is put over the row it names.

pub use trade_client_api as api;

pub mod fold;
pub mod math;
pub mod query;
pub mod wire;

use api::{events, ApiHandler, Candles, Entered, History, Mine, MoreLevels, MoreOrders, Receipt, Spreads, TokenInfo, Waiting, Wallet};
use fold::{Side, State};
use psibase::AccountNumber;
use psibase_client_plugin::{self as pcp, envelope, host, kind, Error, Notify, Remote, Result};
use psio::{PsszPack, PsszUnpack};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::BTreeMap;

/// The type of the SET-ASIDE a deposit is taken from (Amendment 3, T1):
/// {trustee: the user, beneficiary: trade, kind 16, no tag}.
pub const KIND_DEPOSIT: u8 = 16;
/// The type of the address a transfer waits at until its receiver accepts it (T4).
pub const KIND_WAITING: u8 = 1;
const WALLET: &str = "tokens";
/// The most levels of a side and the most orders that are held.
const MOST_LEVELS: usize = 1000;
const MOST_ORDERS: usize = 5000;
/// For a build that lists an account's orders one market at a time: the
/// most markets each of which is asked (one personal request each).
pub const MOST_MARKETS_ASKED: usize = 8;

/// A limit price, as the service's `take` takes it (W1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Price {
    pub m: u16,
    pub x: i8,
}

mod others {
    pub mod wallet {
        use psibase_client_plugin::interface;
        interface! {
            pub trait Wallet = "tokens" {
                fn token(id: u32) -> Option<tokens_client_api::TokenInfo>;
                fn balance_of_user(token: u32) -> tokens_client_api::OneBalance;
                fn sources_of_user(token: u32) -> Vec<tokens_client_api::Source>;
                fn request_read() -> String;
                fn balances_of_user(page: psibase_client_plugin::Page) -> psibase_client_plugin::Connection<tokens_client_api::UserBalance>;
                fn request_payment(tx: u64, token: u32, amount: String, from: tokens_client_api::Address, to: tokens_client_api::Address, memo: String, standing: Option<tokens_client_api::Limits>, back: String) -> bool;
            }
        }
    }
}

/// THE BLOCK'S TIME (Amendment 12, D3; SPEC-PROBLEMS P18). The host's
/// `subscribe` once more, read with a notice that has the block's `time`
/// behind the three fields every host gives: a host that says a block's
/// time (branch `claude/host-block-time`) says it on the block's own
/// notice of the HEAD subscription, in microseconds; from a host that
/// does not, the fourth field is absent and reads as none (PSSZ: a
/// trailing optional). Declared here, not taken from the host's crate, so
/// that this one plugin runs under either host.
pub mod head {
    use psibase_client_plugin::{host::Query, interface};
    use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

    #[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
    pub struct Notice {
        pub block: u32,
        pub answer: Option<Vec<u8>>,
        pub events: Vec<Vec<u8>>,
        /// Microseconds since 1970; none: the host did not say it.
        pub time: Option<i64>,
    }

    interface! {
        pub trait Head = "host" {
            fn subscribe(request: Query) -> Notice;
        }
    }

    /// A block's time in whole seconds, rounded down (D1's unit); none where the host said none.
    pub fn seconds(notice: &Notice) -> Option<u32> {
        notice.time.filter(|us| *us > 0).map(|us| (us / 1_000_000).min(u32::MAX as i64) as u32)
    }

    /// After this many block notices in a row with no time the host is taken to say none, and is not listened to.
    pub const SILENT: u32 = 3;
}

#[derive(Default)]
struct Session {
    started: bool,
    state: State,
    markets_loaded: bool,
    tokens: BTreeMap<u32, TokenInfo>,
}

thread_local! {
    static SESSION: RefCell<Session> = RefCell::new(Session::default());
}

fn with<T>(f: impl FnOnce(&mut Session) -> T) -> T {
    SESSION.with(|s| f(&mut s.borrow_mut()))
}

struct Trade;

fn emit() -> events::api::Proxy<Notify> {
    events::api::Proxy(Notify::views())
}

fn own_view_only() -> Result<()> {
    if host::origin() == host::service() && envelope::is_view(&host::sender()) {
        return Ok(());
    }
    Err(Error::new("this is for the Trade app's own view"))
}

fn signed_in() -> Result<String> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    Ok(user)
}

fn number_of(name: &str) -> u64 {
    AccountNumber::from_exact(name).map(|a| a.value).unwrap_or(0)
}

fn atoms(text: &str, what: &str) -> Result<u64> {
    text.trim().parse::<u64>().map_err(|_| Error::new(format!("{what} is not an amount")))
}

/// Atoms as the wallet writes an amount of a token.
pub fn decimal(units: u64, precision: u8) -> String {
    let digits = units.to_string();
    let p = precision as usize;
    if p == 0 {
        return digits;
    }
    let padded = format!("{digits:0>width$}", width = p + 1);
    let (whole, part) = padded.split_at(padded.len() - p);
    format!("{whole}.{part}")
}

/// A decimal amount as the wallet writes it ("12.3400") in the token's
/// smallest unit; none where it is no such amount.
pub fn units_of(text: &str, precision: u8) -> Option<u64> {
    let text = text.trim();
    let (whole, part) = text.split_once('.').unwrap_or((text, ""));
    if whole.is_empty() && part.is_empty() || part.len() > precision as usize || !whole.bytes().chain(part.bytes()).all(|b| b.is_ascii_digit()) {
        return None;
    }
    format!("{whole}{part:0<width$}", width = precision as usize).parse().ok()
}

/// A query of the service: its `data` and the block it was read at
/// (where the node did not say: the newest block an event named, which
/// the host asks every read to be at least of).
async fn read(text: String) -> Result<(Value, u32)> {
    let (body, block) = read_body(text).await?;
    Ok((query::data(&body)?, block))
}

/// The same, before the answer is looked into: what the node sent.
async fn read_body(text: String) -> Result<(Vec<u8>, u32)> {
    let (body, block) = match host::read(text.clone()).await {
        Ok(stamped) => (stamped.body, stamped.block.map(|b| b.number)),
        Err(e) if e.is_unknown_method() => (host::query(text).await?.into_bytes(), None),
        Err(e) => return Err(e),
    };
    let head = with(|s| s.state.head);
    Ok((body, block.unwrap_or(head)))
}

/// A query whose text asks a trade's or a history entry's `time` and
/// `block` (`make` makes the text anew each time): a build from before
/// Amendment 16 or 12 refuses the field, and is asked again with one
/// field less, until the first standard's fields alone are asked.
/// (`bad interval` is the standard's own refusal and is passed on.)
async fn read_entries(make: impl Fn() -> String) -> Result<(Value, u32)> {
    loop {
        let level = query::entry_level();
        match read(make()).await {
            Ok(read) => return Ok(read),
            Err(refused) if refused.to_string().contains("bad interval") => return Err(refused),
            Err(_) if query::lower_entries(level) => {}
            Err(refused) => return Err(refused),
        }
    }
}

fn put_markets(session: &mut Session, list: &Value, block: u32) {
    let (nodes, more, _) = query::connection(list);
    session.state.markets = nodes.into_iter().filter_map(query::market_of).map(|m| (m.id, m)).collect();
    session.state.more_markets = more;
    session.state.markets_as_of = block;
    session.markets_loaded = true;
}

fn side_of(list: &Value, block: u32) -> Side {
    let (nodes, more, cursor) = query::connection(list);
    Side { rows: nodes.into_iter().map(query::level_of).filter(|row| row.gen.r > 0).collect(), more, cursor, as_of: block, loaded: true }
}

/// How the tokens are written: the wallet's word, asked once for each.
///
/// NEVER FOR A VISITOR (`fold::asks_the_wallet`): the wallet's plugin reads
/// the token service's own host, which is not public; on a network that
/// lets nobody in unidentified the node answers that read "sign-in
/// required", and the client host then takes the whole session for ended
/// (every later call of the page fails "signed-out", and what it shows is
/// said to be stale). A visitor is shown the token's number, said as not
/// known; the public queries of the standard give a market's token ids
/// and nothing else of a token (SPEC-PROBLEMS P16, F2-PROPOSALS S6).
async fn learn(ids: &[u32]) -> Vec<TokenInfo> {
    let mut out = Vec::new();
    let visitor = !fold::asks_the_wallet(&host::user());
    for id in ids {
        if *id == 0 || out.iter().any(|t: &TokenInfo| t.id == *id) {
            continue;
        }
        if let Some(known) = with(|s| s.tokens.get(id).cloned()) {
            out.push(known);
            continue;
        }
        if visitor {
            out.push(fold::unknown_token(*id));
            continue;
        }
        let info = match others::wallet::wallet::Proxy(Remote::new(WALLET)).token(*id).await {
            Ok(Some(info)) => TokenInfo { id: *id, precision: info.precision, label: info.label(), known: true },
            _ => fold::unknown_token(*id),
        };
        if info.known {
            with(|s| s.tokens.insert(*id, info.clone()));
        }
        out.push(info);
    }
    out
}

/// Follows the service's events for as long as the instance lives.
async fn follow() -> Result<()> {
    loop {
        let mut heard = false;
        let mut updates = host::subscribe(query::markets());
        while let Some(update) = updates.next().await {
            let Ok(update) = update else { break };
            heard = true;
            if let Some(answer) = &update.answer {
                if let Ok(data) = query::data(answer) {
                    with(|s| {
                        put_markets(s, &data["public"]["markets"], update.block);
                        s.state.head = s.state.head.max(update.block);
                    });
                }
            }
            let service = with(|s| s.state.service);
            let events: Vec<wire::Event> = update.events.iter().filter_map(|body| wire::of_body(body, service)).collect();
            if events.len() != update.events.len() {
                not_read(&update.events, service);
            }
            let delta = with(|s| s.state.apply_message(update.block, &events));
            if !State::is_empty(&delta) {
                emit().block(delta);
            }
        }
        // What is held can no longer be continued: nothing is kept, the
        // views are told, and they ask again. Subscribed again at once:
        // the host holds the subscription until the node can be asked.
        let had = with(|s| {
            let had = s.state.market != 0 || s.state.own.loaded;
            let (service, user, head, collects) = (s.state.service, s.state.user, s.state.head, s.state.collects);
            s.state = State { service, user, head, collects, ..State::default() };
            s.markets_loaded = false;
            had
        });
        if had {
            emit().reset();
        }
        if !heard {
            let _ = host::sleep(2_000).await;
        }
    }
}

/// The chain's head, block after block, for the BLOCKS' TIMES: each one a
/// host says is passed to the views as a `block` with no rows
/// (`Delta::time`). A trade's event comes before its block's notice (the
/// node sends a transaction's events when it is applied); the view joins
/// the two by the block's number. Under a host that says no time this
/// ends after `head::SILENT` notices and costs nothing more.
async fn follow_head() -> Result<()> {
    loop {
        let mut notices = head::head::Proxy(pcp::Streaming::new(envelope::HOST)).subscribe(host::Query { content_type: host::HEAD.to_string(), body: Vec::new() });
        let (mut heard, mut silent, mut first) = (false, 0, true);
        while let Some(notice) = notices.next().await {
            let Ok(notice) = notice else { break };
            heard = true;
            // (The first reply is the head the host knows, at once: it never has a time.)
            if std::mem::replace(&mut first, false) {
                continue;
            }
            match head::seconds(&notice) {
                Some(time) => {
                    silent = 0;
                    emit().block(api::Delta { block: notice.block, time, ..api::Delta::default() });
                }
                None => {
                    silent += 1;
                    if silent >= head::SILENT {
                        return Ok(());
                    }
                }
            }
        }
        let _ = host::sleep(if heard { 1_000 } else { 5_000 }).await;
    }
}

/// Says, for the developer, each event of this service that is not one of
/// the standard's eight records: a service that emits another number or
/// packs another way keeps the page from following it, and this is the
/// only place that shows.
fn not_read(bodies: &[Vec<u8>], service: u64) {
    for body in bodies {
        if let Some((emitter, index, data)) = event_wire::unpack_body(body) {
            if emitter == service && wire::decode(index, data).is_none() {
                let hex: String = data.iter().take(48).map(|b| format!("{b:02x}")).collect();
                pcp::log(&format!("trade: an event that is not the standard's (Amendment 3 E1/E2, Amendment 6 I1): number {index}, {} bytes of data: {hex}", data.len()));
            }
        }
    }
}

fn start() {
    let first = with(|s| {
        if s.state.service == 0 {
            s.state.service = number_of(&host::service());
            s.state.user = number_of(&host::user());
        }
        !std::mem::replace(&mut s.started, true)
    });
    // (A visitor is not followed: the node tells a guest of blocks only, and the host refuses the
    // subscription "not-signed-in" each time it is asked. What a visitor sees is as of its read.)
    if first && fold::follows(&host::user()) {
        pcp::spawn(follow());
        pcp::spawn(follow_head());
    }
}

/// A transaction opened here with the WALLET's transfer in it: the
/// wallet's plugin decides whether the user must be asked, asks in its own
/// view, and adds its own action. Anything but its yes ends the
/// transaction: a decline in words, its `needs-user` as it said it.
async fn asked_of_the_wallet(token: u32, amount: String, from: tokens_client_api::Address, to: tokens_client_api::Address, back: String) -> Result<host::SharedTransaction> {
    let tx = host::open_transaction().await?;
    let asked = others::wallet::wallet::Proxy(Remote::new(WALLET).timeout(0)).request_payment(tx.handle(), token, amount, from, to, String::new(), None, back).await;
    match asked {
        Ok(true) => Ok(tx),
        Ok(false) => {
            tx.drop().await?;
            Err(Error::of(kind::DECLINED, "You declined it in your wallet. Nothing was moved."))
        }
        Err(error) => {
            tx.drop().await?;
            Err(error)
        }
    }
}

/// An action that needs tokens the user's balance here does not cover:
/// ONE transaction that first moves `deposits` (token, atoms; zeros are
/// left out) from the user's wallet into the set-aside {user, trade, 16},
/// each by the wallet's own plugin and its own action (it asks the user
/// in its own view where it must; until then this fails `needs-user`,
/// as the wallet said it, and nothing is sent), then deposits each, then
/// the action. All of it or nothing.
async fn funded(deposits: &[(u32, u64)], method: &'static str, data: Vec<u8>, back: String) -> Result<Receipt> {
    own_view_only()?;
    let user = signed_in()?;
    let deposits: Vec<(u32, u64)> = deposits.iter().copied().filter(|(_, units)| *units > 0).collect();
    let mut written = Vec::new();
    for (token, units) in &deposits {
        let Some(info) = learn(&[*token]).await.into_iter().find(|t| t.known) else {
            return Err(Error::new(format!("the wallet did not say how token {token} is written")));
        };
        written.push((info.label.clone(), decimal(*units, info.precision)));
    }
    let tx = host::open_transaction().await?;
    for ((token, _), (label, amount)) in deposits.iter().zip(&written) {
        let to = tokens_client_api::Address::held(user.clone(), host::service(), KIND_DEPOSIT);
        let asked = others::wallet::wallet::Proxy(Remote::new(WALLET).timeout(0)).request_payment(tx.handle(), *token, amount.clone(), tokens_client_api::Address::default(), to, String::new(), None, back.clone()).await;
        match asked {
            Ok(true) => {}
            Ok(false) => {
                tx.drop().await?;
                return Err(Error::of(kind::DECLINED, format!("You declined the transfer of {amount} {label} in your wallet. Nothing was moved.")));
            }
            Err(error) => {
                tx.drop().await?;
                return Err(error);
            }
        }
    }
    for (token, units) in &deposits {
        tx.add("deposit", psio::to_pssz(&(*token, *units))).await?;
    }
    tx.add(method, data).await?;
    let applied = tx.submit().await?;
    Ok(Receipt { block: applied.block.map_or(0, |b| b.number) })
}

/// One transaction of this service's actions.
async fn submit(actions: Vec<(&'static str, Vec<u8>)>) -> Result<Receipt> {
    let mut transaction = host::transaction();
    for (method, data) in actions {
        transaction.add(method, data);
    }
    let applied = transaction.submit().await?;
    Ok(Receipt { block: applied.block.map_or(0, |b| b.number) })
}

/// A transaction made from what is held of the account's orders (claims
/// in front of an action; the cancels of "cancel all"). What is held can
/// be a moment old in one way that matters: the same account settled an
/// order from another tab or device, and the event has not come yet; the
/// service then refuses that claim or cancel, and with it the whole
/// transaction. Then the orders are read again, the transaction is made
/// again and sent ONCE more; the views are told to read again too.
async fn submit_from_orders(make: impl Fn(&State) -> Vec<(&'static str, Vec<u8>)>, uses_orders: impl Fn(&State) -> bool) -> Result<Receipt> {
    let (actions, used) = with(|s| (make(&s.state), uses_orders(&s.state)));
    match submit(actions).await {
        Err(refused) if used && fold::stale_refusal(&refused.to_string()) => {
            let (user, market) = (host::user(), with(|s| s.state.own.market));
            read_mine(user, market).await?;
            let again = submit(with(|s| make(&s.state))).await;
            emit().reset();
            again
        }
        other => other,
    }
}

/// An action that spends tokens: with the claims in front that make the
/// one balance spendable (`fold::claims_for`), in one transaction.
async fn spend(method: &'static str, data: Vec<u8>, needs: Vec<fold::Need>) -> Result<Receipt> {
    own_view_only()?;
    signed_in()?;
    let front = |state: &State| -> Vec<(&'static str, Vec<u8>)> {
        let mut actions: Vec<(&'static str, Vec<u8>)> = state.claims_for(&needs).into_iter().map(|order| ("claim", psio::to_pssz(&(order,)))).collect();
        actions.push((method, data.clone()));
        actions
    };
    submit_from_orders(front, |state| !state.claims_for(&needs).is_empty()).await
}

/// One action of the service's, as one transaction of the user's.
async fn act(method: &str, data: Vec<u8>) -> Result<Receipt> {
    own_view_only()?;
    signed_in()?;
    let mut transaction = host::transaction();
    transaction.add(method, data);
    let applied = transaction.submit().await?;
    Ok(Receipt { block: applied.block.map_or(0, |b| b.number) })
}

/// The account's own rows, read and put over what was held: balances,
/// pool shares, and the orders of every market (a build with Amendment
/// 16, R1) or of `market` alone.
async fn read_mine(user: String, market: u32) -> Result<Mine> {
    // An order's `page` (Amendment 15, P9) and `open` (Amendment 7, G3) are asked, and with them the orders
    // of every market (Amendment 16, R1, told by R3's `activity`); a build from before any of them refuses
    // the field and is asked again without it (also when another call on its way was refused first and
    // turned the asking off). A build that ANSWERS `page` settles an account's orders by itself: nothing
    // is put in front of an action from then on (`State::collects`).
    let (mut all, mut paged, mut open) = (query::ALL_MARKETS.with(|a| a.get()), query::ORDER_PAGE.with(|p| p.get()), query::ORDER_OPEN.with(|o| o.get()));
    let (data, block) = loop {
        match read(query::own(&user, market)).await {
            Ok(read) => break read,
            // (Amendment 16 is built in the same change as 15: a build that has no `page` has neither. One
            // that names `activity` alone as what it lacks has 15 and not 16.)
            Err(refused) if all && (!paged || fold::lacks_only_activity(&refused.to_string())) => {
                query::ALL_MARKETS.with(|a| a.set(false));
                all = false;
            }
            Err(_) if paged => {
                query::ORDER_PAGE.with(|p| p.set(false));
                query::ALL_MARKETS.with(|a| a.set(false));
                (paged, all) = (false, false);
            }
            Err(_) if open => {
                query::ORDER_OPEN.with(|o| o.set(false));
                open = false;
            }
            Err(refused) => return Err(refused),
        }
    };
    // With every market's orders in one list: the pages after the first (an account has at most 256).
    let mut later = Vec::new();
    if all {
        let (_, mut more, mut cursor) = query::connection(&data["me"]["orders"]);
        while more && later.len() < 4 {
            let (page, _) = read(query::orders(&user, 0, &cursor)).await?;
            (_, more, cursor) = query::connection(&page["me"]["orders"]);
            later.push(page);
        }
    }
    with(|s| s.state.collects = paged);
    let me = &data["me"];
    let mut tokens = Vec::new();
    let mine = with(|s| {
        let state = &mut s.state;
        let (balances, _, _) = query::connection(&me["balances"]);
        let (shares, _, _) = query::connection(&me["poolShares"]);
        let (orders, more, cursor) = query::connection(&me["orders"]);
        let mut own = fold::Own { loaded: true, as_of: block, market, more_orders: more && !all, orders_cursor: cursor, all, ..fold::Own::default() };
        own.balances = balances.iter().map(|b| (query::n64(&b["token"]) as u32, query::n64(&b["amount"]))).collect();
        own.shares = shares.iter().map(|p| (query::n64(&p["market"]) as u32, query::n64(&p["shares"]))).collect();
        state.own = own;
        for order in orders {
            state.hold(query::order_of(order, market));
        }
        for page in &later {
            for order in query::connection(&page["me"]["orders"]).0 {
                state.hold(query::order_of(order, market));
            }
        }
        state.catch_up();
        tokens = state.own.balances.keys().copied().collect();
        // (The tokens of every market an order is in: a view names them.)
        for held in state.own.orders.values() {
            if let Some(row) = state.markets.get(&held.market) {
                tokens.extend([row.base, row.quote]);
            }
        }
        Mine {
            block: state.head.max(block),
            user: user.clone(),
            market,
            balances: state.own.balances.iter().map(|(token, amount)| api::Balance { token: *token, amount: amount.to_string() }).collect(),
            shares: state.own.shares.iter().map(|(market, shares)| api::Share { market: *market, shares: shares.to_string() }).collect(),
            orders: state.own.orders.values().map(|held| state.order_row(held)).collect(),
            more_orders: state.own.more_orders,
            tokens: Vec::new(),
            all_orders: all,
            collects: paged,
        }
    });
    Ok(Mine { tokens: learn(&tokens).await, ..mine })
}

impl ApiHandler for Trade {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        if host::sender() != envelope::HOST {
            return Err(Error::new("only the broker signs a plugin in"));
        }
        start();
        Ok(())
    }

    async fn enter(&self, market: u32) -> Result<Entered> {
        own_view_only()?;
        start();
        if !with(|s| s.markets_loaded) {
            let (data, block) = read(query::markets()).await?;
            with(|s| {
                if !s.markets_loaded {
                    put_markets(s, &data["public"]["markets"], block);
                }
            });
        }
        let id = with(|s| if market != 0 { market } else { s.state.markets.keys().next().copied().unwrap_or(0) });
        if id == 0 {
            return Ok(with(|s| Entered { block: s.state.head, markets: Vec::new(), ..Entered::default() }));
        }
        // (A build from before Amendment 16 or 12 has no `block` or `time` in a trade: asked again without.)
        let (first, block) = read_entries(|| query::market(id)).await?;
        let (second, asks_block) = read(query::levels(id, 1, "")).await?;
        let public = &first["public"];
        let Some(row) = query::market_of(&public["market"]) else {
            return Err(Error::new("there is no such market"));
        };
        let (base, quote) = (row.base, row.quote);
        let (nodes, _, _) = query::connection(&public["trades"]);
        let mut trades: Vec<api::Trade> = nodes.into_iter().map(query::trade_of).collect();
        let mut entered = with(|s| {
            let state = &mut s.state;
            if state.own.market != id {
                state.own = fold::Own::default();
            }
            state.market = id;
            state.market_as_of = block;
            state.markets.insert(id, row);
            state.book = [side_of(&public["levels"], block), side_of(&second["public"]["levels"], asks_block)];
            // What came while the answers were on their way.
            state.catch_up();
            let recent = state.recent_trades(id, block.saturating_sub(fold::INDEX_LAG));
            let newer = fold::joined(std::mem::take(&mut trades), recent, fold::same_trade);
            Entered {
                block: state.head.max(block).max(asks_block),
                markets: state.market_rows(),
                more_markets: state.more_markets,
                market: id,
                tokens: Vec::new(),
                bids: state.levels(0),
                more_bids: state.book[0].more,
                asks: state.levels(1),
                more_asks: state.book[1].more,
                trades: newer,
            }
        });
        entered.tokens = learn(&[base, quote]).await;
        Ok(entered)
    }

    async fn token(&self, id: u32) -> Result<TokenInfo> {
        own_view_only()?;
        learn(&[id]).await.into_iter().next().ok_or_else(|| Error::new("there is no token 0"))
    }

    async fn more_levels(&self, side: u8) -> Result<MoreLevels> {
        own_view_only()?;
        let side = side & 1;
        let (market, cursor, more, held) = with(|s| {
            let book = &s.state.book[side as usize];
            (s.state.market, book.cursor.clone(), book.more, book.rows.len())
        });
        if market == 0 || !more || held >= MOST_LEVELS {
            return Ok(MoreLevels::default());
        }
        let (data, _) = read(query::levels(market, side, &cursor)).await?;
        let page = side_of(&data["public"]["levels"], 0);
        Ok(with(|s| {
            if s.state.market != market || s.state.book[side as usize].cursor != cursor {
                return MoreLevels::default();
            }
            let from = s.state.book[side as usize].rows.len();
            let book = &mut s.state.book[side as usize];
            let last = book.rows.last().map(|row| row.key());
            // Past what is held only: a level that moved up meanwhile came by its event.
            book.rows.extend(page.rows.into_iter().filter(|row| last.is_none_or(|last| if side == 0 { row.key() < last } else { row.key() > last })));
            book.more = page.more;
            book.cursor = page.cursor;
            s.state.catch_up();
            let all = s.state.levels(side);
            MoreLevels { levels: all.into_iter().skip(from).collect(), more: s.state.book[side as usize].more }
        }))
    }

    async fn candles(&self, market: u32, interval: u32, first: u32, after: String) -> Result<Candles> {
        own_view_only()?;
        start();
        let newest = after.is_empty();
        let text = || query::candles(market, interval, first.clamp(1, 100), &after, newest);
        // (Only the newest page asks trades, and with them an entry's `time` and `block`.)
        let asked = if newest { read_entries(text).await } else { read(text()).await };
        let (data, block) = match asked {
            Ok(read) => read,
            // The standard's own refusal (an interval that is not one of the four).
            Err(refused) if refused.to_string().contains("bad interval") => return Err(refused),
            // Anything else: if the service answers its smallest public question it is there and has no
            // `candles` (a build from before Amendment 11), which is said as that and is no failure.
            Err(refused) => {
                return match read(query::probe(market)).await {
                    Ok((_, block)) => Ok(Candles { block, unavailable: true, ..Candles::default() }),
                    Err(_) => Err(refused),
                }
            }
        };
        let public = &data["public"];
        let (nodes, more, cursor) = query::connection(&public["candles"]);
        let rows: Vec<api::Candle> = nodes.into_iter().map(query::candle_of).collect();
        // The trades that came by events and that the index had not taken when it answered (it trails by a block).
        let pending = if newest {
            let (listed, _, _) = query::connection(&public["trades"]);
            let listed: Vec<api::Trade> = listed.into_iter().map(query::trade_of).collect();
            with(|s| {
                let recent = s.state.recent_trades(market, block.saturating_sub(fold::INDEX_LAG));
                (recent.len() - fold::within(&listed, &recent, fold::same_trade)) as u32
            })
        } else {
            0
        };
        Ok(Candles { block, rows, next: if more { cursor } else { String::new() }, pending, unavailable: false })
    }

    async fn mine(&self, market: u32) -> Result<Mine> {
        own_view_only()?;
        let user = signed_in()?;
        start();
        read_mine(user, market).await
    }

    async fn more_orders(&self) -> Result<MoreOrders> {
        own_view_only()?;
        let user = signed_in()?;
        let (market, cursor, more, held) = with(|s| (s.state.own.market, s.state.own.orders_cursor.clone(), s.state.own.more_orders, s.state.own.orders.len()));
        if !more || held >= MOST_ORDERS {
            return Ok(MoreOrders::default());
        }
        let (data, _) = read(query::orders(&user, market, &cursor)).await?;
        Ok(with(|s| {
            let state = &mut s.state;
            if state.own.market != market || state.own.orders_cursor != cursor {
                return MoreOrders::default();
            }
            let (orders, more, cursor) = query::connection(&data["me"]["orders"]);
            let mut ids = Vec::new();
            for order in orders {
                let held = query::order_of(order, market);
                if !state.own.orders.contains_key(&held.id) {
                    ids.push(held.id);
                    state.hold(held);
                }
            }
            state.own.more_orders = more;
            state.own.orders_cursor = cursor;
            state.catch_up();
            MoreOrders { orders: ids.iter().filter_map(|id| state.own.orders.get(id)).map(|held| state.order_row(held)).collect(), more, whole: state.own.all }
        }))
    }

    async fn other_orders(&self) -> Result<MoreOrders> {
        own_view_only()?;
        let user = signed_in()?;
        let (loaded, all, open, markets) = with(|s| (s.state.own.loaded, s.state.own.all, s.state.own.market, s.state.markets.keys().copied().collect::<Vec<u32>>()));
        if !loaded || all {
            return Ok(MoreOrders { whole: all, ..MoreOrders::default() });
        }
        let others: Vec<u32> = markets.into_iter().filter(|id| *id != open).collect();
        if others.len() > MOST_MARKETS_ASKED || with(|s| s.state.more_markets) {
            return Ok(MoreOrders::default());
        }
        let mut ids = Vec::new();
        let mut whole = true;
        for market in others {
            let (data, block) = read(query::orders(&user, market, "")).await?;
            with(|s| {
                let state = &mut s.state;
                if state.own.market != open || !state.own.loaded {
                    whole = false;
                    return;
                }
                let (orders, more, _) = query::connection(&data["me"]["orders"]);
                whole &= !more;
                for order in orders {
                    let held = query::order_of(order, market);
                    ids.push(held.id);
                    state.hold(held);
                }
                state.own.others.insert(market, block);
            });
        }
        let orders = with(|s| {
            let state = &mut s.state;
            if state.own.market != open || !state.own.loaded {
                return Vec::new();
            }
            state.own.all = whole;
            state.catch_up();
            ids.iter().filter_map(|id| state.own.orders.get(id)).map(|held| state.order_row(held)).collect()
        });
        let tokens: Vec<u32> = with(|s| orders.iter().filter_map(|o: &api::Order| s.state.markets.get(&o.market)).flat_map(|row| [row.base, row.quote]).collect());
        learn(&tokens).await;
        Ok(MoreOrders { orders, more: false, whole })
    }

    async fn spreads(&self) -> Result<Spreads> {
        own_view_only()?;
        start();
        let listed = |s: &Session, unavailable: bool| Spreads { block: s.state.head, markets: s.state.market_rows(), more_markets: s.state.more_markets, unavailable };
        if !query::BEST_PRICES.with(|b| b.get()) {
            return Ok(with(|s| listed(s, true)));
        }
        let (data, block) = match read(query::markets_with_best()).await {
            Ok(read) => read,
            // A build from before Amendment 16: if it answers its smallest public question it is there and
            // has no best prices, which is said as that and is no failure.
            Err(refused) => {
                return match read(query::probe(0)).await {
                    Ok(_) => {
                        query::BEST_PRICES.with(|b| b.set(false));
                        Ok(with(|s| listed(s, true)))
                    }
                    Err(_) => Err(refused),
                }
            }
        };
        Ok(with(|s| {
            let list = &data["public"]["markets"];
            // (Pools only where this answer is newer than what the events have brought.)
            if block >= s.state.head || !s.markets_loaded {
                put_markets(s, list, block);
            }
            let (nodes, _, _) = query::connection(list);
            for node in nodes {
                let best = |v: &Value| match query::best_of(v) {
                    (0, _) => fold::Best::Empty,
                    (m, x) => fold::Best::At(m, x),
                };
                s.state.best.insert(query::n64(&node["id"]) as u32, [best(&node["bestBid"]), best(&node["bestAsk"])]);
            }
            s.state.best_as_of = block;
            s.state.catch_up();
            Spreads { block: s.state.head.max(block), ..listed(s, false) }
        }))
    }

    async fn history(&self, market: u32, after: String) -> Result<History> {
        own_view_only()?;
        let user = signed_in()?;
        let (data, block) = read_entries(|| query::history(&user, market, &after)).await?;
        let (nodes, more, cursor) = query::connection(&data["me"]["history"]);
        let mut rows: Vec<api::Activity> = nodes.into_iter().map(query::activity_of).collect();
        if after.is_empty() {
            // The newest page: with what came by events and the index may not have yet.
            let recent = with(|s| s.state.recent_activity(Some(market), block.saturating_sub(fold::INDEX_LAG)));
            rows = fold::joined(rows, recent, fold::same_activity);
        }
        Ok(History { rows, next: if more { cursor } else { String::new() }, unavailable: false })
    }

    async fn activity(&self, after: String) -> Result<History> {
        own_view_only()?;
        let user = signed_in()?;
        if !query::ALL_MARKETS.with(|a| a.get()) {
            return Ok(History { unavailable: true, ..History::default() });
        }
        let (data, block) = match read_entries(|| query::activity(&user, &after)).await {
            Ok(read) => read,
            // A build from before Amendment 16 (the account's first read usually told already).
            Err(refused) => {
                return match read(query::probe(0)).await {
                    Ok(_) => {
                        query::ALL_MARKETS.with(|a| a.set(false));
                        Ok(History { unavailable: true, ..History::default() })
                    }
                    Err(_) => Err(refused),
                }
            }
        };
        let (nodes, more, cursor) = query::connection(&data["me"]["activity"]);
        let mut rows: Vec<api::Activity> = nodes.into_iter().map(query::activity_of).collect();
        if after.is_empty() {
            let recent = with(|s| s.state.recent_activity(None, block.saturating_sub(fold::INDEX_LAG)));
            rows = fold::joined(rows, recent, fold::same_activity);
        }
        Ok(History { rows, next: if more { cursor } else { String::new() }, unavailable: false })
    }

    async fn deposit(&self, token: u32, amount: String, back: String) -> Result<Receipt> {
        own_view_only()?;
        let user = signed_in()?;
        let units = atoms(&amount, "The amount")?;
        let Some(info) = learn(&[token]).await.into_iter().find(|t| t.known) else {
            return Err(Error::new("the wallet did not say how this token is written"));
        };
        // ONE transaction of two plugins: the wallet's plugin adds ITS
        // transfer (after the user allowed it there: until then it
        // answers `needs-user`, which goes to the view as the wallet said
        // it), then this plugin adds `trade.deposit`.
        let to = tokens_client_api::Address::held(user, host::service(), KIND_DEPOSIT);
        let tx = asked_of_the_wallet(token, decimal(units, info.precision), tokens_client_api::Address::default(), to, back).await?;
        tx.add("deposit", psio::to_pssz(&(token, units))).await?;
        let applied = tx.submit().await?;
        Ok(Receipt { block: applied.block.map_or(0, |b| b.number) })
    }

    async fn wallet(&self, token: u32) -> Result<Wallet> {
        own_view_only()?;
        signed_in()?;
        let service = host::service();
        let wallet = || others::wallet::wallet::Proxy(Remote::new(WALLET));
        let balance = match wallet().balance_of_user(token).await {
            Ok(balance) => balance.units,
            Err(refused) if refused.to_string().starts_with(&format!("{}: ", tokens_client_api::read::NOT_GRANTED)) => {
                return Ok(Wallet { token, state: "ask".into(), balance: "0".into(), waiting: Vec::new() });
            }
            Err(_) => return Ok(Wallet { token, state: "off".into(), balance: "0".into(), waiting: Vec::new() }),
        };
        // What trade's withdrawals left waiting for the user (T4): held by trade for them, type 1.
        let waiting = wallet().sources_of_user(token).await.unwrap_or_default().into_iter().filter(|s| s.from.trustee == service && s.from.kind == KIND_WAITING && s.units > 0).map(|s| Waiting { tag: s.from.tag, amount: s.units.to_string() }).collect();
        Ok(Wallet { token, state: "granted".into(), balance: balance.to_string(), waiting })
    }

    async fn grant_wallet(&self) -> Result<bool> {
        own_view_only()?;
        signed_in()?;
        Ok(others::wallet::wallet::Proxy(Remote::new(WALLET).timeout(0)).request_read().await? == tokens_client_api::read::GRANTED)
    }

    async fn collect(&self, token: u32, tag: String, amount: String, back: String) -> Result<Receipt> {
        own_view_only()?;
        let user = signed_in()?;
        let units = atoms(&amount, "The amount")?;
        let Some(info) = learn(&[token]).await.into_iter().find(|t| t.known) else {
            return Err(Error::new("the wallet did not say how this token is written"));
        };
        // The wallet's own transfer, out of what waits for the user into their balance. Nothing of trade's is added.
        let from = tokens_client_api::Address { trustee: host::service(), beneficiary: user.clone(), kind: KIND_WAITING, tag, name: String::new() };
        let tx = asked_of_the_wallet(token, decimal(units, info.precision), from, tokens_client_api::Address::held(user.clone(), user, 0), back).await?;
        let applied = tx.submit().await?;
        Ok(Receipt { block: applied.block.map_or(0, |b| b.number) })
    }

    async fn withdraw(&self, token: u32, amount: String) -> Result<Receipt> {
        let units = atoms(&amount, "The amount")?;
        spend("withdraw", psio::to_pssz(&(token, units)), vec![(token, Some(units))]).await
    }

    async fn create(&self, base: u32, quote: u32, x0: String, y0: String, deposit_base: String, deposit_quote: String, back: String) -> Result<Receipt> {
        let data = psio::to_pssz(&(base, quote, atoms(&x0, "The base amount")?, atoms(&y0, "The quote amount")?));
        let deposits = [(base, atoms(&deposit_base, "The deposit")?), (quote, atoms(&deposit_quote, "The deposit")?)];
        if deposits.iter().all(|(_, units)| *units == 0) {
            return act("create", data).await;
        }
        funded(&deposits, "create", data, back).await
    }

    async fn join(&self, market: u32, shares: String, deposit_base: String, deposit_quote: String, back: String) -> Result<Receipt> {
        let units = atoms(&shares, "The shares")?;
        let data = psio::to_pssz(&(market, units));
        let amounts = [atoms(&deposit_base, "The deposit")?, atoms(&deposit_quote, "The deposit")?];
        if amounts == [0, 0] {
            let needs = with(|s| s.state.join_needs(market, units)).map(|both| both.to_vec()).unwrap_or_default();
            return spend("join", data, needs).await;
        }
        let Some((base, quote)) = with(|s| s.state.markets.get(&market).map(|row| (row.base, row.quote))) else {
            return Err(Error::new("no market"));
        };
        funded(&[(base, amounts[0]), (quote, amounts[1])], "join", data, back).await
    }

    async fn holdings(&self) -> Result<api::Holdings> {
        own_view_only()?;
        signed_in()?;
        let wallet = || others::wallet::wallet::Proxy(Remote::new(WALLET));
        let page = match wallet().balances_of_user(pcp::Page::first(100)).await {
            Ok(page) => page,
            Err(refused) if refused.to_string().starts_with(&format!("{}: ", tokens_client_api::read::NOT_GRANTED)) => return Ok(api::Holdings { state: "ask".into(), ..api::Holdings::default() }),
            Err(_) => return Ok(api::Holdings { state: "off".into(), ..api::Holdings::default() }),
        };
        let mut rows = Vec::new();
        for edge in &page.edges {
            let balance = &edge.node;
            let Some(units) = units_of(&balance.balance, balance.precision) else { continue };
            if units == 0 {
                continue;
            }
            // (The wallet's word for the token: its label, and its issuer's name of it.)
            let info = wallet().token(balance.token_id).await.ok().flatten();
            let label = info.as_ref().map(|i| i.label()).unwrap_or_else(|| if balance.symbol.is_empty() { format!("Token {}", balance.token_id) } else { balance.symbol.to_uppercase() });
            if info.is_some() {
                with(|s| s.tokens.insert(balance.token_id, TokenInfo { id: balance.token_id, precision: balance.precision, label: label.clone(), known: true }));
            }
            rows.push(api::Holding { token: balance.token_id, precision: balance.precision, label, issuer_name: info.map(|i| i.issuer_name).unwrap_or_default(), wallet: units.to_string() });
        }
        Ok(api::Holdings { state: "granted".into(), rows, more: page.page_info.has_next_page })
    }

    async fn leave(&self, market: u32, shares: String) -> Result<Receipt> {
        act("leave", psio::to_pssz(&(market, atoms(&shares, "The shares")?))).await
    }

    async fn place(&self, market: u32, side: u8, m: u16, x: i8, amount: String) -> Result<Receipt> {
        let units = atoms(&amount, "The amount")?;
        // A bid offers quote, an ask base: exactly the amount.
        let token = with(|s| s.state.markets.get(&market).map(|row| if side & 1 == 0 { row.quote } else { row.base }));
        spend("place", psio::to_pssz(&(market, side, m, x, units)), token.map(|t| (t, Some(units))).into_iter().collect()).await
    }

    async fn cancel_all(&self, market: u32) -> Result<api::CancelledAll> {
        own_view_only()?;
        signed_in()?;
        let (ids, left) = with(|s| s.state.cancels(market));
        if ids.is_empty() {
            return Ok(api::CancelledAll::default());
        }
        // Amendment 15, P6: the service's own action, every order of the market (0: of every market) in one.
        if with(|s| s.state.collects) {
            let receipt = act("cancelAll", psio::to_pssz(&(market,))).await?;
            return Ok(api::CancelledAll { block: receipt.block, cancelled: ids.len() as u32 + left, left: 0 });
        }
        let make = move |state: &State| -> Vec<(&'static str, Vec<u8>)> { state.cancels(market).0.into_iter().map(|order| ("cancel", psio::to_pssz(&(order,)))).collect() };
        let receipt = submit_from_orders(make, |_| true).await?;
        // (How many are left is of what was held when it was sent: the cancels' own events take them away as they come.)
        Ok(api::CancelledAll { block: receipt.block, cancelled: ids.len() as u32, left })
    }

    async fn cancel(&self, order: u64) -> Result<Receipt> {
        act("cancel", psio::to_pssz(&(order,))).await
    }

    async fn claim(&self, order: u64) -> Result<Receipt> {
        act("claim", psio::to_pssz(&(order,))).await
    }

    async fn take(&self, market: u32, side: u8, amount: String, limit_m: u16, limit_x: i8, rest: bool) -> Result<Receipt> {
        let limit = (limit_m != 0).then_some(Price { m: limit_m, x: limit_x });
        let units = atoms(&amount, "The amount")?;
        // A sell spends the base amount (and its fee, a thousandth, in base); what a buy spends of quote is
        // the service's to work out: everything the orders would pay of it is brought in (at most 16 claims).
        let need = with(|s| s.state.markets.get(&market).map(|row| if side & 1 == 1 { (row.base, Some(units.saturating_add(units / 1000 + 1))) } else { (row.quote, None) }));
        spend("take", psio::to_pssz(&(market, side, units, limit, rest)), need.into_iter().collect()).await
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag, events::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move { api::api_dispatch(&Trade, &m.method, &m.body).await },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_notice_is_read_from_a_host_that_says_the_time_and_from_one_that_does_not() {
        // What a host of today packs: the three fields of `psibase_client_plugin::host::Update`.
        let old = psio::to_pssz(&host::Update { block: 7, answer: None, events: Vec::new() });
        let read: head::Notice = psio::from_pssz(&old).expect("a notice without a time is read");
        assert_eq!((read.block, read.time, head::seconds(&read)), (7, None, None));
        // What a host that says the time packs: the same with the time behind.
        let new = psio::to_pssz(&head::Notice { block: 8, answer: None, events: Vec::new(), time: Some(1_797_093_540_999_999) });
        let read: head::Notice = psio::from_pssz(&new).unwrap();
        assert_eq!(head::seconds(&read), Some(1_797_093_540), "whole seconds, rounded down");
        // And a plugin built before reads the new notice as it read the old.
        let before: host::Update = psio::from_pssz(&new).expect("the three fields are read from the longer notice");
        assert_eq!(before.block, 8);
    }

    #[test]
    fn the_schema_can_be_written() {
        assert!(!__schema().is_empty());
    }

    #[test]
    fn an_amount_the_wallet_wrote_is_read_back_in_the_smallest_unit() {
        assert_eq!(units_of("12.3456", 4), Some(123456));
        assert_eq!(units_of("0.0001", 4), Some(1));
        assert_eq!(units_of("7", 0), Some(7));
        assert_eq!(units_of("7", 4), Some(70000));
        assert_eq!(units_of("1.5", 4), Some(15000));
        assert_eq!(units_of("18446744073709.551615", 6), Some(u64::MAX));
        assert_eq!(units_of("18446744073709.551616", 6), None);
        assert_eq!(units_of("1.23456", 4), None);
        assert_eq!(units_of("", 4), None);
        assert_eq!(units_of("1,5", 4), None);
        for (units, precision) in [(0u64, 4u8), (1, 4), (123456, 4), (7, 0), (u64::MAX, 6)] {
            assert_eq!(units_of(&decimal(units, precision), precision), Some(units));
        }
    }

    #[test]
    fn an_amount_is_written_as_the_wallet_writes_it() {
        assert_eq!(decimal(1, 4), "0.0001");
        assert_eq!(decimal(123456, 4), "12.3456");
        assert_eq!(decimal(7, 0), "7");
        assert_eq!(decimal(10000, 4), "1.0000");
    }
}
