//! The host the producers' client plugin is played against: a node that
//! answers what the plugin asks of the service's query side, the
//! subscription to the service's events, the transactions the plugin
//! hands over, and what the plugin answered its askers. No node and no
//! broker. It records every read it is asked to make.
//!
//! WHAT THE NODE ANSWERS is what the query service answers where the
//! service's state is what the test says ([`Host::state`]): the same
//! records (`views`, the query service's own file), put through the same
//! dispatcher. A test changes the state by hand, as the service would
//! have, and then says the events the service would have said
//! ([`Host::next_block`]); what the plugin then answers from its memory is
//! held to what the node answers from the state. The plugin's fold is the
//! code under test: the test never calls it.
//!
//! That the query service itself answers as these records say is not held
//! here: it is held on a chain, by the client-state audit in the query
//! service's own tests.
//!
//! A request the state cannot answer (a field the plugin never holds) is
//! answered as the test says ([`Host::says`]); one the test said nothing
//! of fails the test.
//!
//! ONE HOST A TEST. What the plugin holds is the plugin's own (a test has
//! a thread, and so a plugin, of its own).
#![allow(dead_code)]

use producers_client_plugin::__dispatcher as plugin;
use producers_client_plugin::fill::{self, Whole};
use producers_client_plugin::picture::{change_view, Picture};
use producers_client_plugin::query;
use producers_client_plugin::views::{
    card_view, Candidate, CandidatePage, CardView, Decision, Ended, Limit, Me, Network, Pending,
    ReleaseView, Seat, Settings,
};
use producers_core::{change_bytes, Card, Change, ProducersUi, APPLIED, NO, YES};
use psibase::{AccountNumber, UiEvents};
use psibase_client_plugin::envelope::{Envelope, CANCEL, ERROR, HOST, NEXT, OK};
use psibase_client_plugin::host::{self, api::args, Update};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::{Stamp, Stamped};
use serde_json::Value;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

pub const SERVICE: &str = "producers";
pub const VIEW: &str = "producers/view";
/// Another app, and its plugin's address.
pub const OTHER: &str = "tokens";

/// How the service refuses the open decisions to who is no producer.
pub const FOR_PRODUCERS: &str = "not authorized: for the producers";

pub fn account(name: &str) -> AccountNumber {
    AccountNumber::from_exact(name).unwrap_or_else(|_| panic!("`{name}` is no account"))
}

// ------------------------------------------------------------ the state

/// The key of a seat or of a candidate, by a number: its id and its bytes.
pub fn key_id(key: u8) -> Vec<u8> {
    vec![key; 32]
}

pub fn key(key: u8) -> Vec<u8> {
    vec![key ^ 0xff; 91]
}

/// The code that checks the keys of these tests, by its hash: what a
/// claim holds, and what the service says and answers of a key.
pub const KEY_VERIFIER: [u8; 32] = [0x5e; 32];

pub fn seat(name: &str, with_key: u8) -> Seat {
    Seat {
        account: account(name),
        keyVerifier: KEY_VERIFIER.to_vec(),
        keyId: key_id(with_key),
        key: key(with_key),
        card: None,
    }
}

pub fn candidate(name: &str, with_key: u8, producer: bool) -> Candidate {
    Candidate {
        account: account(name),
        endpoint: format!("{name}.example:8080"),
        keyVerifier: KEY_VERIFIER.to_vec(),
        keyId: key_id(with_key),
        key: key(with_key),
        proven: true,
        finality: false,
        producer,
        card: None,
    }
}

pub fn card(operator: &str) -> CardView {
    card_view(a_card(operator))
}

fn limit(value: u32, least: u32, most: u32) -> Limit {
    Limit { value, least, most }
}

