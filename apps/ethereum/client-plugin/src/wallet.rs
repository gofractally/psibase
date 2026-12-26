//! THE ACCOUNT'S OWN ETHEREUM WALLET: addresses whose keys are in the
//! user's vault on the device, what they hold as an Ethereum node says it,
//! sending, the coins a person added, and the nodes that are asked.
//!
//! WHAT THE PLUGIN HOLDS, AND WHERE.
//! - KEPT ON THE DEVICE, for the account (the host's persistent tables of
//!   this plugin): the wallet's ADDRESSES (public: an address and its place
//!   in the wallet, never a key), which wallet is shown, the person's
//!   choices about the nodes, the coins they added on each network with
//!   what each contract said of itself, and what the wallet sent. Read
//!   once when a view first selects the wallet, then kept in memory beside
//!   the tables.
//! - IN MEMORY ONLY, gone when the plugin starts again: what the addresses
//!   hold and their counts as the last read said, when that was, the
//!   vault's state as it last said it, each node's state, the contract
//!   last asked about, and the last quote; and WHAT THE BRIDGE'S VAULT
//!   KEEPS for the addresses the account's paid withdrawals went to, as
//!   the last read said (a payment the vault could not deliver).
//!
//! WHO IS ASKED, AND WHEN. The vault (`vault_status`, `vault_names`,
//! `vault_xpub`, `vault_sign`, `vault_ticket`) and an Ethereum node (the
//! host's `outside` call) are asked ONLY inside six intents, each while
//! the call a view made is open: [`open`] and [`ticket`] (the vault),
//! [`read`], [`quote`] and [`token`] (a node), [`send`] (the vault, then a
//! node). Nothing here spawns a
//! task, waits for a time or follows an event: a live query's answer is
//! made from what is held, and what is held changes only by an intent.
//!
//! NO KEY. A public key comes from the vault and an address is made of it
//! at once; a digest goes to the vault and a signature comes back. Neither
//! a private key nor a phrase is ever here, and the 78 bytes the vault
//! answers (which carry a chain code) are not kept.
//!
//! AN ETHEREUM NODE IS A STRANGER. What it answers is checked for its form
//! and for the network it says it is on, its words are cut before they are
//! shown, and a contract's name for itself is data. What an address holds
//! is the node's word: this part of the wallet proves none of it.

use crate::api::{self, send_state, vault, WALLET_SEED};
use crate::evm::{self, Word};
use crate::{live, logic};
use psibase_client_plugin::host::{self, OutsideRequest, VaultKey, VaultSignItem};
use psibase_client_plugin::page::Page;
use psibase_client_plugin::table::{Row, Table};
use psibase_client_plugin::{self as pcp, kind, table, Error, Result};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::BTreeMap;

/// A phrase the person brought in on the vault's page has such a name.
pub const IMPORTED: &str = "imported/";
/// The most addresses one wallet shows.
pub const MAX_ADDRESSES: u32 = 20;
/// The most wallets of the vault that are listed.
pub const MAX_WALLETS: usize = 32;
/// The most coins a person adds on one network.
pub const MAX_COINS: usize = 32;
/// The most sends kept for one network.
pub const MAX_SENDS: usize = 50;
/// The most requests of one JSON-RPC batch, and the most bytes of one
/// (under the host's bound on a request to an outside host).
pub const MAX_BATCH_CALLS: usize = 100;
pub const MAX_BATCH_BYTES: usize = host::OUTSIDE_CAP - 1;
/// The most characters of a person's own node's address.
pub const MAX_OWN: usize = 200;
/// The most addresses one read asks the bridge's vault about: those of the
/// account's newest paid withdrawals.
pub const MAX_KEPT: usize = 16;

/// The path of the wallet's address `n`: m/44'/60'/0'/0/n, as MetaMask, a
/// Ledger's default and others have it.
pub fn path(n: u32) -> Vec<u32> {
    const HARDENED: u32 = 1 << 31;
    vec![HARDENED | 44, HARDENED | 60, HARDENED, 0, n]
}

// ---------------------------------------------------------------------------
// WHAT IS KEPT ON THE DEVICE
// ---------------------------------------------------------------------------

/// One address of a wallet: PUBLIC. No key is kept.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct KeptAddress {
    /// The wallet: its name in the vault.
    pub seed: String,
    /// The n of m/44'/60'/0'/0/n.
    pub index: u32,
    /// 40 hex digits.
    pub address: String,
}
table!(KeptAddress as "WalletAddress", persistent, (String, u32), |row| (
    row.seed.clone(),
    row.index
));

/// Which wallet is shown. One row.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct KeptShown {
    pub id: u8,
    pub seed: String,
}
table!(KeptShown as "WalletShown", persistent, u8, |row| row.id);

/// The person's choices about one network's nodes.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct KeptServers {
    pub chain_id: u64,
    /// The node asked first, as `servers` lists it; empty: the first listed.
    pub picked: String,
    /// The person's own node, as they gave it (`https://...`); empty: none.
    pub own: String,
    /// The next node is asked when one does not answer.
    pub next: bool,
}
table!(KeptServers as "WalletServers", persistent, u64, |row| row
    .chain_id);

/// The person's choices about one network's BEACON nodes: the same three
/// as for its Ethereum nodes, in a table of their own.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct KeptBeacons {
    pub chain_id: u64,
    pub picked: String,
    pub own: String,
    pub next: bool,
}
table!(KeptBeacons as "WalletBeacons", persistent, u64, |row| row
    .chain_id);

/// WHICH OF THE TWO LISTS of outside hosts: a network's Ethereum nodes
/// (JSON-RPC, what the wallet reads and sends through), or its beacon
/// nodes (the light-client routes, which say what Ethereum made final).
/// A host is on one or the other; the person allows each by its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum List {
    Nodes,
    Beacons,
}

/// A coin the person added on one network, with what its contract said of
/// itself then.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct KeptCoin {
    pub chain_id: u64,
    /// 40 hex digits.
    pub contract: String,
    pub symbol: String,
    pub name: String,
    pub decimals: Option<u8>,
    /// When it was added (milliseconds since 1970).
    pub added: u64,
}
table!(KeptCoin as "WalletCoin", persistent, (u64, String), |row| (
    row.chain_id,
    row.contract.clone()
));

/// Something the wallet sent.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct KeptSend {
    pub chain_id: u64,
    /// 64 hex digits.
    pub hash: String,
    pub from: String,
    /// The coin's contract; empty for ETH.
    pub coin: String,
    pub to: String,
    /// 32 bytes, the big end first.
    pub amount: Vec<u8>,
    pub nonce: u64,
    pub gas: u64,
    pub max_fee: u64,
    pub tip: u64,
    /// When (milliseconds since 1970).
    pub sent: u64,
    /// One of [`send_state`].
    pub state: u8,
    pub block: u64,
}
table!(KeptSend as "WalletSend", persistent, (u64, String), |row| (
    row.chain_id,
    row.hash.clone()
));

// ---------------------------------------------------------------------------
// WHAT IS HELD IN MEMORY
// ---------------------------------------------------------------------------

/// A node as it was when it was last asked.
#[derive(Debug, Clone, Default)]
struct NodeState {
    allowed: Option<bool>,
    answering: Option<bool>,
    said: String,
    answered: u64,
}

/// The last quote: the transaction a send of it signs.
#[derive(Debug, Clone)]
struct Quoted {
    chain_id: u64,
    seed: String,
    index: u32,
    said: api::Quote,
    tx: evm::Tx,
    endpoint: Endpoint,
}

#[derive(Default)]
pub(crate) struct State {
    /// Whose wallet this is.
    user: String,
    /// What is kept on the device was read into what follows.
    loaded: bool,
    /// The vault's state as it last said it; none: not asked.
    vault: Option<u8>,
    /// The phrases the person brought in, as the vault last listed them.
    imported: Vec<String>,
    /// The wallet shown; empty: the app's own.
    shown: String,
    addresses: BTreeMap<(String, u32), String>,
    servers: BTreeMap<u64, KeptServers>,
    /// The same choices about each network's beacon nodes.
    beacons: BTreeMap<u64, KeptServers>,
    /// Of every network, in the order added.
    coins: Vec<KeptCoin>,
    /// Of every network, the newest first.
    sends: Vec<KeptSend>,
    /// What an address holds of a coin (its contract; empty for ETH), and
    /// its count of transactions: as the last read of `read_chain` said.
    held: BTreeMap<(String, String), Word>,
    nonces: BTreeMap<String, u64>,
    /// What the bridge's vault keeps of a coin (its contract; empty for
    /// ETH) for an address, in the coin's smallest part: as the last read
    /// of `read_chain` said. Nothing kept is no entry.
    kept: BTreeMap<(String, String), Word>,
    read_chain: u64,
    as_of: u64,
    reading: bool,
    said: String,
    server: String,
    /// By the list, the network and the node's address.
    nodes: BTreeMap<(List, u64, String), NodeState>,
    /// The contract last asked about, and what it said.
    asked: Option<(u64, api::TokenSaid)>,
    quote: Option<Quoted>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

/// What is held, for who is signed in now: another account's is nobody's.
pub(crate) fn state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let user = host::user();
    STATE.with(|state| {
        let mut state = state.borrow_mut();
        if state.user != user {
            *state = State {
                user,
                ..State::default()
            };
        }
        f(&mut state)
    })
}

