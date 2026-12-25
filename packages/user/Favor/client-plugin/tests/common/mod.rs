//! The host the Favor plugin's tests play: the plugin's persistent table,
//! a node that answers what the plugin reads of the favor service, the
//! subscription to the service's events, transactions, and what the host
//! says accounts are called. No node and no broker.
#![allow(dead_code)]

use favor_client_plugin::__dispatcher as plugin;
use favor_core::ui::FavorUi;
use psibase_client_plugin::envelope::{Envelope, CANCEL, ERROR, HOST, NEXT, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::{Action, Applied, Update};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::{Stamp, Stamped};
use psibase_client_plugin::store::Store;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const VIEW: &str = "favor/view";
/// The chain's time when a test begins: seconds since 1970.
pub const T: u32 = 1_800_000_000;

/// What the node has now, as the query service gives its rows.
#[derive(Default)]
pub struct Node {
    pub block: u32,
    /// The chain's own time: seconds since 1970.
    pub time: u32,
    /// By unit and account, as the service lists them.
    pub ties: Vec<Value>,
    pub request_only: bool,
    pub ready: bool,
    pub requests: Vec<Value>,
    /// The oldest first, as the service keeps them.
    pub history: Vec<Value>,
    /// The number of the account's newest entry, where a test's history
    /// rows do not say it (`newestEntry` answers the greater of the two).
    pub entry: u64,
}

/// A tie as the query service gives it: its figures are `favor_core`'s.
pub fn tie_row(peer: &str, unit: u16, standing: i64, you_extend: u64, they_extend: u64) -> Value {
    let seen = favor_core::tie::seen(standing, you_extend, they_extend);
    json!({
        "peer": peer, "unit": unit,
        "shownToYou": seen.shown_to_you, "shownByYou": seen.shown_by_you,
        "youExtend": you_extend, "theyExtend": they_extend,
        "canFlowToYou": seen.can_flow_to_you, "canFlowToThem": seen.can_flow_to_them,
        "yourFeePpm": 0, "theirFeePpm": 0, "yourForwarding": true, "theirForwarding": true,
    })
}

/// A history entry as the query service gives it: a favor `peer` showed
/// the account. (Its number is a number.)
pub fn entry_row(id: u64, peer: &str, amount: u64) -> Value {
    json!({
        "id": id, "kind": 1, "unit": 840, "peer": peer, "amount": amount,
        "from": null, "to": peer, "received": 0, "sent": amount, "earned": 0, "memo": "lunch",
        "time": 1_800_000_000u32,
    })
}

/// A request as the query service gives it: one the chain lists, for
/// whoever holds its secret.
pub fn request_row(name: &[u8; 32], amount: u64, expires_at: u32) -> Value {
    json!({
        "hash": name.to_vec(), "unit": 840, "amount": amount, "expiresAt": expires_at,
        "from": null,
    })
}

/// One page of `rows` as the service's connection: `first`/`after` or
/// `last`/`before` of `args`, a row's cursor being `c` and its place.
fn connection(rows: &[Value], args: &str) -> Value {
    let number = |name: &str| {
        let rest = args.split(&format!("{name}: ")).nth(1)?;
        rest.split(|c: char| !c.is_ascii_digit())
            .next()?
            .parse::<usize>()
            .ok()
    };
    let cursor = |name: &str| {
        let rest = args.split(&format!("{name}: \"c")).nth(1)?;
        rest.split('"').next()?.parse::<usize>().ok()
    };
    let (from, to) = match number("last") {
        Some(last) => {
            let end = cursor("before").unwrap_or(rows.len());
            (end.saturating_sub(last), end)
        }
        None => {
            let start = cursor("after").map_or(0, |at| at + 1);
            (
                start,
                (start + number("first").unwrap_or(25)).min(rows.len()),
            )
        }
    };
    let edges: Vec<Value> = (from..to)
        .map(|at| json!({"cursor": format!("c{at}"), "node": rows[at]}))
        .collect();
    json!({
        "edges": edges,
        "pageInfo": {
            "hasNextPage": to < rows.len(), "hasPreviousPage": from > 0,
            "startCursor": if from < to { format!("c{from}") } else { String::new() },
            "endCursor": if from < to { format!("c{}", to - 1) } else { String::new() },
        }
    })
}

/// The arguments of the field `name` in `query`; none: it is not asked.
fn asked<'a>(query: &'a str, name: &str) -> Option<&'a str> {
    if let Some(at) = query.find(&format!("{name}(")) {
        let rest = &query[at + name.len() + 1..];
        return Some(&rest[..rest.find(')').unwrap()]);
    }
    query.contains(&format!("{name} {{")).then_some("")
}

