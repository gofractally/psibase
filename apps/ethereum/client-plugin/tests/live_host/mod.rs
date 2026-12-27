//! The host of the live-query tests: the broker's messages delivered by
//! hand (`rt::testing`), the live queries a view has open, the node's
//! answers given by the test (each read with the block it is as of), the
//! wallet's and the relay's plugins played by the test, the bridge's UI
//! events as a subscriber is sent them, and queries prepared against the
//! schema the plugin publishes. The plugin's tables on the device are
//! played here as EMPTY ones (the wallet's list of coins is read when
//! this app's own view is shown a coin), unless a test plays them itself
//! ([`play_tables`]; the wallet's tests do).
#![allow(dead_code)]

use ethereum_client_plugin::__dispatcher as plugin;
use psibase_client_plugin::envelope::{Envelope, CANCEL, ERROR, HOST, NEXT, OK};
use psibase_client_plugin::host::{self, api::args};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::{Stamp, Stamped};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

pub const VIEW: &str = "eth/view";
pub const APP: &str = "eth";
pub const WALLET: &str = "tokens";
pub const RELAY: &str = "ethrelay";

thread_local! {
    static OUT: RefCell<Vec<Envelope>> = RefCell::default();
    static ITEMS: RefCell<BTreeMap<u64, Vec<Live>>> = RefCell::default();
    static ENDED: RefCell<BTreeMap<u64, String>> = RefCell::default();
    /// The block the node's reads are as of.
    static HEAD: Cell<u32> = const { Cell::new(30) };
    /// The plugin's tables on the device are answered here, as empty.
    static TABLES: Cell<bool> = const { Cell::new(true) };
    /// How many reads of a table were answered here.
    static TABLE_READS: Cell<u32> = const { Cell::new(0) };
}

/// Whether the plugin's tables on the device are answered here, as empty
/// ones (so at a start), or left to the test.
pub fn play_tables(here: bool) {
    TABLES.with(|t| t.set(here));
}

/// How many reads of the plugin's tables on the device were answered here
/// since the client started.
pub fn table_reads() -> u32 {
    TABLE_READS.with(Cell::get)
}

/// Runs the plugin until it waits, filing what it sent.
pub fn settle() {
    broker::tick();
    loop {
        let sent = broker::sent();
        if sent.is_empty() {
            return;
        }
        file(sent);
    }
}

fn file(sent: Vec<Envelope>) {
    for e in sent {
        if TABLES.with(Cell::get) && e.in_reply_to.is_none() {
            // The plugin's tables on the device: empty ones.
            let empty = psibase_client_plugin::store::Store::default();
            let answer = match e.method.as_str() {
                "table_get" => {
                    let a: args::table_get = psio::from_pssz(&e.body).unwrap();
                    Some(psio::to_pssz(&empty.get(&a.table, &a.key)))
                }
                "table_range" => {
                    let a: args::table_range = psio::from_pssz(&e.body).unwrap();
                    Some(psio::to_pssz(&empty.range(&a.table, &a.page).unwrap()))
                }
                _ => None,
            };
            if let Some(answer) = answer {
                TABLE_READS.with(|n| n.set(n.get() + 1));
                broker::reply(plugin, e.request, OK, answer);
                continue;
            }
        }
        match (e.in_reply_to, e.method.as_str()) {
            (Some(request), NEXT) => {
                let item = psio::from_pssz::<Live>(&e.body).expect("a live query's item");
                ITEMS.with(|i| i.borrow_mut().entry(request).or_default().push(item));
            }
            (Some(request), ERROR) if e.to != HOST => {
                let why = psio::from_pssz::<String>(&e.body).unwrap_or_default();
                ENDED.with(|x| x.borrow_mut().insert(request, why));
            }
            _ => OUT.with(|o| o.borrow_mut().push(e)),
        }
    }
}

/// What the plugin sent by `method` and nobody took yet.
pub fn take(method: &str) -> Vec<Envelope> {
    settle();
    OUT.with(|o| {
        let mut out = o.borrow_mut();
        let (taken, rest) = out.drain(..).partition(|e| e.method == method);
        *out = rest;
        taken
    })
}