/// A new client: nothing is held. For this crate's tests.
#[doc(hidden)]
pub fn reset() {
    STATE.with(|state| *state.borrow_mut() = State::default());
    crate::own::reset();
}

/// Something a live query selects of the wallet changed.
pub(crate) fn tell() {
    live::tell();
}

pub(crate) fn signed_in() -> Result<String> {
    crate::signed_in()
}

/// What a call ends with where somebody else signed in while it waited.
pub(crate) const GONE: &str = "another account signed in meanwhile";

/// What happens after a wait is still for `user`: another account that
/// signed in meanwhile gets nothing of it, in memory or on the device.
pub(crate) fn still(user: &str) -> Result<()> {
    if host::user() == user {
        Ok(())
    } else {
        Err(Error::new(GONE))
    }
}

/// The Ethereum network the wallet is on: the one the bridge is bound to.
pub(crate) async fn chain() -> Result<u64> {
    crate::bridge_now()
        .await?
        .map(|bridge| bridge.chain_id)
        .ok_or_else(|| {
            Error::new(
                "the bridge is not set up on this network, and the wallet is on the Ethereum network the bridge names",
            )
        })
}

/// Every row of a table of this plugin's on the device.
pub(crate) async fn all<R: Row>() -> Result<Vec<R>> {
    let table = Table::<R>::new();
    let (mut rows, mut after) = (Vec::new(), None::<String>);
    loop {
        let page = match &after {
            None => Page::first(100),
            Some(cursor) => Page::after(100, cursor.clone()),
        };
        let found = table.range(page).await?;
        let (more, end) = (
            found.page_info.has_next_page,
            found.page_info.end_cursor.clone(),
        );
        rows.extend(found.edges.into_iter().map(|edge| edge.node));
        if !more || end.is_empty() {
            return Ok(rows);
        }
        after = Some(end);
    }
}

/// Whether what is kept on the device is held in memory, for who is
/// signed in. (A visitor has no wallet: nothing is to be read.)
pub fn loaded() -> bool {
    host::user().is_empty() || state(|s| s.loaded)
}

/// Reads what is kept on the device into memory, once for an account.
pub async fn load() -> Result<()> {
    if loaded() {
        return Ok(());
    }
    let user = host::user();
    let addresses = all::<KeptAddress>().await?;
    let shown = Table::<KeptShown>::new().get(&0).await?;
    let servers = all::<KeptServers>().await?;
    let beacons = all::<KeptBeacons>().await?;
    let moves = all::<crate::own::KeptMove>().await?;
    let mut coins = all::<KeptCoin>().await?;
    let mut sends = all::<KeptSend>().await?;
    coins.sort_by(|a, b| (a.added, &a.contract).cmp(&(b.added, &b.contract)));
    sends.sort_by(|a, b| (b.sent, &b.hash).cmp(&(a.sent, &a.hash)));
    if host::user() != user {
        return Ok(());
    }
    state(|s| {
        // (Whoever read first holds it: an intent may have changed what
        // is held since, and its change is on the device too.)
        if s.loaded {
            return;
        }
        s.addresses = addresses
            .into_iter()
            .map(|row| ((row.seed, row.index), row.address))
            .collect();
        s.shown = shown.map(|row| row.seed).unwrap_or_default();
        s.servers = servers.into_iter().map(|row| (row.chain_id, row)).collect();
        s.beacons = beacons
            .into_iter()
            .map(|row| {
                let choices = KeptServers {
                    chain_id: row.chain_id,
                    picked: row.picked,
                    own: row.own,
                    next: row.next,
                };
                (row.chain_id, choices)
            })
            .collect();
        crate::own::loaded(moves);
        s.coins = coins;
        s.sends = sends;
        s.loaded = true;
    });
    tell();
    Ok(())
}

// ---------------------------------------------------------------------------
// THE NODES
// ---------------------------------------------------------------------------

/// Where a node is: `https://<host><path>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    /// As `servers` lists it: the host, and the path where it is more
    /// than `/`.
    pub address: String,
    /// With its port, if any: what the host's `outside` call takes.
    pub host: String,
    pub path: String,
    /// The person's own.
    pub own: bool,
}

impl Endpoint {
    /// The path of `route` (which begins with `/`) at this node: after
    /// the node's own path, where it has one.
    pub fn at(&self, route: &str) -> String {
        format!("{}{route}", self.path.trim_end_matches('/'))
    }
}

fn endpoint(host: &str, path: &str, own: bool) -> Endpoint {
    Endpoint {
        address: match path {
            "/" => host.to_string(),
            path => format!("{host}{path}"),
        },
        host: host.to_string(),
        path: path.to_string(),
        own,
    }
}

/// The Ethereum nodes the app names for a network: public ones that ask
/// for no key. None for a network it names none for.
///
/// EACH WAS ASKED ON 21 DECEMBER 2026, as a browser asks (from another
/// site, with the check a browser makes first), everything this wallet
/// asks in one request: the nine methods of [`read`], [`quote`] and
/// [`send`] together. Each answered all nine. A public node that takes
/// at most a few questions in one request, wants a key, lacks
/// `eth_maxPriorityFeePerGas`, or does not answer another site's page is
/// of no use here, and several well-known ones are one of these. Such a
/// list goes out of date: a person's own node, in Settings, is the way
/// round it.
pub fn built_in(chain_id: u64) -> Vec<Endpoint> {
    let named: &[(&str, &str)] = match chain_id {
        1 => &[
            ("ethereum-rpc.publicnode.com", "/"),
            ("ethereum.rpc.thirdweb.com", "/"),
            ("public-eth.nownodes.io", "/"),
        ],
        11155111 => &[
            ("ethereum-sepolia-rpc.publicnode.com", "/"),
            ("sepolia.rpc.thirdweb.com", "/"),
        ],
        _ => &[],
    };
    named
        .iter()
        .map(|(host, path)| endpoint(host, path, false))
        .collect()
}

/// The BEACON nodes the app names for a network: public ones that ask for
/// no key and answer another site's page. None for a network it names
/// none for.
///
/// EACH WAS ASKED ON 21 DECEMBER 2026, as a browser asks (from another
/// site): `light_client/finality_update` and `light_client/updates`, the
/// two routes a person's own proof of finality is made of. Each answered
/// both, to any origin. Such a list goes out of date: a person's own
/// beacon node, in Settings, is the way round it.
pub fn built_in_beacons(chain_id: u64) -> Vec<Endpoint> {
    let named: &[(&str, &str)] = match chain_id {
        1 => &[
            ("ethereum-beacon-api.publicnode.com", "/"),
            ("lodestar-mainnet.chainsafe.io", "/"),
        ],
        11155111 => &[
            ("ethereum-sepolia-beacon-api.publicnode.com", "/"),
            ("lodestar-sepolia.chainsafe.io", "/"),
        ],
        _ => &[],
    };
    named
        .iter()
        .map(|(host, path)| endpoint(host, path, false))
        .collect()
}

/// A PERSON'S OWN NODE, as they typed it: `https://`, a host BY NAME of
/// two labels or more (with a port, if any), and a path. `Err`: why it is
/// not taken, in words. Never plain `http`, never a host by number, never
/// a name and password: the host's `outside` call takes none of them, and
/// nothing here makes an exception.
pub fn own_endpoint(text: &str) -> std::result::Result<Endpoint, String> {
    let text = text.trim();
    if text.chars().count() > MAX_OWN {
        return Err(format!("an address has at most {MAX_OWN} characters"));
    }
    if text
        .chars()
        .any(|c| c.is_control() || c.is_whitespace() || c == '#')
    {
        return Err("an address has no space in it and no #".to_string());
    }
    let rest = match text.split_once("://") {
        Some(("https", rest)) => rest,
        Some(("http", _)) => {
            return Err(
                "your own node's address begins https:// (plain http is not taken)".to_string(),
            )
        }
        _ => return Err("your own node's address begins https://".to_string()),
    };
    let (authority, path) = match rest.find('/') {
        Some(at) => (&rest[..at], &rest[at..]),
        None => match rest.find('?') {
            Some(_) => return Err("a path begins with / before any ?".to_string()),
            None => (rest, "/"),
        },
    };
    if authority.contains('@') {
        return Err("an address with a name and password in it is not taken".to_string());
    }
    let (name, port) = match authority.rsplit_once(':') {
        Some((name, port)) => (name, Some(port)),
        None => (authority, None),
    };
    if let Some(port) = port {
        let plain = !port.is_empty() && port.len() <= 5 && port.bytes().all(|b| b.is_ascii_digit());
        if !plain || !(1..=65535).contains(&port.parse::<u32>().unwrap_or(0)) {
            return Err("a port is a number from 1 to 65535".to_string());
        }
    }
    let name = name.to_ascii_lowercase();
    let labels: Vec<&str> = name.split('.').collect();
    let label = |label: &&str| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    if name.len() > 253 || !labels.iter().all(label) {
        return Err("that is not a host's name".to_string());
    }
    if labels
        .last()
        .is_some_and(|last| last.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err("a host by number is not taken: give its name".to_string());
    }
    if labels.len() < 2 {
        return Err("a host's name has a dot in it (two parts or more)".to_string());
    }
    let host = match port {
        Some(port) => format!("{name}:{port}"),
        None => name,
    };
    Ok(endpoint(&host, path, true))
}

