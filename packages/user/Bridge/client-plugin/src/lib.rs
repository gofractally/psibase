//! The bridge app's client plugin: `bridge`'s `/client/client-plugin.wasm`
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
//!   `relay.carrier`), through the broker: how far a message is; THE
//!   PROOF of one, fetched from a provider of the sending chain and
//!   attached to a transaction this plugin opened (`prove_into`); and the
//!   void of an expired one, which is relay's own action.
//!
//! WHAT IT KEEPS, on this device, for the signed-in account: the
//! transfers it sent from here WITH THEIR BODIES (`Sent`; and when each
//! was sent, `SentAt`, which they are listed by), and the transfers it
//! was given a link to, with theirs (`Given`). Neither is on a chain. A
//! body is what a transfer is received with, and what it is taken back
//! with if it is voided: the chains prove only its hash.
//!
//! Which actions a command is, in what order and in how many
//! transactions, is `logic`: the same lists the service's chain tests
//! push.

pub use bridge_client_api as api;

pub mod logic;
mod query;

use api::{
    events, state, About, ApiHandler, Asked, ChainSeen, Deposit, Holdings, Locked, Progress,
    Receipt, Received, SendReceipt, Sendable, UsedProvider, Waiting, WrappedToken,
};
use psibase::AccountNumber;
use psibase_client_plugin::{
    self as pcp, envelope, host, interface, kind, table, Batch, Connection, Edge, Error, Notify,
    Page, PageInfo, Remote, Result, Table,
};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use relay_client_api as carrier;
use std::collections::BTreeMap;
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
    /// The transfer's body.
    pub body: Vec<u8>,
    /// The days it was given to be received.
    pub days: u16,
    /// (Added later: a trailing optional.) The other network's page said
    /// it arrived there: its word, kept on this device, nothing on chain.
    pub arrived: Option<bool>,
    /// (Added later: a trailing optional.) The account of the other
    /// network that page said delivered it there.
    pub by: Option<String>,
}
table!(Sent, persistent, (String, u64), |row| (
    row.to_chain.clone(),
    row.seq
));

/// WHEN EACH TRANSFER OF [`Sent`] WAS SENT: the same transfers in the
/// order of time, which is the order `sent` lists them in, the newest
/// first. `Sent` is kept by chain and number, which is what a transfer
/// is looked up by, and that is no order of time across chains. A row
/// here is written with its transfer's, as one group, and neither is
/// ever erased. (A transfer kept before this table was is not listed.)
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct SentAt {
    /// The transfer's `sent_at`: seconds since 1970.
    pub at: u64,
    pub to_chain: String,
    pub seq: u64,
}
table!(SentAt, persistent, (u64, String, u64), |row| (
    row.at,
    row.to_chain.clone(),
    row.seq
));

/// A transfer the user was given a link to, until it was received or
/// forgotten.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Given {
    pub from_chain: String,
    pub seq: u64,
    pub added_at: u64,
    /// The transfer's body, as the link carried it; empty: it did not.
    pub body: Vec<u8>,
}
table!(Given, persistent, (String, u64), |row| (
    row.from_chain.clone(),
    row.seq
));

/// A provider this device has sent to: the host the person saw and went
/// on with, and the chain it was for.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Used {
    pub provider: String,
    pub chain: String,
    pub since: u64,
}
table!(Used, persistent, String, |row| row.provider.clone());

/// A site this device has answered in the check window.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Site {
    pub site: String,
    pub since: u64,
}
table!(Site, persistent, String, |row| row.site.clone());

/// A provider's host as it is kept: lower case, no scheme, no path.
fn provider_of(text: &str) -> Result<String> {
    let host = text.trim().to_lowercase();
    let fine = !host.is_empty()
        && host.len() <= 253
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'))
        && !host.starts_with('.')
        && !host.ends_with('.');
    match fine {
        true => Ok(host),
        false => Err(Error::new(
            "a network's address is a host's name, as in closed.localhost or example.org:8443",
        )),
    }
}

/// A site as the browser names it: `https://host[:port]`, nothing after.
fn site_of(text: &str) -> Result<String> {
    let site = text.trim().to_lowercase();
    match site.strip_prefix("https://").map(provider_of) {
        Some(Ok(_)) => Ok(site),
        _ => Err(Error::new("a site is https:// and a host's name")),
    }
}

/// A PAGE OF A LIST THIS DEVICE KEEPS (`sent`, `waiting`), as the library
/// reads one: a cursor is what an earlier answer handed out, the hex of
/// a row's key. No text at all, text that is no key's hex, and a key
/// longer than the library takes (1024 bytes) name no place in the list:
/// refused here in this plugin's words, and the host is asked nothing.
///
/// (The keys this plugin itself writes are far inside that bound, and
/// each is checked before it is one: a chain's id is 64 hex digits
/// ([`chain_of`]), a network's address at most 253 characters
/// ([`provider_of`]), a site that and `https://` ([`site_of`]).)
fn kept_page(page: Page) -> Result<Page> {
    for cursor in [&page.after, &page.before].into_iter().flatten() {
        let fine =
            pcp::page::key_of(cursor).is_ok_and(|key| pcp::page::key_out_of_bounds(&key).is_none());
        if !fine {
            return Err(Error::new("not a cursor of this list"));
        }
    }
    Ok(page)
}

/// How many of the user's newest `sent` events are read to find the
/// number of the transfer just sent.
const NEWEST_SENT: u32 = 10;
/// Said with a send's receipt where the transfer was sent and this device
/// could not keep it: what it sent is what `sent` lists, and a transfer
/// is taken back from the device that kept it.
const NOT_KEPT: &str =
    " This device could not keep it in its list of what you sent, so it is not shown there.";
/// The most networks a card is drawn for, the most chains `chains` shows,
/// the most tokens `sendable` asks about, and the most vaults `holdings`.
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
        /// The same back: an amount in the smallest unit, as it is written.
        fn to_decimal(token: u32, units: u64) -> String;
        /// THE WALLET IS ASKED for the user's acceptance of a token they
        /// do not hold yet, into the transaction the caller has open: "held",
        /// "added" or "declined", or `needs-user` (asked once per token).
        fn accept_into(token: u32, back: String) -> String;
        /// THE WALLET IS ASKED to move the user's tokens as part of the
        /// transaction the caller has open (the skill's "Asking another app
        /// for something"): the wallet consults ITS rules; with a
        /// permission, or once the user approved exactly this request,
        /// it adds ITS OWN action and answers true; false: the user
        /// declined; else it records the request and fails `needs-user`
        /// with the request's id, for the user to decide in the wallet.
        fn request_payment(token: u32, amount: String, from: tokens_client_api::Address, to: tokens_client_api::Address, memo: String, standing: Option<tokens_client_api::Limits>, back: String) -> bool;
        /// The user's own balances, under the wallet's read grant for
        /// the calling app; and the request for that grant.
        fn balances_of_user(page: Page) -> Connection<tokens_client_api::UserBalance>;
        /// Where a token of the user's can be paid from, under the same grant.
        fn sources_of_user(token: u32) -> Vec<tokens_client_api::Source>;
        fn request_read() -> String;
    }
}

/// Another chain as it is shown: its proven name and its provider, as
/// the relay app says them OF THE CHANNEL THE BRIDGE ACCEPTS THAT CHAIN
/// ON (the one this chain's producers endorsed). The channel is passed:
/// the relay app's own default is the one the bridge has declared, and
/// the bridge declares none until it first sends or receives.
async fn chain_seen(chain: &str) -> Result<ChainSeen> {
    let mut seen = ChainSeen {
        chain: chain.to_string(),
        ..ChainSeen::default()
    };
    let channel = query::channel(chain).await?;
    let said = match &channel {
        Some(channel) => {
            the_carrier()
                .described(id_bytes(chain), Some(channel.to_vec()))
                .await
        }
        None => Err(Error::new(NO_CHANNEL)),
    };
    match said {
        Ok(said) => {
            seen.name = said.name;
            seen.name_time = said.name_time;
            seen.same_name = !said.same_name.is_empty();
            seen.provider = said.provider;
        }
        // The relay app cannot say (or this chain accepts nothing from
        // that one): its sentence, and the provider read alone.
        Err(error) => {
            seen.problem = error.text().to_string();
            seen.provider = the_carrier()
                .provider(id_bytes(chain))
                .await
                .unwrap_or_default();
        }
    }
    Ok(seen)
}

fn the_wallet() -> wallet::Proxy<Remote> {
    // (A decision of the user's may be awaited: no limit of this plugin's.)
    wallet::Proxy(Remote::new("tokens").timeout(0))
}

/// An id as the relay app's plugin takes it: its 32 bytes. (This plugin
/// holds a chain's id as hex text; what is not an id goes as no bytes,
/// which the relay app refuses.)
fn id_bytes(hex: &str) -> Vec<u8> {
    logic::chain_id(hex)
        .map(|id| id.to_vec())
        .unwrap_or_default()
}

