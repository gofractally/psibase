//! The host of the live-query tests: the broker's messages delivered by
//! hand (`rt::testing`), the live queries a view has open, the node's and
//! the wallet's answers given by the test, and queries prepared against
//! the schema the plugin publishes.
#![allow(dead_code)]

use psibase_client_plugin::envelope::{Envelope, CANCEL, ERROR, HOST, NEXT, OK};
use psibase_client_plugin::host::{self, api::args};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::{self, testing as broker};
use std::cell::RefCell;
use std::collections::BTreeMap;
use vserver_client_plugin::__dispatcher as plugin;

pub const VIEW: &str = "vserver/view";
pub const APP: &str = "vserver";

/// What a host answers `table_scan`: the page asked for, of the rows it
/// keeps under that table, read as every table's page is read
/// (`psibase_client_plugin::store::Store::scan`).
fn scanned<'a>(
    rows: impl Iterator<Item = (&'a (String, Vec<u8>), &'a Vec<u8>)>,
    body: &[u8],
) -> Vec<u8> {
    let asked = psio::from_pssz::<args::table_scan>(body).unwrap();
    let mut store = psibase_client_plugin::store::Store::default();
    for ((table, key), value) in rows {
        store
            .tables
            .entry(table.clone())
            .or_default()
            .insert(key.clone(), value.clone());
    }
    psio::to_pssz(&store.scan(&asked.table, &asked.page).unwrap())
}

thread_local! {
    static OUT: RefCell<Vec<Envelope>> = RefCell::default();
    static ITEMS: RefCell<BTreeMap<u64, Vec<Live>>> = RefCell::default();
    static ENDED: RefCell<BTreeMap<u64, String>> = RefCell::default();
    static STORE: RefCell<BTreeMap<(String, Vec<u8>), Vec<u8>>> = RefCell::default();
}

fn query_text(e: &Envelope) -> String {
    String::from_utf8(
        psio::from_pssz::<args::query>(&e.body)
            .unwrap()
            .request
            .body,
    )
    .unwrap()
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
        // (This host has no read for a block: the plugin then asks with a
        // plain query, which a test answers.)
        if e.method == "read_at" || e.method == "read" {
            broker::reply(
                plugin,
                e.request,
                ERROR,
                psio::to_pssz(&"no such method: read".to_string()),
            );
            continue;
        }
        // The host's storage, served as a host does.
        if e.to == HOST && e.in_reply_to.is_none() && e.request != 0 {
            match e.method.as_str() {
                "table_get" => {
                    let get = psio::from_pssz::<args::table_get>(&e.body).unwrap();
                    let row = STORE.with(|s| s.borrow().get(&(get.table, get.key)).cloned());
                    broker::reply(plugin, e.request, OK, psio::to_pssz(&row));
                    continue;
                }
                "table_scan" => {
                    let page = STORE.with(|s| scanned(s.borrow().iter(), &e.body));
                    broker::reply(plugin, e.request, OK, page);
                    continue;
                }
                "table_apply" => {
                    for write in psio::from_pssz::<args::table_apply>(&e.body)
                        .unwrap()
                        .writes
                    {
                        STORE.with(|s| match write.value {
                            Some(value) => {
                                s.borrow_mut().insert((write.table, write.key), value);
                            }
                            None => {
                                s.borrow_mut().remove(&(write.table, write.key));
                            }
                        });
                    }
                    broker::reply(plugin, e.request, OK, psio::to_pssz(&true));
                    continue;
                }
                _ => {}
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

/// A new client with `user` signed in: the request of the plugin's one
/// subscription to its service.
pub fn start(user: &str) -> u64 {
    broker::reset();
    OUT.with(|o| o.borrow_mut().clear());
    ITEMS.with(|i| i.borrow_mut().clear());
    ENDED.with(|x| x.borrow_mut().clear());
    STORE.with(|s| s.borrow_mut().clear());
    login(user);
    let mut found = take("subscribe");
    assert_eq!(found.len(), 1, "one subscription");
    found.remove(0).request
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
        answer: (block == 40)
            .then(|| br#"{"data":{"userResources":{"balanceUnits":"0"}}}"#.to_vec()),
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

/// The queries the plugin asked of the node and nobody answered yet.
pub fn queries() -> Vec<(u64, String)> {
    take("query")
        .into_iter()
        .map(|e| (e.request, query_text(&e)))
        .collect()
}

/// The node's answer to a query: these members of `data`.
pub fn data(members: &str) -> Vec<u8> {
    psio::to_pssz(&format!(r#"{{"data":{{{members}}}}}"#).into_bytes())
}

/// What the plugin asked the WALLET's plugin by `method`, not yet answered.
pub fn asked_wallet(method: &str) -> Vec<Envelope> {
    take(method)
        .into_iter()
        .filter(|e| e.to == "tokens")
        .collect()
}

/// A UI event of the service as a subscriber is sent it: its number, its data.
pub fn event(bit: u64, data: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(&0x1234u64.to_le_bytes());
    body.extend_from_slice(&((1u64 << 56) | bit).to_le_bytes());
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(data);
    body
}

/// The service's billing event (`Billed`: 201 bytes) of a transaction
/// that left `credit`, with the account's disk after it.
pub fn billed(credit: u64, disk_added: u64, reserved: u64, paid: u64) -> Vec<u8> {
    let mut figures = [0u64; 24];
    figures[7] = credit;
    figures[8] = disk_added;
    // (Used from the reservation, at no cost.)
    figures[11] = disk_added;
    figures[20] = reserved;
    figures[21] = paid;
    let mut data = Vec::new();
    data.extend_from_slice(&0x04dfae831b2ab800u64.to_le_bytes());
    data.push(0);
    for figure in figures {
        data.extend_from_slice(&figure.to_le_bytes());
    }
    assert_eq!(data.len(), 201);
    event(vserver_client_plugin::BILLED, &data)
}

/// The service's block event (`Summary`: 96 bytes) with this spot price.
pub fn summary(block: u32, spot: u64) -> Vec<u8> {
    let mut data = Vec::new();
    data.extend_from_slice(&block.to_le_bytes());
    data.extend_from_slice(&1_797_000_000u32.to_le_bytes());
    // spot, surge fee, surge ppm, used, reserved, pool, unpaid, capacity, index, cpu price, net price
    for figure in [
        spot,
        0,
        0,
        5_000_000,
        1_000_000,
        0,
        0,
        1_000_000_000,
        spot,
        7,
        9,
    ] {
        data.extend_from_slice(&(figure as u64).to_le_bytes());
    }
    assert_eq!(data.len(), 96);
    event(vserver_client_plugin::SUMMARY, &data)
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

/// A query prepared against the schema the plugin publishes, as a view
/// has it when it is built; here, with the compiler at hand.
pub struct Prepared {
    schema: psio::graphql::GqlSchema,
    query: psio::graphql::Query,
}

impl Prepared {
    pub fn new(text: &str) -> Prepared {
        let schema = psio::graphql::GqlSchema::from_bytes(include_bytes!("../../schema.bin"))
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