/// A chain with three producers under CFT (`alice`, `bob`, `carol`, each
/// registered) and one candidate more (`dave`), with nothing open,
/// nothing ended and nothing named: as `user` is answered it.
pub fn chain_as(user: &str) -> Whole {
    let producers = ["alice", "bob", "carol"];
    let producer = producers.contains(&user);
    Whole {
        network: Network {
            bft: false,
            needed: 2,
            maxProducers: 21,
            producers: vec![seat("alice", 1), seat("bob", 2), seat("carol", 3)],
            pending: None,
        },
        candidates: CandidatePage {
            candidates: vec![
                candidate("alice", 1, true),
                candidate("bob", 2, true),
                candidate("carol", 3, true),
                candidate("dave", 4, false),
            ],
            next: None,
        },
        decisions: match producer {
            true => Ok(Vec::new()),
            false => Err(FOR_PRODUCERS.to_string()),
        },
        results: Vec::new(),
        releases: Vec::new(),
        settings: Settings {
            maxProducers: limit(21, 3, 128),
            maxBlockSize: limit(1 << 20, 65_536, 8 << 20),
            maxCallDepth: limit(8, 8, 64),
            maxServices: limit(16, 16, 128),
            maxUiEvents: limit(1024, 1024, 991_232),
        },
        me: Me {
            producer,
            candidate: producers.contains(&user) || user == "dave",
            ownKeyNotBefore: None,
        },
    }
}

/// The candidate `name` in `state`, to be changed.
pub fn candidate_mut<'a>(state: &'a mut Whole, name: &str) -> &'a mut Candidate {
    state
        .candidates
        .candidates
        .iter_mut()
        .find(|candidate| candidate.account == account(name))
        .unwrap_or_else(|| panic!("`{name}` is no candidate of the state"))
}

// ---------------------------------------------------------- the queries

/// What a page asks, each of one field of the root.
pub const NETWORK: &str = "{ network { bft needed maxProducers \
    producers { account keyVerifier keyId key card { operator country } } \
    pending { sinceBlock bft producers { account keyId card { operator } } } } }";
pub const CANDIDATES: &str = "{ candidates { candidates { account endpoint keyVerifier keyId key \
    proven finality producer card { peer operator country site contact software } } next } }";
pub const DECISIONS: &str = "{ decisions { id kind \
    change { ... on Admit { account } ... on Remove { account } ... on MaxBlockSize { bytes } \
        ... on Upgrade { release } } \
    proposer proposed expires yes no needed } }";
pub const RESULTS: &str = "{ results { id kind \
    change { ... on Admit { account } ... on Remove { account } ... on MaxBlockSize { bytes } \
        ... on Upgrade { release } } \
    outcome yes no block at } }";
pub const RELEASES: &str =
    "{ releases { id folder label node accounts { account folder code { sub name hash } } \
    by named until } }";
pub const SETTINGS: &str = "{ settings { maxProducers { value least most } \
    maxBlockSize { value least most } maxCallDepth { value least most } \
    maxServices { value least most } maxUiEvents { value least most } } }";
pub const ME: &str = "{ me { producer candidate ownKeyNotBefore } }";

/// One query for each field the plugin holds, as `user` may ask them.
pub fn page_queries() -> Vec<Prepared> {
    [
        NETWORK, CANDIDATES, DECISIONS, RESULTS, RELEASES, SETTINGS, ME,
    ]
    .into_iter()
    .map(Prepared::new)
    .collect()
}

// ----------------------------------------------------------- the events

/// The bits of a type the node writes for a UI event.
pub const UI: u64 = 1 << 56;

/// What a subscriber is sent for `event`: the size of the fixed part
/// (18), the emitting service, the type, where the data starts (18), the
/// data as the service's own declaration packs it.
pub fn said(event: ProducersUi) -> Vec<u8> {
    let bit = event.ui_event_bit();
    body(SERVICE, UI | (1 << bit), &event.into_data())
}