/// A new client with `user` signed in ("": a visitor), with nothing asked yet.
pub fn start(user: &str) {
    start_at(user, 1_000);
}

/// The same, at a time of the test's choosing (milliseconds since 1970).
pub fn start_at(user: &str, now: u64) {
    broker::reset();
    broker::set_now(now);
    ethereum_client_plugin::live::reset();
    OUT.with(|o| o.borrow_mut().clear());
    ITEMS.with(|i| i.borrow_mut().clear());
    ENDED.with(|x| x.borrow_mut().clear());
    HEAD.with(|h| h.set(30));
    TABLES.with(|t| t.set(true));
    TABLE_READS.with(|n| n.set(0));
    login(user);
}

/// The block the node's reads are as of from here on.
pub fn head(block: u32) {
    HEAD.with(|h| h.set(block));
}

/// The requests of the subscriptions to the service the plugin asked for
/// and nobody took yet.
pub fn subscriptions() -> Vec<u64> {
    take("subscribe").into_iter().map(|e| e.request).collect()
}

/// The plugin's one subscription to its service.
pub fn subscription() -> u64 {
    let found = subscriptions();
    assert_eq!(found.len(), 1, "one subscription");
    found[0]
}

/// `user` signs in at the same client.
pub fn login(user: &str) {
    broker::login(plugin, user, APP, "c0ffee");
    settle();
}

/// The node's next word on the subscription: `block`, with these events
/// (each the body a subscriber is sent).
pub fn block(subscription: u64, block: u32, events: Vec<Vec<u8>>) {
    let update = host::Update {
        block,
        answer: None,
        events,
        time: None,
    };
    broker::reply(plugin, subscription, NEXT, psio::to_pssz(&update));
    settle();
}

pub fn reply(request: u64, method: &str, body: Vec<u8>) {
    broker::reply(plugin, request, method, body);
    settle();
}

/// The reads the plugin asked of the node and nobody answered yet: each
/// with its request and its query's text.
pub fn queries() -> Vec<(u64, String)> {
    take("read")
        .into_iter()
        .map(|e| {
            let asked = psio::from_pssz::<args::read>(&e.body).unwrap().request.body;
            (e.request, String::from_utf8(asked).unwrap())
        })
        .collect()
}

/// The node's answer to a read: these members of `data`, as of the head.
pub fn data(members: &str) -> Vec<u8> {
    psio::to_pssz(&Stamped {
        body: format!(r#"{{"data":{{{members}}}}}"#).into_bytes(),
        block: Some(Stamp {
            number: HEAD.with(Cell::get),
            id: String::new(),
        }),
    })
}

/// A UI event of the service as a subscriber is sent it.
pub fn event(event: ethbridge::ui::BridgeUi) -> Vec<u8> {
    use psibase::UiEvents;
    let bit = 1u64 << event.ui_event_bit();
    let data = event.into_data();
    let mut body = Vec::new();
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(
        &psibase::AccountNumber::from_exact(APP)
            .unwrap()
            .value
            .to_le_bytes(),
    );
    body.extend_from_slice(&((1u64 << 56) | bit).to_le_bytes());
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(&data);
    body
}

pub fn account(name: &str) -> psibase::AccountNumber {
    psibase::AccountNumber::from_exact(name).unwrap()
}

/// Bytes of an event (an address: 20, a hash: 32), of their hex digits;
/// of no digits, zeros (a block there is none of yet).
pub fn bytes<const N: usize>(hex: &str) -> [u8; N] {
    let mut bytes = [0; N];
    if !hex.is_empty() {
        assert_eq!(hex.len(), 2 * N, "{hex}");
        for (at, byte) in bytes.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&hex[2 * at..2 * at + 2], 16).unwrap();
        }
    }
    bytes
}

/// This app's own view opens a live query, as request `request`.
pub fn open(request: u64, query: Vec<u8>) -> u64 {
    open_as(request, VIEW, APP, query)
}

