//! The bridge app's client plugin: `bridge`'s `/client-plugin.wasm`
//! (gofractally/psibase#2449; `services/bridge.md`; `../MOCK.md`).
//!
//! WHAT IT ASKS OF OTHERS.
//! - Its own service, by query through the host (`query`): which local
//!   token stands for which token of another chain, what is locked,
//!   whether a token is open to deposits, whether a chain has an endorsed
//!   channel, and (as the signed-in account) its own deposits and the
//!   transfers it sent. A client plugin can query no other service.
//! - The wallet's plugin (`tokens`), through the broker: a token by what
//!   the user typed, an amount as typed, and the user's own transfers
//!   into and out of their deposit, which the wallet adds to a
//!   transaction this plugin opened. A plugin adds only its own service's
//!   actions: `open` and `send` are this one's.
//! - The relay app's plugin, through the broker, by the one carrying
//!   interface (`api::carrier`): how far a message is, and its delivery
//!   added to a transaction this plugin opened.
//!
//! WHAT IT KEEPS, on this device, for the signed-in account: the
//! transfers it sent from here (`Sent`), and the transfers it was given a
//! link to (`Given`). Neither is on a chain.
//!
//! Which actions a command is, in what order and in how many
//! transactions, is `logic`: the same lists the service's chain tests
//! push.

pub use bridge_client_api as api;

pub mod logic;
mod query;

use api::{carrier, events, state, ApiHandler, Deposit, Holdings, Locked, Progress, Receipt, Received, SendReceipt, Waiting, WrappedToken};
use logic::Receiving;
use psibase::AccountNumber;
use psibase_client_plugin::{self as pcp, envelope, host, interface, kind, table, Connection, Edge, Error, Notify, Page, Remote, Result, Table};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use tokens_client_api::TokenInfo;

/// A transfer the user sent from this chain, on this device.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Sent {
    pub to_chain: String,
    pub seq: u64,
    pub token: u32,
    pub units: u64,
    pub receiver: String,
    pub locked: bool,
    /// When: seconds since 1970.
    pub sent_at: u64,
}
table!(Sent, persistent, (String, u64), |row| (row.to_chain.clone(), row.seq));

/// A transfer the user was given a link to, until it was received or
/// forgotten.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Given {
    pub from_chain: String,
    pub seq: u64,
    pub added_at: u64,
}
table!(Given, persistent, (String, u64), |row| (row.from_chain.clone(), row.seq));

/// How many of the user's newest `sent` events are read to find the
/// number of the transfer just sent.
const NEWEST_SENT: u32 = 10;
/// The most tokens `deposits` asks about, and the most vaults `holdings`.
const MAX_ASKED: usize = 32;

// The wallet's plugin's methods this one calls, declared here so that
// this crate needs only their shapes (tokens-client-api has them, all but
// the last).
interface! {
    pub trait Wallet = "tokens" {
        /// By what a person types: "3", "#3" or "psi".
        fn find_token(name: String) -> Option<TokenInfo>;
        fn token(id: u32) -> Option<TokenInfo>;
        /// An amount as typed, in the token's smallest unit.
        fn to_units(token: u32, amount: String) -> u64;
        /// Adds the user's transfer into what the CALLER holds for them
        /// (`{bridge, user, kind}`) to a transaction the caller opened.
        fn deposit_into(tx: u64, token: u32, kind: u8, amount_units: String, memo: String);
        /// The mirror: out of what the caller holds for the user, into
        /// the user's own balance.
        fn withdraw_from(tx: u64, token: u32, kind: u8, amount_units: String, memo: String);
        /// Adds the user's `tokens.accept(token)` to a transaction the
        /// caller opened. NOT IN THE WALLET'S PLUGIN TODAY: it is what
        /// this plugin needs of it to take an arrived token into the
        /// balance of an account that never held it.
        fn accept_into(tx: u64, token: u32);
    }
}

fn the_wallet() -> wallet::Proxy<Remote> {
    // (A decision of the user's may be awaited: no limit of this plugin's.)
    wallet::Proxy(Remote::new("tokens").timeout(0))
}

fn the_carrier() -> carrier::api::Proxy<Remote> {
    carrier::api::Proxy(Remote::new(carrier::SERVICE))
}

fn emit() -> events::api::Proxy<Notify> {
    events::api::Proxy(Notify::views())
}

