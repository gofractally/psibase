//! The host the live tests of the directory's plugin play: one device's
//! tables, a node that answers what the plugin asks of the directory (an
//! account's keys, `keysOf`; the signed-in account's own, `myPublishedKeys`),
//! the subscription to the directory's events, the vault's opening of an
//! answer, and what the plugin answered its askers. No node, no broker,
//! no vault. It records every read it is asked to make.
#![allow(dead_code)]

use key_roots_client_api::first_contact_key;
use key_roots_client_plugin::__dispatcher as plugin;
use key_roots_core::ui::KeyRootsUi;
use psibase::{AccountNumber, UiEvents};
use psibase_client_plugin::envelope::{Envelope, CANCEL, ERROR, HOST, NEXT, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::{MadeAsk, OpenedAnswer, Update};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::{Stamp, Stamped};
use psibase_client_plugin::store::Store;
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// The directory's own view: the account's panel.
pub const PANEL: &str = "key-roots/view";
/// An app whose plugin asks for keys.
pub const APP: &str = "notes";

/// What the plugin asks the directory for the signed-in account's keys.
pub const OWN: &str = "query { myPublishedKeys { rows { app kind } more } }";

/// Every member of both fields.
pub const BOTH: &str = "{ changedKeys { keys { account app was now answer } more full } publishedKeys { rows { app kind } more } }";
pub const CHANGED: &str = "{ changedKeys { keys { account app was now answer } more full } }";
pub const PUBLISHED: &str = "{ publishedKeys { rows { app kind } more } }";

pub fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
        .collect()
}
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A published first-contact key of the vectors.
pub fn published(case: usize) -> Vec<u8> {
    let path = format!(
        "{}/../../../../rust/psibase_app_keys/vectors/app-keys.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let file: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    unhex(file["cases"][case]["first_contact"].as_str().unwrap())
}

/// A plain key that is one (a child of the published key).
pub fn plain(first: &[u8], name: &str) -> Vec<u8> {
    first_contact_key(first, name).unwrap().to_vec()
}

/// A read of the node the plugin had the host make.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    pub query: String,
    /// The block it was asked to be of, or later (`read_at`); none: `read`.
    pub at_least: Option<u32>,
}

pub struct Host {
    /// The device's tables. They outlive an instance of the plugin ([`Host::start_on`]).
    pub store: Store,
    /// What the directory holds: an account's published first-contact key.
    pub chain: BTreeMap<String, Vec<u8>>,
    /// Every account that is not in `chain` has this published key.
    pub anybody: Option<Vec<u8>>,
    /// What the directory answers the signed-in account of its own rows: the app (empty: the account's own
    /// row, or its roots), the kind.
    pub own: Vec<(String, u32)>,
    /// The directory says that the account has more app keys than it listed.
    pub own_more: bool,
    /// The directory refuses `myPublishedKeys`, with this sentence.
    pub refusal: Option<String>,
    pub block: u32,
    /// The reads the plugin had the host make (`read`, `read_at`), in order.
    pub reads: Vec<Read>,
    /// Every read fails, as the host says a failure: `kind: sentence`.
    pub fail_reads: Option<String>,
    /// The next read of the account's own keys is answered by a node that
    /// is behind: these rows, as of this block.
    pub behind: Option<(u32, Vec<(String, u32)>)>,
    /// How often the plugin asked the host for a pause.
    pub pauses: usize,
    /// Every subscription the plugin made: its request and its query.
    pub subscriptions: Vec<(u64, String)>,
    /// A subscription is not answered when it is made: the test says how
    /// it goes. Otherwise the node answers it at once and its next block
    /// follows: the plugin is sent the directory's events from then on.
    pub hold_subscriptions: bool,
    /// What the vault says the next answer opens as; None: it does not open.
    pub opens_as: Option<(u8, Vec<u8>)>,
    /// THE REGISTRY, for `account_names`: a hashed account's number, and the name it is registered under. A
    /// number that is not here is answered as a host answers one with no stored spelling: the text of the number.
    pub registry: BTreeMap<u64, String>,
    /// How often the plugin asked the host what accounts are called.
    pub named: usize,
    asks: u64,
    replies: BTreeMap<u64, Envelope>,
    items: BTreeMap<u64, Vec<Live>>,
    next: u64,
}

impl Host {
    pub fn start() -> Host {
        Host::start_as("alice")
    }

