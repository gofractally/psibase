//! The relay plugin against a played host: no node and no broker. The
//! host here answers the queries the plugin makes of its own service
//! (`relay+1`), keeps its table, plays the `outside` call (the user's
//! list of hosts, and another chain's `relay` and `merkle` behind it),
//! and records the transaction the plugin submits, which a played chain
//! then applies. Anything else the plugin asked for is recorded too: it
//! asks nothing else.

use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::{Action, Applied, Evidence, OutsideResponse};
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::store::Store;
use relay_client_plugin::__dispatcher as plugin;
use relay_client_plugin::api::{state, Carried, Waiting, WaitingMessage};
use relay_core::{channel_id, hex, message_key, CheckpointClaim, CheckpointProof, ClaimProof, DescentClaim, DescentProof, EventsClaim, EventsProof, Message, RelayClaim, RelayProof};
use std::collections::BTreeMap;

fn id(byte: u8) -> [u8; 32] {
    [byte; 32]
}
fn chain(byte: u8) -> String {
    hex(&id(byte))
}
fn here() -> String {
    chain(0xaa)
}
fn there() -> String {
    chain(0xbb)
}
fn third() -> String {
    chain(0xcc)
}
/// The provider the user enters for the other chain, and its two hosts.
const ROOT: &str = "other.example:8443";
const RELAY_HOST: &str = "relay.other.example:8443";
const MERKLE_HOST: &str = "merkle.other.example:8443";
/// The consensus the other chain is at, and the channel that makes here.
fn consensus() -> [u8; 32] {
    id(0x55)
}
fn channel() -> String {
    hex(&channel_id(&id(0xbb), &consensus()))
}

/// A message on this chain: the service it is for, who sent it, its
/// bytes, and whether it was taken.
#[derive(Clone)]
struct Held {
    to: String,
    from: String,
    payload: Vec<u8>,
    taken: bool,
}

/// THE OTHER CHAIN, as its provider's two hosts answer.
struct Other {
    /// What it says its id is.
    id: String,
    /// Messages it sent to this chain: number -> (the message, the
    /// checkpoint block it is proven under, whether it is proven yet).
    messages: BTreeMap<u64, (Message, u32, bool)>,
    irreversible: u32,
    changes: u32,
    /// Where a message this chain sent is there: (seq) -> state.
    arrived: BTreeMap<u64, String>,
    /// What it gives as a claim's chain: its own, unless it lies.
    claims_about: [u8; 32],
}

struct Host {
    /// (channel, chain, endorsed, changes) this chain holds.
    channels: Vec<(String, String, bool, u32)>,
    /// (channel, seq) delivered here.
    held: BTreeMap<(String, u64), Held>,
    checkpoints: Vec<(String, u32)>,
    /// (channel, service) -> the limit, where it is not 256.
    limits: BTreeMap<(String, String), u64>,
    /// Messages this chain has sent, by chain.
    sent: Vec<(String, u64)>,
    /// The user's list of outside hosts: (page's app, plugin's app, host).
    allowed: Vec<(String, String, String)>,
    other: Other,
    tables: Store,
    /// Every query the plugin made of its own service.
    queries: Vec<String>,
    /// Every outside request made: (host, method, path decoded).
    asked: Vec<(String, String, String)>,
    /// Every transaction submitted.
    submitted: Vec<(Vec<Action>, Vec<Evidence>)>,
    /// A service whose inbox fills between the plugin's look and the
    /// transaction: `deliver` then leaves its message out.
    fills_meanwhile: Option<String>,
    /// The questions the plugin had the client ask: title, text, choices.
    questions: Vec<(String, String, Vec<String>)>,
    /// What the user answers: the index of a choice.
    answer: u32,
    /// Everything else the plugin asked the host for.
    unplayed: Vec<String>,
    /// The app whose page's call is open.
    page: String,
    next: u64,
}

fn message(seq: u64, to: &str, payload: &[u8]) -> Message {
    Message { fromChain: id(0xbb), toChain: id(0xaa), seq, fromService: "rly-echo".parse().unwrap(), toService: to.parse().unwrap(), payload: payload.to_vec() }
}

fn decoded(path: &str) -> String {
    let mut out = Vec::new();
    let bytes = path.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            out.push(u8::from_str_radix(&path[at + 1..at + 3], 16).unwrap());
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).unwrap()
}

fn quoted(text: &str, name: &str) -> String {
    text.split_once(name).unwrap().1.split('"').next().unwrap().to_string()
}
fn number(text: &str, name: &str) -> u64 {
    text.split_once(name).unwrap().1.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap()
}

impl Host {
    /// A user signed in on this chain, which holds a channel for the
    /// other chain; the other chain has sent nothing. Nothing is allowed
    /// and no provider is entered.
    fn start(user: &str) -> Host {
        broker::reset();
        let mut host = Host {
            channels: vec![(channel(), there(), false, 3)],
            held: BTreeMap::new(),
            checkpoints: Vec::new(),
            limits: BTreeMap::new(),
            sent: Vec::new(),
            allowed: Vec::new(),
            other: Other { id: there(), messages: BTreeMap::new(), irreversible: 100, changes: 3, arrived: BTreeMap::new(), claims_about: id(0xbb) },
            tables: Store::default(),
            queries: Vec::new(),
            asked: Vec::new(),
            submitted: Vec::new(),
            fills_meanwhile: None,
            questions: Vec::new(),
            answer: 0,
            unplayed: Vec::new(),
            page: String::new(),
            next: 10,
        };
        broker::login(plugin, user, "relay", &here());
        host.serve(None);
        host
    }