struct Bridge;

fn own_view() -> bool {
    host::origin() == host::service() && envelope::is_view(&host::sender())
}

fn signed_in() -> Result<AccountNumber> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    AccountNumber::from_exact(&user).map_err(|_| Error::new(format!("{user} is not an account's name")))
}

/// The app's own view asks: anybody may look, signed in or not.
fn own() -> Result<()> {
    if !own_view() {
        return Err(Error::new("this is for the Bridge app's own view"));
    }
    Ok(())
}

/// The app's own view, with somebody signed in.
fn mine() -> Result<AccountNumber> {
    own()?;
    signed_in()
}

/// This chain's id.
fn here() -> Result<[u8; 32]> {
    logic::chain_id(&host::chain()).ok_or_else(|| Error::new("this chain's id is not known"))
}

fn chain_of(text: &str) -> Result<[u8; 32]> {
    logic::chain_id(text).ok_or_else(|| Error::new("a chain is named by its id: 64 hex digits"))
}

/// A chain's id, short enough for a sentence.
fn short(chain: &str) -> String {
    match chain.get(..8) {
        Some(first) if chain.len() > 8 => format!("{first}…"),
        _ => chain.to_string(),
    }
}

/// A refusal as the refusing service worded it: a chain's refusal names
/// the service before its words.
fn plain(error: Error) -> Error {
    match error.text().split_once("' aborted with message: ") {
        Some((service, words)) if service.starts_with("service '") => Error::of(error.kind(), words),
        _ => error,
    }
}

fn decimal(units: u64, precision: u8) -> String {
    tokens_core::decimal::format(units, precision)
}

/// A token as it is shown; a wrapped one says so.
fn name_of(info: &TokenInfo, wrapped: bool) -> String {
    match wrapped {
        true => format!("wrapped {}", info.label()),
        false => info.label(),
    }
}

/// A token of this chain by its number: its name and an amount of it as a
/// person writes it. A token the wallet does not know is shown by its
/// number, the amount in its smallest unit.
async fn shown(token: u32, wrapped: bool, units: u64) -> Result<(String, String)> {
    Ok(match the_wallet().token(token).await? {
        Some(info) => (name_of(&info, wrapped), decimal(units, info.precision)),
        None => (format!("{}#{token}", if wrapped { "wrapped " } else { "" }), units.to_string()),
    })
}

fn link(here: &str, seq: u64) -> String {
    format!("/receive?from={here}&n={seq}")
}

fn receipt_of(applied: &host::Applied) -> (String, u32) {
    (applied.id.clone(), applied.block.as_ref().map_or(0, |block| block.number))
}

fn account_text(number: u64) -> String {
    AccountNumber::new(number).to_string()
}

/// One transfer the user sent, with what the carrier says of it.
async fn progress(row: &Sent) -> Result<Progress> {
    let chain = host::chain();
    let (token_name, amount) = shown(row.token, !row.locked, row.units).await?;
    let mut progress = Progress {
        to_chain: row.to_chain.clone(),
        seq: row.seq,
        token: row.token,
        token_name,
        amount,
        units: row.units,
        receiver: row.receiver.clone(),
        locked: row.locked,
        link: link(&chain, row.seq),
        ..Progress::default()
    };
    match the_carrier().carried(chain, row.to_chain.clone(), row.seq).await {
        Ok(carried) => {
            progress.state = carried.state;
            progress.ready_at_block = carried.ready_at_block;
        }
        Err(error) => {
            progress.state = state::UNKNOWN.to_string();
            progress.problem = error.text().to_string();
        }
    }
    Ok(progress)
}

