//! The host the Roles plugin's tests play: a node that answers what the
//! plugin asks of the registry (`rolesOf`), the subscription to the
//! registry's events, and what the plugin answered its askers. No node
//! and no broker. It records every read it is asked to make.
#![allow(dead_code)]

use psibase::{AccountNumber, UiEvents};
use psibase_client_plugin::envelope::{Envelope, CANCEL, ERROR, HOST, NEXT, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::Update;
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::{Stamp, Stamped};
use roles_client_plugin::__dispatcher as plugin;
use roles_core::RolesUi;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const VIEW: &str = "roles/view";

/// Every field of a row.
pub const ROLES: &str =
    "{ rolesOf { account authService level slot public owned via deeper waiting ready more } }";

/// A row as `roles+1` answers it.
pub fn row(account: &str, auth_service: &str, level: &str, slot: &str) -> Value {
    // (The node answers account names: a test that writes none is told here.)
    for name in [account, auth_service] {
        assert!(
            AccountNumber::from_exact(name).is_ok(),
            "{name} is not an account name"
        );
    }
    json!({
        "account": account, "authService": auth_service, "level": level, "slot": slot,
        "public": false, "owned": false, "via": null, "deeper": false,
        "waiting": 0, "ready": 0, "more": null,
    })
}

/// The same row with these members said otherwise.
pub fn with(mut row: Value, members: Value) -> Value {
    for (name, value) in members.as_object().unwrap() {
        row[name] = value.clone();
    }
    row
}

/// What the node has now.
#[derive(Default)]
pub struct Node {
    /// What `roles+1` answers the signed-in person's `rolesOf`.
    pub rows: Vec<Value>,
    /// The registry refuses the query, with this sentence.
    pub refusal: Option<String>,
    pub block: u32,
}

/// A read of the node the plugin had the host make.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    pub query: String,
    /// The block it was asked to be of, or later (`read_at`); none: `read`.
    pub at_least: Option<u32>,
}

#[derive(Default)]
pub struct Host {
    pub node: Node,
    /// The reads the plugin had the host make (`read`, `read_at`), in order.
    pub reads: Vec<Read>,
    /// The plain queries (`query`: the one-shot `roles_of`), in order.
    pub queries: Vec<String>,
    /// Every read fails, as the host says a failure: `kind: sentence`.
    pub fail_reads: Option<String>,
    /// The next read is answered by a node that is behind: these rows, as
    /// of this block.
    pub behind: Option<(u32, Vec<Value>)>,
    /// How often the plugin asked the host for a pause.
    pub pauses: usize,
    /// Every other request to the host, by method.
    pub other: Vec<String>,
    /// Every subscription the plugin made: its request and its query.
    pub subscriptions: Vec<(u64, String)>,
    /// A subscription is not answered when it is made: the test says how
    /// it goes (`answer_subscription`, `block`, `end_subscription`).
    /// Otherwise the node answers it at once and its next block follows:
    /// the plugin is sent the registry's events from then on.
    pub hold_subscriptions: bool,
    /// The replies that came, by the request they answer.
    replies: BTreeMap<u64, Envelope>,
    /// The items of the streams that are open, by request.
    items: BTreeMap<u64, Vec<Live>>,
    next: u64,
}

impl Host {
    pub fn start() -> Host {
        Host::start_as("alice")
    }

    pub fn start_as(user: &str) -> Host {
        broker::reset();
        let mut host = Host {
            node: Node {
                block: 40,
                ..Node::default()
            },
            next: 10,
            ..Host::default()
        };
        broker::login(plugin, user, "roles", "c0ffee");
        host.serve();
        host
    }

    fn stamp(&self, number: u32) -> Option<Stamp> {
        Some(Stamp {
            number,
            id: "ab".repeat(32),
        })
    }

    /// The registry's answer to `rolesOf`, as the host gives it to a plugin.
    fn answer(&self, rows: &[Value]) -> Vec<u8> {
        match &self.node.refusal {
            Some(sentence) => json!({"data": null, "errors": [{"message": sentence}]}),
            None => json!({"data": {"rolesOf": rows}}),
        }
        .to_string()
        .into_bytes()
    }

    /// One read of the node: what it is answered with.
    fn read(&mut self, query: String, at_least: Option<u32>) -> Result<Stamped, String> {
        self.reads.push(Read { query, at_least });
        if let Some(failure) = &self.fail_reads {
            return Err(failure.clone());
        }
        let (block, rows) = self
            .behind
            .take()
            .unwrap_or((self.node.block, self.node.rows.clone()));
        Ok(Stamped {
            body: self.answer(&rows),
            block: self.stamp(block),
        })
    }