/// The person's choices for a network; with none made: the first node
/// listed is asked first, and the next when it does not answer.
fn choices(s: &State, list: List, chain_id: u64) -> KeptServers {
    let chosen = match list {
        List::Nodes => &s.servers,
        List::Beacons => &s.beacons,
    };
    chosen.get(&chain_id).cloned().unwrap_or(KeptServers {
        chain_id,
        next: true,
        ..KeptServers::default()
    })
}

/// The nodes of a network: the app's, then the person's own if any.
fn listed(list: List, chain_id: u64, choices: &KeptServers) -> Vec<Endpoint> {
    let mut listed = match list {
        List::Nodes => built_in(chain_id),
        List::Beacons => built_in_beacons(chain_id),
    };
    if let Ok(own) = own_endpoint(&choices.own) {
        listed.retain(|node| node.address != own.address);
        listed.push(own);
    }
    listed
}

/// The node that is asked first: the one picked, else the first listed.
fn picked(listed: &[Endpoint], choices: &KeptServers) -> Option<usize> {
    listed
        .iter()
        .position(|node| node.address == choices.picked)
        .or((!listed.is_empty()).then_some(0))
}

/// The nodes one read asks, in order: the one picked, then (where the
/// person left that on) the others as listed.
pub(crate) fn candidates(s: &State, list: List, chain_id: u64) -> Vec<Endpoint> {
    let choices = choices(s, list, chain_id);
    let mut listed = listed(list, chain_id, &choices);
    let Some(first) = picked(&listed, &choices) else {
        return vec![];
    };
    let first = listed.remove(first);
    if !choices.next {
        return vec![first];
    }
    listed.insert(0, first);
    listed
}

/// Why a node gave no answer that can be used.
pub(crate) enum Failure {
    /// The client refused: the node is not on the person's list for this
    /// app. Nothing was sent, and nothing is said of the node itself.
    NotAllowed,
    /// No answer came, in the client's words: whether the request reached
    /// the node is not known.
    Silent(String),
    /// It answered, and not usably: why.
    Failing(String),
    /// It answered MORE THAN THE CLIENT TAKES in one answer (the host's
    /// bound on an outside host's answer, `host::OUTSIDE_CAP`): the same
    /// asked for in smaller parts may be taken.
    TooLong,
}

pub(crate) type Answers = BTreeMap<u64, std::result::Result<Value, String>>;

/// What a host that took no answer says when the answer was longer than
/// it takes: both clients say it in these words (the browser's
/// `Supervisor/ui/src/host/outside.ts`, the terminal's `clpsi/src/
/// outside.rs`), after the outside host's name.
const TOO_LONG: &str = "answered more than";

/// A request to a node that came back with no answer: why.
fn unanswered(error: &Error) -> Failure {
    if error.kind() == kind::NOT_ALLOWED {
        return Failure::NotAllowed;
    }
    if error.text().contains(TOO_LONG) {
        return Failure::TooLong;
    }
    Failure::Silent(format!(
        "it did not answer ({})",
        evm::node_words(error.text())
    ))
}

/// One HTTP request to a node: a JSON-RPC batch, and what it answered by
/// each request's id.
pub(crate) async fn post(node: &Endpoint, body: Vec<u8>) -> std::result::Result<Answers, Failure> {
    let request = OutsideRequest {
        method: "POST".to_string(),
        path: node.path.clone(),
        content_type: "application/json".to_string(),
        body,
    };
    match host::outside(node.host.clone(), request).await {
        Err(error) => Err(unanswered(&error)),
        Ok(answer) if answer.status != 200 => Err(Failure::Failing(format!(
            "it answered HTTP {}",
            answer.status
        ))),
        Ok(answer) => evm::answers(&answer.body).map_err(Failure::Failing),
    }
}

/// One `GET` of a beacon node: `route` at the node, and the JSON it
/// answered.
pub(crate) async fn get(node: &Endpoint, route: &str) -> std::result::Result<Value, Failure> {
    let request = OutsideRequest {
        method: "GET".to_string(),
        path: node.at(route),
        content_type: String::new(),
        body: Vec::new(),
    };
    match host::outside(node.host.clone(), request).await {
        Err(error) => Err(unanswered(&error)),
        Ok(answer) if answer.status != 200 => Err(Failure::Failing(format!(
            "it answered HTTP {}",
            answer.status
        ))),
        Ok(answer) => serde_json::from_slice(&answer.body)
            .map_err(|_| Failure::Failing("its answer is not JSON".to_string())),
    }
}

/// Keeps what a node did when it was asked, and answers it in words.
pub(crate) fn mark(
    list: List,
    chain_id: u64,
    node: &Endpoint,
    outcome: std::result::Result<(), &Failure>,
) -> String {
    let now = pcp::now_ms();
    state(|s| {
        let kept = s
            .nodes
            .entry((list, chain_id, node.address.clone()))
            .or_default();
        match outcome {
            Ok(()) => {
                *kept = NodeState {
                    allowed: Some(true),
                    answering: Some(true),
                    said: String::new(),
                    answered: now,
                };
            }
            Err(Failure::NotAllowed) => {
                kept.allowed = Some(false);
                kept.answering = None;
                kept.said = "Not allowed: you have not allowed this app to reach it.".to_string();
            }
            // (No answer: whether the client let the request go at all is
            // not said, and nothing is claimed of it. A refusal it gave
            // before is not said of now either: this time it did not
            // refuse, and the person may have allowed the node since.)
            Err(Failure::Silent(why)) => {
                if kept.allowed == Some(false) {
                    kept.allowed = None;
                }
                kept.answering = Some(false);
                kept.said = format!("Not answering: {why}.");
            }
            Err(Failure::Failing(why)) => {
                kept.allowed = Some(true);
                kept.answering = Some(false);
                kept.said = format!("Not answering: {why}.");
            }
            // (It answered: it is allowed, and there. What it answered
            // was more than is taken at once, which is said of the
            // asking, not of the node.)
            Err(Failure::TooLong) => {
                kept.allowed = Some(true);
                kept.answering = Some(true);
                kept.said = String::new();
                kept.answered = now;
            }
        }
        kept.said.clone()
    })
}

/// The answer to request `id`, which was a call of `method`. `Err`: the
/// node gave none, or refused, in words.
pub(crate) fn answer<'a>(
    answers: &'a Answers,
    id: u64,
    method: &str,
) -> std::result::Result<&'a Value, String> {
    match answers.get(&id) {
        Some(Ok(value)) => Ok(value),
        Some(Err(why)) => Err(format!("it refused {method}: {why}")),
        None => Err(format!("it did not answer {method}")),
    }
}

/// ASKS ONE NODE all of `requests` (the first of which, id 0, asks the
/// network's id), as batches. A NODE OF ANOTHER NETWORK IS REFUSED before
/// anything more is asked of it or taken from it.
pub(crate) async fn ask_one(
    node: &Endpoint,
    chain_id: u64,
    requests: &[Value],
) -> std::result::Result<Answers, Failure> {
    let user = host::user();
    let mut all = Answers::new();
    let bodies = evm::batches(requests, MAX_BATCH_BYTES, MAX_BATCH_CALLS);
    for (n, body) in bodies.into_iter().enumerate() {
        let answered = post(node, body).await;
        // (ANOTHER ACCOUNT SIGNED IN MEANWHILE: the requests that are left
        // are not sent in its session.)
        if host::user() != user {
            return Err(Failure::Silent(GONE.to_string()));
        }
        all.extend(answered?);
        if n > 0 {
            continue;
        }
        let said = answer(&all, 0, "eth_chainId").map_err(Failure::Failing)?;
        match evm::quantity_small(said) {
            Some(id) if id == chain_id => {}
            Some(other) => {
                return Err(Failure::Failing(format!(
                    "it is on Ethereum network {other}, and this wallet is on {chain_id}"
                )))
            }
            None => {
                return Err(Failure::Failing(
                    "it did not say which network it is on".to_string(),
                ))
            }
        }
    }
    Ok(all)
}

