//! The host PowerPlay's plugin tests play: a node that answers what the
//! plugin reads of the `pwp` service (the queries of `picture`'s one
//! module of query text), the subscription to the service's events,
//! transactions, and the items of the live queries. No node and no
//! broker.
//!
//! THE NODE HERE IS THE TEST'S TO SET: it runs no service. What the
//! service stores and says for an action is the chain tests' to show
//! (`service/src/tests.rs`); a test here says what the node has and which
//! events came.
#![allow(dead_code)]

use powerplay_client_plugin::__dispatcher as plugin;
use powerplay_core::ui::PowerPlayUi;
use psibase_client_plugin::envelope::{Envelope, CANCEL, ERROR, HOST, NEXT, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::{Action, Applied, Update};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::{Stamp, Stamped};
use psibase_client_plugin::store::Store;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const APP: &str = "pwp";
pub const VIEW: &str = "pwp/view";
/// The token of the played chain's pots, its name and its places.
pub const TOKEN: u32 = 7;
pub const LABEL: &str = "psi";
pub const POT: u64 = 340_277;
pub const WINDOW: u32 = powerplay_core::WINDOW_SECONDS;

/// What the service's words are for a question that is not the asker's own.
pub const NOT_YOURS: &str = "this is answered to the account itself, signed in to PoWer Play";

/// A round as the node has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Round {
    pub seed: [u8; 32],
    pub difficulty: u8,
    pub program: [u8; 32],
    pub token: u32,
    pub pot: u64,
    pub weight: u64,
    pub wins: u32,
    pub best: [u8; 32],
    pub finder: String,
}

/// A round nobody has won in, of a seed made from its window.
pub fn opened(window: u32) -> Round {
    Round {
        seed: [window as u8; 32],
        difficulty: 12,
        program: [(window as u8) ^ 0xa5; 32],
        token: TOKEN,
        pot: POT,
        weight: 0,
        wins: 0,
        best: [0xff; 32],
        finder: String::new(),
    }
}

/// What the node has now.
#[derive(Default)]
pub struct Node {
    pub block: u32,
    pub started: bool,
    pub token: u32,
    pub pot: u64,
    pub newest: u32,
    pub rounds: BTreeMap<u32, Round>,
    /// account -> window -> (weight, next).
    pub held: BTreeMap<String, BTreeMap<u32, (u64, u64)>>,
    /// account -> (token, amount).
    pub earned: BTreeMap<String, (u32, u64)>,
    /// account -> token -> all it was ever paid.
    pub paid: BTreeMap<String, BTreeMap<u32, u64>>,
    /// The node takes the session for nobody's: an account's own is refused.
    pub no_session: bool,
}

impl Node {
    /// `account` holds `weight` in the round of `window`, the round's
    /// weight grown by as much.
    pub fn wins(&mut self, account: &str, window: u32, weight: u64, next: u64) {
        let round = self.rounds.get_mut(&window).expect("an open round");
        round.weight += weight;
        round.wins += 1;
        let held = self
            .held
            .entry(account.into())
            .or_default()
            .entry(window)
            .or_default();
        held.0 += weight;
        held.1 = next;
    }

    /// What the service's event to `account` says it holds in a round now.
    pub fn held_event(&self, account: &str, window: u32) -> PowerPlayUi {
        let (weight, next) = self.held[account][&window];
        let round = &self.rounds[&window];
        PowerPlayUi::Held {
            window,
            account: self::account(account),
            weight,
            next,
            token: round.token,
            pot: round.pot,
            total: round.weight,
        }
    }

    /// What the service's event to everybody says of a round's totals now.
    pub fn total_event(&self, window: u32) -> PowerPlayUi {
        let round = &self.rounds[&window];
        PowerPlayUi::Total {
            window,
            weight: round.weight,
            wins: round.wins,
            best: round.best,
            finder: if round.finder.is_empty() {
                psibase::AccountNumber::new(0)
            } else {
                self::account(&round.finder)
            },
        }
    }