pub fn open_as(request: u64, from: &str, origin: &str, query: Vec<u8>) -> u64 {
    ITEMS.with(|i| i.borrow_mut().remove(&request));
    ENDED.with(|x| x.borrow_mut().remove(&request));
    rt::deliver(
        Envelope {
            instance: rt::instance(),
            request,
            from: from.to_string(),
            origin: Some(origin.to_string()),
            method: "live".to_string(),
            body: psio::to_pssz(&(query,)),
            ..Envelope::default()
        },
        plugin,
    );
    settle();
    request
}

/// The answers the query was given since they were last taken.
pub fn items(request: u64) -> Vec<Live> {
    settle();
    ITEMS.with(|i| i.borrow_mut().remove(&request).unwrap_or_default())
}

/// Why the live query ended, if it has.
pub fn ended(request: u64) -> Option<String> {
    settle();
    ENDED.with(|x| x.borrow().get(&request).cloned())
}

/// The view lets go of a live query.
pub fn withdraw(request: u64) {
    rt::deliver(
        Envelope {
            instance: rt::instance(),
            from: HOST.to_string(),
            method: CANCEL.to_string(),
            body: psio::to_pssz(&request),
            ..Envelope::default()
        },
        plugin,
    );
    settle();
}

/// The live queries the plugin opened on the plugin of `app` and nobody
/// took yet: each request, and the query's bytes. (What it opened on
/// another app's stays where it is.)
fn watches(app: &str) -> Vec<(u64, Vec<u8>)> {
    settle();
    OUT.with(|o| {
        let mut out = o.borrow_mut();
        let (taken, rest): (Vec<Envelope>, Vec<Envelope>) = out
            .drain(..)
            .partition(|e| e.method == "live" && e.to == app);
        *out = rest;
        taken
    })
    .into_iter()
    .map(|e| (e.request, psio::from_pssz::<(Vec<u8>,)>(&e.body).unwrap().0))
    .collect()
}

/// The live queries the plugin opened on the wallet's plugin and nobody
/// took yet.
pub fn wallet_queries() -> Vec<(u64, Vec<u8>)> {
    watches(WALLET)
}

/// The live queries the plugin opened on the relay's plugin and nobody
/// took yet.
pub fn relay_queries() -> Vec<(u64, Vec<u8>)> {
    watches(RELAY)
}

/// The relay's plugin's next answer to the plugin's query `request`: a
/// relay whose finalized slot is `slot`, holding the headers `first` to
/// `last`, as of `block`, with the relay's plugin kept current or not.
pub fn relay_says(request: u64, block: u32, followed: bool, slot: u64, first: u64, last: u64) {
    let item = Live {
        block,
        pending: false,
        followed,
        answer: ethereum_client_plugin::live::relay_answer(true, slot, first, last, false),
    };
    reply(request, NEXT, psio::to_pssz(&item));
}

/// The wallet's next answer to the plugin's query `request`: what the
/// bridge holds for the account (the row of kind 16 of `token`), as of
/// `block`, with the wallet kept current or not.
pub fn wallet_says(request: u64, block: u32, followed: bool, token: u32, amount: &str) {
    let item = Live {
        block,
        pending: false,
        followed,
        answer: ethereum_client_plugin::live::wallet_answer(&[(token, 16, 0, amount)]),
    };
    reply(request, NEXT, psio::to_pssz(&item));
}

/// The wallet's next answer to the plugin's query `request`, whole: these
/// rows of what is held (token, kind, tag, amount) and these tokens
/// (number, name, label), as of `block`.
pub fn wallet_says_all(
    request: u64,
    block: u32,
    followed: bool,
    rows: &[(u32, u8, u64, &str)],
    tokens: &[(u32, &str, &str)],
) {
    let item = Live {
        block,
        pending: false,
        followed,
        answer: ethereum_client_plugin::live::wallet_answer_named(rows, tokens),
    };
    reply(request, NEXT, psio::to_pssz(&item));
}

/// A query prepared against the schema the plugin publishes, as a view
/// has it when it is built; here, with the compiler at hand.
pub struct Prepared {
    schema: psio::graphql::GqlSchema,
    query: psio::graphql::Query,
}