/// ASKS THE NODES OF A NETWORK IN TURN until one answers usably: the one
/// picked, then (where the person left that on) the next. `read` makes of
/// a node's answers what was asked for, or says why they cannot be used,
/// which is that node failing. Answers the node that answered, what was
/// made, and what there is to say of the ones before it. `Err`: none
/// answered, in words for a person.
pub(crate) async fn ask<T>(
    chain_id: u64,
    requests: &[Value],
    read: impl Fn(&Answers) -> std::result::Result<T, String>,
) -> std::result::Result<(Endpoint, T, String), String> {
    let nodes = state(|s| candidates(s, List::Nodes, chain_id));
    if nodes.is_empty() {
        return Err(
            "No Ethereum node is set for this network. Give your own in Settings.".to_string(),
        );
    }
    let user = host::user();
    let mut notes: Vec<String> = Vec::new();
    for node in nodes {
        let asked = ask_one(&node, chain_id, requests).await;
        // (ANOTHER ACCOUNT SIGNED IN MEANWHILE: the next node is not asked
        // in its session, and nothing is kept of this one for it.)
        if host::user() != user {
            return Err(GONE.to_string());
        }
        let outcome = match asked {
            Ok(answers) => read(&answers).map_err(Failure::Failing),
            Err(failure) => Err(failure),
        };
        match outcome {
            Ok(made) => {
                mark(List::Nodes, chain_id, &node, Ok(()));
                let note = match notes.is_empty() {
                    true => String::new(),
                    false => format!("{} Using {}.", notes.join(" "), node.address),
                };
                return Ok((node, made, note));
            }
            Err(failure) => notes.push(noted(List::Nodes, chain_id, &node, &failure)),
        }
    }
    tell();
    Err(notes.join(" "))
}

/// Keeps that a node failed, and says it of the node by its address.
pub(crate) fn noted(list: List, chain_id: u64, node: &Endpoint, failure: &Failure) -> String {
    let said = mark(list, chain_id, node, Err(failure));
    match failure {
        Failure::TooLong => format!(
            "{} answered more than this app takes in one answer.",
            node.address
        ),
        _ => format!("{} is {}", node.address, lower_first(&said)),
    }
}

fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}

// ---------------------------------------------------------------------------
// THE INTENTS
// ---------------------------------------------------------------------------

/// The vault's state in words, where there is something to say.
pub fn vault_said(state: u8) -> &'static str {
    match state {
        vault::NONE => "This account has no vault on this device.",
        vault::LOCKED => "Your vault is locked.",
        vault::UNAVAILABLE => "The vault could not be asked.",
        vault::NOT_HERE => {
            "A terminal has no vault: your own Ethereum addresses and coins are in the browser."
        }
        _ => "",
    }
}

pub(crate) fn set_vault(now: u8) {
    state(|s| s.vault = Some(now));
    tell();
}

/// `wallet_open`: see the interface.
pub async fn open(seed: String, more: u32) -> Result<()> {
    let user = signed_in()?;
    load().await?;
    let said = match host::vault_status().await {
        Ok(said) => said,
        // (A terminal: the client has no vault call at all.)
        Err(error) if error.is_unknown_method() => {
            still(&user)?;
            set_vault(vault::NOT_HERE);
            return Ok(());
        }
        Err(error) => return Err(error),
    };
    still(&user)?;
    let now = match said {
        host::vault_state::NONE => vault::NONE,
        host::vault_state::LOCKED => vault::LOCKED,
        host::vault_state::UNLOCKED => vault::READY,
        _ => vault::UNAVAILABLE,
    };
    if now != vault::READY {
        set_vault(now);
        return Ok(());
    }
    // (Locked between two calls: that is its state, not a failure.)
    macro_rules! of_vault {
        ($call:expr) => {
            match $call.await {
                Ok(answer) => {
                    still(&user)?;
                    answer
                }
                Err(error) if error.kind() == kind::VAULT_LOCKED => {
                    still(&user)?;
                    set_vault(vault::LOCKED);
                    return Ok(());
                }
                Err(error) => return Err(error),
            }
        };
    }
    let mut imported: Vec<String> = of_vault!(host::vault_names());
    imported.retain(|name| name.starts_with(IMPORTED) && name.len() <= 32);
    imported.sort();
    imported.dedup();
    imported.truncate(MAX_WALLETS);
    if !seed.is_empty() && seed != WALLET_SEED && !imported.contains(&seed) {
        return Err(Error::new("your vault has no wallet of that name"));
    }
    // The wallet shown: the one asked for, else the one shown before where
    // the vault still has it, else the app's own.
    let before = state(|s| s.shown.clone());
    let shown = match seed.as_str() {
        "" if before.is_empty() || imported.contains(&before) => before.clone(),
        "" | WALLET_SEED => String::new(),
        seed => seed.to_string(),
    };
    if shown != before {
        Table::<KeptShown>::new()
            .put(&KeptShown {
                id: 0,
                seed: shown.clone(),
            })
            .await?;
        still(&user)?;
    }
    state(|s| {
        s.vault = Some(vault::READY);
        s.imported = imported;
        s.shown = shown.clone();
    });
    tell();
    let name = match shown.as_str() {
        "" => WALLET_SEED.to_string(),
        shown => shown.to_string(),
    };
    let held = state(|s| {
        (0..MAX_ADDRESSES)
            .take_while(|n| s.addresses.contains_key(&(name.clone(), *n)))
            .count() as u32
    });
    // (The first address, and `more` beyond those held.)
    let wanted = held.max(1).saturating_add(more);
    if wanted > MAX_ADDRESSES {
        return Err(Error::new(format!(
            "a wallet shows at most {MAX_ADDRESSES} addresses"
        )));
    }
    for index in held..wanted {
        let key = VaultKey {
            seed: name.clone(),
            path: path(index),
            tweak: Vec::new(),
        };
        // (The 78 bytes carry a chain code: the address is made of the
        // key at once, and they are let go.)
        let xpub: Vec<u8> = of_vault!(host::vault_xpub(key));
        let address = evm::address_of_xpub(&xpub)
            .ok_or_else(|| Error::new("the vault's answer is not a public key"))?;
        let row = KeptAddress {
            seed: name.clone(),
            index,
            address: evm::address_text(&address),
        };
        Table::<KeptAddress>::new().put(&row).await?;
        still(&user)?;
        state(|s| s.addresses.insert((row.seed, row.index), row.address));
        tell();
    }
    Ok(())
}

/// A read that is under way: no longer so when this is dropped (it ended,
/// or the call that made it was let go).
struct Reading;

impl Drop for Reading {
    fn drop(&mut self) {
        let _ = STATE.try_with(|state| state.borrow_mut().reading = false);
        tell();
    }
}

/// What one read asks: by the request's id, less one.
enum Asked {
    Balance(String),
    Nonce(String),
    Held(String, String),
    Receipt(String),
    /// What the bridge's vault keeps of a coin for an address.
    Kept(String, String),
}

/// What one read was answered.
enum Said {
    Balance(String, Word),
    Nonce(String, u64),
    /// None: the coin's contract did not answer for that address.
    Held(String, String, Option<Word>),
    /// None: the send is in no block yet. Else whether it did what it
    /// said, and its block.
    Receipt(String, Option<(bool, u64)>),
    /// None: the vault did not answer (none is at that address there).
    Kept(String, String, Option<Word>),
}