    pub fn start_as(user: &str) -> Host {
        let mut host = Host {
            store: Store::default(),
            chain: BTreeMap::new(),
            anybody: None,
            own: Vec::new(),
            own_more: false,
            refusal: None,
            block: 40,
            reads: Vec::new(),
            fail_reads: None,
            behind: None,
            pauses: 0,
            subscriptions: Vec::new(),
            hold_subscriptions: false,
            opens_as: None,
            registry: BTreeMap::new(),
            named: 0,
            asks: 0,
            replies: BTreeMap::new(),
            items: BTreeMap::new(),
            next: 100,
        };
        broker::reset();
        broker::login(plugin, user, "key-roots", "c0ffee");
        host.serve();
        host
    }

    /// ANOTHER INSTANCE of the plugin on the device whose tables are
    /// `store`: its memory is new. (An instance's memory is its thread's
    /// here: the instance that wrote `store` ran on a thread that is gone.)
    pub fn start_on(store: Store) -> Host {
        let mut host = Host::start();
        host.store = store;
        host
    }

    fn first_contact(&self, account: &str) -> Option<Vec<u8>> {
        self.chain
            .get(account)
            .cloned()
            .or_else(|| self.anybody.clone())
    }

    /// The directory's answer to `myPublishedKeys`, as the host gives it to a plugin.
    fn own_answer(&self, rows: &[(String, u32)]) -> Vec<u8> {
        match &self.refusal {
            Some(sentence) => json!({"data": null, "errors": [{"message": sentence}]}),
            None => json!({"data": {"myPublishedKeys": {"rows": rows
                .iter()
                .map(|(app, kind)| json!({"app": app, "kind": kind}))
                .collect::<Vec<_>>(), "more": self.own_more}}}),
        }
        .to_string()
        .into_bytes()
    }

    /// One read of the node: what it is answered with.
    fn read(&mut self, query: String, at_least: Option<u32>) -> Result<Stamped, String> {
        self.reads.push(Read {
            query: query.clone(),
            at_least,
        });
        if let Some(failure) = &self.fail_reads {
            return Err(failure.clone());
        }
        if query == OWN {
            let (block, rows) = self.behind.take().unwrap_or((self.block, self.own.clone()));
            return Ok(Stamped {
                body: self.own_answer(&rows),
                block: Some(Stamp {
                    number: block,
                    id: "ab".repeat(32),
                }),
            });
        }
        let quoted: Vec<&str> = query.split('"').collect();
        assert!(
            query.starts_with("query { keysOf(accounts: [\"") && quoted.len() == 5,
            "the plugin asked its service: {query}"
        );
        let account = quoted[1];
        let body = match self.first_contact(account) {
            Some(first) => {
                json!({"data": {"keysOf": [{"account": account, "state": "first-contact", "kind": 0, "key": "", "firstContact": hex(&first)}]}})
            }
            None => {
                json!({"data": {"keysOf": [{"account": account, "state": "no-keys", "kind": 0, "key": "", "firstContact": ""}]}})
            }
        };
        Ok(Stamped {
            body: body.to_string().into_bytes(),
            block: Some(Stamp {
                number: self.block,
                id: "ab".repeat(32),
            }),
        })
    }

    /// The reads of an account's keys (`keysOf`) the plugin had made.
    pub fn words_read(&self) -> usize {
        self.reads.iter().filter(|read| read.query != OWN).count()
    }

    /// The reads of the signed-in account's own keys.
    pub fn own_reads(&self) -> Vec<Option<u32>> {
        self.reads
            .iter()
            .filter(|read| read.query == OWN)
            .map(|read| read.at_least)
            .collect()
    }