/// What the played host does when it is asked what accounts are called
/// (`account_names`).
#[derive(Default)]
pub enum Naming {
    /// It answers, in the order asked.
    #[default]
    Answers,
    /// It has no such call: "no such method".
    NoSuchCall,
    /// The node could not be read: the call fails, with this (`kind: text`).
    Fails(String),
}

#[derive(Default)]
pub struct Host {
    pub store: Store,
    pub node: Node,
    /// The queries the plugin had the host read.
    pub reads: Vec<String>,
    /// Every transaction the plugin had the host submit (answered or held).
    pub submitted: Vec<Vec<Action>>,
    /// Transactions are not answered until `applied` or `refused`.
    pub hold_transactions: bool,
    held: Vec<u64>,
    /// How often the plugin asked the host for a pause.
    pub pauses: usize,
    /// Every subscription the plugin made, by request, in order.
    pub subscriptions: Vec<u64>,
    /// A subscription is not answered when it is made: the test says how
    /// it goes. Otherwise the node answers it at once and its next block
    /// follows: the plugin is sent the service's events from then on.
    pub hold_subscriptions: bool,
    /// What the host says hashed accounts are called, by number. An
    /// account that is not here has no stored spelling: the host answers
    /// the text of its number, as the hosts do.
    pub names: BTreeMap<u64, String>,
    /// What the host does when it is asked what accounts are called.
    pub naming: Naming,
    /// Each time the plugin asked what accounts are called: the numbers.
    pub named: Vec<Vec<u64>>,
    /// A read whose query has this text in it is not made: the host says
    /// this failure of it (`kind: text`), as of a node it could not read.
    pub failing: Vec<(String, String)>,
    /// A read whose query has this text in it the service refuses: the
    /// answer is this error, and no data.
    pub refusing: Vec<(String, String)>,
    /// The requests the plugin let go of before they ended (a
    /// subscription it dropped), in order.
    pub let_go: Vec<u64>,
    /// The host does not say which block an answer of the node is of.
    pub unstamped: bool,
    /// The host does not say which block a transaction was applied in.
    pub unstamped_applied: bool,
    /// A read is not answered when it is made: what the node has then is
    /// its answer, and `answer_reads` delivers it.
    pub hold_reads: bool,
    held_reads: Vec<(u64, Vec<u8>)>,
    /// Every other request to the host, by method.
    pub other: Vec<String>,
    replies: BTreeMap<u64, Envelope>,
    items: BTreeMap<u64, Vec<Live>>,
    next: u64,
}

impl Host {
    pub fn start() -> Host {
        Host::start_as("alice")
    }

    pub fn start_as(user: &str) -> Host {
        broker::reset();
        favor_client_plugin::picture::as_new();
        let mut host = Host {
            node: Node {
                block: 40,
                time: T,
                ..Node::default()
            },
            next: 10,
            ..Host::default()
        };
        broker::login(plugin, user, "favor", "c0ffee");
        host.serve();
        host
    }

    /// Another account signs in, at the host: the plugin learns of it
    /// where it next asks the host who is signed in.
    pub fn signs_in(&mut self, user: &str) {
        broker::login(plugin, user, "favor", "c0ffee");
        self.serve();
    }

    fn stamp(&self) -> Option<Stamp> {
        Some(Stamp {
            number: self.node.block,
            id: "ab".repeat(32),
        })
    }

    /// What the host says a transaction applied in the node's block now
    /// became.
    fn applied_now(&self) -> Vec<u8> {
        psio::to_pssz(&Applied {
            id: "cd".repeat(32),
            block: self.stamp().filter(|_| !self.unstamped_applied),
        })
    }