/// A transfer from another chain, as far as it can be known here.
async fn waiting_of(from_chain: &str, seq: u64) -> Result<(Waiting, Option<carrier::Carried>)> {
    let from = chain_of(from_chain)?;
    let here_id = here()?;
    if from == here_id {
        return Err(Error::new("that is this chain: a transfer arrives from another chain"));
    }
    let from_chain = logic::hex(&from);
    let kept = Table::<Given>::new().get(&(from_chain.clone(), seq)).await?.is_some();
    let mut waiting = Waiting { from_chain: from_chain.clone(), seq, kept, ..Waiting::default() };
    let carried = match the_carrier().carried(from_chain, host::chain(), seq).await {
        Ok(carried) => carried,
        Err(error) => {
            waiting.state = state::UNKNOWN.to_string();
            waiting.problem = error.text().to_string();
            return Ok((waiting, None));
        }
    };
    waiting.state = carried.state.clone();
    waiting.ready_at_block = carried.ready_at_block;
    if carried.state == state::NOT_SENT {
        return Ok((waiting, Some(carried)));
    }
    let arriving = match logic::arriving(&carried.from_service, &carried.payload, &from, &here_id) {
        Ok(arriving) => arriving,
        Err(why) => {
            waiting.problem = why;
            return Ok((waiting, Some(carried)));
        }
    };
    waiting.wrapped = arriving.wrapped;
    waiting.home_chain = logic::hex(&arriving.home_chain);
    waiting.home_token = arriving.home_token;
    waiting.units = arriving.units;
    waiting.receiver = account_text(arriving.receiver);
    waiting.mine = host::user() == waiting.receiver;
    let local = match arriving.wrapped {
        true => query::wrapped(&waiting.home_chain, arriving.home_token).await?,
        false => Some(arriving.home_token),
    };
    match local {
        Some(token) => {
            waiting.token = token;
            (waiting.token_name, waiting.amount) = shown(token, arriving.wrapped, arriving.units).await?;
        }
        None => {
            // Not here yet: the message says how the amount is written.
            waiting.token_name = "wrapped token".to_string();
            waiting.amount = decimal(arriving.units, arriving.precision.unwrap_or(0));
            waiting.first_arrival = carried.state != state::RECEIVED;
        }
    }
    Ok((waiting, Some(carried)))
}

/// Out of the user's deposit into their balance: the wallet's two
/// actions, added to `tx`.
async fn into_balance(tx: &host::SharedTransaction, token: u32, units: u64) -> Result<()> {
    the_wallet().accept_into(tx.handle(), token).await?;
    the_wallet().withdraw_from(tx.handle(), token, api::KIND_DEPOSIT, units.to_string(), logic::memo::RECEIVED.to_string()).await
}

impl ApiHandler for Bridge {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn card(&self) -> Result<pcp::card::Card> {
        if !pcp::card::for_this_caller() {
            return Err(Error::new("a card is for the landing page"));
        }
        let mut card = pcp::card::Card { title: "Bridge".to_string(), ..Default::default() };
        if host::user().is_empty() {
            card.lines.push("Sign in to send a token to another chain".to_string());
            return Ok(card);
        }
        card.lines.push("Send a token to another chain, and receive what was sent to you".to_string());
        let given = Table::<Given>::new().range(Page::first(pcp::page::MAX_PAGE)).await?.edges.len();
        if given > 0 {
            card.notice = format!("{given} waiting for you");
        }
        Ok(card)
    }