fn the_carrier() -> carrier::api::Proxy<Remote> {
    carrier::api::Proxy(Remote::new(carrier::SERVICE))
}

fn emit() -> events::api::Proxy<Notify> {
    events::api::Proxy(Notify::views())
}

/// THE NETWORKS THIS ONE KNOWS, for every visitor the same: what the relay
/// app's plugin lists (one for a network id: the connection this network's
/// block producers accepted where there is one, else the first known),
/// each with the tokens that crossed, as the bridge counted them.
async fn known_networks() -> Result<Vec<query::NetworkRow>> {
    let mut rows: Vec<carrier::Network> = Vec::new();
    let mut after: Option<Vec<u8>> = None;
    // (Pages of relay's list: at most three hundred channels are read for a page of cards.)
    for _ in 0..3 {
        let page = the_carrier().networks(100, after.clone()).await?;
        after = page.rows.last().map(|row| row.channel.clone());
        let more = page.more;
        for row in page.rows {
            match rows.iter_mut().find(|other| other.chain == row.chain) {
                Some(other) => {
                    if row.endorsed && !other.endorsed {
                        *other = row;
                    }
                }
                None => rows.push(row),
            }
        }
        if !more || after.is_none() {
            break;
        }
    }
    rows.truncate(MAX_ASKED);
    let asked: Vec<(String, Option<String>)> = rows
        .iter()
        .map(|row| (logic::hex(&row.chain), Some(logic::hex(&row.channel))))
        .collect();
    let counted = query::networks(&asked).await?;
    Ok(rows
        .into_iter()
        .zip(counted)
        .map(|(row, counted)| query::NetworkRow {
            chain: logic::hex(&row.chain),
            channel: logic::hex(&row.channel),
            name: row.name,
            name_time: row.name_time,
            same_name: !row.same_name.is_empty(),
            endorsed: row.endorsed,
            any_one_producer: row.any_one_producer,
            changes: row.changes,
            checkpoint_time: row.checkpoint_time,
            logo: logic::hex(&row.profile),
            display_name: row.display_name,
            tokens: counted.map(|counted| counted.tokens).unwrap_or_default(),
        })
        .collect())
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
    AccountNumber::from_exact(&user)
        .map_err(|_| Error::new(format!("{user} is not an account's name")))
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

/// This chain's id as every id here is written: a host may give it in
/// capitals, and a link, a message to another window and a comparison
/// all take the one form.
fn here_hex() -> Result<String> {
    Ok(logic::hex(&here()?))
}

fn chain_of(text: &str) -> Result<[u8; 32]> {
    logic::chain_id(text).ok_or_else(|| Error::new("a chain is named by its id: 64 hex digits"))
}

fn decimal(units: u64, precision: u8) -> String {
    tokens_core::decimal::format(units, precision)
}

/// A token as it is shown: THE WALLET'S OWN LABEL for it, as is (its
/// issuer's name of it: "bridge.open-psi").
fn name_of(info: &TokenInfo) -> String {
    info.label.clone()
}

/// THE ONE READING OF A TYPED TOKEN on the bridge's host, for everything
/// that takes one (`send`, `send_to`, `preview`, `about`; a link's token
/// and the terminal view's reach here through them). The text is trimmed
/// and put in small letters. ONE WORD that is a name is the bridge's own
/// token of that name where it has one (`logic::named_by_bridge`:
/// `open-gold` is `bridge.open-gold`). Anything else, and a word under
/// which the bridge has no token, is read as the wallet reads what a
/// person types. `None`: no such token; and text longer than any label
/// (`tokens_core::name::MAX_LABEL`) is none, without anybody being
/// asked: it is never cut to fit.
async fn typed_token(text: &str) -> Result<Option<TokenInfo>> {
    let named = text.trim().to_lowercase();
    if named.is_empty() || named.len() > tokens_core::name::MAX_LABEL {
        return Ok(None);
    }
    if let Some(label) = logic::named_by_bridge(&named) {
        if let Some(info) = the_wallet().find_token(label).await? {
            return Ok(Some(info));
        }
    }
    the_wallet().find_token(named).await
}

/// A token of this chain by its number: its name and an amount of it as a
/// person writes it. A token the wallet does not know is shown by its
/// number, the amount in its smallest unit.
async fn shown(token: u32, units: u64) -> Result<(String, String)> {
    Ok(shown_as(
        the_wallet().token(token).await?.as_ref(),
        token,
        units,
    ))
}

/// The same, from what the wallet said of the token (none: it knows no
/// such token).
fn shown_as(info: Option<&TokenInfo>, token: u32, units: u64) -> (String, String) {
    match info {
        Some(info) => (name_of(info), decimal(units, info.precision)),
        None => (format!("#{token}"), units.to_string()),
    }
}

/// WHAT THE WALLET SAID OF EACH TOKEN OF ONE ANSWER. A list's rows are
/// shown through this: the wallet's plugin is asked ONCE FOR A TOKEN, and
/// the rows of the answer that name the same token share what it said.
/// (It lives for one call: nothing the wallet said is kept after it.)
#[derive(Default)]
struct Known(BTreeMap<u32, Option<TokenInfo>>);

impl Known {
    /// As [`shown`].
    async fn shown(&mut self, token: u32, units: u64) -> Result<(String, String)> {
        if !self.0.contains_key(&token) {
            let info = the_wallet().token(token).await?;
            self.0.insert(token, info);
        }
        Ok(shown_as(
            self.0.get(&token).and_then(Option::as_ref),
            token,
            units,
        ))
    }
}

/// THE PAGE A LIST OF THE CHAIN'S IS READ BY: how many rows, and the token
/// they come after. Such a list is read forward only, from its start
/// (`first`, `after`). A page that names no size is the first rows, as
/// many as one page holds at most: never the whole list. A page of no
/// rows (`first: 0`) is read as a page of one: the service reads it so
/// too. A cursor is the `end_cursor` an earlier answer handed out: a
/// token's number.
fn forward(page: &Page) -> Result<(usize, Option<u32>)> {
    if page.last.is_some() || page.before.is_some() {
        return Err(Error::new(
            "this list is read from its start: `first` and `after`",
        ));
    }
    let size = page
        .first
        .unwrap_or(pcp::page::MAX_PAGE)
        .clamp(1, pcp::page::MAX_PAGE) as usize;
    let after = match page.after.as_deref().filter(|cursor| !cursor.is_empty()) {
        Some(cursor) => Some(
            cursor
                .parse::<u32>()
                .map_err(|_| Error::new("not a cursor of this list"))?,
        ),
        None => None,
    };
    Ok((size, after))
}

/// A page read forward from the chain, as a connection: where it says
/// more follow, the next page is asked with `after: end_cursor`.
fn forward_page<T>(
    edges: Vec<Edge<T>>,
    more: bool,
    end: Option<u32>,
    after: Option<u32>,
) -> Connection<T> {
    // Where more follow: where the service stopped, which need not be a
    // row (it asks about so many tokens a page). Else the last row's.
    let last = edges.last().map(|edge| edge.cursor.clone());
    let end_cursor = match (more, end) {
        (true, Some(token)) => Some(token.to_string()),
        _ => last,
    };
    Connection {
        page_info: PageInfo {
            // (With nowhere to go on from, a caller would ask the same page again.)
            has_next_page: more && end_cursor.is_some(),
            has_previous_page: after.is_some(),
            start_cursor: edges
                .first()
                .map(|edge| edge.cursor.clone())
                .unwrap_or_default(),
            end_cursor: end_cursor.unwrap_or_default(),
        },
        edges,
        block: 0,
    }
}

/// The transaction's id as a receipt shows it (hex; nothing where the
/// host states none) and the block it was applied in.
fn receipt_of(applied: &host::Applied) -> (String, u32) {
    (
        applied.id.map(|id| logic::hex(&id)).unwrap_or_default(),
        applied.block.as_ref().map_or(0, |block| block.number),
    )
}

/// One transfer the user sent: whether this chain was told it was voided
/// (then it can be taken back, or was), else what the carrier says.
async fn progress(row: &Sent) -> Result<Progress> {
    let chain = here_hex()?;
    let (token_name, amount) = shown(row.token, row.units).await?;
    let mut progress = Progress {
        to_chain: row.to_chain.clone(),
        seq: row.seq,
        token: row.token,
        token_name,
        amount,
        units: row.units,
        receiver: row.receiver.clone(),
        locked: row.locked,
        link: logic::link(&chain, row.seq, &row.body),
        has_body: !row.body.is_empty(),
        arrived: row.arrived == Some(true),
        arrived_by: row.by.clone().unwrap_or_default(),
        ..Progress::default()
    };
    if row.days > 0 {
        progress.expires = (row.sent_at + row.days as u64 * 86_400) as i64;
        progress.expired = pcp::now_ms() / 1000 >= progress.expires as u64;
    }
    if let Some(channel) = query::channel(&row.to_chain).await? {
        if let Some(void) = query::void_of(&channel, row.seq).await? {
            progress.state = if void.refunded {
                state::TAKEN_BACK
            } else {
                state::CAN_TAKE_BACK
            }
            .to_string();
            return Ok(progress);
        }
    }
    match the_carrier()
        .carried(id_bytes(&chain), id_bytes(&row.to_chain), row.seq)
        .await
    {
        // Asked on the sending chain: sent, or not. No more is known here.
        Ok(carried) => progress.state = carried.state,
        Err(error) => {
            progress.state = state::UNKNOWN.to_string();
            progress.problem = error.text().to_string();
        }
    }
    Ok(progress)
}

/// An amount of a token that has no wrapped form here yet, as a person
/// writes it: the transfer itself says how many decimal places its token
/// has. (Where it does not, the amount in the token's smallest unit.)
fn first_arrival(body: &[u8], units: u64) -> String {
    match bridge_core::payload::unpack(body) {
        Some(bridge_core::BridgePayload::Lock(lock)) if lock.precision <= 18 => {
            decimal(units, lock.precision)
        }
        _ => units.to_string(),
    }
}

/// What a token that has no form here yet is called: what its home
/// network calls it, as the transfer itself says ("psi"); "unnamed token"
/// where the transfer names none (it reads after an amount).
fn first_name(body: &[u8]) -> String {
    const UNNAMED: &str = "unnamed token";
    match bridge_core::payload::unpack(body) {
        Some(bridge_core::BridgePayload::Lock(lock)) => {
            bridge_core::payload::name_text(lock.name).unwrap_or_else(|| UNNAMED.to_string())
        }
        _ => UNNAMED.to_string(),
    }
}

/// THE MEMO OF A TAKE, as the wallet's history shows it: for a token that
/// stands for another network's, "received from <that network's
/// confirmed name>", as its arrival said "from <name>"; "received from
/// another network" where no name is confirmed, and for a token of this
/// network that came back (it may have been on several).
async fn take_memo(token: u32) -> String {
    let name = match query::home(token).await {
        Ok(Some(home)) => chain_seen(&logic::hex(&home.chain))
            .await
            .map(|seen| seen.name)
            .unwrap_or_default(),
        _ => String::new(),
    };
    logic::take_memo(&name)
}

/// The body a caller gave as text. Empty text: none given.
/// RECEIVE, however the proof is had. `proof` None: the relay app's
/// plugin fetches it from the sending chain's provider. Some: the bytes
/// the sending chain's page handed over, attached as given.
async fn receive_with(
    from_chain: String,
    seq: u64,
    body: String,
    proof: Option<Vec<u8>>,
) -> Result<Received> {
    let user = mine()?;

    let from = chain_of(&from_chain)?;
    if from == here()? {
        return Err(Error::new(
            "that is this chain: a transfer arrives from another chain",
        ));
    }
    let from_chain = logic::hex(&from);
    let given = (from_chain.clone(), seq);
    let mut body = body_given(&body)?;
    if body.is_empty() {
        body = Table::<Given>::new()
            .get(&given)
            .await?
            .map(|row| row.body)
            .unwrap_or_default();
    }

    // WHAT THE RELAY APP SAYS OF IT, before anything is opened. On
    // this chain it knows whether it was received or voided; with a
    // provider of the sending chain, how far it is and who sent it.
    // (With the proof in hand nobody outside need be reachable: where the
    // relay app cannot say how far it is, the proof decides.)
    let carried = match the_carrier()
        .carried(id_bytes(&from_chain), here()?.to_vec(), seq)
        .await
    {
        Ok(carried) => carried,
        Err(_) if proof.is_some() => carrier::Carried::default(),
        Err(error) => return Err(error),
    };
    match carried.state.as_str() {
        state::RECEIVED => {
            Table::<Given>::new().erase(&given).await?;
            emit().transfers_changed();
            return Ok(Received { text: "It was received here already. What arrived for you and is not yet in your balance shows under “Received, not yet in your balance”.".to_string(), taken: false });
        }
        state::VOIDED => return Err(Error::new("It was not received in time and was voided here. Its sender takes it back on the chain it was sent from.")),
        state::EXPIRED => return Err(Error::new(EXPIRED)),
        state::LOST => return Err(Error::new(LOST)),
        state::NOT_SENT => return Err(Error::new("That chain knows no such transfer.")),
        state::WAITING if proof.is_none() => return Err(Error::new("It was sent only a moment ago. It can be received shortly: try again.")),
        _ => {}
    }
    // A transfer with no link is not received; a notice (the relay
    // app's own message) needs none: it is rebuilt below.
    let may_be_notice = carried.from_service.is_empty() || carried.from_service == carrier::SERVICE;
    if body.is_empty() && !may_be_notice {
        return Err(Error::new(NO_LINK_TO_RECEIVE));
    }

    // THE FIRST TRANSACTION: the bridge's `receive`, alone, with the
    // proof. The relay app's plugin fetches the proof from the
    // sending chain and attaches it; where it cannot, its sentence is
    // the answer, unchanged.
    // (A FIRST TRANSFER FROM A CHAIN needs nothing more: where the
    // bridge has declared no channel yet, the relay app proves for
    // the channel this chain's producers endorsed, and the bridge's
    // `receive` declares it before it accepts.)
    let tx = host::open_transaction().await?;
    let asked = match proof {
        Some(proof) => the_carrier().prove_from(proof, None).await,
        None => {
            the_carrier()
                .prove_into(id_bytes(&from_chain), seq, None)
                .await
        }
    };
    let answer = match asked {
        Ok(answer) => answer,
        Err(error) => {
            tx.drop().await?;
            // (The relay app's own kinds of failure are not ones the
            // plugin library reads out of a failure: the kind is the
            // text's first word.)
            return Err(
                match error
                    .text()
                    .starts_with(&format!("{}: ", carrier::failure::NO_CHANNEL))
                {
                    true => Error::new(NO_CHANNEL),
                    false => error,
                },
            );
        }
    };
    match answer.state.as_str() {
        state::EXPIRED => {
            tx.drop().await?;
            return Err(Error::new(EXPIRED));
        }
        state::LOST => {
            tx.drop().await?;
            return Err(Error::new(LOST));
        }
        state::READY => {}
        other => {
            tx.drop().await?;
            return Err(Error::new(format!(
                "The relay app cannot prove that transfer now: it says it is “{other}”."
            )));
        }
    }
    let Some(proven) = logic::proven(
        &answer.channel,
        answer.checkpoint.as_deref(),
        &answer.events,
        &answer.record,
    ) else {
        tx.drop().await?;
        return Err(Error::new("the relay app's answer is not a proof's claims"));
    };
    let record = &proven.record;
    let from_service = record.fromService.to_string();
    let notice = from_service == carrier::SERVICE;
    let mut voided = None;
    if notice && body.is_empty() {
        // A notice's body is rebuilt from the transfer it is of.
        if let Some((row, rebuilt)) = notice_of(&from_chain, &record.bodyHash).await? {
            body = rebuilt;
            voided = Some(row);
        }
    }
    // What the service will check, checked before anything is signed.
    let refusal = if body.is_empty() {
        Some(match notice {
            true => "That is the other chain's notice that a transfer sent from here was not received there in time. This device did not send that transfer, so it cannot pass the notice on; the device that sent it can.".to_string(),
            false => NO_LINK_TO_RECEIVE.to_string(),
        })
    } else if psibase::sha256(&body) != record.bodyHash {
        Some(
            "This link is not that transfer's: it may be the link of another transfer.".to_string(),
        )
    } else {
        None
    };
    if let Some(why) = refusal {
        tx.drop().await?;
        return Err(Error::new(why));
    }
    // A NOTICE TOLD AGAIN (the other chain sends one as often as it
    // is asked): this chain knows already, and nothing is signed.
    if notice {
        if let Some(told) = bridge_core::payload::unpack_voided(&body) {
            if let Some(void) = query::void_of(&proven.channel, told.seq).await? {
                tx.drop().await?;
                Table::<Given>::new().erase(&given).await?;
                let then = match (void.refunded, voided.is_some()) {
                    (true, _) => "It was taken back.",
                    (false, true) => "Take it back under “On its way”.",
                    (false, false) => "Its sender takes it back.",
                };
                return Ok(Received { text: format!("This chain knows already that transfer number {} was not received on the other chain in time. {then}", told.seq), taken: false });
            }
        }
    }
    let judged = query::judged(&from_chain, &from_service, &body).await?;
    let refusal = match judged.would.as_str() {
        WOULD_RECEIVE | WOULD_RECORD => None,
        WOULD_NOT_HEAR => Some(NO_CHANNEL.to_string()),
        _ => Some(format!("The bridge would refuse it: {}.", judged.why)),
    };
    if let Some(why) = refusal {
        tx.drop().await?;
        return Err(Error::new(why));
    }
    let action = logic::receive(&proven, &body);
    tx.add(action.method, action.data).await?;
    tx.submit().await?;
    Table::<Given>::new().erase(&given).await?;
    emit().transfers_changed();

    if notice {
        let text = match voided {
            Some(row) => format!("This chain now knows: your transfer number {} was not received on the other chain in time. Take it back under “On its way”.", row.seq),
            None => "This chain now knows: a transfer was not received on the other chain in time. Its sender takes it back.".to_string(),
        };
        return Ok(Received { text, taken: false });
    }

    let said = &judged.said;
    let units = said.units.unwrap_or(0);
    // The token here: a wrapped token's first arrival has just made it.
    let token = match said.token {
        Some(token) => Some(token),
        None => query::wrapped(&said.home_chain, said.home_token).await?,
    };
    let (name, amount) = match token {
        Some(token) => shown(token, units).await?,
        None => (first_name(&body), first_arrival(&body, units)),
    };
    if AccountNumber::from_exact(&said.receiver).ok() != Some(user) {
        return Ok(Received {
            text: format!(
                "Received: {amount} {name} is waiting for {}, who takes it into their balance.",
                said.receiver
            ),
            taken: false,
        });
    }
    // RECEIVED INTO WHAT THE BRIDGE HOLDS FOR THEM. Into the balance is
    // `take`: the wallet asks about that, which is its own press.
    Ok(Received { text: format!("Received: {amount} {name} is held for you by the bridge. Take it into your balance under “Received, not yet in your balance”."), taken: false })
}

fn body_given(text: &str) -> Result<Vec<u8>> {
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    logic::body_of(text)
        .ok_or_else(|| Error::new("that is not a transfer's body: copy the whole link"))
}

const NO_CHANNEL: &str = "This chain does not accept transfers from that chain: its producers have endorsed no channel for it.";
const NO_LINK_TO_RECEIVE: &str = "This page does not have that transfer's link, and it is received only with it. Its sender has the link.";

/// A transfer from another chain: what was entered, how far the relay
/// app says it is, and what its body says where the body is known
/// (`body`, or the one kept with the link).
async fn waiting_of(from_chain: &str, seq: u64, body: Vec<u8>) -> Result<Waiting> {
    let from = chain_of(from_chain)?;
    if from == here()? {
        return Err(Error::new(
            "that is this chain: a transfer arrives from another chain",
        ));
    }
    let from_chain = logic::hex(&from);
    let kept = Table::<Given>::new()
        .get(&(from_chain.clone(), seq))
        .await?;
    let body = match (&kept, body.is_empty()) {
        (Some(row), true) => row.body.clone(),
        _ => body,
    };
    let mut waiting = Waiting {
        from_chain: from_chain.clone(),
        seq,
        kept: kept.is_some(),
        has_body: !body.is_empty(),
        ..Waiting::default()
    };
    match the_carrier()
        .carried(id_bytes(&from_chain), here()?.to_vec(), seq)
        .await
    {
        Ok(carried) => waiting.state = carried.state,
        Err(error) => {
            waiting.state = state::UNKNOWN.to_string();
            waiting.problem = error.text().to_string();
        }
    }
    if !body.is_empty() {
        let judged = query::judged(&from_chain, logic::BRIDGE, &body).await?;
        let units = judged.said.units.unwrap_or(0);
        (waiting.token_name, waiting.amount) = match judged.said.token {
            Some(token) => shown(token, units).await?,
            // No wrapped token yet: the amount with the decimal places the transfer names.
            None => (first_name(&body), first_arrival(&body, units)),
        };
        waiting.token = judged.said.token.unwrap_or(0);
        waiting.units = units;
        waiting.receiver = judged.said.receiver.clone();
        waiting.refused = match judged.would.as_str() {
            WOULD_REFUSE => judged.why,
            WOULD_NOT_HEAR => NO_CHANNEL.to_string(),
            _ => String::new(),
        };
    }
    Ok(waiting)
}

const EXPIRED: &str = "It was not received in time and has expired here. It can be voided now; its sender then takes it back on the chain it was sent from.";
const LOST: &str =
    "It was not received in time, and the time in which it could be voided has passed too.";

// The bridge service's words for what `receive` would do (`judged`).
const WOULD_RECEIVE: &str = "received";
const WOULD_RECORD: &str = "recorded";
const WOULD_REFUSE: &str = "refused";
const WOULD_NOT_HEAR: &str = "no-channel";

/// OUT OF WHAT THE BRIDGE HOLDS FOR THE USER INTO THEIR BALANCE: the
/// wallet is asked, and the user decides in the wallet where it has no
/// answer yet (`needs-user`, passed up as it is).
///
/// 1. The user's acceptance of the token, where they do not hold it: the
///    wallet asks once per token. It is A TRANSACTION OF ITS OWN: an
///    approval is used up when the wallet adds its action, so it is
///    submitted then, and not left to wait on the second question.
/// 2. The movement home: the wallet asks each time.
///
/// False: declined in the wallet.
async fn into_balance(
    token: u32,
    units: u64,
    user: AccountNumber,
) -> Result<Option<host::Applied>> {
    let back = api::back_to_take(token);
    let accepting = host::open_transaction().await?;
    match the_wallet().accept_into(token, back.clone()).await {
        Ok(said) if said == tokens_client_api::accepting::ADDED => {
            accepting.submit().await?;
        }
        Ok(said) if said == tokens_client_api::accepting::HELD => accepting.drop().await?,
        Ok(_) => {
            accepting.drop().await?;
            return Ok(None);
        }
        Err(error) => {
            accepting.drop().await?;
            return Err(error);
        }
    }
    let tx = host::open_transaction().await?;
    let from = tokens_client_api::Address {
        trustee: logic::BRIDGE.to_string(),
        beneficiary: user.to_string(),
        kind: api::KIND_DEPOSIT,
        ..Default::default()
    };
    let to = tokens_client_api::Address {
        trustee: user.to_string(),
        beneficiary: user.to_string(),
        ..Default::default()
    };
    let amount = match the_wallet().to_decimal(token, units).await {
        Ok(amount) => amount,
        Err(error) => {
            tx.drop().await?;
            return Err(error);
        }
    };
    match the_wallet()
        .request_payment(token, amount, from, to, take_memo(token).await, None, back)
        .await
    {
        Ok(true) => Ok(Some(tx.submit().await?)),
        Ok(false) => {
            tx.drop().await?;
            Ok(None)
        }
        Err(error) => {
            tx.drop().await?;
            Err(error)
        }
    }
}

/// THE BODY OF A NOTICE, rebuilt: the notice says one of the transfers
/// this device sent to `chain` was voided there, and names it by a hash
/// of its number and its body's hash. The one whose rebuilt notice has
/// that hash; none: it is not of a transfer this device sent.
async fn notice_of(chain: &str, body_hash: &[u8; 32]) -> Result<Option<(Sent, Vec<u8>)>> {
    for row in Table::<Sent>::new()
        .range(Page::first(pcp::page::MAX_PAGE))
        .await?
        .nodes()
        .filter(|row| row.to_chain == chain && !row.body.is_empty())
    {
        let notice = logic::notice_body(row.seq, &row.body);
        if psibase::sha256(&notice) == *body_hash {
            return Ok(Some((row.clone(), notice)));
        }
    }
    Ok(None)
}

/// TAKE BACK: the bridge's refund alone, into what the bridge holds for
/// the person; `take` then brings it into the balance.
async fn take_back_now(to_chain: String, seq: u64) -> Result<Receipt> {
    mine()?;
    let to_chain = logic::hex(&chain_of(&to_chain)?);
    let Some(row) = Table::<Sent>::new().get(&(to_chain.clone(), seq)).await? else {
        return Err(Error::new(format!(
            "no transfer number {seq} to that chain was sent from this device"
        )));
    };
    if row.body.is_empty() {
        return Err(Error::new(
            "This device does not have that transfer's link, and it is taken back only with it.",
        ));
    }
    let Some(channel) = query::channel(&to_chain).await? else {
        return Err(Error::new(NO_CHANNEL));
    };
    match query::void_of(&channel, seq).await? {
            None => return Err(Error::new("That transfer cannot be taken back yet: it has not been voided on the other chain, or this chain has not been told. Until it expires it can still be received there.")),
            Some(void) if void.refunded => return Err(Error::new("that transfer was taken back already")),
            Some(_) => {}
        }
    // ONE transaction: the bridge's refund.
    let tx = host::open_transaction().await?;
    let action = logic::refund(&channel, seq, &row.body);
    tx.add(action.method, action.data).await?;
    let applied = tx.submit().await?;
    let (id, block) = receipt_of(&applied);
    let (name, amount) = shown(row.token, row.units).await?;
    emit().transfers_changed();
    Ok(Receipt {
            id,
            block,
            text: format!("Given back: {amount} {name} is held for you by the bridge. Take it into your balance under “Received, not yet in your balance”."),
        })
}

/// What the wallet is proposed as the period of a standing permission
/// for sends: the user sets what is given.
const PROPOSED_DAYS: u32 = 30;
/// Where the user returns after deciding in the wallet: a path on the
/// bridge's own site, where the page finds the form it kept.
pub const BACK_TO_SEND: &str = "/?back=send";

impl ApiHandler for Bridge {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn card(&self) -> Result<pcp::card::Card> {
        if !pcp::card::for_this_caller() {
            return Err(Error::new("a card is for the landing page"));
        }
        let mut card = pcp::card::Card {
            title: "Bridge".to_string(),
            ..Default::default()
        };
        if host::user().is_empty() {
            card.lines
                .push("Sign in to send a token to another chain".to_string());
            return Ok(card);
        }
        card.lines
            .push("Send a token to another chain, and receive what was sent to you".to_string());
        let given = Table::<Given>::new()
            .range(Page::first(pcp::page::MAX_PAGE))
            .await?
            .edges
            .len();
        if given > 0 {
            card.notice = format!("{given} waiting for you");
        }
        Ok(card)
    }

    async fn send(
        &self,
        token: String,
        amount: String,
        to_chain: String,
        receiver: String,
        days: u16,
        from: api::PaidFrom,
    ) -> Result<SendReceipt> {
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
        let receiver = AccountNumber::from_exact(&receiver_name)
            .map(|account| account.value)
            .unwrap_or(0);
        let mut sending = logic::Sending {
            units: 1,
            here: here_id,
            to_chain: to,
            receiver,
            days,
            home: None,
            unrecallable: true,
            uncancellable: true,
            endorsed: true,
        };
        if let Some(why) = logic::refuse_send(&sending) {
            return Err(Error::new(why));
        }
        // The token and the amount, as the wallet reads them.
        let Some(info) = typed_token(&token).await? else {
            return Err(Error::new(format!("there is no token {}", token.trim())));
        };
        sending.units = the_wallet()
            .to_units(info.id, amount.trim().to_string())
            .await?;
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
        // ONE transaction, in `logic::send_actions`' order: the bridge's
        // `open` where the token was never sent; the user's transfer into
        // their deposit, WHICH THE WALLET IS ASKED FOR and adds itself if
        // its rules allow; the bridge's `send`.
        let tx = host::open_transaction().await?;
        let ours = logic::send_actions(
            user,
            info.id,
            units,
            &to,
            AccountNumber::new(receiver),
            days,
            wrapped || facts.opened,
        );
        for action in ours {
            if action.service == logic::BRIDGE_ACCOUNT {
                tx.add(action.method, action.data).await?;
                continue;
            }
            // The user's own balance (all empty) to what the bridge holds
            // for them. With it, a proposal for a standing permission of
            // the same size, which the user is free to refuse or change.
            let asked = decimal(units, info.precision);
            let into = tokens_client_api::Address {
                trustee: logic::BRIDGE.to_string(),
                beneficiary: user.to_string(),
                kind: api::KIND_DEPOSIT,
                ..Default::default()
            };
            // WHERE IT IS PAID FROM: the user's own balance (all empty), or
            // the place of theirs the view named. What the bridge already
            // holds for them to send is there already: nothing is moved,
            // and the wallet is not asked.
            let paid_from = match from.trustee.trim() {
                "" => tokens_client_api::Address::default(),
                trustee => tokens_client_api::Address {
                    trustee: trustee.to_lowercase(),
                    beneficiary: user.to_string(),
                    kind: from.kind,
                    tag: from.tag,
                    name: String::new(),
                },
            };
            if paid_from == into {
                continue;
            }
            let proposal = tokens_client_api::Limits {
                each: asked.clone(),
                total: asked.clone(),
                days: PROPOSED_DAYS,
            };
            let answer = the_wallet()
                .request_payment(
                    info.id,
                    asked,
                    paid_from,
                    into,
                    logic::memo::TO_SEND.to_string(),
                    Some(proposal),
                    BACK_TO_SEND.to_string(),
                )
                .await;
            match answer {
                Ok(true) => {}
                Ok(false) => {
                    tx.drop().await?;
                    return Err(Error::of(
                        kind::DECLINED,
                        "You declined it in your wallet. Nothing was sent.",
                    ));
                }
                // `needs-user` with the request's id, or any other failure
                // of the wallet's: as the wallet said it, kind and all.
                Err(error) => {
                    tx.drop().await?;
                    return Err(error);
                }
            }
        }
        let applied = tx.submit().await?;
        // IT IS SENT. From here on nothing that fails makes the answer a
        // refusal: a person told that it was refused sends again, and the
        // first transfer is on its way all the same. The receipt comes
        // back, and what could not be done after the send is said in it.
        let (id, block) = receipt_of(&applied);
        let amount = decimal(units, info.precision);
        let name = name_of(&info);
        let mut text = match wrapped {
            false => format!("{amount} {name} is held here. {receiver_name} receives the same amount on the other network, which can be sent back at any time."),
            true => format!("{amount} {name} is on its way home. {receiver_name} receives {amount} of the original on its home network."),
        };
        // The transfer's number and its body are in the service's `sent`
        // event: the newest of the user's that is this transfer and not
        // yet known here.
        let mut found = None;
        match query::sent_by(&user.to_string(), NEWEST_SENT).await {
            Ok(rows) => {
                for row in rows.into_iter().filter(|row| {
                    row.to_chain == to_chain
                        && row.token == info.id
                        && row.units == units
                        && row.receiver == receiver_name
                }) {
                    match Table::<Sent>::new().get(&(to_chain.clone(), row.seq)).await {
                        // (An older transfer alike, kept here already.)
                        Ok(Some(_)) => {}
                        Ok(None) => {
                            found = Some((row.seq, row.body));
                            break;
                        }
                        // (What this device keeps cannot be read: which of
                        // the like transfers this one is cannot be told.)
                        Err(error) => {
                            pcp::log(&format!(
                                "bridge: the number of the transfer just sent was not read: {error}"
                            ));
                            break;
                        }
                    }
                }
            }
            Err(error) => pcp::log(&format!(
                "bridge: the number of the transfer just sent was not read: {error}"
            )),
        }
        let mut receipt = SendReceipt {
            id,
            block,
            seq: found.as_ref().map(|(seq, _)| *seq),
            // (With the number: what names the transfer, as its row.)
            to_chain: to_chain.clone(),
            ..SendReceipt::default()
        };
        match found {
            Some((seq, body)) => {
                receipt.link = logic::link(&logic::hex(&here_id), seq, &body);
                let row = Sent {
                    to_chain,
                    seq,
                    token: info.id,
                    units,
                    receiver: receiver_name,
                    locked: !wrapped,
                    sent_at: pcp::now_ms() / 1000,
                    body,
                    days,
                    arrived: None,
                    by: None,
                };
                // (With when it was sent, which `sent` lists it by: both
                // rows, or neither.)
                let kept = Batch::new()
                    .put(&SentAt {
                        at: row.sent_at,
                        to_chain: row.to_chain.clone(),
                        seq,
                    })
                    .put(&row)
                    .commit()
                    .await;
                text.push_str(&format!(
                    " It is on its way, as number {seq}, and can be received there for {days} {}.",
                    if days == 1 { "day" } else { "days" }
                ));
                if !receipt.link.ends_with('=') {
                    text.push_str(" Keep the link: it is what the transfer is received with.");
                }
                // (Sent, and not kept here: said, never a refusal.)
                if !matches!(kept, Ok(true)) {
                    let why = kept
                        .err()
                        .map_or("not written".to_string(), |e| e.to_string());
                    pcp::log(&format!(
                        "bridge: the transfer just sent was not kept: {why}"
                    ));
                    text.push_str(NOT_KEPT);
                }
            }
            // (Without its number nothing names it here: no row of it
            // is kept either, and that is said with it.)
            None => {
                text.push_str(" It is on its way; its number could not be read yet.");
                text.push_str(NOT_KEPT);
            }
        }
        receipt.text = text;
        receipt.token_name = name;
        emit().transfers_changed();
        Ok(receipt)
    }

    async fn sent(&self, page: Page) -> Result<Connection<Progress>> {
        mine()?;
        let page = kept_page(page)?;
        // THE NEWEST FIRST. The list is the table of when each was sent,
        // read from its end: the page asked for is that table's page the
        // other way round (`first` and `after` here are its `last` and
        // `before`), and its rows are turned. One page of it is read,
        // and each of its transfers by its key: never the whole table.
        let times = Table::<SentAt>::new()
            .range(Page {
                first: page.last,
                after: page.before,
                last: page.first,
                before: page.after,
            })
            .await?;
        let mut edges = Vec::with_capacity(times.edges.len());
        for edge in times.edges.into_iter().rev() {
            // (Written together and never erased: the transfer is there.)
            let key = (edge.node.to_chain, edge.node.seq);
            if let Some(row) = Table::<Sent>::new().get(&key).await? {
                edges.push(Edge {
                    node: progress(&row).await?,
                    cursor: edge.cursor,
                });
            }
        }
        Ok(Connection {
            page_info: PageInfo {
                has_next_page: times.page_info.has_previous_page,
                has_previous_page: times.page_info.has_next_page,
                start_cursor: edges
                    .first()
                    .map(|edge| edge.cursor.clone())
                    .unwrap_or_default(),
                end_cursor: edges
                    .last()
                    .map(|edge| edge.cursor.clone())
                    .unwrap_or_default(),
            },
            edges,
            block: 0,
        })
    }

    async fn status(&self, to_chain: String, seq: u64) -> Result<Progress> {
        mine()?;
        let to_chain = logic::hex(&chain_of(&to_chain)?);
        match Table::<Sent>::new().get(&(to_chain.clone(), seq)).await? {
            Some(row) => progress(&row).await,
            None => Err(Error::new(format!(
                "no transfer number {seq} to that chain was sent from this device"
            ))),
        }
    }

    async fn take_back(&self, to_chain: String, seq: u64) -> Result<Receipt> {
        take_back_now(to_chain, seq).await
    }

    async fn transfer(&self, from_chain: String, seq: u64, body: String) -> Result<Waiting> {
        own()?;
        waiting_of(&from_chain, seq, body_given(&body)?).await
    }

    async fn add_link(&self, from_chain: String, seq: u64, body: String) -> Result<Waiting> {
        mine()?;
        // (Whether that chain sent such a transfer is the relay app's to
        // say, where a provider of that chain is entered: what the person
        // entered is kept as they entered it.)
        let body = body_given(&body)?;
        let mut waiting = waiting_of(&from_chain, seq, body.clone()).await?;
        let table = Table::<Given>::new();
        let key = (waiting.from_chain.clone(), seq);
        let kept = table.get(&key).await?;
        match kept {
            // Kept already: a body it did not have is added.
            Some(row) if !row.body.is_empty() || body.is_empty() => {}
            Some(row) => table.put(&Given { body, ..row }).await?,
            None => {
                if table
                    .range(Page::first(pcp::page::MAX_PAGE))
                    .await?
                    .edges
                    .len()
                    >= api::MAX_LINKS
                {
                    return Err(Error::new(format!("{} transfers are kept here, and that is the most: receive or forget one first", api::MAX_LINKS)));
                }
                table
                    .put(&Given {
                        from_chain: key.0,
                        seq,
                        added_at: pcp::now_ms() / 1000,
                        body,
                    })
                    .await?;
                waiting.kept = true;
                emit().transfers_changed();
            }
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
        let rows = Table::<Given>::new().range(kept_page(page)?).await?;
        let mut edges = Vec::with_capacity(rows.edges.len());
        for edge in rows.edges {
            edges.push(Edge {
                node: waiting_of(&edge.node.from_chain, edge.node.seq, Vec::new()).await?,
                cursor: edge.cursor,
            });
        }
        Ok(Connection {
            edges,
            page_info: rows.page_info,
            block: 0,
        })
    }

    async fn receive(&self, from_chain: String, seq: u64, body: String) -> Result<Received> {
        receive_with(from_chain, seq, body, None).await
    }

    async fn receive_given(
        &self,
        from_chain: String,
        seq: u64,
        body: String,
        proof: Vec<u8>,
    ) -> Result<Received> {
        // (BYTES, as the sending network's plugin gave them: nothing here turns a proof into text.)
        if proof.is_empty() || proof.len() > logic::MOST_PROOF {
            return Err(Error::new("what was handed over is not a transfer's proof"));
        }
        receive_with(from_chain, seq, body, Some(proof)).await
    }

    async fn follows(&self, from_chain: String) -> Result<u32> {
        own()?;
        let from = logic::hex(&chain_of(&from_chain)?);
        query::follows(&from)
            .await?
            .ok_or_else(|| Error::new(NO_CHANNEL))
    }

    async fn export(&self, to_chain: String, seq: u64, changes: u32) -> Result<Vec<u8>> {
        mine()?;
        let to = logic::hex(&chain_of(&to_chain)?);
        // The relay app's plugin on this chain: the message with its
        // whole proof. Its failures are the answer, unchanged.
        the_carrier()
            .export_proof(id_bytes(&to), seq, changes)
            .await
    }

    async fn void(&self, from_chain: String, seq: u64) -> Result<()> {
        mine()?;
        let from = chain_of(&from_chain)?;
        if from == here()? {
            return Err(Error::new(
                "that is this chain: a transfer arrives from another chain",
            ));
        }
        // Relay's own action, in relay's own transaction: its plugin's.
        the_carrier().void(from.to_vec(), seq).await?;
        emit().transfers_changed();
        Ok(())
    }

    async fn provider(&self, chain: String) -> Result<String> {
        own()?;
        the_carrier().provider(chain_of(&chain)?.to_vec()).await
    }

    async fn set_provider(&self, chain: String, root: String) -> Result<()> {
        mine()?;
        // Kept by the relay app's plugin, for this app's pages: it is
        // the relay app that asks the other chain.
        the_carrier()
            .set_provider(chain_of(&chain)?.to_vec(), root.trim().to_string())
            .await?;
        emit().transfers_changed();
        Ok(())
    }

    async fn sendable(&self) -> Result<Vec<Sendable>> {
        mine()?;
        // The wallet's own answer: no second source of balances.
        let held = the_wallet()
            .balances_of_user(Page::first(pcp::page::MAX_PAGE))
            .await?;
        let mut tokens = Vec::new();
        for line in held.nodes().take(MAX_ASKED) {
            // Where the wallet says it can be paid from: the balance, the
            // user's sub-accounts of it, what others hold for them.
            let sources: Vec<api::Source> = the_wallet()
                .sources_of_user(line.token_id)
                .await?
                .into_iter()
                .map(|source| {
                    let ours = source.from.trustee == logic::BRIDGE
                        && source.from.kind == api::KIND_DEPOSIT
                        && source.from.tag == 0;
                    api::Source {
                        what: if ours {
                            "bridge".to_string()
                        } else {
                            source.what
                        },
                        from: api::PaidFrom {
                            trustee: source.from.trustee,
                            kind: source.from.kind,
                            tag: source.from.tag,
                        },
                        name: source.name,
                        amount: source.amount,
                        whole_only: source.whole_only,
                    }
                })
                .collect();
            // (Nothing anywhere is not something to send.)
            let nothing = |text: &str| text.chars().all(|c| c == '0' || c == '.');
            if nothing(&line.balance) && sources.iter().all(|source| nothing(&source.amount)) {
                continue;
            }
            let Some(info) = the_wallet().token(line.token_id).await? else {
                continue;
            };
            let home = query::home(line.token_id).await?;
            let why = match (&home, info.unrecallable, info.uncancellable) {
                (Some(_), _, _) | (None, true, true) => String::new(),
                (None, false, _) => bridge_core::Error::Recallable.message(),
                (None, true, false) => bridge_core::Error::Cancellable.message(),
            };
            tokens.push(Sendable {
                token: line.token_id,
                token_name: name_of(&info),
                balance: line.balance.clone(),
                can_send: why.is_empty(),
                why,
                home_chain: home.map(|home| logic::hex(&home.chain)).unwrap_or_default(),
                sources,
            });
        }
        Ok(tokens)
    }

    async fn ask_balances(&self) -> Result<String> {
        mine()?;
        the_wallet().request_read().await
    }

    async fn this_chain(&self) -> Result<String> {
        own()?;
        // (As every id here is written: a host may give it in capitals.)
        here_hex()
    }

    async fn preview(
        &self,
        token: String,
        amount: String,
        receiver: String,
    ) -> Result<api::Preview> {
        let user = mine()?;
        if token.trim().is_empty() {
            return Err(Error::new("name the token to send"));
        }
        let receiver_name = receiver.trim().to_lowercase();
        let Ok(to) = AccountNumber::from_exact(&receiver_name) else {
            return Err(Error::new(bridge_core::Error::NoReceiver.message()));
        };
        let Some(info) = typed_token(&token).await? else {
            return Err(Error::new(format!("there is no token {}", token.trim())));
        };
        let units = the_wallet()
            .to_units(info.id, amount.trim().to_string())
            .await?;
        if units == 0 {
            return Err(Error::new(bridge_core::Error::ZeroAmount.message()));
        }
        // As the service builds it (`bridge_core::send`): a wrapped token
        // goes home as a Return; a token of this chain leaves as a Lock.
        let payload = match query::home(info.id).await? {
            Some(home) => bridge_core::BridgePayload::Return(bridge_core::Return {
                token: bridge_core::TokenRef {
                    home: home.chain,
                    token: home.home_token,
                },
                amount: units,
                receiver: to.value,
                sender: Some(user.value),
            }),
            None => {
                if !info.unrecallable {
                    return Err(Error::new(bridge_core::Error::Recallable.message()));
                }
                if !info.uncancellable {
                    return Err(Error::new(bridge_core::Error::Cancellable.message()));
                }
                let most = tokens_core::decimal::parse(&info.max_issued, info.precision)
                    .ok_or_else(|| Error::new("the token's maximum could not be read"))?;
                {
                    // (As the service fills them: the token's name here and its issuer, read by the bridge itself.)
                    let (name, issuer) = query::named(info.id).await?;
                    bridge_core::BridgePayload::Lock(bridge_core::Lock {
                        token: bridge_core::TokenRef {
                            home: here()?,
                            token: info.id,
                        },
                        precision: info.precision,
                        maxIssued: most,
                        amount: units,
                        receiver: to.value,
                        name: bridge_core::payload::name_number(&name),
                        issuer,
                        sender: Some(user.value),
                    })
                }
            }
        };
        let body = bridge_core::payload::pack(&payload)
            .ok_or_else(|| Error::new(bridge_core::Error::PayloadTooLong.message()))?;
        Ok(api::Preview {
            body: logic::body_text(&body),
            token: info.id,
            token_name: name_of(&info),
        })
    }

    async fn asked(&self, from_chain: String, body: String) -> Result<Asked> {
        own()?;
        let from = chain_of(&from_chain)?;
        if from == here()? {
            return Err(Error::new(
                "that is this chain: a transfer arrives from another chain",
            ));
        }
        let from_chain = logic::hex(&from);
        let body = body_given(&body)?;
        if body.is_empty() {
            return Err(Error::new("nothing was asked"));
        }
        let judged = query::judged(&from_chain, logic::BRIDGE, &body).await?;
        let units = judged.said.units.unwrap_or(0);
        let (token_name, amount) = match judged.said.token {
            Some(token) => shown(token, units).await?,
            None => (first_name(&body), first_arrival(&body, units)),
        };
        let sender = match bridge_core::payload::unpack(&body) {
            Some(bridge_core::BridgePayload::Lock(lock)) => lock.sender,
            Some(bridge_core::BridgePayload::Return(ret)) => ret.sender,
            None => None,
        };
        let why = match judged.would.as_str() {
            WOULD_RECEIVE => String::new(),
            WOULD_NOT_HEAR => NO_CHANNEL.to_string(),
            WOULD_RECORD => "that is not a transfer".to_string(),
            _ => judged.why.clone(),
        };
        Ok(Asked {
            ok: why.is_empty(),
            why,
            token_name,
            amount,
            receiver: judged.said.receiver.clone(),
            sender: sender
                .map(|s| AccountNumber::new(s).to_string())
                .unwrap_or_default(),
            from: chain_seen(&from_chain).await?,
            here: here_hex()?,
        })
    }

    async fn used_providers(&self) -> Result<Vec<UsedProvider>> {
        own()?;
        if host::user().is_empty() {
            return Ok(Vec::new());
        }
        Ok(Table::<Used>::new()
            .range(Page::first(pcp::page::MAX_PAGE))
            .await?
            .nodes()
            .map(|row| UsedProvider {
                provider: row.provider.clone(),
                chain: row.chain.clone(),
            })
            .collect())
    }

    async fn use_provider(&self, provider: String, chain: String) -> Result<()> {
        mine()?;
        let provider = provider_of(&provider)?;
        let chain = logic::hex(&chain_of(&chain)?);
        if let Some(kept) = Table::<Used>::new().get(&provider).await? {
            // A provider is one chain's, for good on this device.
            return match kept.chain == chain {
                true => Ok(()),
                false => Err(Error::new(format!(
                    "{provider} was used for another chain before: it is not used for this one"
                ))),
            };
        }
        // Where that chain is reached, for the relay app too.
        the_carrier()
            .set_provider(id_bytes(&chain), provider.clone())
            .await?;
        Table::<Used>::new()
            .put(&Used {
                provider,
                chain,
                since: pcp::now_ms() / 1000,
            })
            .await?;
        emit().transfers_changed();
        Ok(())
    }

    async fn arrived(&self, to_chain: String, seq: u64, by: String) -> Result<()> {
        mine()?;
        let to_chain = logic::hex(&chain_of(&to_chain)?);
        let table = Table::<Sent>::new();
        let Some(row) = table.get(&(to_chain, seq)).await? else {
            return Err(Error::new(format!(
                "no transfer number {seq} to that network was sent from this device"
            )));
        };
        // (Another page's word: kept only where it reads as an account's name.)
        let by = Some(by).filter(|by| logic::is_account_name(by));
        if row.arrived != Some(true) || (by.is_some() && row.by != by) {
            table
                .put(&Sent {
                    arrived: Some(true),
                    by: by.or(row.by.clone()),
                    ..row
                })
                .await?;
            emit().transfers_changed();
        }
        Ok(())
    }

    async fn meet(&self, network: String) -> Result<ChainSeen> {
        mine()?;
        let provider = provider_of(&network)?;
        let chain = match Table::<Used>::new().get(&provider).await? {
            Some(kept) => kept.chain,
            None => {
                // The network says which chain it is. Its word is used
                // for nothing but to find what THIS chain has of it.
                let request = host::OutsideRequest {
                    method: "POST".to_string(),
                    path: "/graphql".to_string(),
                    content_type: "application/graphql".to_string(),
                    body: b"query { chainId }".to_vec(),
                };
                let at = format!("relay.{provider}");
                let answer = host::outside(at.clone(), request).await?;
                let said = (answer.status == 200)
                    .then(|| serde_json::from_slice::<serde_json::Value>(&answer.body).ok())
                    .flatten();
                let id = said
                    .as_ref()
                    .and_then(|json| json["data"]["chainId"].as_str())
                    .and_then(logic::chain_id);
                let Some(id) = id else {
                    return Err(Error::new(format!(
                        "{provider} did not say which network it is: check the address"
                    )));
                };
                if id == here()? {
                    return Err(Error::new(format!(
                        "{provider} is this network: a transfer goes to another"
                    )));
                }
                let chain = logic::hex(&id);
                if query::channel(&chain).await?.is_none() {
                    return Err(Error::new(format!("This network has no connection to {provider} yet: nothing can be sent there.")));
                }
                chain
            }
        };
        let mut seen = chain_seen(&chain).await?;
        seen.provider = provider;
        Ok(seen)
    }

    async fn send_to(
        &self,
        token: String,
        amount: String,
        to: String,
        days: u16,
        from: api::PaidFrom,
    ) -> Result<SendReceipt> {
        mine()?;
        let (receiver, network) = match to.trim().split_once('@') {
            Some((receiver, network)) if !receiver.trim().is_empty() && !network.contains('@') => {
                (receiver.trim().to_lowercase(), provider_of(network)?)
            }
            _ => {
                return Err(Error::new(
                    "write who receives it as name@network, as in bob@closed.localhost",
                ))
            }
        };
        let Some(kept) = Table::<Used>::new().get(&network).await? else {
            return Err(Error::of(api::NOT_MET, format!("You have not sent to {network} before. Look at it first (meet {network}), then send.")));
        };
        self.send(token, amount, kept.chain, receiver, days, from)
            .await
    }

    async fn known_site(&self, site: String) -> Result<bool> {
        own()?;
        if host::user().is_empty() {
            return Ok(false);
        }
        Ok(Table::<Site>::new().get(&site_of(&site)?).await?.is_some())
    }

    async fn know_site(&self, site: String) -> Result<()> {
        mine()?;
        Table::<Site>::new()
            .put(&Site {
                site: site_of(&site)?,
                since: pcp::now_ms() / 1000,
            })
            .await?;
        Ok(())
    }

    async fn prove_name(&self, chain: String) -> Result<()> {
        mine()?;
        let chain = logic::hex(&chain_of(&chain)?);
        let Some(channel) = query::channel(&chain).await? else {
            return Err(Error::new(NO_CHANNEL));
        };
        // Relay's own action, in relay's own transaction: its plugin's.
        the_carrier()
            .set_name(id_bytes(&chain), Some(channel.to_vec()))
            .await?;
        emit().transfers_changed();
        Ok(())
    }

    async fn chain(&self, chain: String) -> Result<ChainSeen> {
        own()?;
        chain_seen(&logic::hex(&chain_of(&chain)?)).await
    }

    async fn about(&self, token: String) -> Result<About> {
        own()?;
        // (A word in this address is the bridge's own name of a token
        // first: the one reading, `typed_token`.)
        let Some(info) = typed_token(&token).await? else {
            return Ok(About::default());
        };
        let mut about = About {
            exists: true,
            token: info.id,
            token_name: name_of(&info),
            unrecallable: info.unrecallable,
            unfreezable: info.unfreezable,
            ..About::default()
        };
        if let Some(home) = query::home(info.id).await? {
            about.bridged = true;
            about.home = chain_seen(&logic::hex(&home.chain)).await?;
            about.home_token = home.home_token;
            about.home_name = home.home_name.clone();
            about.home_issuer = home.home_issuer.clone();
            if home.same_name != 0 {
                about.same_name = shown(home.same_name, 0).await?.0;
            }
        }
        Ok(about)
    }

    async fn networks(&self) -> Result<Vec<api::Network>> {
        own()?;
        let today = (pcp::now_ms() / 86_400_000) as u32;
        let mut networks = Vec::new();
        for row in known_networks().await? {
            // Where this device reaches it: the relay app's record (set when the person entered it).
            let provider = the_carrier()
                .provider(id_bytes(&row.chain))
                .await
                .unwrap_or_default();
            let same_name = row.same_name;
            let mut tokens = Vec::with_capacity(row.tokens.len());
            let (mut sent, mut received) = (0u64, 0u64);
            for token in &row.tokens {
                // (The wallet's own label and places; a token it does not know: its number, in its smallest unit.)
                let (name, places) = match the_wallet().token(token.token).await {
                    Ok(Some(info)) => (name_of(&info), info.precision),
                    _ => (format!("#{}", token.token), 0),
                };
                let amount = |units: u128| logic::decimal_wide(units, places);
                let of_today = |pair: (u64, u128)| if token.day == today { pair } else { (0, 0) };
                let (sent_today, received_today) = (
                    of_today(token.sent_that_day),
                    of_today(token.received_that_day),
                );
                sent += token.sent.0;
                received += token.received.0;
                tokens.push(api::NetworkToken {
                    token: token.token,
                    token_name: name,
                    received_here: token.wrapped,
                    home_name: token.home_name.clone(),
                    home_issuer: token.home_issuer.clone(),
                    standing: amount(token.standing),
                    sent: token.sent.0.to_string(),
                    sent_amount: amount(token.sent.1),
                    received: token.received.0.to_string(),
                    received_amount: amount(token.received.1),
                    returned: token.returned.0.to_string(),
                    returned_amount: amount(token.returned.1),
                    sent_today: sent_today.0.to_string(),
                    sent_amount_today: amount(sent_today.1),
                    received_today: received_today.0.to_string(),
                    received_amount_today: amount(received_today.1),
                });
            }
            networks.push(api::Network {
                chain: row.chain,
                name: row.name,
                name_time: row.name_time,
                same_name,
                provider,
                status: logic::link_status(row.endorsed, row.any_one_producer).to_string(),
                changes: row.changes,
                last_update: row.checkpoint_time,
                logo: row.logo.clone(),
                display_name: row.display_name.clone(),
                tokens,
                sent: sent.to_string(),
                received: received.to_string(),
            });
        }
        Ok(networks)
    }

    async fn logo(&self, chain: String) -> Result<api::Logo> {
        own()?;
        let chain = logic::hex(&chain_of(&chain)?);
        // THE RELAY APP'S TO FETCH AND TO CHECK (its plugin's `logo`): from this network's own store, else from that network through
        // the host's `outside` call, so only where the person has that host on their list; the image must hash to what
        // the network's name proof says. Nothing is kept here.
        let Some(row) = known_networks()
            .await?
            .into_iter()
            .find(|row| row.chain == chain)
        else {
            return Ok(api::Logo::default());
        };
        let logo = the_carrier().logo(id_bytes(&row.channel)).await?;
        Ok(api::Logo {
            image: logo.image,
            content_type: logo.content_type,
        })
    }

    async fn relay_to(&self, address: String, chain: String, back: String) -> Result<api::RelayTo> {
        own()?;
        let address = provider_of(&address)?;
        // (Which network the address is, as its own window said: the relay app then reads it here and asks nobody
        // outside. Nothing binds an address to a network on this one; what is kept is this device's, for the bridge.)
        if !chain.is_empty() {
            the_carrier()
                .set_provider(id_bytes(&logic::hex(&chain_of(&chain)?)), address.clone())
                .await?;
        }
        // THE RELAY APP'S TO ANSWER, AND TO MAKE: where it has no connection its plugin asks for its own page and
        // this ends with its `needs-user`, passed on as it is. The bridge adds nothing and opens no transaction.
        let network = the_carrier().need(address, back).await?;
        Ok(api::RelayTo {
            chain: logic::hex(&network.chain),
            name: network.name,
            usable: logic::link_status(network.endorsed, network.any_one_producer)
                != api::link::PROPOSED,
        })
    }

    async fn chains(&self) -> Result<Vec<ChainSeen>> {
        own()?;
        if host::user().is_empty() {
            return Ok(Vec::new());
        }
        let mut ids: Vec<String> = Vec::new();
        for row in Table::<Sent>::new()
            .range(Page::first(pcp::page::MAX_PAGE))
            .await?
            .nodes()
        {
            if !ids.contains(&row.to_chain) {
                ids.push(row.to_chain.clone());
            }
        }
        for row in Table::<Given>::new()
            .range(Page::first(pcp::page::MAX_PAGE))
            .await?
            .nodes()
        {
            if !ids.contains(&row.from_chain) {
                ids.push(row.from_chain.clone());
            }
        }
        ids.truncate(MAX_ASKED);
        let mut chains = Vec::with_capacity(ids.len());
        for id in &ids {
            chains.push(chain_seen(id).await?);
        }
        Ok(chains)
    }

    async fn deposits(&self, page: Page) -> Result<Connection<Deposit>> {
        let user = mine()?;
        let (size, after) = forward(&page)?;
        // ONE PAGE of what the bridge holds for this account, as the
        // chain says it: whoever sent it, from whatever device.
        let held = query::deposits_page(&user.to_string(), size, after).await?;
        let mut known = Known::default();
        let mut edges = Vec::with_capacity(held.rows.len());
        for (token, _wrapped, units) in held.rows {
            let (token_name, amount) = known.shown(token, units).await?;
            edges.push(Edge {
                node: Deposit {
                    token,
                    token_name,
                    amount,
                    units,
                },
                cursor: token.to_string(),
            });
        }
        Ok(forward_page(edges, held.more, held.end, after))
    }

    async fn take(&self, token: u32) -> Result<Receipt> {
        let user = mine()?;
        let units = query::deposits(&user.to_string(), &[token])
            .await?
            .first()
            .copied()
            .unwrap_or(0);
        // Asked and not used: see the note to Bridge's owner.
        let _wrapped = query::home(token).await?.is_some();
        if units == 0 {
            let (name, _) = shown(token, 0).await?;
            return Err(Error::new(format!(
                "nothing of {name} waits in your deposit"
            )));
        }
        let Some(applied) = into_balance(token, units, user).await? else {
            return Err(Error::of(
                kind::DECLINED,
                "You declined it in your wallet. It stays held for you by the bridge.",
            ));
        };
        let (id, block) = receipt_of(&applied);
        let (name, amount) = shown(token, units).await?;
        emit().transfers_changed();
        Ok(Receipt {
            id,
            block,
            text: format!("{amount} {name} is in your balance."),
        })
    }

    async fn holdings(&self, page: Page) -> Result<Holdings> {
        own()?;
        let (size, after) = forward(&page)?;
        // ONE PAGE of the wrapped tokens here.
        let listed = query::wrapped_tokens(size, after).await?;
        // (The wallet is asked once for a token, for the whole answer.)
        let mut known = Known::default();
        let mut edges = Vec::with_capacity(listed.rows.len());
        for wrapped in listed.rows {
            let (token_name, _) = known.shown(wrapped.token, 0).await?;
            edges.push(Edge {
                cursor: wrapped.token.to_string(),
                node: WrappedToken {
                    token: wrapped.token,
                    token_name,
                    home_chain: logic::hex(&wrapped.chain),
                    home_token: wrapped.home_token,
                },
            });
        }
        let mut holdings = Holdings {
            wrapped: forward_page(edges, listed.more, listed.end, after),
            locked: Vec::new(),
        };
        // What is locked comes with the first page: whoever asks for a
        // later page of the wrapped tokens has it.
        if after.is_some() || host::user().is_empty() {
            return Ok(holdings);
        }
        // What is locked: asked for the tokens and chains this account
        // sent to from this device. The bridge lists no vaults.
        let mut asked: Vec<(u32, String)> = Vec::new();
        for row in Table::<Sent>::new()
            .range(Page::first(pcp::page::MAX_PAGE))
            .await?
            .nodes()
            .filter(|row| row.locked)
        {
            if !asked.contains(&(row.token, row.to_chain.clone())) {
                asked.push((row.token, row.to_chain.clone()));
            }
        }
        asked.truncate(MAX_ASKED);
        let held = query::vaults(&asked).await?;
        for ((token, chain), units) in asked.into_iter().zip(held) {
            let (token_name, amount) = known.shown(token, units).await?;
            holdings.locked.push(Locked {
                token,
                token_name,
                chain,
                amount,
                units,
            });
        }
        Ok(holdings)
    }

    async fn locked(&self, token: u32, chain: String) -> Result<Locked> {
        own()?;
        let chain = logic::hex(&chain_of(&chain)?);
        let units = query::vaults(&[(token, chain.clone())])
            .await?
            .first()
            .copied()
            .unwrap_or(0);
        let (token_name, amount) = shown(token, units).await?;
        Ok(Locked {
            token,
            token_name,
            chain,
            amount,
            units,
        })
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag, api::events::api::Tag],
    tables: [Sent, SentAt, Given, Used, Site],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Bridge, &m.method, &m.body).await
    },
}