    /// What the service's event to everybody says of a round as it opened.
    pub fn round_event(&self, window: u32) -> PowerPlayUi {
        let round = &self.rounds[&window];
        PowerPlayUi::Round {
            window,
            seed: round.seed,
            difficulty: round.difficulty,
            program: round.program,
            token: round.token,
            pot: round.pot,
        }
    }
}

/// An action of a transaction: its method and its packed arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub method: String,
    pub data: Vec<u8>,
}

pub fn step<T: psio::pssz::PsszPack<psio::Pssz>>(method: &str, arguments: &T) -> Step {
    Step {
        method: method.to_string(),
        data: psio::to_pssz(arguments),
    }
}

#[derive(Default)]
pub struct Host {
    pub user: String,
    pub node: Node,
    /// The queries the plugin had the host read.
    pub reads: Vec<String>,
    /// Reads of the node are not answered until `answer_reads`.
    pub hold_reads: bool,
    held_reads: Vec<(u64, String)>,
    /// The host says no block: it has no stamped read (`read` is no
    /// method of it), and a transaction's answer names no block.
    pub no_stamps: bool,
    /// Every transaction the plugin had the host submit (answered or held).
    pub submitted: Vec<Vec<Step>>,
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
    /// What the host keeps for the device: the plugin's persistent tables.
    pub store: Store,
    /// Every other request to the host, by method.
    pub other: Vec<String>,
    replies: BTreeMap<u64, Envelope>,
    items: BTreeMap<u64, Vec<Live>>,
    next: u64,
}

/// The numbers a query names after `marker`, up to the closing bracket.
fn windows(query: &str, marker: &str) -> Option<Vec<u32>> {
    let rest = &query[query.find(marker)? + marker.len()..];
    Some(
        rest[..rest.find(']')?]
            .split(',')
            .filter_map(|n| n.trim().parse().ok())
            .collect(),
    )
}

/// The account a query names for `field`.
fn asked_of<'a>(query: &'a str, field: &str) -> Option<&'a str> {
    let marker = format!(r#" {field}(account: ""#);
    let rest = &query[query.find(&marker)? + marker.len()..];
    Some(&rest[..rest.find('"')?])
}

impl Host {
    /// Mining started, alice signed in, at block 40 and at the first
    /// second of window 1,000.
    pub fn start() -> Host {
        Host::start_as("alice")
    }

    pub fn start_as(user: &str) -> Host {
        Host::start_with(user, false)
    }

    pub fn start_with(user: &str, no_stamps: bool) -> Host {
        broker::reset();
        powerplay_client_plugin::picture::start_again_for_tests();
        broker::set_now(u64::from(1_000 * WINDOW) * 1000);
        let mut host = Host {
            user: user.to_string(),
            node: Node {
                block: 40,
                started: true,
                token: TOKEN,
                pot: POT,
                ..Node::default()
            },
            no_stamps,
            next: 10,
            ..Host::default()
        };
        broker::login(plugin, user, APP, "c0ffee");
        host.serve();
        host
    }

    /// THE PAGE IS LOADED AGAIN, and the plugin with it: nothing either
    /// held in memory is left. What the host keeps for the device, and
    /// the node, are as they were.
    pub fn loaded_again(self) -> Host {
        let mut host = Host::start_as(&self.user);
        host.store = self.store;
        host.node = self.node;
        host
    }

    /// Somebody else signs in at this app: the same module, another person.
    pub fn sign_in(&mut self, user: &str) {
        self.user = user.to_string();
        broker::login(plugin, user, APP, "c0ffee");
        self.serve();
    }

    fn stamp(&self) -> Option<Stamp> {
        (!self.no_stamps).then(|| Stamp {
            number: self.node.block,
            id: "ab".repeat(32),
        })
    }

    fn stake(&self, account: &str, window: u32) -> Value {
        match self
            .node
            .held
            .get(account)
            .and_then(|held| held.get(&window))
        {
            Some((weight, next)) => {
                let round = self.node.rounds.get(&window);
                json!({
                    "window": window,
                    "weight": weight,
                    "next": next,
                    "token": round.map_or(0, |r| r.token),
                    "pot": round.map_or(0, |r| r.pot),
                    "total": round.map_or(0, |r| r.weight),
                })
            }
            None => Value::Null,
        }
    }