    /// The user enters the provider from bridge's page and allows its two
    /// hosts for bridge through relay.
    fn with_provider(mut self) -> Host {
        self.set_provider("bridge", &there(), ROOT).unwrap();
        for host in [RELAY_HOST, MERKLE_HOST] {
            self.allowed.push(("bridge".into(), "relay".into(), host.into()));
        }
        self
    }

    fn waiting(&self, channel: &str, service: &str) -> u64 {
        self.held.iter().filter(|((of, _), held)| of == channel && held.to == service && !held.taken).count() as u64
    }
    fn limit(&self, channel: &str, service: &str) -> u64 {
        self.limits.get(&(channel.to_string(), service.to_string())).copied().unwrap_or(256)
    }

    /// `relay+1` of this chain, played: the fields the plugin asks.
    fn answer_query(&mut self, query: &str) -> String {
        self.queries.push(query.to_string());
        let mut fields = Vec::new();
        if query.contains("chainId") {
            fields.push(format!(r#""chainId":"{}""#, here()));
        }
        if query.contains("chains {") {
            let rows: Vec<String> = self.channels.iter().map(|(channel, chain, endorsed, changes)| format!(r#"{{"channel":"{channel}","chain":"{chain}","endorsed":{endorsed},"changes":{changes}}}"#)).collect();
            fields.push(format!(r#""chains":[{}]"#, rows.join(",")));
        }
        if query.contains("delivered(channel: \"") {
            let key = (quoted(query, "delivered(channel: \""), quoted(query, "seq: \"").parse::<u64>().unwrap());
            fields.push(format!(r#""delivered":{}"#, self.held.contains_key(&key)));
        }
        if query.contains("messageAt(channel: \"") {
            let key = (quoted(query, "messageAt(channel: \""), quoted(query, "seq: \"").parse::<u64>().unwrap());
            fields.push(match self.held.get(&key) {
                None => r#""messageAt":{"state":"not-delivered","fromService":null,"payload":null}"#.to_string(),
                Some(held) if held.taken => r#""messageAt":{"state":"taken","fromService":null,"payload":null}"#.to_string(),
                Some(held) => format!(r#""messageAt":{{"state":"waiting","fromService":"{}","payload":"{}"}}"#, held.from, hex(&held.payload)),
            });
        }
        if query.contains("hasCheckpoint(") {
            let key = (quoted(query, "channel: \""), number(query, "number: ") as u32);
            fields.push(format!(r#""hasCheckpoint":{}"#, self.checkpoints.contains(&key)));
        }
        if query.contains("inbox(channel: \"") {
            let (channel, service) = (quoted(query, "inbox(channel: \""), quoted(query, "service: \""));
            let (waiting, limit) = (self.waiting(&channel, &service), self.limit(&channel, &service));
            let first = if query.contains("first: \"") { quoted(query, "first: \"").parse::<u64>().unwrap() } else { 0 };
            let messages: Vec<String> = self
                .held
                .iter()
                .filter(|((of, seq), held)| *of == channel && held.to == service && !held.taken && *seq >= first)
                .take(50)
                .map(|((_, seq), held)| format!(r#"{{"seq":"{seq}","fromService":"{}","payload":"{}"}}"#, held.from, hex(&held.payload)))
                .collect();
            fields.push(format!(r#""inbox":{{"waiting":{waiting},"limit":{limit},"full":{},"messages":[{}]}}"#, waiting >= limit, messages.join(",")));
        }
        if query.contains("sent(toChain: \"") {
            let to = quoted(query, "sent(toChain: \"");
            fields.push(format!(r#""sent":"{}""#, self.sent.iter().find(|(chain, _)| *chain == to).map_or(0, |(_, count)| *count)));
        }
        assert!(!fields.is_empty(), "a query the played service does not know: {query}");
        format!("{{\"data\":{{{}}}}}", fields.join(","))
    }

    /// The other chain's `relay+1` and `merkle+1`, played.
    fn answer_outside(&mut self, at: &str, query: &str) -> String {
        let other = &self.other;
        let mut fields = Vec::new();
        if at == RELAY_HOST {
            if query.contains("chainId") {
                fields.push(format!(r#""chainId":"{}""#, other.id));
            }
            if query.contains("sent(toChain: \"") {
                assert_eq!(quoted(query, "sent(toChain: \""), here());
                fields.push(format!(r#""sent":"{}""#, other.messages.keys().next_back().map_or(0, |last| last + 1)));
            }
            if query.contains("chains {") {
                // The other chain's channel for this one.
                fields.push(format!(r#""chains":[{{"channel":"{}","chain":"{}","endorsed":false}}]"#, chain(0x77), here()));
            }
            if query.contains("messageAt(channel: \"") {
                assert_eq!(quoted(query, "messageAt(channel: \""), chain(0x77));
                let seq = quoted(query, "seq: \"").parse::<u64>().unwrap();
                fields.push(format!(r#""messageAt":{{"state":"{}"}}"#, other.arrived.get(&seq).map_or("not-delivered", String::as_str)));
            }
        } else if at == MERKLE_HOST {
            if query.contains("identity {") {
                fields.push(format!(r#""identity":{{"chain":"{}","irreversible":{}}}"#, other.id, other.irreversible));
            }
            if query.contains("proofs(") {
                assert!(query.contains(r#"relay: "relay""#) && query.contains("checkpointsHeld: []"));
                let key = quoted(query, "keys: [\"");
                let found = other.messages.iter().find(|(seq, _)| hex(&message_key(&id(0xaa), **seq)) == key);
                fields.push(match found {
                    None => r#""proofs":{"found":[],"proven":[],"waiting":[]}"#.to_string(),
                    Some((_, (message, checkpoint, false))) => {
                        format!(r#""proofs":{{"found":[{{"key":"{key}","value":"{}"}}],"proven":[],"waiting":[{{"key":"{key}","checkpoint":{checkpoint}}}]}}"#, hex(&psio::to_pssz(message)))
                    }
                    Some((_, (message, checkpoint, true))) => {
                        let claim = RelayClaim::Events(EventsClaim { chain: other.claims_about, checkpoint: *checkpoint, rangeRoot: id(0x33), leaves: vec![id(0x44)] });
                        format!(
                            r#""proofs":{{"found":[{{"key":"{key}","value":"{}"}}],"proven":[{{"checkpoint":{checkpoint},"keys":["{key}"],"claim":"{}","proof":"{}"}}],"waiting":[]}}"#,
                            hex(&psio::to_pssz(message)),
                            hex(&psio::to_pssz(&claim)),
                            hex(&psio::to_pssz(&RelayProof::Events(EventsProof::default())))
                        )
                    }
                });
            }
            if query.contains("checkpoint(number: ") {
                let asked = number(query, "checkpoint(number: ") as u32;
                let known = number(query, "changesKnown: ") as u32;
                let claim = RelayClaim::Checkpoint(CheckpointClaim { chain: other.claims_about, fromConsensus: consensus(), toConsensus: consensus(), changes: other.changes - known, checkpoint: asked, rangeRoot: id(0x33) });
                fields.push(format!(r#""checkpoint":{{"claim":"{}","proof":"{}"}}"#, hex(&psio::to_pssz(&claim)), hex(&psio::to_pssz(&RelayProof::Checkpoint(CheckpointProof::default())))));
            }
            if query.contains("descent {") {
                let claim = RelayClaim::Descent(DescentClaim { chain: other.claims_about, consensus: consensus(), changes: other.changes, anyOneProducer: false, verifiers: Vec::new() });
                fields.push(format!(r#""descent":{{"claim":"{}","proof":"{}"}}"#, hex(&psio::to_pssz(&claim)), hex(&psio::to_pssz(&RelayProof::Descent(DescentProof::default())))));
            }
        }
        assert!(!fields.is_empty(), "{at} was asked what it does not answer: {query}");
        format!("{{\"data\":{{{}}}}}", fields.join(","))
    }

    /// THE PLAYED CHAIN applies relay's actions as relay does, as far as
    /// the plugin can tell: a channel, a checkpoint, a delivery (or a
    /// message left out for a full inbox).
    fn apply(&mut self, actions: &[Action], evidence: &[Evidence]) {
        // What verify-rly does first: each claim is 32 bytes, the digest
        // of the claim that its proof holds.
        let claims: Vec<RelayClaim> = evidence
            .iter()
            .map(|piece| {
                let held: ClaimProof = psio::from_pssz(&piece.proof).expect("a claim with its proof");
                assert_eq!(piece.claim, held.claim.digest().to_vec(), "the transaction's claim is the digest of the claim proven");
                held.claim
            })
            .collect();
        // What relay does: the action's own claim must be one of them.
        let carried = |claim: RelayClaim| assert!(claims.contains(&claim), "the action's claim is not one the transaction carries");
        for action in actions {
            match action.method.as_str() {
                "register" => {
                    let (chain, _name, claim): ([u8; 32], String, DescentClaim) = psio::from_pssz(&action.data).unwrap();
                    assert_eq!(claim.chain, chain);
                    carried(RelayClaim::Descent(claim.clone()));
                    self.channels.push((hex(&channel_id(&chain, &claim.consensus)), hex(&chain), false, claim.changes));
                }
                "checkpoint" => {
                    let (channel, claim): ([u8; 32], CheckpointClaim) = psio::from_pssz(&action.data).unwrap();
                    carried(RelayClaim::Checkpoint(claim.clone()));
                    self.checkpoints.push((hex(&channel), claim.checkpoint));
                }
                "deliver" => {
                    let (channel, claim, messages): ([u8; 32], EventsClaim, Vec<relay_core::Carried>) = psio::from_pssz(&action.data).unwrap();
                    let channel = hex(&channel);
                    assert!(self.checkpoints.contains(&(channel.clone(), claim.checkpoint)), "the checkpoint is held before the delivery");
                    carried(RelayClaim::Events(claim));
                    for carried in messages {
                        let message: Message = psio::from_pssz(&carried.message).unwrap();
                        assert_eq!(carried.key, message_key(&message.toChain, message.seq));
                        let to = message.toService.to_string();
                        if self.fills_meanwhile.as_deref() == Some(to.as_str()) {
                            self.limits.insert((channel.clone(), to.clone()), self.waiting(&channel, &to));
                        }
                        if self.waiting(&channel, &to) >= self.limit(&channel, &to) {
                            continue;
                        }
                        self.held.entry((channel.clone(), message.seq)).or_insert(Held { to, from: message.fromService.to_string(), payload: message.payload, taken: false });
                    }
                }
                other => panic!("an action that is not relay's carrying: {other}"),
            }
        }
    }

    fn serve(&mut self, request: Option<u64>) -> Option<Envelope> {
        let mut reply = None;
        for _ in 0..2000 {
            let out = broker::sent();
            if out.is_empty() {
                return reply;
            }
            for envelope in out {
                if request.is_some() && envelope.in_reply_to == request {
                    reply = Some(envelope);
                    continue;
                }
                if envelope.in_reply_to.is_some() || envelope.request == 0 {
                    continue;
                }
                let failed = |why: String| (ERROR, psio::to_pssz(&why));
                let (method, body) = match (envelope.to.as_str(), envelope.method.as_str()) {
                    (HOST, "query") => {
                        let a: args::query = psio::from_pssz(&envelope.body).unwrap();
                        let query = String::from_utf8(a.request.body).unwrap();
                        (OK, psio::to_pssz(&self.answer_query(&query).into_bytes()))
                    }
                    (HOST, "table_get") => {
                        let a: args::table_get = psio::from_pssz(&envelope.body).unwrap();
                        (OK, psio::to_pssz(&self.tables.get(&a.table, &a.key)))
                    }
                    (HOST, "table_apply") => {
                        let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
                        (OK, psio::to_pssz(&self.tables.apply(&a.writes)))
                    }
                    (HOST, "outside") => {
                        let a: args::outside = psio::from_pssz(&envelope.body).unwrap();
                        let path = decoded(&a.request.path);
                        self.asked.push((a.host.clone(), a.request.method.clone(), path.clone()));
                        assert!(a.request.body.is_empty() && a.request.content_type.is_empty());
                        // The list is for (the app whose page asked, the
                        // plugin's app, the host), matched exactly.
                        // (The host knows which page's call is open; the
                        // plugin does not say.)
                        let page = self.page.clone();
                        if !self.allowed.contains(&(page.clone(), "relay".to_string(), a.host.clone())) {
                            failed(format!("not-allowed: {page}, through relay, may not contact {}", a.host))
                        } else {
                            let query = path.strip_prefix("/graphql?query=query { ").and_then(|rest| rest.strip_suffix(" }")).expect("a query in the address").to_string();
                            let body = self.answer_outside(&a.host, &query).into_bytes();
                            (OK, psio::to_pssz(&OutsideResponse { status: 200, content_type: "application/json".into(), body }))
                        }
                    }
                    (HOST, "ask") => {
                        let a: args::ask = psio::from_pssz(&envelope.body).unwrap();
                        self.questions.push((a.question.title, a.question.text, a.question.choices));
                        (OK, psio::to_pssz(&self.answer))
                    }
                    (HOST, "submit_with") => {
                        let a: args::submit_with = psio::from_pssz(&envelope.body).unwrap();
                        self.submitted.push((a.actions.clone(), a.evidence.clone()));
                        self.apply(&a.actions, &a.evidence);
                        (OK, psio::to_pssz(&Applied { id: "00".repeat(32), block: None }))
                    }
                    (to, method) => {
                        // Nothing else is this plugin's to ask: no other
                        // plugin, no transaction without its proofs.
                        self.unplayed.push(format!("{to}.{method}"));
                        failed("not played".to_string())
                    }
                };
                broker::reply(plugin, envelope.request, method, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    /// A request of `app`'s plugin, started at `app`'s view.
    fn call(&mut self, app: &str, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.next += 1;
        let request = self.next;
        self.page = app.to_string();
        let envelope = Envelope { instance: rt::instance(), request, from: app.to_string(), origin: Some(app.to_string()), method: method.to_string(), body, ..Envelope::default() };
        rt::deliver(envelope, plugin);
        let reply = self.serve(Some(request)).expect("an answer");
        if reply.method == OK {
            Ok(reply.body)
        } else {
            Err(psio::from_pssz::<String>(&reply.body).unwrap())
        }
    }

    fn carried(&mut self, from: &str, to: &str, seq: u64) -> Result<Carried, String> {
        self.call("bridge", "carried", psio::to_pssz(&(from.to_string(), to.to_string(), seq))).map(|bytes| psio::from_pssz(&bytes).unwrap())
    }
    fn carry(&mut self, from: &str, seq: u64) -> Result<(), String> {
        self.call("bridge", "carry", psio::to_pssz(&(from.to_string(), seq))).map(|_| ())
    }
    fn set_provider(&mut self, app: &str, chain: &str, root: &str) -> Result<(), String> {
        self.call(app, "set_provider", psio::to_pssz(&(chain.to_string(), root.to_string()))).map(|_| ())
    }
    fn inbox_of(&mut self, app: &str, channel: &str, first: u64) -> Result<Waiting, String> {
        self.call(app, "waiting", psio::to_pssz(&(channel.to_string(), first))).map(|bytes| psio::from_pssz(&bytes).unwrap())
    }
    fn provider(&mut self, app: &str, chain: &str) -> Result<String, String> {
        self.call(app, "provider", psio::to_pssz(&(chain.to_string(),))).map(|bytes| psio::from_pssz(&bytes).unwrap())
    }
    /// The methods of the transactions submitted, one list for each.
    fn methods(&self) -> Vec<Vec<String>> {
        self.submitted.iter().map(|(actions, _)| actions.iter().map(|action| action.method.clone()).collect()).collect()
    }
}

fn said(state: &str) -> Carried {
    Carried { state: state.to_string(), ready_at_block: 0, from_service: String::new(), payload: Vec::new() }
}

/// ON THE RECEIVING CHAIN, WITH NO PROVIDER, the plugin says what this
/// chain holds and nothing it cannot know: delivered (with who sent it
/// and its bytes, which this chain proved), taken, or not received. It
/// asks no other host.
#[test]
fn on_the_receiving_chain_without_a_provider() {
    let mut host = Host::start("alice");
    assert_eq!(host.carried(&there(), &here(), 0), Ok(said(state::NOT_RECEIVED)));
    host.held.insert((channel(), 0), Held { to: "bridge".into(), from: "rly-echo".into(), payload: b"hello".to_vec(), taken: false });
    assert_eq!(host.carried(&there(), &here(), 0), Ok(Carried { state: state::DELIVERED.into(), ready_at_block: 0, from_service: "rly-echo".into(), payload: b"hello".to_vec() }));
    assert_eq!(host.carried(&there(), &here(), 1), Ok(said(state::NOT_RECEIVED)));
    host.held.get_mut(&(channel(), 0)).unwrap().taken = true;
    assert_eq!(host.carried(&there().to_uppercase(), &here(), 0), Ok(said(state::TAKEN)), "upper case is the same chain; a taken message keeps nothing");

    // A second channel of that chain, endorsed: it is the one asked of.
    host.channels.push((chain(0x02), there(), true, 0));
    assert_eq!(host.carried(&there(), &here(), 0), Ok(said(state::NOT_RECEIVED)), "delivered on the other channel only");
    // Two channels and none endorsed: there is none a page can choose.
    host.channels[1].2 = false;
    assert!(host.carried(&there(), &here(), 0).unwrap_err().contains("several channels"));
    // A chain this chain has not registered: nothing was received from it.
    assert_eq!(host.carried(&third(), &here(), 0), Ok(said(state::NOT_RECEIVED)));

    assert!(host.carried(&there(), &third(), 0).unwrap_err().contains("neither of those chains is this one"));
    assert!(host.carried(&here(), &here(), 0).unwrap_err().contains("from one chain to another"));
    assert!(host.carried("abc", &here(), 0).unwrap_err().contains("64 hex digits"));
    assert_eq!((host.asked.len(), host.submitted.len(), host.unplayed.clone()), (0, 0, vec![]), "only its own service was asked");
}

/// ON THE RECEIVING CHAIN, WITH A PROVIDER of the sending chain: not
/// sent; waiting, with the block from which it can be proven; ready. The
/// sender and the payload are the provider's word. Only the provider's
/// two hosts are asked, by GET, each a query in the address.
#[test]
fn on_the_receiving_chain_with_a_provider() {
    let mut host = Host::start("alice").with_provider();
    assert_eq!(host.carried(&there(), &here(), 0), Ok(said(state::NOT_SENT)));

    // Sent; its checkpoint block 128 is not made yet.
    host.other.messages.insert(0, (message(0, "bridge", b"five tokens"), 128, false));
    let waiting = Carried { state: state::WAITING.into(), ready_at_block: 128, from_service: "rly-echo".into(), payload: b"five tokens".to_vec() };
    assert_eq!(host.carried(&there(), &here(), 0), Ok(waiting.clone()));
    assert_eq!(host.carried(&there(), &here(), 1), Ok(said(state::NOT_SENT)));
    // Proven to its checkpoint, which is not final yet.
    host.other.messages.get_mut(&0).unwrap().2 = true;
    host.other.irreversible = 127;
    assert_eq!(host.carried(&there(), &here(), 0), Ok(waiting));
    // Final.
    host.other.irreversible = 128;
    assert_eq!(host.carried(&there(), &here(), 0), Ok(Carried { state: state::READY.into(), ready_at_block: 0, from_service: "rly-echo".into(), payload: b"five tokens".to_vec() }));

    // Delivered here: this chain's word, and the other chain is not asked.
    let before = host.asked.len();
    host.held.insert((channel(), 0), Held { to: "bridge".into(), from: "rly-echo".into(), payload: b"five tokens".to_vec(), taken: false });
    assert_eq!(host.carried(&there(), &here(), 0).unwrap().state, state::DELIVERED);
    assert_eq!(host.asked.len(), before);

    for (at, method, path) in &host.asked {
        assert!(at == RELAY_HOST || at == MERKLE_HOST, "{at}");
        assert_eq!(method, "GET");
        assert!(path.starts_with("/graphql?query=query { "), "{path}");
    }
    assert!(host.asked.iter().any(|(at, _, _)| at == RELAY_HOST) && host.asked.iter().any(|(at, _, _)| at == MERKLE_HOST));
    assert_eq!((host.submitted.len(), host.unplayed.clone()), (0, vec![]));
}

/// ON THE SENDING CHAIN: not sent, or sent; and with a provider of the
/// receiving chain, delivered there or taken there.
#[test]
fn on_the_sending_chain() {
    let mut host = Host::start("alice");
    assert_eq!(host.carried(&here(), &there(), 0), Ok(said(state::NOT_SENT)));
    host.sent.push((there(), 3));
    assert_eq!(host.carried(&here(), &there(), 0), Ok(said(state::SENT)));
    assert_eq!(host.carried(&here(), &there(), 3), Ok(said(state::NOT_SENT)));
    // Sending needs no channel: a chain this chain never registered.
    assert_eq!(host.carried(&here(), &third(), 0), Ok(said(state::NOT_SENT)));
    assert_eq!(host.asked.len(), 0);

    let mut host = host.with_provider();
    host.other.arrived.insert(1, "waiting".into());
    host.other.arrived.insert(2, "taken".into());
    assert_eq!(host.carried(&here(), &there(), 0), Ok(said(state::SENT)));
    assert_eq!(host.carried(&here(), &there(), 1), Ok(said(state::DELIVERED)));
    assert_eq!(host.carried(&here(), &there(), 2), Ok(said(state::TAKEN)));
    // Not sent is this chain's to say: nobody else is asked.
    let before = host.asked.len();
    assert_eq!(host.carried(&here(), &there(), 3), Ok(said(state::NOT_SENT)));
    assert_eq!(host.asked.len(), before);
    assert!(host.asked.iter().all(|(at, _, _)| at == RELAY_HOST));
    assert_eq!((host.submitted.len(), host.unplayed.clone()), (0, vec![]));
}

/// A PROVIDER IS ENTERED BY THE USER, for the app whose page asks, and
/// is a host name: not a link, not an address. Another app's page
/// neither sees nor changes it.
#[test]
fn a_provider_is_entered_for_the_app_that_asks() {
    let mut host = Host::start("alice");
    assert_eq!(host.provider("bridge", &there()), Ok(String::new()));
    assert_eq!(host.set_provider("bridge", &there(), "  Other.Example:8443 "), Ok(()));
    assert_eq!(host.provider("bridge", &there()), Ok(ROOT.to_string()));
    assert_eq!(host.provider("bridge", &third()), Ok(String::new()), "for that chain only");
    // Another app's page.
    assert_eq!(host.provider("wallet", &there()), Ok(String::new()));
    assert_eq!(host.set_provider("wallet", &there(), "evil.example"), Ok(()));
    assert_eq!(host.provider("bridge", &there()), Ok(ROOT.to_string()));
    // Removed.
    assert_eq!(host.set_provider("wallet", &there(), ""), Ok(()));
    assert_eq!(host.provider("wallet", &there()), Ok(String::new()));

    for wrong in ["https://other.example", "other.example/path", "10.0.0.1", "[::1]", "localhost", "other.example:0", "other.example:99999", "other..example", "-a.example", "a b.example", "other.example:"] {
        let why = host.set_provider("bridge", &there(), wrong).unwrap_err();
        assert!(why.contains("a provider is named by its host"), "{wrong}: {why}");
    }
    assert!(host.set_provider("bridge", "abc", ROOT).unwrap_err().contains("64 hex digits"));
    assert_eq!(host.provider("bridge", &there()), Ok(ROOT.to_string()), "a refused entry changes nothing");
    assert_eq!(host.asked.len(), 0, "entering a provider contacts nobody");
}

/// A HOST THAT IS NOT ON THE USER'S LIST is not contacted, and the page
/// is told which host to allow and that there are two. The list is for
/// the app whose page asks: what the user allowed for another app's page
/// does not count.
#[test]
fn a_host_not_on_the_list_is_named_to_the_page() {
    let mut host = Host::start("alice");
    host.set_provider("bridge", &there(), ROOT).unwrap();
    host.other.messages.insert(0, (message(0, "bridge", b"x"), 128, true));
    host.other.irreversible = 128;
    // Allowed for another app's page only.
    host.allowed.push(("wallet".into(), "relay".into(), RELAY_HOST.into()));
    for why in [host.carried(&there(), &here(), 0).unwrap_err(), host.carry(&there(), 0).unwrap_err()] {
        assert!(why.starts_with("not-allowed: "), "{why}");
        assert!(why.contains(RELAY_HOST) && why.contains("for bridge through relay"), "{why}");
        assert!(why.contains("relay.<provider> and merkle.<provider>") && why.contains("each is its own entry"), "{why}");
    }
    // The first of the two allowed: the second is named.
    host.allowed.push(("bridge".into(), "relay".into(), RELAY_HOST.into()));
    let why = host.carry(&there(), 0).unwrap_err();
    assert!(why.starts_with("not-allowed: ") && why.contains(MERKLE_HOST), "{why}");
    assert_eq!(host.submitted.len(), 0);
    // Both: carried.
    host.allowed.push(("bridge".into(), "relay".into(), MERKLE_HOST.into()));
    assert_eq!(host.carry(&there(), 0), Ok(()));
    assert_eq!(host.submitted.len(), 1);
}

/// `carry` DELIVERS: one transaction of relay's own actions, the
/// checkpoint (if this chain lacks it) and the delivery, each with its
/// claim and proof as evidence for `verify-rly`. The message is then in
/// the inbox; the service it is for is not called. Carried again: no
/// transaction.
#[test]
fn carry_delivers_in_relays_own_transaction() {
    let mut host = Host::start("alice").with_provider();
    host.other.messages.insert(0, (message(0, "bridge", b"five tokens"), 128, true));
    host.other.messages.insert(1, (message(1, "bridge", b"six tokens"), 128, true));
    host.other.irreversible = 130;
    assert_eq!(host.carry(&there(), 0), Ok(()));
    assert_eq!(host.methods(), vec![vec!["checkpoint".to_string(), "deliver".to_string()]]);
    let (actions, evidence) = host.submitted[0].clone();
    assert!(evidence.iter().all(|piece| piece.verify_service == "verify-rly"));
    // Each piece: 32 bytes, and beside them the claim with its proof.
    assert!(evidence.iter().all(|piece| piece.claim.len() == 32));
    let kinds: Vec<(bool, bool)> = evidence.iter().map(|piece| psio::from_pssz::<ClaimProof>(&piece.proof).unwrap()).map(|held| (matches!(held.claim, RelayClaim::Checkpoint(_)), matches!(held.proof, RelayProof::Checkpoint(_)))).collect();
    assert_eq!(kinds, vec![(true, true), (false, false)], "the checkpoint, then the events");
    // The checkpoint's proof was asked for from the changes this chain
    // has followed (3).
    assert!(host.asked.iter().any(|(at, _, path)| at == MERKLE_HOST && path.contains("checkpoint(number: 128, changesKnown: 3)")));
    assert!(host.asked.iter().any(|(_, _, path)| path.contains("changesKnown: 3, checkpointsHeld: []")));
    // The delivery: the channel, the checkpoint, the one message with the
    // key of its chain and number and its bytes as the other chain has them.
    let (of, claim, messages): ([u8; 32], EventsClaim, Vec<relay_core::Carried>) = psio::from_pssz(&actions[1].data).unwrap();
    assert_eq!((hex(&of), claim.checkpoint, claim.chain), (channel(), 128, id(0xbb)));
    assert_eq!(evidence[1].claim, RelayClaim::Events(claim).digest().to_vec(), "the action's claim is the one the transaction carries");
    assert_eq!(messages, vec![relay_core::Carried { key: message_key(&id(0xaa), 0), message: psio::to_pssz(&message(0, "bridge", b"five tokens")) }]);
    // In the inbox, not taken.
    assert_eq!(host.carried(&there(), &here(), 0).unwrap().state, state::DELIVERED);

    // Again: already delivered, nothing sent, nobody asked.
    let asked = host.asked.len();
    assert_eq!(host.carry(&there(), 0), Ok(()));
    assert_eq!((host.submitted.len(), host.asked.len()), (1, asked));
    // The next message of the same checkpoint: the delivery alone.
    assert_eq!(host.carry(&there(), 1), Ok(()));
    assert_eq!(host.methods()[1], vec!["deliver".to_string()]);
    assert_eq!(host.submitted[1].1.len(), 1);
    assert_eq!(host.questions.len(), 0, "a chain already registered: no question of the plugin's");
    assert_eq!(host.unplayed, Vec::<String>::new());
}

/// A FIRST MESSAGE FROM A CHAIN THIS CHAIN HAS NO CHANNEL FOR: the same
/// transaction registers the chain, with the proof that its producers
/// descend from its chain id, then takes the checkpoint and delivers.
#[test]
fn carry_registers_a_chain_with_its_first_message() {
    let mut host = Host::start("alice").with_provider();
    host.channels.clear();
    host.other.messages.insert(0, (message(0, "bridge", b"first"), 128, true));
    host.other.irreversible = 128;
    assert_eq!(host.carried(&there(), &here(), 0).unwrap().state, state::READY);
    // THE USER IS ASKED FIRST, in the client's own question, and told
    // what else the transaction does. A no: nothing is submitted.
    host.answer = 1;
    assert_eq!(host.carry(&there(), 0).unwrap_err(), "declined: the chain was not added, and nothing was received");
    assert_eq!((host.submitted.len(), host.channels.len()), (0, 0));
    let (title, text, choices) = host.questions[0].clone();
    assert_eq!(title, "Receive from a chain that is new here");
    assert_eq!(text, format!("Receiving this message also adds chain {} to this chain's list of chains it can hear from. It trusts nobody by that.", there()));
    assert_eq!(choices, vec!["Add the chain and receive".to_string(), "Cancel".to_string()]);
    host.answer = 0;
    assert_eq!(host.carry(&there(), 0), Ok(()));
    assert_eq!(host.questions.len(), 2);
    assert_eq!(host.methods(), vec![vec!["register".to_string(), "checkpoint".to_string(), "deliver".to_string()]]);
    let (actions, evidence) = host.submitted[0].clone();
    assert_eq!(evidence.len(), 3, "the descent, the checkpoint, the events");
    let (registered, name, claim): ([u8; 32], String, DescentClaim) = psio::from_pssz(&actions[0].data).unwrap();
    assert_eq!((registered, name.as_str(), claim.chain, claim.consensus, claim.changes), (id(0xbb), "chain bbbbbbbb", id(0xbb), consensus(), 3));
    assert_eq!(evidence[0].claim, RelayClaim::Descent(claim).digest().to_vec());
    // The checkpoint and the delivery name the channel that registration makes.
    let (of, _): ([u8; 32], CheckpointClaim) = psio::from_pssz(&actions[1].data).unwrap();
    assert_eq!(hex(&of), channel());
    // The checkpoint's proof starts from the consensus registered.
    assert!(host.asked.iter().any(|(_, _, path)| path.contains("checkpoint(number: 128, changesKnown: 3)")));
    assert_eq!(host.carried(&there(), &here(), 0).unwrap().state, state::DELIVERED);
}

/// WHAT `carry` REFUSES, each in words and with a kind a caller can
/// read, and with nothing submitted: no provider; not sent; not ready;
/// the receiver's inbox full.
#[test]
fn carry_says_why_it_cannot() {
    let mut host = Host::start("alice");
    let why = host.carry(&there(), 0).unwrap_err();
    assert!(why.starts_with("no-provider: ") && why.contains(&there()), "{why}");
    assert_eq!(host.asked.len(), 0);

    let mut host = host.with_provider();
    assert_eq!(host.carry(&there(), 0).unwrap_err(), "not-ready: that message has not been sent");
    host.other.messages.insert(0, (message(0, "bridge", b"x"), 128, false));
    assert_eq!(host.carry(&there(), 0).unwrap_err(), "not-ready: that message can be carried once block 128 of its chain is final (now: 100)");
    host.other.messages.get_mut(&0).unwrap().2 = true;
    assert!(host.carry(&there(), 0).unwrap_err().starts_with("not-ready: "), "proven, and its checkpoint not final");
    host.other.irreversible = 128;

    // THE INBOX IS FULL: said before anything is paid for.
    host.limits.insert((channel(), "bridge".into()), 2);
    for seq in [7, 8] {
        host.held.insert((channel(), seq), Held { to: "bridge".into(), from: "rly-echo".into(), payload: vec![], taken: false });
    }
    assert_eq!(host.carry(&there(), 0).unwrap_err(), "inbox-full: the receiver's inbox is full: 2 waiting of limit 2 (the service bridge)");
    assert_eq!(host.submitted.len(), 0);
    // The service takes one: the same call delivers.
    host.held.get_mut(&(channel(), 7)).unwrap().taken = true;
    assert_eq!(host.carry(&there(), 0), Ok(()));
    assert_eq!(host.submitted.len(), 1);

    // IT FILLS BETWEEN THE LOOK AND THE TRANSACTION: the transaction is
    // applied, `deliver` leaves the message out, and the plugin says so.
    host.other.messages.insert(1, (message(1, "bridge", b"y"), 128, true));
    host.held.get_mut(&(channel(), 8)).unwrap().taken = true;
    host.fills_meanwhile = Some("bridge".into());
    let why = host.carry(&there(), 1).unwrap_err();
    assert!(why.starts_with("inbox-full: the receiver's inbox is full: 1 waiting of limit 1"), "{why}");
    assert_eq!(host.submitted.len(), 2);
    assert_eq!(host.carried(&there(), &here(), 1).unwrap().state, state::READY, "not delivered: it can be carried again");
    assert!(host.carry(&here(), 0).unwrap_err().contains("from one chain to another"));
    assert_eq!(host.unplayed, Vec::<String>::new());
}

/// A PROVIDER'S ANSWERS ARE NOT TRUSTED: one that is another chain, that
/// gives another message than the one asked for, or a claim about
/// another chain, is refused in words and nothing is submitted.
#[test]
fn a_provider_that_lies_gets_nothing_submitted() {
    let mut host = Host::start("alice").with_provider();
    host.other.messages.insert(0, (message(0, "bridge", b"x"), 128, true));
    host.other.irreversible = 128;

    // It says it is another chain.
    host.other.id = third();
    for why in [host.carry(&there(), 0).unwrap_err(), host.carried(&there(), &here(), 0).unwrap_err()] {
        assert!(why.contains("other.example:8443 is not a provider of chain") && why.contains("another chain"), "{why}");
    }
    host.other.id = there();

    // Another message under the key asked for: another number, another
    // chain it is for, another chain it is from.
    let honest = message(0, "bridge", b"x");
    for lie in [Message { seq: 5, ..honest.clone() }, Message { toChain: id(0xcc), ..honest.clone() }, Message { fromChain: id(0xcc), ..honest.clone() }] {
        host.other.messages.insert(0, (lie, 128, true));
        assert!(host.carry(&there(), 0).unwrap_err().contains("gave another message than the one asked for"));
        assert!(host.carried(&there(), &here(), 0).unwrap_err().contains("gave another message than the one asked for"));
    }
    host.other.messages.insert(0, (honest, 128, true));

    // Claims about another chain.
    host.other.claims_about = id(0xcc);
    assert!(host.carry(&there(), 0).unwrap_err().contains("gave a claim about another chain"));
    // The same for a first registration.
    host.channels.clear();
    assert!(host.carry(&there(), 0).unwrap_err().contains("gave a claim about another chain"));
    assert_eq!(host.submitted.len(), 0);
    assert_eq!(host.channels.len(), 0);

    // Honest again: carried, with the registration.
    host.other.claims_about = id(0xbb);
    assert_eq!(host.carry(&there(), 0), Ok(()));
    assert_eq!(host.submitted.len(), 1);
}

/// WHAT WAITS FOR THE CALLER: the inbox of the app whose plugin calls,
/// and of no other. The call has no argument that names a service; the
/// service asked of relay is the caller's, by the broker's word. Paged
/// from the number given.
#[test]
fn an_app_is_told_of_its_own_inbox_only() {
    let mut host = Host::start("alice");
    let held = |to: &str, payload: &[u8]| Held { to: to.into(), from: "rly-echo".into(), payload: payload.to_vec(), taken: false };
    host.held.insert((channel(), 2), held("bridge", b"two"));
    host.held.insert((channel(), 5), held("bridge", b"five"));
    host.held.insert((channel(), 6), Held { taken: true, ..held("bridge", b"taken") });
    host.held.insert((channel(), 3), held("wallet", b"the wallet's"));
    host.limits.insert((channel(), "bridge".into()), 2);
    let message = |seq: u64, payload: &[u8]| WaitingMessage { seq, from_service: "rly-echo".into(), payload: payload.to_vec() };

    assert_eq!(host.inbox_of("bridge", &channel(), 0), Ok(Waiting { waiting: 2, limit: 2, full: true, messages: vec![message(2, b"two"), message(5, b"five")] }));
    // From a number on.
    assert_eq!(host.inbox_of("bridge", &channel(), 3).unwrap().messages, vec![message(5, b"five")]);
    // Another app's plugin: its own, and nothing of bridge's.
    assert_eq!(host.inbox_of("wallet", &channel(), 0), Ok(Waiting { waiting: 1, limit: 256, full: false, messages: vec![message(3, b"the wallet's")] }));
    // An app with nothing waiting.
    assert_eq!(host.inbox_of("shop", &channel(), 0), Ok(Waiting { waiting: 0, limit: 256, full: false, messages: vec![] }));

    // The service relay was asked about is the caller, each time.
    let asked: Vec<String> = host.queries.iter().filter(|query| query.contains("inbox(")).map(|query| quoted(query, "service: \"")).collect();
    assert_eq!(asked, vec!["bridge", "bridge", "wallet", "shop"]);
    // A caller that puts a name where the number goes changes nothing
    // it can use: the arguments are a channel and a number, and a third
    // is not read.
    let extra = psio::to_pssz(&(channel(), 0u64, "wallet".to_string()));
    match host.call("bridge", "waiting", extra) {
        Ok(bytes) => assert_eq!(psio::from_pssz::<Waiting>(&bytes).unwrap().waiting, 2, "bridge's own"),
        Err(why) => assert!(why.contains("bad arguments"), "{why}"),
    }
    assert_eq!(host.queries.iter().filter(|query| query.contains("service: \"wallet\"")).count(), 1, "the wallet's inbox was asked for once, by the wallet");
    assert!(host.inbox_of("bridge", "abc", 0).unwrap_err().contains("a channel is named by its id"));
    assert_eq!((host.asked.len(), host.submitted.len(), host.unplayed.clone()), (0, 0, vec![]));
}