/// `wallet_read`: see the interface.
pub async fn read() -> Result<()> {
    let user = signed_in()?;
    let chain_id = chain().await?;
    load().await?;
    still(&user)?;
    if state(|s| std::mem::replace(&mut s.reading, true)) {
        return Ok(());
    }
    tell();
    let _reading = Reading;
    // WHAT THE BRIDGE'S VAULT KEEPS for the addresses the account's paid
    // withdrawals went to (as the plugin holds them: none where no view
    // has shown the account's rows), each with its coin: a payment the
    // vault could not deliver stays there until somebody sends it on.
    let vault = live::bridge_kept()
        .filter(|bridge| bridge.terms.chain_id == chain_id)
        .and_then(|bridge| evm::address_bytes(&bridge.terms.vault));
    let paid = match vault {
        Some(_) => live::paid_kept(MAX_KEPT),
        None => vec![],
    };
    let mut asked: Vec<Asked> = state(|s| {
        let name = match s.shown.as_str() {
            "" => WALLET_SEED,
            shown => shown,
        };
        let addresses: Vec<&String> = s
            .addresses
            .iter()
            .filter(|((seed, _), _)| seed == name)
            .map(|(_, address)| address)
            .collect();
        let mut asked = Vec::new();
        for address in &addresses {
            asked.push(Asked::Balance(address.to_string()));
            asked.push(Asked::Nonce(address.to_string()));
        }
        for coin in s.coins.iter().filter(|coin| coin.chain_id == chain_id) {
            for address in &addresses {
                asked.push(Asked::Held(address.to_string(), coin.contract.clone()));
            }
        }
        for send in &s.sends {
            if send.chain_id == chain_id && send.state == send_state::SENT {
                asked.push(Asked::Receipt(send.hash.clone()));
            }
        }
        asked
    });
    asked.extend(
        paid.into_iter()
            .map(|(coin, address)| Asked::Kept(coin, address)),
    );
    let mut requests = vec![evm::request(0, "eth_chainId", json!([]))];
    for (n, asked) in asked.iter().enumerate() {
        let id = n as u64 + 1;
        let bytes = |address: &str| evm::address_bytes(address).unwrap_or_default();
        requests.push(match asked {
            Asked::Balance(address) => evm::request(
                id,
                "eth_getBalance",
                json!([format!("0x{address}"), "latest"]),
            ),
            Asked::Nonce(address) => evm::request(
                id,
                "eth_getTransactionCount",
                json!([format!("0x{address}"), "latest"]),
            ),
            Asked::Held(address, coin) => {
                evm::call(id, &bytes(coin), &evm::balance_of(&bytes(address)))
            }
            Asked::Receipt(hash) => evm::request(
                id,
                "eth_getTransactionReceipt",
                json!([format!("0x{hash}")]),
            ),
            // (ETH is the coin of all zeros to the vault.)
            Asked::Kept(coin, address) => evm::call(
                id,
                &vault.unwrap_or_default(),
                &logic::claimable(&bytes(coin), &bytes(address)),
            ),
        });
    }
    let found = ask(chain_id, &requests, |answers| {
        let mut said = Vec::with_capacity(asked.len());
        for (n, asked) in asked.iter().enumerate() {
            let id = n as u64 + 1;
            said.push(match asked {
                Asked::Balance(address) => {
                    let value = answer(answers, id, "eth_getBalance")?;
                    let amount = evm::quantity(value)
                        .ok_or("its answer to eth_getBalance is not an amount")?;
                    Said::Balance(address.clone(), amount)
                }
                Asked::Nonce(address) => {
                    let value = answer(answers, id, "eth_getTransactionCount")?;
                    let count = evm::quantity_small(value)
                        .ok_or("its answer to eth_getTransactionCount is not a count")?;
                    Said::Nonce(address.clone(), count)
                }
                // A contract that does not answer (none is there, or it
                // is no coin) is the coin's matter, not the node failing.
                Asked::Held(address, coin) => Said::Held(
                    address.clone(),
                    coin.clone(),
                    match answers.get(&id) {
                        Some(Ok(value)) => evm::data(value)
                            .filter(|data| data.len() == 32)
                            .and_then(|data| evm::word(&data)),
                        Some(Err(_)) => None,
                        None => return Err("it did not answer eth_call".to_string()),
                    },
                ),
                Asked::Receipt(hash) => {
                    let value = answer(answers, id, "eth_getTransactionReceipt")?;
                    let receipt = match value {
                        Value::Null => None,
                        receipt => {
                            let status = evm::quantity_small(&receipt["status"]);
                            let block = evm::quantity_small(&receipt["blockNumber"]);
                            match (status, block) {
                                (Some(status @ (0 | 1)), Some(block)) => Some((status == 1, block)),
                                _ => return Err("its receipt of a send cannot be read".to_string()),
                            }
                        }
                    };
                    Said::Receipt(hash.clone(), receipt)
                }
                // A vault that does not answer (none is at that address
                // on this node's network) is not the node failing.
                Asked::Kept(coin, address) => Said::Kept(
                    coin.clone(),
                    address.clone(),
                    match answers.get(&id) {
                        Some(Ok(value)) => evm::data(value)
                            .filter(|data| data.len() == 32)
                            .and_then(|data| evm::word(&data)),
                        Some(Err(_)) => None,
                        None => return Err("it did not answer eth_call".to_string()),
                    },
                ),
            });
        }
        Ok(said)
    })
    .await;
    still(&user)?;
    let (node, said, note) = match found {
        Ok(found) => found,
        // (What was read before is still shown, as of when it was read.)
        Err(why) => {
            state(|s| s.said = why);
            return Ok(());
        }
    };
    let now = pcp::now_ms();
    let mut settled: Vec<KeptSend> = Vec::new();
    state(|s| {
        s.read_chain = chain_id;
        s.as_of = now;
        s.server = node.address.clone();
        s.said = note;
        // (What the vault keeps is as of this read, whole.)
        s.kept.clear();
        for said in said {
            match said {
                Said::Balance(address, amount) => {
                    s.held.insert((address, String::new()), amount);
                }
                Said::Nonce(address, count) => {
                    s.nonces.insert(address, count);
                }
                Said::Held(address, coin, Some(amount)) => {
                    s.held.insert((address, coin), amount);
                }
                Said::Held(address, coin, None) => {
                    s.held.remove(&(address, coin));
                }
                Said::Kept(coin, address, Some(amount)) if amount != evm::ZERO => {
                    s.kept.insert((coin, address), amount);
                }
                Said::Kept(..) => {}
                Said::Receipt(_, None) => {}
                Said::Receipt(hash, Some((good, block))) => {
                    let sent = s
                        .sends
                        .iter_mut()
                        .find(|send| send.chain_id == chain_id && send.hash == hash);
                    if let Some(send) = sent {
                        send.state = match good {
                            true => send_state::IN_BLOCK,
                            false => send_state::FAILED,
                        };
                        send.block = block;
                        settled.push(send.clone());
                    }
                }
            }
        }
    });
    tell();
    for send in settled {
        Table::<KeptSend>::new().put(&send).await?;
        still(&user)?;
    }
    Ok(())
}

/// What a quote and a send are asked for, read: the address's place in the
/// shown wallet, and the transaction's recipient, value and data.
struct Wanted {
    seed: String,
    index: u32,
    from: String,
    coin: String,
    to: String,
    amount: Word,
}

fn wanted(chain_id: u64, from: &str, coin: &str, to: &str, amount: &[u8]) -> Result<Wanted> {
    let from = logic::address(from)?;
    let to = logic::address(to)?;
    let coin = match coin.trim() {
        "" => String::new(),
        coin => logic::address(coin)?,
    };
    if amount.len() != 32 {
        return Err(Error::new(
            "an amount is 32 bytes: a whole number of the coin's smallest part",
        ));
    }
    let amount = evm::word(amount).unwrap_or(evm::ZERO);
    if amount == evm::ZERO {
        return Err(Error::new("an amount is more than nothing"));
    }
    if to == "0".repeat(40) {
        return Err(Error::new(
            "that is the address of nobody: what is sent there is lost",
        ));
    }
    let found = state(|s| {
        let name = match s.shown.as_str() {
            "" => WALLET_SEED,
            shown => shown,
        };
        let place = s
            .addresses
            .iter()
            .find(|((seed, _), address)| seed == name && **address == from)
            .map(|((seed, index), _)| (seed.clone(), *index));
        let listed = coin.is_empty()
            || s.coins
                .iter()
                .any(|kept| kept.chain_id == chain_id && kept.contract == coin);
        (place, listed)
    });
    let (Some((seed, index)), listed) = found else {
        return Err(Error::new(
            "that is not an address of the wallet that is shown",
        ));
    };
    if !listed {
        return Err(Error::new(
            "that coin is not on your list: add it by its contract first",
        ));
    }
    if !coin.is_empty() && to == coin {
        return Err(Error::new(
            "that is the coin's own contract: coins sent to it are lost",
        ));
    }
    Ok(Wanted {
        seed,
        index,
        from,
        coin,
        to,
        amount,
    })
}

/// The place of `from` (40 hex digits) in the wallet that is shown: its
/// wallet's name in the vault and its number there. None: it is not an
/// address of that wallet.
pub(crate) fn place_of(from: &str) -> Option<(String, u32)> {
    state(|s| {
        let name = match s.shown.as_str() {
            "" => WALLET_SEED,
            shown => shown,
        };
        s.addresses
            .iter()
            .find(|((seed, _), address)| seed == name && address.as_str() == from)
            .map(|((seed, index), _)| (seed.clone(), *index))
    })
}

/// What a node said for a quote.
struct Quoting {
    nonce: u64,
    balance: Word,
    tip: u64,
    base_fee: u64,
    /// `Err`: the node says it would fail, in the node's words.
    estimate: std::result::Result<u64, String>,
    /// Of the coin; none: its contract did not answer.
    held: Option<Word>,
}

