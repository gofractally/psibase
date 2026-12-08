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
//! - The relay app's plugin (`relay-client-api`, the interface
//!   `relay.carrier`), through the broker: whether this chain has sent a
//!   message, or has received one, and the carrying, which a page cannot
//!   do yet. Nothing of the other chain is known here: not a message's
//!   payload, so not the amount, the token or the receiver of a transfer
//!   that is on its way to this chain.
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

use api::{events, state, ApiHandler, Deposit, Holdings, Locked, Progress, Receipt, Received, SendReceipt, Waiting, WrappedToken};
use relay_client_api as carrier;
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
// this crate needs only their shapes (tokens-client-api has them).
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
        /// caller opened: what lets an arrived token into the balance of
        /// an account that never held it.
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
        // Asked on the sending chain: sent, or not. No more is known here.
        Ok(carried) => progress.state = carried.state,
        Err(error) => {
            progress.state = state::UNKNOWN.to_string();
            progress.problem = error.text().to_string();
        }
    }
    Ok(progress)
}

/// A transfer from another chain, as far as this chain knows it: what was
/// entered, and whether it was received here.
async fn waiting_of(from_chain: &str, seq: u64) -> Result<Waiting> {
    let from = chain_of(from_chain)?;
    if from == here()? {
        return Err(Error::new("that is this chain: a transfer arrives from another chain"));
    }
    let from_chain = logic::hex(&from);
    let kept = Table::<Given>::new().get(&(from_chain.clone(), seq)).await?.is_some();
    let mut waiting = Waiting { from_chain: from_chain.clone(), seq, kept, ..Waiting::default() };
    match the_carrier().carried(from_chain, host::chain(), seq).await {
        // Asked on the receiving chain: received, or not.
        Ok(carried) => waiting.state = carried.state,
        Err(error) => {
            waiting.state = state::UNKNOWN.to_string();
            waiting.problem = error.text().to_string();
        }
    }
    Ok(waiting)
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
        waiting_of(&from_chain, seq).await
    }

    async fn add_link(&self, from_chain: String, seq: u64) -> Result<Waiting> {
        mine()?;
        // (Whether that chain sent such a transfer cannot be asked here:
        // what the person entered is kept as they entered it.)
        let mut waiting = waiting_of(&from_chain, seq).await?;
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
            edges.push(Edge { node: waiting_of(&edge.node.from_chain, edge.node.seq).await?, cursor: edge.cursor });
        }
        Ok(Connection { edges, page_info: rows.page_info, block: 0 })
    }

    async fn receive(&self, from_chain: String, seq: u64) -> Result<Received> {
        mine()?;
        let from = chain_of(&from_chain)?;
        if from == here()? {
            return Err(Error::new("that is this chain: a transfer arrives from another chain"));
        }
        let from_chain = logic::hex(&from);
        // The carrying is the relay app's. Where it cannot (a page cannot
        // carry yet), its sentence is the answer, unchanged: it names the
        // carrier program's command. Nothing is submitted here.
        // (The relay app no longer carries: a receiving app's own action
        // receives. This page's receiving is rebuilt with the bridge's.)
        Err::<(), Error>(Error::new("This page cannot receive yet: receiving is being rebuilt."))?;
        // Delivered here already. It is no longer waiting; what arrived
        // is in its receiver's deposit.
        Table::<Given>::new().erase(&(from_chain, seq)).await?;
        emit().transfers_changed();
        Ok(Received { text: "Received here. What arrived for you shows under “Received, not yet in your balance”: take it into your balance there.".to_string() })
    }

    async fn deposits(&self) -> Result<Vec<Deposit>> {
        let user = mine()?;
        // Everything the bridge holds for this account, as the chain says
        // it: whoever sent it, from whatever device.
        let mut deposits = Vec::new();
        for (token, wrapped, units) in query::all_deposits(&user.to_string()).await? {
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