    /// The node's answer to the plugin's query text, as the query service answers it.
    fn answer(&self, query: &str) -> String {
        let node = &self.node;
        let mut data = serde_json::Map::new();
        let mut errors = Vec::new();
        if query.contains(" state {") {
            data.insert(
                "state".into(),
                if node.started {
                    json!({
                        "token": node.token,
                        "label": if node.token == TOKEN { LABEL.to_string() } else { format!("t{}", node.token) },
                        "precision": 4,
                        // (A large number is written in its digits.)
                        "pot": node.pot.to_string(),
                        "newest": node.newest,
                    })
                } else {
                    Value::Null
                },
            );
        }
        if let Some(asked) = windows(query, " rounds(windows: [") {
            data.insert(
                "rounds".into(),
                asked
                    .iter()
                    .map(|window| match node.rounds.get(window) {
                        Some(r) => json!({
                            "window": window,
                            "seed": r.seed.to_vec(),
                            "difficulty": r.difficulty,
                            "program": r.program.to_vec(),
                            "token": r.token,
                            "pot": r.pot,
                            "weight": r.weight,
                            "wins": r.wins,
                            "best": r.best.to_vec(),
                            "finder": r.finder,
                        }),
                        None => Value::Null,
                    })
                    .collect(),
            );
        }
        // An account's own: answered to the account itself.
        let mut own = |field: &str, answer: &dyn Fn(&str) -> Value| {
            if let Some(account) = asked_of(query, field) {
                if self.node.no_session || account != self.user {
                    data.insert(field.into(), Value::Null);
                    errors.push(json!({ "message": NOT_YOURS, "path": [field] }));
                } else {
                    data.insert(field.into(), answer(account));
                }
            }
        };
        own("stakes", &|account| {
            windows(query, "windows: [")
                .unwrap_or_default()
                .iter()
                .map(|window| self.stake(account, *window))
                .collect()
        });
        own("held", &|account| {
            node.held
                .get(account)
                .map(|held| {
                    held.keys()
                        .take(32)
                        .map(|window| self.stake(account, *window))
                        .collect()
                })
                .unwrap_or_else(|| json!([]))
        });
        own("earned", &|account| {
            let (token, amount) = node.earned.get(account).copied().unwrap_or((0, 0));
            json!({ "token": token, "amount": amount })
        });
        own("paid", &|account| {
            node.paid
                .get(account)
                .map(|paid| {
                    paid.iter()
                        .take(8)
                        .map(|(token, amount)| json!({ "token": token, "amount": amount }))
                        .collect()
                })
                .unwrap_or_else(|| json!([]))
        });
        let mut answer = json!({ "data": data });
        if !errors.is_empty() {
            answer["errors"] = errors.into();
        }
        answer.to_string()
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
                let body = match envelope.method.as_str() {
                    "read" if self.no_stamps => {
                        broker::reply(
                            plugin,
                            envelope.request,
                            ERROR,
                            psio::to_pssz(&psibase_client_plugin::failure(
                                "unknown-method",
                                "no such method",
                            )),
                        );
                        continue;
                    }
                    "read" => {
                        let a: args::read = psio::from_pssz(&envelope.body).unwrap();
                        let query = String::from_utf8(a.request.body.clone()).unwrap();
                        if self.hold_reads {
                            self.held_reads.push((envelope.request, query));
                            continue;
                        }
                        let answer = self.answer(&query);
                        self.reads.push(query);
                        psio::to_pssz(&Stamped {
                            body: answer.into_bytes(),
                            block: self.stamp(),
                        })
                    }
                    "query" => {
                        let a: args::query = psio::from_pssz(&envelope.body).unwrap();
                        let query = String::from_utf8(a.request.body.clone()).unwrap();
                        let answer = self.answer(&query);
                        self.reads.push(query);
                        psio::to_pssz(&answer.into_bytes())
                    }
                    "table_get" => {
                        let a: args::table_get = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.store.get(&a.table, &a.key))
                    }
                    "table_apply" => {
                        let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.store.apply(&a.writes))
                    }
                    "submit" => {
                        let a: args::submit = psio::from_pssz(&envelope.body).unwrap();
                        let steps = a
                            .actions
                            .into_iter()
                            .map(|Action { method, data }| Step { method, data })
                            .collect();
                        self.submitted.push(steps);
                        if self.hold_transactions {
                            self.held.push(envelope.request);
                            continue;
                        }
                        self.node.block += 1;
                        psio::to_pssz(&Applied {
                            id: "cd".repeat(32),
                            block: self.stamp(),
                            answers: None,
                        })
                    }
                    "sleep" => {
                        self.pauses += 1;
                        continue;
                    }
                    "subscribe" => {
                        self.subscriptions.push(envelope.request);
                        if !self.hold_subscriptions {
                            let block = self.node.block;
                            for update in [
                                Update {
                                    block,
                                    answer: Some(br#"{"data":{"state":{"newest":0}}}"#.to_vec()),
                                    events: vec![],
                                    time: None,
                                },
                                Update {
                                    block: block + 1,
                                    answer: None,
                                    events: vec![],
                                    time: None,
                                },
                            ] {
                                broker::reply(
                                    plugin,
                                    envelope.request,
                                    NEXT,
                                    psio::to_pssz(&update),
                                );
                            }
                            self.node.block = block + 1;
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

    /// The reads that were held are answered, with what the node has now.
    pub fn answer_reads(&mut self) {
        for (request, query) in std::mem::take(&mut self.held_reads) {
            let answer = self.answer(&query);
            self.reads.push(query);
            broker::reply(
                plugin,
                request,
                OK,
                psio::to_pssz(&Stamped {
                    body: answer.into_bytes(),
                    block: self.stamp(),
                }),
            );
        }
        self.serve();
    }

    /// The transactions that were held are applied, in the node's next
    /// block. (Its events are the test's to send: `block`.)
    pub fn applied(&mut self) -> u32 {
        for request in std::mem::take(&mut self.held) {
            self.node.block += 1;
            broker::reply(
                plugin,
                request,
                OK,
                psio::to_pssz(&Applied {
                    id: "cd".repeat(32),
                    block: self.stamp(),
                    answers: None,
                }),
            );
        }
        self.serve();
        self.node.block
    }

    /// The transactions that were held are applied, in the block `block`
    /// (whose events the plugin may have been sent already).
    pub fn applied_in(&mut self, block: u32) {
        self.node.block = self.node.block.max(block);
        for request in std::mem::take(&mut self.held) {
            broker::reply(
                plugin,
                request,
                OK,
                psio::to_pssz(&Applied {
                    id: "cd".repeat(32),
                    block: Some(Stamp {
                        number: block,
                        id: "ab".repeat(32),
                    }),
                    answers: None,
                }),
            );
        }
        self.serve();
    }

    /// The transactions that were held are refused by the chain.
    pub fn refused(&mut self, why: &str) {
        for request in std::mem::take(&mut self.held) {
            broker::reply(
                plugin,
                request,
                ERROR,
                psio::to_pssz(&psibase_client_plugin::failure("chain", why)),
            );
        }
        self.serve();
    }

    /// The node's next message on the plugin's newest subscription.
    pub fn update(&mut self, update: Update) {
        let request = *self.subscriptions.last().expect("a subscription");
        broker::reply(plugin, request, NEXT, psio::to_pssz(&update));
        self.serve();
    }

    /// The newest subscription's query is answered, at the node's block.
    pub fn answer_subscription(&mut self) {
        self.update(Update {
            block: self.node.block,
            answer: Some(br#"{"data":{"state":{"newest":0}}}"#.to_vec()),
            events: vec![],
            time: None,
        });
    }

    /// The block `block`, with these events of the service in it, as a
    /// subscriber who may read them is sent it.
    pub fn block(&mut self, block: u32, events: Vec<PowerPlayUi>) {
        self.node.block = self.node.block.max(block);
        self.update(Update {
            block,
            answer: None,
            events: events.into_iter().map(said).collect(),
            time: None,
        });
    }

    /// The node's next block, with these events in it. Its number.
    pub fn next_block(&mut self, events: Vec<PowerPlayUi>) -> u32 {
        let block = self.node.block + 1;
        self.block(block, events);
        block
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

    /// The reply to `request`, if it has come: the answer's bytes, or the failure as it was said.
    pub fn reply(&mut self, request: u64) -> Option<Result<Vec<u8>, String>> {
        self.serve();
        self.replies
            .remove(&request)
            .map(|reply| match reply.method == OK {
                true => Ok(reply.body),
                false => Err(psio::from_pssz::<String>(&reply.body).unwrap()),
            })
    }

    /// A request and its reply.
    pub fn call_on(
        &mut self,
        origin: &str,
        from: &str,
        method: &str,
        body: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
        let request = self.send(origin, from, method, body);
        self.reply(request).expect("an answer")
    }

    /// A request of PowerPlay's own view.
    pub fn view(&mut self, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.call_on(APP, VIEW, method, body)
    }

    /// An intent of PowerPlay's own view, sent and not yet answered. Its number: see `reply`.
    pub fn intent<T: psio::pssz::PsszPack<psio::Pssz>>(
        &mut self,
        method: &str,
        arguments: &T,
    ) -> u64 {
        self.send(APP, VIEW, method, psio::to_pssz(arguments))
    }

    /// An intent and the id of its transaction, or the failure as it was said.
    pub fn does<T: psio::pssz::PsszPack<psio::Pssz>>(
        &mut self,
        method: &str,
        arguments: &T,
    ) -> Result<String, String> {
        self.view(method, psio::to_pssz(arguments))
            .map(|id| psio::from_pssz::<String>(&id).unwrap())
    }

    /// PowerPlay's own view opens a live query. Its number: see `items`, `withdraw`.
    pub fn open(&mut self, query: &Prepared) -> u64 {
        self.open_with(query, "{}")
    }

    /// The host's clock now says `time`, in seconds since 1970.
    pub fn clock(&mut self, time: u32) {
        broker::set_now(u64::from(time) * 1000);
        self.serve();
    }

    /// The same, with these values of the query's parameters (JSON).
    pub fn open_with(&mut self, query: &Prepared, values: &str) -> u64 {
        self.open_request(query.request(values))
    }

    /// The same, of a request as a view built it.
    pub fn open_request(&mut self, request: Vec<u8>) -> u64 {
        self.send(APP, VIEW, "live", psio::to_pssz(&(request,)))
    }

    /// The items the live query `request` was answered with since last asked.
    pub fn items(&mut self, request: u64) -> Vec<Live> {
        self.serve();
        self.items.remove(&request).unwrap_or_default()
    }

    /// The newest item that came since last asked: what the view shows now.
    pub fn shown(&mut self, request: u64) -> Live {
        self.items(request).pop().expect("an answer")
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

/// An event of the `pwp` service, as the node sends a subscriber an event.
pub fn said(event: PowerPlayUi) -> Vec<u8> {
    said_by(APP, event)
}

/// The same, of `service`.
pub fn said_by(service: &str, event: PowerPlayUi) -> Vec<u8> {
    use psibase::UiEvents;
    let bit = event.ui_event_bit();
    // (The node writes the emitting service and the kind into the body.)
    let mut body = Vec::new();
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(&account(service).value.to_le_bytes());
    body.extend_from_slice(&((1u64 << 56) | (1u64 << bit)).to_le_bytes());
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(&event.into_data());
    body
}

pub fn account(name: &str) -> psibase::AccountNumber {
    psibase::AccountNumber::from_exact(name).unwrap()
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
            psio::graphql::GqlSchema::from_bytes(powerplay_client_plugin::api::live::SCHEMA)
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

    /// The `data` of an item's answer.
    pub fn data(&self, item: &Live) -> Value {
        self.read(&item.answer)["data"].clone()
    }
}