    /// Answers what the plugin asks of the host until nothing more comes.
    pub fn serve(&mut self) {
        for _ in 0..500 {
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
                let text = |body: &[u8]| String::from_utf8(body.to_vec()).unwrap();
                let read = match envelope.method.as_str() {
                    "read" => {
                        let a: args::read = psio::from_pssz(&envelope.body).unwrap();
                        Some(self.read(text(&a.request.body), None))
                    }
                    "read_at" => {
                        let a: args::read_at = psio::from_pssz(&envelope.body).unwrap();
                        Some(self.read(text(&a.request.body), Some(a.at_least)))
                    }
                    _ => None,
                };
                let body = match (read, envelope.method.as_str()) {
                    (Some(Ok(read)), _) => psio::to_pssz(&read),
                    (Some(Err(failure)), _) => {
                        broker::reply(plugin, envelope.request, ERROR, psio::to_pssz(&failure));
                        continue;
                    }
                    (None, "query") => {
                        let a: args::query = psio::from_pssz(&envelope.body).unwrap();
                        self.queries.push(text(&a.request.body));
                        psio::to_pssz(&self.answer(&self.node.rows))
                    }
                    (None, "sleep") => {
                        self.pauses += 1;
                        continue;
                    }
                    (None, "subscribe") => {
                        let a: args::subscribe = psio::from_pssz(&envelope.body).unwrap();
                        self.subscriptions
                            .push((envelope.request, text(&a.request.body)));
                        if !self.hold_subscriptions {
                            self.answer_subscription();
                            self.block(self.node.block + 1, vec![]);
                        }
                        continue;
                    }
                    (None, other) => {
                        self.other.push(other.to_string());
                        Vec::new()
                    }
                };
                broker::reply(plugin, envelope.request, OK, body);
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
            block: self.node.block,
            answer: Some(self.answer(&self.node.rows)),
            events: vec![],
        });
    }

    /// The block `block`, with these events of the registry in it, as a
    /// subscriber is sent it.
    pub fn block(&mut self, block: u32, events: Vec<Vec<u8>>) {
        self.update(Update {
            block,
            answer: None,
            events,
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

    /// The node has these rows from now on, as of `block` (changed
    /// elsewhere: the plugin is not told by this).
    pub fn node_has(&mut self, block: u32, rows: Vec<Value>) {
        self.node.block = block;
        self.node.rows = rows;
    }

    /// Delivers a request of `from` on a chain of requests that `origin`'s
    /// view started. Its number.
    pub fn send(&mut self, origin: &str, from: &str, method: &str, body: Vec<u8>) -> u64 {
        self.next += 1;
        let request = self.next;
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
        self.serve();
        request
    }

    /// The reply to `request`, if it has come.
    pub fn reply(&mut self, request: u64) -> Option<Envelope> {
        self.replies.remove(&request)
    }

    /// A request and its reply: the answer's bytes, or the failure's words.
    pub fn call_on(
        &mut self,
        origin: &str,
        from: &str,
        method: &str,
        body: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
        let request = self.send(origin, from, method, body);
        let reply = self.reply(request).expect("an answer");
        if reply.method == OK {
            Ok(reply.body)
        } else {
            Err(psio::from_pssz::<String>(&reply.body).unwrap())
        }
    }

    /// A request of Roles' own view.
    pub fn view(&mut self, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.call_on("roles", VIEW, method, body)
    }

    /// The person presses what makes the view ask again.
    pub fn refresh(&mut self) -> Result<Vec<u8>, String> {
        self.view("refresh", psio::to_pssz(&()))
    }

    /// Opens a live query. Its number: see `items`, `ended`, `withdraw`.
    pub fn open(&mut self, origin: &str, from: &str, query: Vec<u8>) -> u64 {
        self.send(origin, from, "live", psio::to_pssz(&(query,)))
    }

    /// Roles' own view opens a live query.
    pub fn watch(&mut self, query: &Prepared) -> u64 {
        self.open("roles", VIEW, query.request("{}"))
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
pub fn body(service: &str, event: RolesUi) -> Vec<u8> {
    let bit = event.ui_event_bit();
    let mut body = Vec::new();
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(&account(service).value.to_le_bytes());
    body.extend_from_slice(&((1u64 << 56) | (1u64 << bit)).to_le_bytes());
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(&event.into_data());
    body
}

/// The registry tells `user` that its row of `acting_as` is there now.
pub fn set(user: &str, acting_as: &str, auth_service: &str) -> Vec<u8> {
    body(
        "roles",
        RolesUi::Set {
            user: account(user),
            account: account(acting_as),
            authService: account(auth_service),
            slot: 3,
            level: 3,
            owned: false,
        },
    )
}

/// The registry tells `user` that its row of `acting_as` is gone.
pub fn removed(user: &str, acting_as: &str, auth_service: &str) -> Vec<u8> {
    body(
        "roles",
        RolesUi::Removed {
            user: account(user),
            account: account(acting_as),
            authService: account(auth_service),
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
        let schema = psio::graphql::GqlSchema::from_bytes(roles_client_plugin::api::live::SCHEMA)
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

    /// The rows an answer says; null: the field failed.
    pub fn rows(&self, answer: &[u8]) -> Value {
        self.read(answer)["data"]["rolesOf"].clone()
    }

    /// Why the field failed, if it did.
    pub fn failure(&self, answer: &[u8]) -> Option<String> {
        self.read(answer)["errors"][0]["message"]
            .as_str()
            .map(str::to_string)
    }
}