    async fn send(&self, token: String, amount: String, to_chain: String, receiver: String, days: u16) -> Result<SendReceipt> {
        let user = mine()?;
        let here_id = here()?;
        // What can be told without asking anybody.
        if token.trim().is_empty() {
            return Err(Error::new("name the token to send"));
        }
        if amount.trim().is_empty() {
            return Err(Error::new("say how much to send"));
        }
        let to = chain_of(&to_chain)?;
        let to_chain = logic::hex(&to);
        let receiver_name = receiver.trim().to_lowercase();
        let receiver = AccountNumber::from_exact(&receiver_name).map(|account| account.value).unwrap_or(0);
        let mut sending = logic::Sending { units: 1, here: here_id, to_chain: to, receiver, days, home: None, unrecallable: true, uncancellable: true, endorsed: true };
        if let Some(why) = logic::refuse_send(&sending) {
            return Err(Error::new(why));
        }
        // The token and the amount, as the wallet reads them.
        let Some(info) = the_wallet().find_token(token.trim().to_string()).await? else {
            return Err(Error::new(format!("there is no token {}", token.trim())));
        };
        sending.units = the_wallet().to_units(info.id, amount.trim().to_string()).await?;
        // What the bridge's service knows of the token and of that chain.
        let facts = query::send_facts(info.id, &to_chain).await?;
        sending.home = facts.home.as_ref().map(|home| home.chain);
        sending.unrecallable = info.unrecallable;
        sending.uncancellable = info.uncancellable;
        sending.endorsed = facts.endorsed;
        if let Some(why) = logic::refuse_send(&sending) {
            return Err(Error::new(why));
        }
        let wrapped = facts.home.is_some();
        let units = sending.units;
        // ONE transaction. Its order is `logic::send_actions`': the
        // bridge's `open` where the token was never sent, the user's
        // transfer into their deposit (the wallet adds it), `send`.
        let tx = host::open_transaction().await?;
        let ours = logic::send_actions(user, info.id, units, &to, AccountNumber::new(receiver), days, wrapped || facts.opened);
        for action in ours {
            if action.service == logic::BRIDGE {
                tx.add(action.method, action.data).await?;
            } else {
                the_wallet().deposit_into(tx.handle(), info.id, api::KIND_DEPOSIT, units.to_string(), logic::memo::TO_SEND.to_string()).await?;
            }
        }
        let applied = tx.submit().await.map_err(plain)?;
        let (id, block) = receipt_of(&applied);
        let amount = decimal(units, info.precision);
        let name = name_of(&info, wrapped);
        let mut text = match wrapped {
            false => format!("{amount} {name} is locked here. {receiver_name} receives {amount} wrapped {} on chain {}, which can be sent back at any time.", info.label(), short(&to_chain)),
            true => format!("{amount} {name} is on its way home. {receiver_name} receives {amount} of the original on chain {}.", short(&to_chain)),
        };
        // The transfer's number is in the service's `sent` event: the
        // newest of the user's that is this transfer and not yet known here.
        let mut seq = None;
        match query::sent_by(&user.to_string(), NEWEST_SENT).await {
            Ok(rows) => {
                for row in rows.into_iter().filter(|row| row.to_chain == to_chain && row.token == info.id && row.units == units && row.receiver == receiver_name) {
                    if Table::<Sent>::new().get(&(to_chain.clone(), row.seq)).await?.is_none() {
                        seq = Some(row.seq);
                        break;
                    }
                }
            }
            Err(error) => pcp::log(&format!("bridge: the number of the transfer just sent was not read: {error}")),
        }
        let mut receipt = SendReceipt { id, block, seq, ..SendReceipt::default() };
        match seq {
            Some(seq) => {
                Table::<Sent>::new().put(&Sent { to_chain, seq, token: info.id, units, receiver: receiver_name, locked: !wrapped, sent_at: pcp::now_ms() / 1000 }).await?;
                receipt.link = link(&host::chain(), seq);
                text.push_str(&format!(" It is on its way, as number {seq}."));
            }
            None => text.push_str(" It is on its way; its number could not be read yet."),
        }
        receipt.text = text;
        emit().transfers_changed();
        Ok(receipt)
    }

    async fn sent(&self, page: Page) -> Result<Connection<Progress>> {
        mine()?;
        let rows = Table::<Sent>::new().range(page).await?;
        let mut edges = Vec::with_capacity(rows.edges.len());
        for edge in rows.edges {
            edges.push(Edge { node: progress(&edge.node).await?, cursor: edge.cursor });
        }
        Ok(Connection { edges, page_info: rows.page_info, block: 0 })
    }

    async fn status(&self, to_chain: String, seq: u64) -> Result<Progress> {
        mine()?;
        let to_chain = logic::hex(&chain_of(&to_chain)?);
        match Table::<Sent>::new().get(&(to_chain.clone(), seq)).await? {
            Some(row) => progress(&row).await,
            None => Err(Error::new(format!("no transfer number {seq} to chain {} was sent from this device", short(&to_chain)))),
        }
    }

    async fn transfer(&self, from_chain: String, seq: u64) -> Result<Waiting> {
        own()?;
        Ok(waiting_of(&from_chain, seq).await?.0)
    }

    async fn add_link(&self, from_chain: String, seq: u64) -> Result<Waiting> {
        mine()?;
        let (mut waiting, _) = waiting_of(&from_chain, seq).await?;
        if waiting.state == state::NOT_SENT {
            return Err(Error::new(format!("chain {} has sent no transfer number {seq} to this chain", short(&waiting.from_chain))));
        }
        let table = Table::<Given>::new();
        if !waiting.kept {
            if table.range(Page::first(pcp::page::MAX_PAGE)).await?.edges.len() >= api::MAX_LINKS {
                return Err(Error::new(format!("{} transfers are kept here, and that is the most: receive or forget one first", api::MAX_LINKS)));
            }
            table.put(&Given { from_chain: waiting.from_chain.clone(), seq, added_at: pcp::now_ms() / 1000 }).await?;
            waiting.kept = true;
            emit().transfers_changed();
        }
        Ok(waiting)
    }