impl Prepared {
    pub fn new(text: &str) -> Prepared {
        let schema = psio::graphql::GqlSchema::from_bytes(include_bytes!("../../api/schema.bin"))
            .expect("the published schema");
        let query = psio::graphql::Query::prepare(
            &schema,
            text,
            None,
            &psio::graphql::Variables::new(),
            None,
        )
        .unwrap_or_else(|e| panic!("{text}: {e:?}"));
        Prepared { schema, query }
    }

    /// The request's bytes, with these values of its parameters (JSON).
    pub fn request(&self, values: &str) -> Vec<u8> {
        let values = psio::graphql::variables_from_json(values).unwrap();
        self.query.request(&self.schema, &values, None).unwrap()
    }

    /// What an answer says, as the GraphQL response it is.
    pub fn read(&self, answer: &[u8]) -> serde_json::Value {
        serde_json::from_str(
            &self
                .query
                .response_json(&self.schema, None, answer)
                .unwrap(),
        )
        .unwrap()
    }
}

/// A call of this app's own view, as request `request`.
pub fn call(request: u64, method: &str, body: Vec<u8>) {
    call_as(request, VIEW, APP, method, body)
}

pub fn call_as(request: u64, from: &str, origin: &str, method: &str, body: Vec<u8>) {
    rt::deliver(
        Envelope {
            instance: rt::instance(),
            request,
            from: from.to_string(),
            origin: Some(origin.to_string()),
            method: method.to_string(),
            body,
            ..Envelope::default()
        },
        plugin,
    );
    settle();
}

/// The plugin's answer to the call `request`, once it gave one: its words
/// if it failed.
pub fn answered(request: u64) -> Option<Result<Vec<u8>, String>> {
    settle();
    if let Some(why) = ENDED.with(|x| x.borrow_mut().remove(&request)) {
        return Some(Err(why));
    }
    OUT.with(|o| {
        let mut out = o.borrow_mut();
        let at = out.iter().position(|e| e.in_reply_to == Some(request))?;
        let e = out.remove(at);
        Some(if e.method == OK {
            Ok(e.body)
        } else {
            Err(psio::from_pssz::<String>(&e.body).unwrap_or_default())
        })
    })
}

/// The transactions the plugin submitted and nobody applied yet: each
/// request, and the methods of its actions.
pub fn submitted() -> Vec<(u64, Vec<String>)> {
    take("submit")
        .into_iter()
        .map(|e| {
            let actions = psio::from_pssz::<args::submit>(&e.body).unwrap().actions;
            (e.request, actions.into_iter().map(|a| a.method).collect())
        })
        .collect()
}

/// The node applied the transaction `request`, and did not say where.
pub fn applied(request: u64) {
    reply(request, OK, psio::to_pssz(&host::Applied::default()));
}

/// The node applied the transaction `request` as `id`, in `block`.
pub fn applied_in(request: u64, id: &str, block: u32) {
    let applied = host::Applied {
        id: id.to_string(),
        block: Some(Stamp {
            number: block,
            id: String::new(),
        }),
        answers: None,
    };
    reply(request, OK, psio::to_pssz(&applied));
}

/// The node refused the transaction `request`, in these words.
pub fn refused(request: u64, why: &str) {
    reply(request, ERROR, psio::to_pssz(&why.to_string()));
}

/// Plays the node until the plugin asks nothing more: every read is
/// answered by `node` (the members of its `data`, or a refusal). Returns
/// the queries that were asked.
pub fn serve_with(node: &dyn Fn(&str) -> Result<String, String>) -> Vec<String> {
    let mut asked = Vec::new();
    for _ in 0..40 {
        let found = queries();
        if found.is_empty() {
            break;
        }
        for (request, query) in found {
            match node(&query) {
                Ok(members) => reply(request, OK, data(&members)),
                Err(why) => reply(request, ERROR, psio::to_pssz(&why)),
            }
            asked.push(query);
        }
    }
    asked
}