    /// Answers what the plugin asks of the host until nothing more comes.
    pub fn serve(&mut self) {
        for _ in 0..100_000 {
            let out = broker::sent();
            if out.is_empty() {
                return;
            }
            for envelope in out {
                if let Some(request) = envelope.in_reply_to {
                    if envelope.method == NEXT {
                        self.items
                            .entry(request)
                            .or_default()
                            .push(psio::from_pssz(&envelope.body).unwrap());
                    } else {
                        self.replies.insert(request, envelope);
                    }
                    continue;
                }
                if envelope.to != HOST || envelope.request == 0 {
                    continue;
                }
                let id = envelope.request;
                let text = |body: &[u8]| String::from_utf8(body.to_vec()).unwrap();
                let body = match envelope.method.as_str() {
                    "table_get" => {
                        let a: args::table_get = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.store.get(&a.table, &a.key).unwrap())
                    }
                    "table_scan" => {
                        let a: args::table_scan = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.store.scan(&a.table, &a.page).unwrap())
                    }
                    "table_apply" => {
                        let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.store.apply(&a.writes).unwrap())
                    }
                    method @ ("read" | "read_at") => {
                        let (query, at_least) = if method == "read" {
                            let a: args::read = psio::from_pssz(&envelope.body).unwrap();
                            (text(&a.request.body), None)
                        } else {
                            let a: args::read_at = psio::from_pssz(&envelope.body).unwrap();
                            (text(&a.request.body), Some(a.at_least))
                        };
                        match self.read(query, at_least) {
                            Ok(read) => psio::to_pssz(&read),
                            Err(failure) => {
                                broker::reply(plugin, id, ERROR, psio::to_pssz(&failure));
                                continue;
                            }
                        }
                    }
                    "sleep" => {
                        self.pauses += 1;
                        continue;
                    }
                    "account_names" => {
                        let a: args::account_names = psio::from_pssz(&envelope.body).unwrap();
                        self.named += 1;
                        let names: Vec<String> = a
                            .numbers
                            .iter()
                            .map(|value| {
                                self.registry
                                    .get(value)
                                    .cloned()
                                    .unwrap_or_else(|| AccountNumber::new(*value).to_string())
                            })
                            .collect();
                        psio::to_pssz(&names)
                    }
                    "subscribe" => {
                        let a: args::subscribe = psio::from_pssz(&envelope.body).unwrap();
                        self.subscriptions.push((id, text(&a.request.body)));
                        if !self.hold_subscriptions {
                            self.answer_subscription();
                            self.block(self.block + 1, vec![]);
                        }
                        continue;
                    }
                    "key_ask" => {
                        let a: args::key_ask = psio::from_pssz(&envelope.body).unwrap();
                        let first_contact = self.first_contact(&a.to).expect("a published key");
                        self.asks += 1;
                        // (Sixteen bytes that are this ask's alone, and a point.)
                        let mut ask = vec![self.asks as u8; 16];
                        ask.extend_from_slice(&plain(&first_contact, "eph"));
                        psio::to_pssz(&MadeAsk { ask, first_contact })
                    }
                    "key_answer_open" => {
                        let a: args::key_answer_open = psio::from_pssz(&envelope.body).unwrap();
                        let first_contact = self.first_contact(&a.from).unwrap_or_default();
                        psio::to_pssz(&match &self.opens_as {
                            Some((kind, key)) => OpenedAnswer {
                                opened: true,
                                kind: *kind,
                                key: key.clone(),
                                first_contact,
                            },
                            None => OpenedAnswer::default(),
                        })
                    }
                    other => panic!("the plugin asked the host for {other}"),
                };
                broker::reply(plugin, id, OK, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    /// The node's next message on the plugin's newest subscription.
    pub fn update(&mut self, update: Update) {
        let request = self.subscriptions.last().expect("a subscription").0;
        broker::reply(plugin, request, NEXT, psio::to_pssz(&update));
        self.serve();
    }

    /// The newest subscription's query is answered, at the node's block.
    pub fn answer_subscription(&mut self) {
        self.update(Update {
            block: self.block,
            answer: Some(self.own_answer(&self.own)),
            events: vec![],
            time: None,
        });
    }

    /// The block `block`, with these events in it, as a subscriber is sent it.
    pub fn block(&mut self, block: u32, events: Vec<Vec<u8>>) {
        self.update(Update {
            block,
            answer: None,
            events,
            time: None,
        });
    }

    /// The newest subscription ends, as the host says an end of `kind`.
    pub fn end_subscription(&mut self, kind: &str) {
        let request = self.subscriptions.last().expect("a subscription").0;
        broker::reply(
            plugin,
            request,
            ERROR,
            psio::to_pssz(&psibase_client_plugin::failure(kind, "as the host says it")),
        );
        self.serve();
    }

    /// The directory has these keys of the signed-in account from now on,
    /// as of `block` (the plugin is not told by this).
    pub fn node_has(&mut self, block: u32, own: &[(&str, u32)]) {
        self.block = block;
        self.own = own
            .iter()
            .map(|(app, kind)| (app.to_string(), *kind))
            .collect();
    }

    /// Delivers a request of `from`. Its number.
    pub fn send(&mut self, from: &str, method: &str, body: Vec<u8>) -> u64 {
        self.next += 1;
        let request = self.next;
        broker::request(plugin, from, request, method, body);
        self.serve();
        request
    }

    /// A request and its reply: the answer, or the failure's words.
    pub fn call<A, R>(&mut self, from: &str, method: &str, arguments: A) -> Result<R, String>
    where
        A: psio::pssz::PsszPack<psio::Pssz>,
        R: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>,
    {
        let request = self.send(from, method, psio::to_pssz(&arguments));
        let reply = self.replies.remove(&request).expect("an answer");
        if reply.method == OK {
            Ok(psio::from_pssz::<R>(&reply.body).unwrap_or_else(|e| panic!("{method}: {e}")))
        } else {
            Err(psio::from_pssz::<String>(&reply.body).unwrap())
        }
    }

    /// The person presses what makes the panel ask again.
    pub fn refresh(&mut self) -> Result<(), String> {
        self.press_refresh(PANEL)
    }

    /// `from` asks for it. (It answers nothing: only whether it was taken.)
    pub fn press_refresh(&mut self, from: &str) -> Result<(), String> {
        let request = self.send(from, "refresh", psio::to_pssz(&()));
        let reply = self.replies.remove(&request).expect("an answer");
        if reply.method == OK {
            Ok(())
        } else {
            Err(psio::from_pssz::<String>(&reply.body).unwrap())
        }
    }

    /// `from` opens a live query. Its number: see `items`, `ended`, `withdraw`.
    pub fn open(&mut self, from: &str, query: &Prepared) -> u64 {
        self.send(from, "live", psio::to_pssz(&(query.request("{}"),)))
    }

    /// The account's panel opens a live query.
    pub fn watch(&mut self, query: &Prepared) -> u64 {
        self.open(PANEL, query)
    }

    /// The items the live query `request` was answered with since last asked.
    pub fn items(&mut self, request: u64) -> Vec<Live> {
        self.serve();
        self.items.remove(&request).unwrap_or_default()
    }

    /// The one item that came since last asked.
    pub fn item(&mut self, request: u64) -> Live {
        let mut items = self.items(request);
        assert_eq!(items.len(), 1, "one answer: {items:?}");
        items.remove(0)
    }

    /// Why the live query ended, if it has.
    pub fn ended(&mut self, request: u64) -> Option<String> {
        self.replies
            .get(&request)
            .map(|reply| psio::from_pssz::<String>(&reply.body).unwrap_or_default())
    }

    /// The asker lets go of the live query.
    pub fn withdraw(&mut self, request: u64) {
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
        self.serve();
    }
}

pub fn account(name: &str) -> AccountNumber {
    AccountNumber::from_exact(name).unwrap()
}

/// An event's body as the node sends it to a subscriber: the node writes
/// the emitting service and the kind (a UI event: bit 56) before the
/// event's own data. (The layout `event_wire::unpack_body` reads, and the
/// one the Profiles plugin's tests write.)
pub fn body(service: &str, event: KeyRootsUi) -> Vec<u8> {
    let bit = event.ui_event_bit();
    let mut body = Vec::new();
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(&account(service).value.to_le_bytes());
    body.extend_from_slice(&((1u64 << 56) | (1u64 << bit)).to_le_bytes());
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(&event.into_data());
    body
}

/// `service` says that `whose` key for `app` was published (`on`) or removed.
pub fn key_published_by(service: &str, whose: &str, app: &str, kind: u8, on: bool) -> Vec<u8> {
    body(
        service,
        KeyRootsUi::KeyPublished {
            account: account(whose),
            app: account(app),
            kind,
            on,
        },
    )
}

/// The directory says it.
pub fn key_published(whose: &str, app: &str, kind: u8, on: bool) -> Vec<u8> {
    key_published_by("key-roots", whose, app, kind, on)
}

/// The directory says that a row of `whose` own (kind 3: its own row; kind 4: its roots; no app) was written
/// (`on`) or removed.
pub fn own_row_published(whose: &str, kind: u8, on: bool) -> Vec<u8> {
    body(
        "key-roots",
        KeyRootsUi::KeyPublished {
            account: account(whose),
            app: AccountNumber::new(0),
            kind,
            on,
        },
    )
}

/// A query prepared against the schema the plugin publishes, as a view
/// has it when it is built; here, with the compiler at hand.
pub struct Prepared {
    schema: psio::graphql::GqlSchema,
    query: psio::graphql::Query,
}

impl Prepared {
    pub fn new(text: &str) -> Prepared {
        let schema =
            psio::graphql::GqlSchema::from_bytes(key_roots_client_plugin::api::live::SCHEMA)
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
    pub fn read(&self, answer: &[u8]) -> Value {
        serde_json::from_str(
            &self
                .query
                .response_json(&self.schema, None, answer)
                .unwrap(),
        )
        .unwrap()
    }

    /// What a field of an answer says; null: the field failed.
    pub fn field(&self, answer: &[u8], name: &str) -> Value {
        self.read(answer)["data"][name].clone()
    }

    /// Why a field failed, if one did: the first reason.
    pub fn failure(&self, answer: &[u8]) -> Option<String> {
        self.read(answer)["errors"][0]["message"]
            .as_str()
            .map(str::to_string)
    }
}