    async fn forget_link(&self, from_chain: String, seq: u64) -> Result<()> {
        mine()?;
        let from_chain = logic::hex(&chain_of(&from_chain)?);
        Table::<Given>::new().erase(&(from_chain, seq)).await?;
        emit().transfers_changed();
        Ok(())
    }

    async fn waiting(&self, page: Page) -> Result<Connection<Waiting>> {
        mine()?;
        let rows = Table::<Given>::new().range(page).await?;
        let mut edges = Vec::with_capacity(rows.edges.len());
        for edge in rows.edges {
            edges.push(Edge { node: waiting_of(&edge.node.from_chain, edge.node.seq).await?.0, cursor: edge.cursor });
        }
        Ok(Connection { edges, page_info: rows.page_info, block: 0 })
    }

    async fn receive(&self, from_chain: String, seq: u64) -> Result<Received> {
        mine()?;
        let (waiting, carried) = waiting_of(&from_chain, seq).await?;
        let chain = short(&waiting.from_chain);
        let Some(carried) = carried else {
            return Err(Error::new(format!("whether this transfer can be received is asked of the relay app, which could not be asked: {}", waiting.problem)));
        };
        let given = (waiting.from_chain.clone(), seq);
        match carried.state.as_str() {
            state::READY => {}
            state::NOT_SENT => return Err(Error::new(format!("chain {chain} has sent no transfer number {seq} to this chain"))),
            state::WAITING => {
                return Err(Error::new(match carried.ready_at_block {
                    0 => format!("this transfer is waiting for its block to be final on chain {chain}: it cannot be received yet"),
                    block => format!("this transfer is waiting for its block to be final on chain {chain}: it can be received from block {block} there"),
                }))
            }
            state::RECEIVED => {
                Table::<Given>::new().erase(&given).await?;
                emit().transfers_changed();
                let text = match waiting.mine {
                    true => "This transfer was received already. What arrived for you and is not yet in your balance can be taken into it.".to_string(),
                    false => "This transfer was received already.".to_string(),
                };
                return Ok(Received { delivered: true, token: waiting.token, amount: waiting.amount, receiver: waiting.receiver, text, ..Received::default() });
            }
            other => return Err(Error::new(format!("the relay app answered something this app does not know: {other}"))),
        }
        if !waiting.problem.is_empty() {
            return Err(Error::new(waiting.problem));
        }
        let local = (waiting.token != 0).then_some(waiting.token);
        let how = logic::receiving(waiting.mine, local);
        // The first (or only) transaction: the carrier's delivery, which
        // the carrier adds, and with it, where the token is here already
        // and the transfer is the user's, into the balance.
        let tx = host::open_transaction().await?;
        the_carrier().carry(tx.handle(), waiting.from_chain.clone(), seq).await?;
        if let Receiving::One { token } = how {
            into_balance(&tx, token, waiting.units).await?;
        }
        tx.submit().await.map_err(plain)?;
        Table::<Given>::new().erase(&given).await?;
        emit().transfers_changed();
        let mut received = Received {
            transactions: 1,
            delivered: true,
            token: waiting.token,
            amount: waiting.amount.clone(),
            receiver: waiting.receiver.clone(),
            ..Received::default()
        };
        let (amount, name, receiver) = (&waiting.amount, &waiting.token_name, &waiting.receiver);
        match how {
            Receiving::ForAnother => {
                received.text = format!("Delivered: {amount} {name} is waiting for {receiver}, who takes it into their balance.");
            }
            Receiving::One { .. } => {
                received.taken = true;
                received.text = format!("Received: {amount} {name} is in your balance.");
            }
            Receiving::FirstArrival => {
                // The delivery made the wrapped token: now it has a
                // number, and the second transaction names it.
                received.first_arrival = true;
                let second = async {
                    let Some(token) = query::wrapped(&waiting.home_chain, waiting.home_token).await? else {
                        return Err(Error::new("the wrapped token the delivery made is not shown yet"));
                    };
                    let tx = host::open_transaction().await?;
                    into_balance(&tx, token, waiting.units).await?;
                    tx.submit().await.map_err(plain)?;
                    Ok(token)
                };
                match second.await {
                    Ok(token) => {
                        received.transactions = 2;
                        received.taken = true;
                        received.token = token;
                        received.text = format!("Received: {amount} {name} is in your balance.");
                    }
                    Err(error) => {
                        received.problem = error.text().to_string();
                        received.text = format!("Received, not yet in your balance: {amount} {name}. Taking it into your balance was refused: {}.", error.text());
                    }
                }
            }
        }
        Ok(received)
    }