/// `wallet_quote`: see the interface.
pub async fn quote(from: String, coin: String, to: String, amount: Vec<u8>) -> Result<api::Quote> {
    let user = signed_in()?;
    let chain_id = chain().await?;
    load().await?;
    still(&user)?;
    let wanted = wanted(chain_id, &from, &coin, &to, &amount)?;
    let bytes = |address: &str| evm::address_bytes(address).unwrap_or_default();
    let (sender, recipient) = (bytes(&wanted.from), bytes(&wanted.to));
    let (tx_to, value, data) = match wanted.coin.as_str() {
        "" => (recipient, wanted.amount, Vec::new()),
        coin => (
            bytes(coin),
            evm::ZERO,
            evm::transfer(&recipient, &wanted.amount),
        ),
    };
    let from_text = evm::data_text(&sender);
    let mut requests = vec![
        evm::request(0, "eth_chainId", json!([])),
        evm::request(1, "eth_getTransactionCount", json!([from_text, "pending"])),
        evm::request(2, "eth_getBalance", json!([from_text, "latest"])),
        evm::request(3, "eth_maxPriorityFeePerGas", json!([])),
        evm::request(4, "eth_feeHistory", json!(["0x1", "latest", []])),
        evm::request(
            5,
            "eth_estimateGas",
            json!([{
                "from": from_text,
                "to": evm::data_text(&tx_to),
                "value": evm::quantity_text(&value),
                "data": evm::data_text(&data),
            }]),
        ),
    ];
    if !wanted.coin.is_empty() {
        requests.push(evm::call(6, &tx_to, &evm::balance_of(&sender)));
    }
    let of_coin = !wanted.coin.is_empty();
    let found = ask(chain_id, &requests, |answers| {
        let number = |id: u64, method: &str| {
            evm::quantity_small(answer(answers, id, method)?)
                .ok_or(format!("its answer to {method} is not a number"))
        };
        let history = answer(answers, 4, "eth_feeHistory")?;
        let base_fee = history["baseFeePerGas"]
            .as_array()
            .and_then(|fees| fees.last())
            .and_then(evm::quantity_small)
            .ok_or("its answer to eth_feeHistory names no base fee")?;
        Ok(Quoting {
            nonce: number(1, "eth_getTransactionCount")?,
            balance: evm::quantity(answer(answers, 2, "eth_getBalance")?)
                .ok_or("its answer to eth_getBalance is not an amount")?,
            tip: number(3, "eth_maxPriorityFeePerGas")?,
            base_fee,
            // (What would fail is the transaction's matter, not the
            // node's: the node answered.)
            estimate: match answers.get(&5) {
                Some(Ok(value)) => evm::quantity_small(value)
                    .ok_or_else(|| "it gave no estimate of the gas".to_string()),
                Some(Err(why)) => Err(why.clone()),
                None => return Err("it did not answer eth_estimateGas".to_string()),
            },
            held: match answers.get(&6) {
                Some(Ok(value)) => evm::data(value)
                    .filter(|data| data.len() == 32)
                    .and_then(|data| evm::word(&data)),
                Some(Err(_)) => None,
                None if of_coin => return Err("it did not answer eth_call".to_string()),
                None => None,
            },
        })
    })
    .await;
    still(&user)?;
    tell();
    let (node, said, _) = found.map_err(Error::new)?;
    // More than is there, said before the node's own word for it.
    if of_coin {
        match said.held {
            None => {
                return Err(Error::new(
                    "the coin's contract did not say what this address holds of it",
                ))
            }
            Some(held) if wanted.amount > held => {
                return Err(Error::new(
                    "that is more than this address holds of the coin",
                ))
            }
            Some(_) => {}
        }
    } else if wanted.amount > said.balance {
        return Err(Error::new("that is more than this address holds"));
    }
    let estimate = said
        .estimate
        .map_err(|why| Error::new(format!("the node says it would fail: {why}")))?;
    let beyond = || Error::new("the node's figures for the fee are beyond counting");
    let gas = estimate.checked_add(estimate / 5).ok_or_else(beyond)?;
    let max_fee = said
        .base_fee
        .checked_mul(2)
        .and_then(|twice| twice.checked_add(said.tip))
        .ok_or_else(beyond)?;
    let likely = said.base_fee.checked_add(said.tip).ok_or_else(beyond)?;
    let fee = evm::word_of(estimate as u128 * likely as u128);
    let fee_most = evm::word_of(gas as u128 * max_fee as u128);
    let needed = match of_coin {
        true => Some(fee_most),
        false => evm::add(&wanted.amount, &fee_most),
    };
    if !needed.is_some_and(|needed| needed <= said.balance) {
        return Err(Error::new(match of_coin {
            true => "this address does not hold the ETH that Ethereum's fee may take",
            false => "this address holds the amount, and not Ethereum's fee on top of it",
        }));
    }
    let quote = api::Quote {
        from: wanted.from,
        coin: wanted.coin,
        to: wanted.to,
        amount: wanted.amount.to_vec(),
        nonce: said.nonce,
        estimate,
        gas,
        base_fee: said.base_fee,
        tip: said.tip,
        max_fee,
        fee: fee.to_vec(),
        fee_most: fee_most.to_vec(),
        server: node.address.clone(),
    };
    let tx = evm::Tx {
        chain_id,
        nonce: said.nonce,
        tip: evm::word_of(said.tip as u128),
        max_fee: evm::word_of(max_fee as u128),
        gas,
        to: tx_to,
        value,
        data,
    };
    state(|s| {
        s.quote = Some(Quoted {
            chain_id,
            seed: wanted.seed,
            index: wanted.index,
            said: quote.clone(),
            tx,
            endpoint: node,
        })
    });
    Ok(quote)
}

/// `wallet_send`: see the interface.
pub async fn send(from: String, coin: String, to: String, amount: Vec<u8>) -> Result<String> {
    let user = signed_in()?;
    let chain_id = chain().await?;
    load().await?;
    still(&user)?;
    let wanted = wanted(chain_id, &from, &coin, &to, &amount)?;
    // EXACTLY WHAT WAS QUOTED: the person was shown that, and nothing else
    // is signed.
    let quoted = state(|s| {
        s.quote.clone().filter(|q| {
            q.chain_id == chain_id
                && q.seed == wanted.seed
                && q.index == wanted.index
                && q.said.from == wanted.from
                && q.said.coin == wanted.coin
                && q.said.to == wanted.to
                && q.said.amount == wanted.amount
        })
    })
    .ok_or_else(|| {
        Error::new("ask what it costs first: what is sent is the quote you were shown")
    })?;
    // Room among the sends: the oldest that is settled makes way.
    let makes_way = state(|s| {
        let here: Vec<&KeptSend> = s.sends.iter().filter(|s| s.chain_id == chain_id).collect();
        match here.len() < MAX_SENDS {
            true => Ok(None),
            false => here
                .iter()
                .rev()
                .find(|send| send.state != send_state::SENT)
                .map(|send| Some(send.hash.clone()))
                .ok_or(()),
        }
    })
    .map_err(|()| {
        Error::new(format!(
            "{MAX_SENDS} sends are not in a block yet: read again before sending more"
        ))
    })?;
    let digest = quoted.tx.digest();
    let item = VaultSignItem {
        kind: host::vault_sign_kind::ECDSA,
        key: VaultKey {
            seed: quoted.seed.clone(),
            path: path(quoted.index),
            tweak: Vec::new(),
        },
        digest: digest.to_vec(),
    };
    let signatures = match host::vault_sign(vec![item]).await {
        Ok(signatures) => signatures,
        Err(error) if error.is_unknown_method() => {
            return Err(Error::new("this client has no vault: nothing was signed"))
        }
        Err(error) => {
            if error.kind() == kind::VAULT_LOCKED && host::user() == user {
                set_vault(vault::LOCKED);
            }
            return Err(error);
        }
    };
    still(&user)?;
    let signature: [u8; 64] = match signatures.as_slice() {
        [signature] => signature.as_slice().try_into().ok(),
        _ => None,
    }
    .ok_or_else(|| Error::new("the vault's answer is not a signature: nothing was sent"))?;
    let sender = evm::address_bytes(&wanted.from).unwrap_or_default();
    // ETHEREUM'S `v`: the vault says none. A signature that is not this
    // address's (a wallet whose phrase changed under its name) is not sent.
    let parity = evm::parity(&digest, &signature, &sender).map_err(|why| {
        Error::new(format!(
            "the vault's signature was not used ({why}): nothing was sent"
        ))
    })?;
    let raw = quoted.tx.signed(parity, &signature);
    let hash = evm::hex(&evm::hash_of(&raw));
    // (A quote is for one send.)
    state(|s| s.quote = None);
    let request = evm::request(1, "eth_sendRawTransaction", json!([evm::data_text(&raw)]));
    let body = format!("[{request}]").into_bytes();
    let posted = post(&quoted.endpoint, body).await;
    still(&user)?;
    let node = &quoted.endpoint.address;
    // Whether the node has it: yes, no, or NOT KNOWN (no usable answer
    // came back; the request may have reached it all the same).
    let outcome = match &posted {
        Ok(answers) => match answers.get(&1) {
            Some(Ok(_)) => Ok(()),
            Some(Err(why)) => {
                mark(List::Nodes, chain_id, &quoted.endpoint, Ok(()));
                tell();
                return Err(Error::new(format!("the node refused it: {why}")));
            }
            None => Err(format!(
                "{node} gave no answer to the send. It may or may not have taken it"
            )),
        },
        Err(Failure::NotAllowed) => {
            mark(
                List::Nodes,
                chain_id,
                &quoted.endpoint,
                Err(&Failure::NotAllowed),
            );
            tell();
            return Err(Error::of(
                kind::NOT_ALLOWED,
                format!("you have not allowed this app to reach {node}: nothing was sent"),
            ));
        }
        Err(failure @ (Failure::Silent(why) | Failure::Failing(why))) => {
            mark(List::Nodes, chain_id, &quoted.endpoint, Err(failure));
            Err(format!(
                "{node} gave no answer to the send ({why}). It may or may not have taken it"
            ))
        }
        Err(Failure::TooLong) => Err(format!(
            "{node} answered the send with more than this app takes. It may or may not have taken it"
        )),
    };
    if outcome.is_ok() {
        mark(List::Nodes, chain_id, &quoted.endpoint, Ok(()));
    }
    let row = KeptSend {
        chain_id,
        hash: hash.clone(),
        from: wanted.from,
        coin: wanted.coin,
        to: wanted.to,
        amount: wanted.amount.to_vec(),
        nonce: quoted.said.nonce,
        gas: quoted.said.gas,
        max_fee: quoted.said.max_fee,
        tip: quoted.said.tip,
        sent: pcp::now_ms(),
        state: send_state::SENT,
        block: 0,
    };
    // Shown at once, then kept: a send that is out is never left unsaid
    // because the device could not write it down.
    state(|s| {
        if let Some(gone) = &makes_way {
            s.sends
                .retain(|send| !(send.chain_id == chain_id && send.hash == *gone));
        }
        s.sends.insert(0, row.clone());
    });
    tell();
    if let Some(gone) = makes_way {
        Table::<KeptSend>::new().erase(&(chain_id, gone)).await?;
        still(&user)?;
    }
    Table::<KeptSend>::new().put(&row).await?;
    match outcome {
        Ok(()) => Ok(hash),
        Err(why) => Err(Error::new(format!(
            "{why}. It is kept among what you sent: a read will say if it is in a block."
        ))),
    }
}