/// The same, written by its layout: an event of any service, of any
/// type, with any data.
pub fn body(service: &str, r#type: u64, data: &[u8]) -> Vec<u8> {
    let mut out = vec![18, 0];
    out.extend(account(service).value.to_le_bytes());
    out.extend(r#type.to_le_bytes());
    out.extend([18, 0]);
    out.extend(data);
    out
}

// ------------------------------------------------------------- the host

/// The id the host answers for the `nth` transaction it was handed (from
/// 1), in hex as a host says one.
pub fn transaction_id(nth: usize) -> String {
    format!("{nth:02x}").repeat(32)
}

/// What the node says to a request the state does not answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Says {
    /// The service's answer, as the host hands it over.
    Answer(Vec<u8>),
    /// The call fails, as the host says a failure: `kind: sentence`.
    Fails(String),
}

/// A read of the node the plugin had the host make.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    pub request: Vec<u8>,
    /// The block it was asked to be of, or later (`read_at`); none: `read`.
    pub at_least: Option<u32>,
}

/// A read of `request` that names no block.
pub fn now(request: &[u8]) -> Read {
    Read {
        request: request.to_vec(),
        at_least: None,
    }
}

/// A read of `request` at `block` or later.
pub fn at(request: &[u8], block: u32) -> Read {
    Read {
        request: request.to_vec(),
        at_least: Some(block),
    }
}

pub struct Host {
    /// Who is signed in.
    pub user: String,
    /// The node's block: what an answer is as of.
    pub block: u32,
    /// The service's state, as the signed-in account is answered it.
    pub state: Whole,
    /// What the node says to the requests the state does not answer.
    says: BTreeMap<Vec<u8>, Says>,
    /// The blocks the next reads are answered as of, in turn, in place of
    /// the node's block: a node that is ahead of what it has sent.
    pub stamps: VecDeque<u32>,
    /// The reads the plugin had the host make (`read`, `read_at`), in
    /// order. Every one is a compiled query: anything else fails the test.
    pub reads: Vec<Read>,
    /// Every transaction the plugin had the host submit, in order: its
    /// actions, as they left the plugin.
    pub submitted: Vec<Vec<host::Action>>,
    handed: usize,
    /// What the node says to the next transactions, in turn: a refusal,
    /// as the host says one. None left: a transaction is applied in the
    /// node's next block.
    pub refusals: VecDeque<String>,
    /// What the actions of the next transaction answer, as the host says
    /// it; none: the host does not say.
    pub answers: Option<Vec<Vec<u8>>>,
    /// Every other request to the host, by method.
    pub other: Vec<String>,
    /// Every subscription the plugin made: its request and its query.
    pub subscriptions: Vec<(u64, Vec<u8>)>,
    /// A subscription is not answered when it is made: the test says how
    /// it goes. Otherwise the node answers it at once and its next block
    /// follows.
    pub hold_subscriptions: bool,
    /// A read is not answered when it is asked: the node is slow, and
    /// answers when the test says (`answer_held_reads`).
    pub hold_reads: bool,
    held_reads: Vec<(u64, host::Query, Option<u32>)>,
    /// The replies that came, by the request they answer.
    replies: BTreeMap<u64, Envelope>,
    /// The items of the streams that are open, by request.
    items: BTreeMap<u64, Vec<Live>>,
    next: u64,
}

impl Host {
    /// A host whose node is at block 40 and whose service is as `state`
    /// says; `user` is then signed in to the plugin by the host, and its
    /// subscription is answered.
    pub fn start_as(user: &str, state: Whole) -> Host {
        let mut host = Host::unanswered(user, state);
        host.hold_subscriptions = false;
        host.answer_subscription();
        host.next_block(vec![]);
        host
    }

    /// The same, the subscription the sign-in makes not answered: the
    /// test says how it goes.
    pub fn unanswered(user: &str, state: Whole) -> Host {
        broker::reset();
        let mut host = Host {
            user: user.to_string(),
            block: 40,
            state,
            says: BTreeMap::new(),
            stamps: VecDeque::new(),
            reads: Vec::new(),
            submitted: Vec::new(),
            handed: 0,
            refusals: VecDeque::new(),
            answers: None,
            other: Vec::new(),
            subscriptions: Vec::new(),
            hold_subscriptions: true,
            hold_reads: false,
            held_reads: Vec::new(),
            replies: BTreeMap::new(),
            items: BTreeMap::new(),
            next: 10,
        };
        broker::login(plugin, user, SERVICE, "c0ffee");
        host.serve();
        host
    }