    async fn deposits(&self) -> Result<Vec<Deposit>> {
        let user = mine()?;
        // The tokens the bridge can hold something of for this account:
        // every wrapped token here, and what the user sent from here.
        let mut tokens: Vec<(u32, bool)> = query::wrapped_tokens().await?.into_iter().map(|w| (w.token, true)).collect();
        for row in Table::<Sent>::new().range(Page::first(pcp::page::MAX_PAGE)).await?.nodes() {
            if !tokens.iter().any(|(token, _)| *token == row.token) {
                tokens.push((row.token, false));
            }
        }
        tokens.truncate(MAX_ASKED);
        let ids: Vec<u32> = tokens.iter().map(|(token, _)| *token).collect();
        let held = query::deposits(&user.to_string(), &ids).await?;
        let mut deposits = Vec::new();
        for ((token, wrapped), units) in tokens.into_iter().zip(held).filter(|(_, units)| *units > 0) {
            let (token_name, amount) = shown(token, wrapped, units).await?;
            deposits.push(Deposit { token, token_name, amount, units });
        }
        Ok(deposits)
    }

    async fn take(&self, token: u32) -> Result<Receipt> {
        let user = mine()?;
        let units = query::deposits(&user.to_string(), &[token]).await?.first().copied().unwrap_or(0);
        let wrapped = query::home(token).await?.is_some();
        if units == 0 {
            let (name, _) = shown(token, wrapped, 0).await?;
            return Err(Error::new(format!("nothing of {name} waits in your deposit")));
        }
        let tx = host::open_transaction().await?;
        into_balance(&tx, token, units).await?;
        let applied = tx.submit().await.map_err(plain)?;
        let (id, block) = receipt_of(&applied);
        let (name, amount) = shown(token, wrapped, units).await?;
        emit().transfers_changed();
        Ok(Receipt { id, block, text: format!("{amount} {name} is in your balance.") })
    }

    async fn holdings(&self) -> Result<Holdings> {
        own()?;
        let mut holdings = Holdings::default();
        for wrapped in query::wrapped_tokens().await? {
            let (token_name, _) = shown(wrapped.token, true, 0).await?;
            holdings.wrapped.push(WrappedToken { token: wrapped.token, token_name, home_chain: logic::hex(&wrapped.chain), home_token: wrapped.home_token });
        }
        if host::user().is_empty() {
            return Ok(holdings);
        }
        // What is locked: asked for the tokens and chains this account
        // sent to from this device. The bridge lists no vaults.
        let mut asked: Vec<(u32, String)> = Vec::new();
        for row in Table::<Sent>::new().range(Page::first(pcp::page::MAX_PAGE)).await?.nodes().filter(|row| row.locked) {
            if !asked.contains(&(row.token, row.to_chain.clone())) {
                asked.push((row.token, row.to_chain.clone()));
            }
        }
        asked.truncate(MAX_ASKED);
        let held = query::vaults(&asked).await?;
        for ((token, chain), units) in asked.into_iter().zip(held) {
            let (token_name, amount) = shown(token, false, units).await?;
            holdings.locked.push(Locked { token, token_name, chain, amount, units });
        }
        Ok(holdings)
    }

    async fn locked(&self, token: u32, chain: String) -> Result<Locked> {
        own()?;
        let chain = logic::hex(&chain_of(&chain)?);
        let units = query::vaults(&[(token, chain.clone())]).await?.first().copied().unwrap_or(0);
        let (token_name, amount) = shown(token, false, units).await?;
        Ok(Locked { token, token_name, chain, amount, units })
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag, api::events::api::Tag],
    tables: [Sent, Given],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Bridge, &m.method, &m.body).await
    },
}