/// `wallet_token`: see the interface.
pub async fn token(contract: String) -> Result<api::TokenSaid> {
    let user = signed_in()?;
    let chain_id = chain().await?;
    load().await?;
    still(&user)?;
    let contract = logic::address(&contract)?;
    let at = evm::address_bytes(&contract).unwrap_or_default();
    let requests = vec![
        evm::request(0, "eth_chainId", json!([])),
        evm::call(1, &at, &evm::DECIMALS),
        evm::call(2, &at, &evm::SYMBOL),
        evm::call(3, &at, &evm::NAME),
    ];
    let found = ask(chain_id, &requests, |answers| {
        let said = |id: u64| match answers.get(&id) {
            Some(Ok(value)) => Ok(evm::data(value)),
            // (A contract that refuses a call is the contract's matter.)
            Some(Err(_)) => Ok(None),
            None => Err("it did not answer eth_call".to_string()),
        };
        Ok((said(1)?, said(2)?, said(3)?))
    })
    .await;
    still(&user)?;
    tell();
    let (_, (decimals, symbol, name), _) = found.map_err(Error::new)?;
    let said = api::TokenSaid {
        contract,
        symbol: symbol
            .and_then(|answer| evm::said(&answer))
            .unwrap_or_default(),
        name: name
            .and_then(|answer| evm::said(&answer))
            .unwrap_or_default(),
        decimals: decimals.and_then(|answer| evm::decimals(&answer)),
    };
    if said.symbol.is_empty() && said.name.is_empty() && said.decimals.is_none() {
        return Err(Error::new(
            "nothing at that address answers as a coin on this network",
        ));
    }
    state(|s| s.asked = Some((chain_id, said.clone())));
    Ok(said)
}

/// `wallet_add_token`: see the interface.
pub async fn add_token(contract: String) -> Result<()> {
    let user = signed_in()?;
    let chain_id = chain().await?;
    load().await?;
    still(&user)?;
    let contract = logic::address(&contract)?;
    let (asked, listed, count) = state(|s| {
        let here = |coin: &&KeptCoin| coin.chain_id == chain_id;
        (
            s.asked
                .clone()
                .filter(|(chain, said)| *chain == chain_id && said.contract == contract)
                .map(|(_, said)| said),
            s.coins
                .iter()
                .filter(here)
                .any(|coin| coin.contract == contract),
            s.coins.iter().filter(here).count(),
        )
    });
    if listed {
        return Err(Error::new("that coin is on your list already"));
    }
    let Some(said) = asked else {
        return Err(Error::new(
            "what the contract says of itself is shown first, then it is added",
        ));
    };
    if count >= MAX_COINS {
        return Err(Error::new(format!(
            "a list holds at most {MAX_COINS} coins: take one off first"
        )));
    }
    let row = KeptCoin {
        chain_id,
        contract: said.contract,
        symbol: said.symbol,
        name: said.name,
        decimals: said.decimals,
        added: pcp::now_ms(),
    };
    Table::<KeptCoin>::new().put(&row).await?;
    still(&user)?;
    state(|s| {
        s.asked = None;
        s.coins.push(row);
    });
    tell();
    Ok(())
}

/// `wallet_remove_token`: see the interface.
pub async fn remove_token(contract: String) -> Result<()> {
    let user = signed_in()?;
    let chain_id = chain().await?;
    load().await?;
    still(&user)?;
    let contract = logic::address(&contract)?;
    let here = |coin: &KeptCoin| coin.chain_id == chain_id && coin.contract == contract;
    if !state(|s| s.coins.iter().any(here)) {
        return Err(Error::new("that coin is not on your list"));
    }
    Table::<KeptCoin>::new()
        .erase(&(chain_id, contract.clone()))
        .await?;
    still(&user)?;
    state(|s| {
        s.coins.retain(|coin| !here(coin));
        s.held.retain(|(_, coin), _| *coin != contract);
        if s.quote.as_ref().is_some_and(|q| q.said.coin == contract) {
            s.quote = None;
        }
    });
    tell();
    Ok(())
}

/// `wallet_ticket`: see the interface.
pub async fn ticket(kind: u8) -> Result<String> {
    let user = signed_in()?;
    load().await?;
    still(&user)?;
    // What the vault answered, for who asked. A terminal has no vault; a
    // locked one is said as its state too.
    fn of_vault<T>(answer: Result<T>, user: &str) -> Result<T> {
        match answer {
            Ok(answer) => {
                still(user)?;
                Ok(answer)
            }
            Err(error) if error.is_unknown_method() => Err(Error::new("this client has no vault")),
            Err(error) => {
                if error.kind() == kind::VAULT_LOCKED && host::user() == user {
                    set_vault(vault::LOCKED);
                }
                Err(error)
            }
        }
    }
    let seed = match kind {
        host::vault_ticket_kind::SHOW => state(|s| match s.shown.as_str() {
            "" => WALLET_SEED.to_string(),
            shown => shown.to_string(),
        }),
        // (The name is the plugin's to pick: the next that is free.)
        host::vault_ticket_kind::BRING_IN => {
            let taken = of_vault(host::vault_names().await, &user)?;
            (1..=MAX_WALLETS)
                .map(|n| format!("{IMPORTED}{n}"))
                .find(|name| !taken.contains(name))
                .ok_or_else(|| {
                    Error::new(format!(
                        "this app shows at most {MAX_WALLETS} wallets brought in"
                    ))
                })?
        }
        _ => return Err(Error::new("a phrase is shown (1) or brought in (2)")),
    };
    of_vault(host::vault_ticket(kind, &seed).await, &user)
}

/// Changes the person's choices for the bridge's network, and keeps them.
async fn choose(
    list: List,
    change: impl FnOnce(u64, &mut KeptServers) -> Result<()>,
) -> Result<()> {
    let user = signed_in()?;
    let chain_id = chain().await?;
    load().await?;
    still(&user)?;
    let mut row = state(|s| choices(s, list, chain_id));
    change(chain_id, &mut row)?;
    match list {
        List::Nodes => Table::<KeptServers>::new().put(&row).await?,
        List::Beacons => {
            let kept = KeptBeacons {
                chain_id: row.chain_id,
                picked: row.picked.clone(),
                own: row.own.clone(),
                next: row.next,
            };
            Table::<KeptBeacons>::new().put(&kept).await?
        }
    }
    still(&user)?;
    state(|s| match list {
        List::Nodes => {
            s.servers.insert(chain_id, row);
            // (A quote names the node it is sent to: the choice may have
            // changed which that is.)
            s.quote = None;
        }
        List::Beacons => {
            s.beacons.insert(chain_id, row);
        }
    });
    if list == List::Nodes {
        crate::own::nodes_changed();
    }
    tell();
    Ok(())
}

/// `servers_pick` and `beacons_pick`: see the interface.
pub async fn pick(list: List, address: String) -> Result<()> {
    choose(list, |chain_id, row| {
        let address = address.trim();
        if !listed(list, chain_id, row)
            .iter()
            .any(|node| node.address == address)
        {
            return Err(Error::new("that is not one of the nodes listed"));
        }
        row.picked = address.to_string();
        Ok(())
    })
    .await
}

/// `servers_own` and `beacons_own`: see the interface.
pub async fn own(list: List, address: String) -> Result<()> {
    choose(list, |_, row| {
        let was = own_endpoint(&row.own).ok().map(|node| node.address);
        let now = match address.trim() {
            "" => None,
            address => Some(own_endpoint(address).map_err(Error::new)?),
        };
        // (The node that was picked, if it was the person's own, is the
        // new one; with none, the first listed again.)
        if was.is_some_and(|was| was == row.picked) {
            row.picked = now
                .as_ref()
                .map(|node| node.address.clone())
                .unwrap_or_default();
        }
        row.own = match now {
            Some(_) => address.trim().to_string(),
            None => String::new(),
        };
        Ok(())
    })
    .await
}

/// `servers_next` and `beacons_next`: see the interface.
pub async fn next(list: List, on: bool) -> Result<()> {
    choose(list, |_, row| {
        row.next = on;
        Ok(())
    })
    .await
}

// ---------------------------------------------------------------------------
// WHAT A LIVE QUERY IS ANSWERED
// ---------------------------------------------------------------------------