    /// From now on the node says `said` to `request`, whatever the state.
    pub fn says(&mut self, request: &[u8], said: Says) {
        self.says.insert(request.to_vec(), said);
    }

    /// What the query service answers `request` with as of now: from the
    /// state, as the signed-in account is answered.
    pub fn service_says(&self, request: &[u8]) -> Vec<u8> {
        if let Some(Says::Answer(answer)) = self.says.get(request) {
            return answer.clone();
        }
        let state = Picture::of(account(&self.user), self.block, self.state.clone())
            .expect("a state the node answers from");
        query::service_says(Rc::new(state), request)
            .unwrap_or_else(|| panic!("the state has no answer to {request:02x?}"))
    }

    fn stamp(number: u32) -> Option<Stamp> {
        Some(Stamp {
            number,
            id: "ab".repeat(32),
        })
    }

    /// One read of the node: what it is answered with.
    fn read(&mut self, request: host::Query, at_least: Option<u32>) -> Result<Stamped, String> {
        assert_eq!(request.content_type, host::PQL, "a compiled query");
        let said = match self.says.get(&request.body) {
            Some(said) => said.clone(),
            None => Says::Answer(self.service_says(&request.body)),
        };
        self.reads.push(Read {
            request: request.body,
            at_least,
        });
        let block = self.stamps.pop_front().unwrap_or(self.block);
        match said {
            Says::Answer(body) => Ok(Stamped {
                body,
                block: Host::stamp(block),
            }),
            Says::Fails(failure) => Err(failure),
        }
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
                let asked = match envelope.method.as_str() {
                    "read" => {
                        let a: args::read = psio::from_pssz(&envelope.body).unwrap();
                        Some((a.request, None))
                    }
                    "read_at" => {
                        let a: args::read_at = psio::from_pssz(&envelope.body).unwrap();
                        Some((a.request, Some(a.at_least)))
                    }
                    _ => None,
                };
                let read = match asked {
                    Some((request, at_least)) if self.hold_reads => {
                        self.held_reads.push((envelope.request, request, at_least));
                        continue;
                    }
                    Some((request, at_least)) => Some(self.read(request, at_least)),
                    None => None,
                };
                let body = match (read, envelope.method.as_str()) {
                    (Some(Ok(read)), _) => psio::to_pssz(&read),
                    (Some(Err(failure)), _) => {
                        broker::reply(plugin, envelope.request, ERROR, psio::to_pssz(&failure));
                        continue;
                    }
                    (None, "submit") => {
                        let a: args::submit = psio::from_pssz(&envelope.body).unwrap();
                        self.submitted.push(a.actions);
                        self.handed += 1;
                        if let Some(refusal) = self.refusals.pop_front() {
                            broker::reply(plugin, envelope.request, ERROR, psio::to_pssz(&refusal));
                            continue;
                        }
                        self.block += 1;
                        psio::to_pssz(&host::Applied {
                            id: transaction_id(self.handed),
                            block: Host::stamp(self.block),
                            answers: self.answers.take(),
                        })
                    }
                    (None, "subscribe") => {
                        let a: args::subscribe = psio::from_pssz(&envelope.body).unwrap();
                        assert_eq!(a.request.content_type, host::PQL, "a compiled query");
                        self.subscriptions.push((envelope.request, a.request.body));
                        if !self.hold_subscriptions {
                            self.answer_subscription();
                            self.next_block(vec![]);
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
        let query = self.subscriptions.last().expect("a subscription").1.clone();
        let answer = self.service_says(&query);
        self.update(Update {
            block: self.block,
            answer: Some(answer),
            events: vec![],
            time: None,
        });
    }

    /// The node's next block, with these events of the service in it, as
    /// a subscriber is sent it. Its number.
    pub fn next_block(&mut self, events: Vec<Vec<u8>>) -> u32 {
        self.block += 1;
        self.update(Update {
            block: self.block,
            answer: None,
            events,
            time: None,
        });
        self.block
    }

    /// The events of a block the node is already past, as a subscriber is
    /// sent them: a node that answered a read at a later block than the
    /// one whose events it sends now.
    pub fn block_of(&mut self, block: u32, events: Vec<Vec<u8>>) {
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
        let failure = psibase_client_plugin::failure(kind, "as the host says it");
        broker::reply(plugin, request, ERROR, psio::to_pssz(&failure));
        self.serve();
    }

    /// How many reads the node has not answered yet (`hold_reads`).
    pub fn reads_held(&self) -> usize {
        self.held_reads.len()
    }

    /// The node answers the reads it was slow with, each as of now.
    pub fn answer_held_reads(&mut self) {
        for (request, query, at_least) in std::mem::take(&mut self.held_reads) {
            match self.read(query, at_least) {
                Ok(read) => broker::reply(plugin, request, OK, psio::to_pssz(&read)),
                Err(failure) => broker::reply(plugin, request, ERROR, psio::to_pssz(&failure)),
            }
        }
        self.serve();
    }

    /// The reads the plugin had the host make since last asked.
    pub fn read_since(&mut self) -> Vec<Read> {
        std::mem::take(&mut self.reads)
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

    /// A request of the Producers app's own view.
    pub fn view(&mut self, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.call_on(SERVICE, VIEW, method, body)
    }

    /// A request of another app's plugin, on a chain of requests that
    /// app's view started.
    pub fn other_app(&mut self, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.call_on(OTHER, OTHER, method, body)
    }

    /// The Producers app's own view asks `query` once: the answer's bytes.
    pub fn ask(&mut self, query: &Prepared) -> Result<Vec<u8>, String> {
        self.view("read", psio::to_pssz(&(query.request.clone(),)))
            .map(|body| psio::from_pssz::<Vec<u8>>(&body).unwrap())
    }

    /// Another app's plugin asks `query` once.
    pub fn other_asks(&mut self, query: &Prepared) -> Result<Vec<u8>, String> {
        self.other_app("read", psio::to_pssz(&(query.request.clone(),)))
            .map(|body| psio::from_pssz::<Vec<u8>>(&body).unwrap())
    }

    /// The Producers app's own view asks `query`, and the plugin answers
    /// what the query service answers as of now, having asked the node
    /// nothing. What it answered, as the GraphQL response it is.
    pub fn held(&mut self, query: &Prepared) -> Value {
        self.read_since();
        let answer = self.ask(query).expect("an answer");
        let asked = self.read_since();
        assert!(
            asked.is_empty(),
            "the node was asked for what is held: {} ({} reads)",
            query.text,
            asked.len()
        );
        assert_eq!(
            query.read(&answer),
            query.read(&self.service_says(&query.request)),
            "{}",
            query.text
        );
        assert_eq!(answer, self.service_says(&query.request), "{}", query.text);
        query.read(&answer)
    }

    /// The Producers app's own view opens a live query. Its number: see
    /// `items`, `ended`, `withdraw`.
    pub fn watch(&mut self, query: &Prepared) -> u64 {
        self.send(
            SERVICE,
            VIEW,
            "live",
            psio::to_pssz(&(query.request.clone(),)),
        )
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

// ------------------------------------- what the service does, and says

/// The time of the node's block `block`, in seconds.
pub fn time_of(block: u32) -> u32 {
    1_700_000_000 + block
}

/// A named release, whole, as the service answers it.
pub fn release(id: u8, by: &str) -> ReleaseView {
    use producers_client_plugin::views::{AccountView, CodeFile};
    ReleaseView {
        id: vec![id; 32],
        folder: vec![id ^ 0x55; 32],
        label: format!("release {id}"),
        node: Some(vec![1, 2, id.into()]),
        accounts: vec![AccountView {
            account: account("tokens"),
            folder: vec![id ^ 0x0f; 32],
            code: vec![CodeFile {
                sub: 0,
                name: "server/tokens.wasm".to_string(),
                hash: vec![id ^ 0xf0; 32],
            }],
        }],
        by: account(by),
        named: time_of(40),
        until: Some(time_of(40) + 7 * 86_400),
    }
}

/// EACH OF THESE changes the state as the service's action does, in the
/// node's NEXT block, and gives the event the service says of it. Whether
/// the signed-in account is sent the event is the test's to say: it puts
/// it in the block ([`Host::next_block`]) or leaves it out.
impl Host {
    fn at_next(&self) -> u32 {
        self.block + 1
    }

    fn seat_of(&self, name: &str) -> Seat {
        let name = account(name);
        let candidate = self
            .state
            .candidates
            .candidates
            .iter()
            .find(|candidate| candidate.account == name)
            .unwrap_or_else(|| panic!("{name} is no candidate of the state"));
        Seat {
            account: name,
            keyVerifier: candidate.keyVerifier.clone(),
            keyId: candidate.keyId.clone(),
            key: candidate.key.clone(),
            card: candidate.card.clone(),
        }
    }

    /// `proposer` opens decision `id` for `change`, with its yes.
    pub fn opens(&mut self, id: u32, change: &Change, proposer: &str) -> ProducersUi {
        let (proposed, needed) = (time_of(self.at_next()), self.state.network.needed);
        let expires = proposed + 7 * 86_400;
        if let Ok(open) = self.state.decisions.as_mut() {
            let at = open.partition_point(|open| open.id < id);
            open.insert(
                at,
                Decision {
                    id,
                    kind: change.kind().into(),
                    change: change_view(change.clone()),
                    proposer: account(proposer),
                    proposed,
                    expires,
                    yes: vec![account(proposer)],
                    no: Vec::new(),
                    needed,
                },
            );
        }
        ProducersUi::Proposed {
            id,
            kind: change.kind(),
            change: change_bytes(change),
            proposer: account(proposer),
            proposed,
            expires,
        }
    }

    /// `voter`'s vote on decision `id` is now `vote`.
    pub fn votes(&mut self, id: u32, voter: &str, vote: u8) -> ProducersUi {
        let voter = account(voter);
        if let Ok(open) = self.state.decisions.as_mut() {
            let open = open
                .iter_mut()
                .find(|open| open.id == id)
                .expect("an open decision");
            open.yes.retain(|account| *account != voter);
            open.no.retain(|account| *account != voter);
            match vote {
                YES => open.yes.push(voter),
                NO => open.no.push(voter),
                _ => {}
            }
            open.yes.sort_by_key(|account| account.value);
            open.no.sort_by_key(|account| account.value);
        }
        ProducersUi::Voted { id, voter, vote }
    }

    /// Decision `id`, which was for `change`, ends as `outcome` with
    /// these counts. An applied limit is in force; an applied change of
    /// the set is the test's to put in waiting ([`Host::waits`]).
    pub fn ends(&mut self, id: u32, change: &Change, outcome: u8, yes: u8, no: u8) -> ProducersUi {
        let block = self.at_next();
        if let Ok(open) = self.state.decisions.as_mut() {
            open.retain(|open| open.id != id);
        }
        let results = &mut self.state.results;
        let place = results.partition_point(|result| result.id > id);
        results.insert(
            place,
            Ended {
                id,
                kind: change.kind().into(),
                change: change_view(change.clone()),
                outcome: outcome.into(),
                yes: yes.into(),
                no: no.into(),
                block,
                at: time_of(block),
            },
        );
        // (The service keeps the 32 of the highest numbers.)
        results.truncate(32);
        if outcome == APPLIED {
            let settings = &mut self.state.settings;
            match change {
                Change::MaxProducers(most) => self.state.network.maxProducers = (*most).into(),
                Change::MaxBlockSize(bytes) => settings.maxBlockSize.value = *bytes,
                Change::MaxCallDepth(depth) => settings.maxCallDepth.value = *depth,
                Change::MaxServices(services) => settings.maxServices.value = *services,
                Change::MaxUiEvents(events) => settings.maxUiEvents.value = *events,
                _ => {}
            }
        }
        ProducersUi::Decided {
            id,
            kind: change.kind(),
            change: change_bytes(change),
            outcome,
            yes,
            no,
            block,
            at: time_of(block),
        }
    }

    /// A decided set waits from the node's next block: these accounts,
    /// each with the key it has registered.
    pub fn waits(&mut self, bft: bool, names: &[&str]) {
        self.state.network.pending = Some(Pending {
            sinceBlock: self.at_next(),
            bft,
            producers: names.iter().map(|name| self.seat_of(name)).collect(),
        });
    }

    /// The set that waits takes over (the node's act: the service says
    /// nothing): it is in force, a change needs `needed` yes, and the
    /// signed-in account is answered as what it now is.
    pub fn takes_over(&mut self, needed: u32) {
        let pending = self.state.network.pending.take().expect("a set that waits");
        let me = account(&self.user);
        let producer = pending.producers.iter().any(|seat| seat.account == me);
        self.state.network.bft = pending.bft;
        self.state.network.needed = needed;
        self.state.network.producers = pending.producers;
        self.state.me.producer = producer;
        match (producer, self.state.decisions.as_mut()) {
            (true, Ok(open)) => open.iter_mut().for_each(|open| open.needed = needed),
            (true, Err(_)) => self.state.decisions = Ok(Vec::new()),
            (false, _) => self.state.decisions = Err(FOR_PRODUCERS.to_string()),
        }
    }

    /// `name` registers, or registers again: its node's address and the
    /// key of this number.
    pub fn registers(&mut self, name: &str, with_key: u8, endpoint: &str) -> ProducersUi {
        let rows = &mut self.state.candidates.candidates;
        let before = rows.iter().position(|row| row.account == account(name));
        // (What it says of its node stays as it is.)
        let card = before.and_then(|at| rows.remove(at).card);
        let mut registered = candidate(name, with_key, false);
        registered.endpoint = endpoint.to_string();
        registered.card = card;
        rows.push(registered);
        if name == self.user {
            self.state.me.candidate = true;
        }
        ProducersUi::CandidateSet {
            account: account(name),
            endpoint: psio::pssz::BoundedString(endpoint.to_string()),
            keyVerifier: KEY_VERIFIER,
            keyId: [with_key; 32],
            proven: true,
            finality: false,
        }
    }

    /// `name`, which says nothing of its node, is no candidate any more.
    /// (One that says something is first said to say nothing, as the
    /// service does: [`Host::takes_card_back`].)
    pub fn leaves(&mut self, name: &str) -> ProducersUi {
        let gone = account(name);
        assert!(
            candidate_mut(&mut self.state, name).card.is_none(),
            "{name} says something of its node"
        );
        self.state
            .candidates
            .candidates
            .retain(|candidate| candidate.account != gone);
        if name == self.user {
            self.state.me.candidate = false;
            // (the service erases, with the registration, the time its
            // account last took a key of its own)
            self.state.me.ownKeyNotBefore = None;
        }
        ProducersUi::CandidateGone { account: gone }
    }

    /// `name`, a candidate, says `card` of its node.
    pub fn says_card(&mut self, name: &str, card: Card) -> ProducersUi {
        candidate_mut(&mut self.state, name).card = Some(card_view(card.clone()));
        ProducersUi::CardSet {
            account: account(name),
            card,
        }
    }

    /// `name` says nothing of its node any more.
    pub fn takes_card_back(&mut self, name: &str) -> ProducersUi {
        candidate_mut(&mut self.state, name).card = None;
        ProducersUi::CardGone {
            account: account(name),
        }
    }

    /// `release` is named.
    pub fn names(&mut self, release: ReleaseView) -> ProducersUi {
        let id: [u8; 32] = release.id.clone().try_into().expect("an id of 32 bytes");
        let said = ProducersUi::ReleaseNamed {
            id,
            label: psio::pssz::BoundedString(release.label.clone()),
            by: release.by,
            named: release.named,
        };
        let named = &mut self.state.releases;
        named.retain(|named| named.id != release.id);
        let at = named.partition_point(|named| named.id < release.id);
        named.insert(at, release);
        said
    }

    /// A decision for the named release `id` is open: the release has no
    /// time at which it is past.
    pub fn holds(&mut self, id: [u8; 32]) -> ProducersUi {
        let named = self.state.releases.iter_mut().find(|named| named.id == id);
        named.expect("a named release").until = None;
        ProducersUi::ReleaseHeld { id }
    }

    /// The named release `id` is erased.
    pub fn forgets(&mut self, id: [u8; 32]) -> ProducersUi {
        self.state.releases.retain(|named| named.id != id);
        ProducersUi::ReleaseGone { id }
    }
}

/// The member of a list of an answer that is about `name`.
pub fn of<'a>(list: &'a Value, name: &str) -> &'a Value {
    list.as_array()
        .expect("a list")
        .iter()
        .find(|row| row["account"] == name)
        .unwrap_or_else(|| panic!("nothing about {name} in {list}"))
}

/// `names` in the order of their accounts' numbers.
pub fn in_order(names: &[&str]) -> Vec<String> {
    let mut names: Vec<&str> = names.to_vec();
    names.sort_by_key(|name| account(name).value);
    names.into_iter().map(str::to_string).collect()
}

/// What an account says of its node.
pub fn a_card(operator: &str) -> Card {
    Card {
        peer: psio::pssz::BoundedString(format!("{operator}.example:8090")),
        operator: psio::pssz::BoundedString(operator.to_string()),
        country: *b"DE",
        site: psio::pssz::BoundedString(format!("https://{operator}.example")),
        contact: psio::pssz::BoundedString(format!("ops@{operator}.example")),
        software: [1, 2, 3],
    }
}

// ------------------------------------------------------ a prepared query

/// A query compiled against the schema the plugin answers by, as a view
/// has it when it is built; here, with the compiler at hand.
pub struct Prepared {
    pub text: String,
    schema: psio::graphql::GqlSchema,
    query: psio::graphql::Query,
    /// The request's bytes: what a view sends, and what goes to the
    /// service's `/pql`.
    pub request: Vec<u8>,
}

impl Prepared {
    /// `text`, which has no parameters (an account is written by its
    /// name, bytes as a list of numbers).
    pub fn new(text: &str) -> Prepared {
        let schema =
            psio::graphql::GqlSchema::from_bytes(producers_client_plugin::api::live::SCHEMA)
                .expect("the published schema");
        let handlers = psibase::schema_handlers();
        let query = psio::graphql::Query::prepare(
            &schema,
            text,
            None,
            &psio::graphql::Variables::new(),
            Some(&handlers),
        )
        .unwrap_or_else(|e| panic!("{text}: {}", e.message));
        let request = query
            .request(&schema, &psio::graphql::Variables::new(), Some(&handlers))
            .expect("a request");
        Prepared {
            text: text.to_string(),
            schema,
            query,
            request,
        }
    }

    /// What an answer says, as the GraphQL response it is.
    pub fn read(&self, answer: &[u8]) -> Value {
        let handlers = psibase::schema_handlers();
        serde_json::from_str(
            &self
                .query
                .response_json(&self.schema, Some(&handlers), answer)
                .unwrap(),
        )
        .unwrap()
    }

    /// Why the first field that failed did, if any did.
    pub fn failure(&self, answer: &[u8]) -> Option<String> {
        self.read(answer)["errors"][0]["message"]
            .as_str()
            .map(str::to_string)
    }
}

/// The requests the plugin itself makes of the service.
pub fn whole_request() -> Vec<u8> {
    fill::whole_request()
}

pub fn set_request() -> Vec<u8> {
    fill::set_request()
}

pub fn candidate_request(name: &str) -> Vec<u8> {
    fill::candidate_request(account(name))
}

pub fn release_request(id: [u8; 32]) -> Vec<u8> {
    fill::release_request(id)
}