    fn answer(&self, query: &str) -> String {
        if let Some((_, message)) = self.refusing.iter().find(|(has, _)| query.contains(has)) {
            return json!({"data": null, "errors": [{"message": message}]}).to_string();
        }
        let mut data = serde_json::Map::new();
        if let Some(args) = asked(query, "people") {
            data.insert("people".into(), connection(&self.node.ties, args));
        }
        // (One tie by its key: the row, or null where there is none.)
        if let Some(args) = asked(query, "tie") {
            let peer = args
                .split("peer: \"")
                .nth(1)
                .and_then(|rest| rest.split('"').next())
                .unwrap_or_else(|| panic!("the plugin read {query}"));
            let unit: u64 = args
                .split("unit: ")
                .nth(1)
                .and_then(|rest| rest.trim().parse().ok())
                .unwrap_or_else(|| panic!("the plugin read {query}"));
            let row = self.node.ties.iter().find(|row| {
                row["peer"].as_str() == Some(peer) && row["unit"].as_u64() == Some(unit)
            });
            data.insert("tie".into(), row.cloned().unwrap_or(Value::Null));
        }
        // (The number of the account's newest entry, at this block.)
        if query.contains("newestEntry") {
            let listed = self
                .node
                .history
                .iter()
                .filter_map(|row| row["id"].as_u64())
                .max()
                .unwrap_or(0);
            data.insert("newestEntry".into(), json!(self.node.entry.max(listed)));
        }
        if asked(query, "settings").is_some() {
            data.insert(
                "settings".into(),
                json!({"requestOnly": self.node.request_only, "routingReady": self.node.ready, "serverTime": self.node.time}),
            );
        }
        if let Some(args) = asked(query, "requests") {
            data.insert("requests".into(), connection(&self.node.requests, args));
        }
        if let Some(args) = asked(query, "history") {
            data.insert("history".into(), connection(&self.node.history, args));
        }
        assert!(!data.is_empty(), "the plugin read {query}");
        json!({ "data": data }).to_string()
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
                if envelope.to == HOST && envelope.method == CANCEL {
                    self.let_go.push(psio::from_pssz(&envelope.body).unwrap());
                    continue;
                }
                if envelope.to != HOST || envelope.request == 0 {
                    continue;
                }
                let body = match envelope.method.as_str() {
                    "table_get" => {
                        let a: args::table_get = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.store.get(&a.table, &a.key))
                    }
                    "table_range" => {
                        let a: args::table_range = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.store.range(&a.table, &a.page).unwrap())
                    }
                    "table_apply" => {
                        let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.store.apply(&a.writes))
                    }
                    "read" => {
                        let a: args::read = psio::from_pssz(&envelope.body).unwrap();
                        let query = String::from_utf8(a.request.body.clone()).unwrap();
                        if let Some((_, failure)) =
                            self.failing.iter().find(|(has, _)| query.contains(has))
                        {
                            let failure = psio::to_pssz(failure);
                            self.reads.push(query);
                            broker::reply(plugin, envelope.request, ERROR, failure);
                            continue;
                        }
                        let answer = self.answer(&query);
                        self.reads.push(query);
                        let answer = psio::to_pssz(&Stamped {
                            body: answer.into_bytes(),
                            block: self.stamp().filter(|_| !self.unstamped),
                        });
                        if self.hold_reads {
                            self.held_reads.push((envelope.request, answer));
                            continue;
                        }
                        answer
                    }
                    "submit" => {
                        let a: args::submit = psio::from_pssz(&envelope.body).unwrap();
                        self.submitted.push(a.actions);
                        if self.hold_transactions {
                            self.held.push(envelope.request);
                            continue;
                        }
                        self.node.block += 1;
                        self.applied_now()
                    }
                    "account_names" => {
                        let a: args::account_names = psio::from_pssz(&envelope.body).unwrap();
                        let names: Vec<String> = a
                            .numbers
                            .iter()
                            .map(|number| {
                                self.names.get(number).cloned().unwrap_or_else(|| {
                                    psibase_client_plugin::names::AccountNumber::new(*number).text()
                                })
                            })
                            .collect();
                        self.named.push(a.numbers);
                        let failure = match &self.naming {
                            Naming::Answers => None,
                            Naming::NoSuchCall => Some(
                                psibase_client_plugin::Error::unknown_method("account_names")
                                    .message()
                                    .to_string(),
                            ),
                            Naming::Fails(failure) => Some(failure.clone()),
                        };
                        if let Some(failure) = failure {
                            broker::reply(plugin, envelope.request, ERROR, psio::to_pssz(&failure));
                            continue;
                        }
                        psio::to_pssz(&names)
                    }
                    "sleep" => {
                        self.pauses += 1;
                        continue;
                    }
                    "subscribe" => {
                        self.subscriptions.push(envelope.request);
                        if !self.hold_subscriptions {
                            self.answer_subscription(envelope.request);
                        }
                        continue;
                    }
                    other => {
                        self.other.push(other.to_string());
                        Vec::new()
                    }
                };
                broker::reply(plugin, envelope.request, OK, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    /// The node answers the subscription `request` at its block now, and
    /// its next block follows: the service's events come from then on.
    fn answer_subscription(&self, request: u64) {
        let block = self.node.block;
        for update in [
            Update {
                block,
                answer: Some(br#"{"data":{"settings":{"routingReady":true}}}"#.to_vec()),
                events: vec![],
            },
            Update {
                block: block + 1,
                answer: None,
                events: vec![],
            },
        ] {
            broker::reply(plugin, request, NEXT, psio::to_pssz(&update));
        }
    }

    /// The newest subscription, which was held, is answered now: the
    /// plugin is sent the service's events from the node's next block on.
    pub fn follow(&mut self) {
        let request = *self.subscriptions.last().expect("a subscription");
        self.answer_subscription(request);
        self.serve();
    }

    /// The transactions that were held are applied, in the node's next block.
    pub fn applied(&mut self) {
        for request in std::mem::take(&mut self.held) {
            self.node.block += 1;
            let body = self.applied_now();
            broker::reply(plugin, request, OK, body);
        }
        self.serve();
    }

    /// The reads that were held are answered, each with what the node
    /// had when it was made.
    pub fn answer_reads(&mut self) {
        for (request, answer) in std::mem::take(&mut self.held_reads) {
            broker::reply(plugin, request, OK, answer);
        }
        self.serve();
    }

    /// The transactions that were held are refused.
    pub fn refused(&mut self, why: &str) {
        for request in std::mem::take(&mut self.held) {
            broker::reply(plugin, request, ERROR, psio::to_pssz(&why.to_string()));
        }
        self.serve();
    }

    /// The block `block`, with these events of the service in it, as a
    /// subscriber is sent it.
    pub fn block(&mut self, block: u32, events: Vec<Vec<u8>>) {
        let request = *self.subscriptions.last().expect("a subscription");
        let update = Update {
            block,
            answer: None,
            events,
        };
        broker::reply(plugin, request, NEXT, psio::to_pssz(&update));
        self.serve();
    }

    /// The newest subscription ends, as the host says an end of `kind`.
    pub fn end_subscription(&mut self, kind: &str) {
        let request = *self.subscriptions.last().expect("a subscription");
        broker::reply(
            plugin,
            request,
            ERROR,
            psio::to_pssz(&psibase_client_plugin::failure(kind, "as the host says it")),
        );
        self.serve();
    }

    /// The newest subscription ends and the host says no reason.
    pub fn end_subscription_unsaid(&mut self) {
        let request = *self.subscriptions.last().expect("a subscription");
        broker::reply(plugin, request, OK, Vec::new());
        self.serve();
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

    /// A request of Favor's own view. Its number.
    pub fn view(&mut self, method: &str, body: Vec<u8>) -> u64 {
        self.send("favor", VIEW, method, body)
    }

    /// The reply to `request`, if it has come: the answer's bytes, or the
    /// failure's words.
    pub fn reply(&mut self, request: u64) -> Option<Result<Vec<u8>, String>> {
        self.serve();
        self.replies.remove(&request).map(|reply| {
            if reply.method == OK {
                Ok(reply.body)
            } else {
                Err(psio::from_pssz::<String>(&reply.body).unwrap_or_default())
            }
        })
    }

    /// Favor's own view opens a live query. Its number.
    pub fn open(&mut self, query: Vec<u8>) -> u64 {
        self.view("live", psio::to_pssz(&(query,)))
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

/// An event of the favor service, as the node sends a subscriber it.
pub fn said(event: FavorUi) -> Vec<u8> {
    said_by("favor", event)
}

/// The same, of another service.
pub fn said_by(service: &str, event: FavorUi) -> Vec<u8> {
    use psibase::{AccountNumber, UiEvents};
    let bit = event.ui_event_bit();
    // (The node writes the emitting service and the kind into the body.)
    let mut body = Vec::new();
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(
        &AccountNumber::from_exact(service)
            .unwrap()
            .value
            .to_le_bytes(),
    );
    body.extend_from_slice(&((1u64 << 56) | (1u64 << bit)).to_le_bytes());
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(&event.into_data());
    body
}

/// A query prepared against the schema the plugin publishes, as a view
/// has it when it is built; here, with the compiler at hand.
pub struct Prepared {
    schema: psio::graphql::GqlSchema,
    query: psio::graphql::Query,
}

impl Prepared {
    pub fn new(text: &str) -> Prepared {
        let schema = psio::graphql::GqlSchema::from_bytes(favor_client_plugin::api::live::SCHEMA)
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
}

/// A whole number of an answer: written as a number or, where a page's
/// number would round it, as its digits.
pub fn whole(value: &Value) -> u64 {
    value
        .as_u64()
        .or_else(|| value.as_str()?.parse().ok())
        .unwrap_or_else(|| panic!("{value} is no whole number"))
}