fn send_shown(send: &KeptSend) -> api::WalletSend {
    api::WalletSend {
        hash: send.hash.clone(),
        from: send.from.clone(),
        coin: send.coin.clone(),
        to: send.to.clone(),
        amount: send.amount.clone(),
        nonce: send.nonce,
        gas: send.gas,
        max_fee: send.max_fee,
        tip: send.tip,
        sent: send.sent,
        state: send.state,
        block: send.block,
    }
}

/// The wallet on the network `chain_id`, from what is held. `None`: what
/// is kept on the device is not read yet ([`load`]).
pub fn wallet_shown(chain_id: u64) -> Option<api::Wallet> {
    state(|s| {
        if !s.loaded {
            return None;
        }
        let name = match s.shown.as_str() {
            "" => WALLET_SEED,
            shown => shown,
        };
        let coins: Vec<&KeptCoin> = s
            .coins
            .iter()
            .filter(|coin| coin.chain_id == chain_id)
            .collect();
        // (What was read of another network says nothing of this one.)
        let read = s.read_chain == chain_id;
        let addresses = s
            .addresses
            .iter()
            .filter(|((seed, _), _)| seed == name)
            .map(|((_, index), address)| {
                let held = |contract: &str| {
                    s.held
                        .get(&(address.clone(), contract.to_string()))
                        .filter(|_| read)
                        .map(|amount| api::WalletHeld {
                            contract: contract.to_string(),
                            amount: amount.to_vec(),
                        })
                };
                api::WalletAddress {
                    index: *index,
                    address: address.clone(),
                    nonce: s.nonces.get(address).copied().filter(|_| read),
                    held: std::iter::once("")
                        .chain(coins.iter().map(|coin| coin.contract.as_str()))
                        .filter_map(held)
                        .collect(),
                }
            })
            .collect();
        let mut wallets = vec![WALLET_SEED.to_string()];
        wallets.extend(s.imported.iter().cloned());
        if !wallets.iter().any(|wallet| wallet == name) {
            wallets.push(name.to_string());
        }
        let vault = s.vault.unwrap_or(vault::NOT_ASKED);
        let mut shown_coins = vec![api::WalletCoin {
            contract: String::new(),
            symbol: "ETH".to_string(),
            name: "Ether".to_string(),
            decimals: Some(18),
        }];
        shown_coins.extend(coins.iter().map(|coin| api::WalletCoin {
            contract: coin.contract.clone(),
            symbol: coin.symbol.clone(),
            name: coin.name.clone(),
            decimals: coin.decimals,
        }));
        Some(api::Wallet {
            chain_id,
            vault,
            vault_said: vault_said(vault).to_string(),
            wallets,
            shown: name.to_string(),
            addresses,
            coins: shown_coins,
            sends: s
                .sends
                .iter()
                .filter(|send| send.chain_id == chain_id)
                .take(MAX_SENDS)
                .map(send_shown)
                .collect(),
            reading: s.reading,
            as_of: if read { s.as_of } else { 0 },
            server: if read {
                s.server.clone()
            } else {
                String::new()
            },
            said: s.said.clone(),
        })
    })
}

/// The nodes of the network `chain_id` and the person's choices, from what
/// is held. `None`: what is kept on the device is not read yet.
/// WHAT THE CONTRACT AT `contract` (hex) SAYS ITS SYMBOL IS, as the
/// wallet's list for the network holds it: a stranger's word, read when
/// the person put the coin on their list. None: it is not on the list
/// (or the list is not held yet), or the contract said none.
pub fn said_of(chain_id: u64, contract: &str) -> Option<String> {
    state(|s| {
        s.coins
            .iter()
            .find(|coin| coin.chain_id == chain_id && coin.contract == contract)
            .map(|coin| coin.symbol.clone())
            .filter(|symbol| !symbol.is_empty())
    })
}

/// What the bridge's vault keeps on the network `chain_id`, as the last
/// read said: each coin's contract (hex; empty for ETH), the address it is
/// kept for (hex), and how much in the coin's smallest part. Nothing where
/// no read of that network was made.
pub fn kept_shown(chain_id: u64) -> Vec<(String, String, Word)> {
    state(|s| {
        if s.read_chain != chain_id {
            return vec![];
        }
        s.kept
            .iter()
            .map(|((coin, address), amount)| (coin.clone(), address.clone(), *amount))
            .collect()
    })
}

pub fn servers_shown(list: List, chain_id: u64) -> Option<api::Servers> {
    state(|s| {
        if !s.loaded {
            return None;
        }
        let choices = choices(s, list, chain_id);
        let listed = listed(list, chain_id, &choices);
        let first = picked(&listed, &choices);
        Some(api::Servers {
            chain_id,
            own: listed
                .iter()
                .find(|node| node.own)
                .map(|node| node.address.clone())
                .unwrap_or_default(),
            next: choices.next,
            servers: listed
                .iter()
                .enumerate()
                .map(|(n, node)| {
                    let kept = s
                        .nodes
                        .get(&(list, chain_id, node.address.clone()))
                        .cloned()
                        .unwrap_or_default();
                    api::Server {
                        address: node.address.clone(),
                        host: node.host.clone(),
                        own: node.own,
                        picked: first == Some(n),
                        allowed: kept.allowed,
                        answering: kept.answering,
                        said: kept.said,
                        answered: kept.answered,
                    }
                })
                .collect(),
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_persons_own_node_is_https_and_a_name() {
        let good = |text: &str, address: &str, host: &str, path: &str| {
            let node = own_endpoint(text).unwrap_or_else(|why| panic!("{text}: {why}"));
            assert_eq!(
                (
                    node.address.as_str(),
                    node.host.as_str(),
                    node.path.as_str()
                ),
                (address, host, path)
            );
            assert!(node.own);
        };
        good("https://node.example", "node.example", "node.example", "/");
        good("https://node.example/", "node.example", "node.example", "/");
        good(
            " https://Node.Example:8545/rpc ",
            "node.example:8545/rpc",
            "node.example:8545",
            "/rpc",
        );
        good(
            "https://mainnet.example.org/v3/abc?key=1",
            "mainnet.example.org/v3/abc?key=1",
            "mainnet.example.org",
            "/v3/abc?key=1",
        );
        good(
            "https://outside.localhost:40123",
            "outside.localhost:40123",
            "outside.localhost:40123",
            "/",
        );
        for (bad, why) in [
            ("", "begins https://"),
            ("node.example", "begins https://"),
            ("http://node.example", "plain http is not taken"),
            ("HTTP://node.example", "begins https://"),
            ("ws://node.example", "begins https://"),
            ("https://localhost", "has a dot in it"),
            ("https://localhost:8545", "has a dot in it"),
            ("https://127.0.0.1", "by number"),
            ("https://127.0.0.1:8545/", "by number"),
            ("https://10.1", "by number"),
            ("https://[::1]:8545", "not a host's name"),
            ("https://user:pw@node.example", "name and password"),
            ("https://node.example:0", "a port is"),
            ("https://node.example:65536", "a port is"),
            ("https://node.example:80a", "a port is"),
            ("https://node.example:", "a port is"),
            ("https://-node.example", "not a host's name"),
            ("https://node..example", "not a host's name"),
            ("https://node_one.example", "not a host's name"),
            ("https://node.example/a b", "no space"),
            ("https://node.example/#top", "no space in it and no #"),
            ("https://node.example?x=1", "a path begins with /"),
            ("https://", "not a host's name"),
        ] {
            let said = own_endpoint(bad).unwrap_err();
            assert!(said.contains(why), "{bad}: {said}");
        }
        let long = format!("https://node.example/{}", "a".repeat(MAX_OWN));
        assert!(own_endpoint(&long).unwrap_err().contains("at most"));
    }

    #[test]
    fn the_nodes_the_app_names_are_by_network() {
        let addresses = |chain_id: u64| -> Vec<String> {
            built_in(chain_id)
                .into_iter()
                .map(|node| node.address)
                .collect()
        };
        assert_eq!(
            addresses(1),
            [
                "ethereum-rpc.publicnode.com",
                "ethereum.rpc.thirdweb.com",
                "public-eth.nownodes.io"
            ]
        );
        assert_eq!(
            addresses(11155111),
            [
                "ethereum-sepolia-rpc.publicnode.com",
                "sepolia.rpc.thirdweb.com"
            ]
        );
        assert!(addresses(1337).is_empty());
        assert!(addresses(0).is_empty());
        // Each is a host the client's outside call takes: a name, no
        // scheme, a path of its own.
        for node in built_in(1).into_iter().chain(built_in(11155111)) {
            let again = own_endpoint(&format!("https://{}{}", node.host, node.path)).unwrap();
            assert_eq!(
                (again.host, again.path, again.address),
                (node.host, node.path, node.address)
            );
            assert!(!node.own);
        }
    }

    #[test]
    fn the_path_is_the_one_other_wallets_use() {
        assert_eq!(
            path(3),
            [0x8000_002c, 0x8000_003c, 0x8000_0000, 0, 3],
            "m/44'/60'/0'/0/3"
        );
    }
}
