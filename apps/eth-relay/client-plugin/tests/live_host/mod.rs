//! The host of the live-query tests: the broker's messages delivered by
//! hand (`rt::testing`), the live queries somebody has open, the node's
//! answers given by the test (each read with the block it is as of), the
//! relay's UI events as a subscriber is sent them, and queries prepared
//! against the schema the plugin publishes.
#![allow(dead_code)]

use ethrelay_client_plugin::__dispatcher as plugin;
use psibase_client_plugin::envelope::{Envelope, CANCEL, ERROR, HOST, NEXT, OK};
use psibase_client_plugin::host::{self, api::args};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::{Stamp, Stamped};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

pub const APP: &str = "ethrelay";
/// Who asks in these tests: another app's plugin (the Ethereum bridge's).
pub const ASKER: &str = "eth";

thread_local! {
    static OUT: RefCell<Vec<Envelope>> = RefCell::default();
    static ITEMS: RefCell<BTreeMap<u64, Vec<Live>>> = RefCell::default();
    static ENDED: RefCell<BTreeMap<u64, String>> = RefCell::default();
    /// The block the node's reads are as of.
    static HEAD: Cell<u32> = const { Cell::new(30) };
}

/// Runs the plugin until it waits, filing what it sent.
pub fn settle() {
    broker::tick();
    loop {
        let sent = broker::sent();
        if sent.is_empty() {
            return;
        }
        for e in sent {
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
    broker::reset();
    ethrelay_client_plugin::reset();
    OUT.with(|o| o.borrow_mut().clear());
    ITEMS.with(|i| i.borrow_mut().clear());
    ENDED.with(|x| x.borrow_mut().clear());
    HEAD.with(|h| h.set(30));
    broker::login(plugin, user, APP, "c0ffee");
    settle();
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

/// The node's next word on the subscription: `block`, with these events
/// (each the body a subscriber is sent).
pub fn block(subscription: u64, block: u32, events: Vec<Vec<u8>>) {
    let update = host::Update {
        block,
        answer: None,
        events,
        time: None,
    };
    reply(subscription, NEXT, psio::to_pssz(&update));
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

/// The hash this suite gives the execution block of a number.
pub fn hash_of(number: u64) -> String {
    format!("{number:064x}")
}

/// The root this suite gives the beacon block of a slot.
pub fn root_of(slot: u64) -> String {
    format!("b0{slot:062x}")
}

/// The test network: its genesis time, and the relay's two windows in
/// slots (after which it is stale, and after which it takes no update).
pub const GENESIS: u64 = 1_700_000_000;
pub const LIVE_SLOTS: u64 = 256;
pub const TRUST_SLOTS: u64 = 57344;

/// The relay's state as these tests say it: what the query service
/// answers of it and what the service's `State` event says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rel {
    pub network: String,
    pub slot: u64,
    pub root: String,
    pub kept: u32,
    pub capacity: u32,
    /// Why it stopped; empty: it runs.
    pub reason: String,
}

impl Rel {
    pub fn time(&self) -> u64 {
        GENESIS + 12 * self.slot
    }
    pub fn period(&self) -> u64 {
        self.slot / 8192
    }
    pub fn stale_at(&self) -> u64 {
        GENESIS + 12 * (self.slot + LIVE_SLOTS + 1)
    }
    pub fn expires_at(&self) -> u64 {
        GENESIS + 12 * (self.slot + TRUST_SLOTS + 1)
    }
    pub fn stopped(mut self, reason: &str) -> Rel {
        self.reason = reason.to_string();
        self
    }
}

/// A relay of the test network that holds `kept` headers of at most 16,
/// with the beacon block of `slot` final.
pub fn rel(slot: u64, kept: u32) -> Rel {
    Rel {
        network: "01".repeat(32),
        slot,
        root: root_of(slot),
        kept,
        capacity: 16,
        reason: String::new(),
    }
}

/// The relay as the node answers a read of it: its state (none: it is
/// not set up) and the headers it took last, the newest taken first. A
/// 64-bit number is written as its digits, as the text door writes one.
pub fn relay(state: Option<&Rel>, headers: &[(u64, String)]) -> String {
    let state = state.map_or("null".to_string(), |r| {
        format!(
            r#"{{"network":"{}","slot":"{}","root":"{}","time":"{}","period":"{}","kept":{},"capacity":{},"staleAt":"{}","expiresAt":"{}","paused":{},"reason":"{}"}}"#,
            r.network,
            r.slot,
            r.root,
            r.time(),
            r.period(),
            r.kept,
            r.capacity,
            r.stale_at(),
            r.expires_at(),
            !r.reason.is_empty(),
            r.reason
        )
    });
    let headers: Vec<String> = headers
        .iter()
        .map(|(number, hash)| format!(r#"{{"number":"{number}","hash":"{hash}"}}"#))
        .collect();
    format!(r#""relay":{state},"headers":[{}]"#, headers.join(","))
}

/// These blocks, each with the hash this suite gives it.
pub fn blocks(numbers: &[u64]) -> Vec<(u64, String)> {
    numbers.iter().map(|n| (*n, hash_of(*n))).collect()
}

/// The body a subscriber is sent for a UI event of the relay's service.
fn body_of(event: ethrelay::ui::RelayUi) -> Vec<u8> {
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

fn text<const N: usize>(text: &str) -> psio::pssz::BoundedString<N> {
    psio::pssz::BoundedString::try_from_string(text.to_string()).unwrap()
}

/// A header the relay took as its service says it.
pub fn said_header(number: u64, hash: &str) -> Vec<u8> {
    body_of(ethrelay::ui::RelayUi::Header {
        number,
        hash: text(hash),
    })
}

/// The header of a block of this suite as the service says it.
pub fn said_block(number: u64) -> Vec<u8> {
    said_header(number, &hash_of(number))
}

/// The relay's state as its service says it: the body a subscriber is sent.
pub fn said(r: &Rel) -> Vec<u8> {
    body_of(ethrelay::ui::RelayUi::State {
        network: text(&r.network),
        slot: r.slot,
        root: text(&r.root),
        time: r.time(),
        period: r.period(),
        kept: r.kept,
        capacity: r.capacity,
        stale_at: r.stale_at(),
        expires_at: r.expires_at(),
        paused: !r.reason.is_empty(),
        reason: text(&r.reason),
    })
}

/// A 64-bit number of an answer read as JSON: a number, or its digits.
pub fn number(value: &serde_json::Value) -> u64 {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|digits| digits.parse().ok()))
        .unwrap_or_else(|| panic!("{value} is no number"))
}

/// The relay's state as an answer that selects all of it says it; none:
/// the answer says it is not set up.
pub fn relay_read(relay: &serde_json::Value) -> Option<Rel> {
    assert!(relay.is_object(), "{relay}");
    let r = Rel {
        network: relay["network"].as_str().unwrap().to_string(),
        slot: number(&relay["slot"]),
        root: relay["root"].as_str().unwrap().to_string(),
        kept: number(&relay["kept"]) as u32,
        capacity: number(&relay["capacity"]) as u32,
        reason: relay["reason"].as_str().unwrap().to_string(),
    };
    if relay["ready"] == false {
        // (Not set up: the rest is empty.)
        assert_eq!(
            (
                r.network.as_str(),
                r.slot,
                r.root.as_str(),
                r.kept,
                r.capacity,
                r.reason.as_str()
            ),
            ("", 0, "", 0, 0, ""),
            "{relay}"
        );
        return None;
    }
    // What the tests' `Rel` derives is what was answered.
    assert_eq!(
        (
            number(&relay["time"]),
            number(&relay["period"]),
            number(&relay["staleAt"]),
            number(&relay["expiresAt"]),
            relay["paused"].as_bool().unwrap()
        ),
        (
            r.time(),
            r.period(),
            r.stale_at(),
            r.expires_at(),
            !r.reason.is_empty()
        ),
        "{relay}"
    );
    Some(r)
}

/// The headers an answer lists: each one's number and hash.
pub fn headers_read(headers: &serde_json::Value) -> Vec<(u64, String)> {
    headers
        .as_array()
        .expect("a list of headers")
        .iter()
        .map(|h| {
            (
                number(&h["number"]),
                h["hash"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

/// Another app's plugin opens a live query, as request `request`.
pub fn open(request: u64, query: Vec<u8>) -> u64 {
    ITEMS.with(|i| i.borrow_mut().remove(&request));
    ENDED.with(|x| x.borrow_mut().remove(&request));
    rt::deliver(
        Envelope {
            instance: rt::instance(),
            request,
            from: ASKER.to_string(),
            origin: Some(ASKER.to_string()),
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

/// Whoever opened a live query lets go of it.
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

/// A query prepared against the schema the plugin publishes, as whoever
/// asks has it when it is built; here, with the compiler at hand.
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

    /// The request's bytes (the query has no parameters).
    pub fn request(&self) -> Vec<u8> {
        let values = psio::graphql::variables_from_json("{}").unwrap();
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

/// Answers every read the plugin has asked with `members`; returns how
/// many reads that was.
pub fn node_answers(members: &str) -> usize {
    let found = queries();
    for (request, _) in &found {
        reply(*request, OK, data(members));
    }
    found.len()
}
