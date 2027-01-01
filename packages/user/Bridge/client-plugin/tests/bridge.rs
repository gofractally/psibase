//! The bridge plugin against a played host: no node and no broker. The
//! host here keeps the persistent tables; answers the queries the plugin
//! makes of its own service; plays the wallet's plugin (which is ASKED
//! for the user's transfer of a send, `request_payment`, and adds it only
//! by its own rules; and adds the transfers out of the deposit); plays
//! the relay app's plugin (`relay-client-api`: how far a message is, THE
//! PROOF of one attached to a transaction the bridge's plugin opened, and
//! the void of an expired one); and records every transaction the plugin
//! had signed.
//!
//! RELAY PROVES A HASH: a transfer is a record and a BODY. The played
//! relay answers real `relay_core` records and claims, packed; the played
//! chain, when a transaction is submitted, holds the plugin to what the
//! real host and chain do: a transaction that was proven into carries
//! only the bridge's own actions, and `bridge.receive`'s arguments are
//! the channel, the claims and the record relay answered, with a body
//! whose SHA-256 is the record's.

use bridge_client_plugin::__dispatcher as plugin;
use bridge_client_plugin::api::{
    state, ChainSeen, Deposit, Holdings, Locked, PaidFrom, Progress, Receipt, Received,
    SendReceipt, Sendable, Source, Waiting, MAX_LINKS,
};
use bridge_client_plugin::logic::{self, Act};
use bridge_core::payload::{self, BridgePayload, Lock, Return, TokenRef};
use bridge_core::reason;
use psibase::services::token_types::Quantity;
use psibase::services::tokens::{Address, Wrapper as Tokens};
use psibase::{sha256, AccountNumber, Checksum256, Memo, ServiceWrapper};
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK, VIEWS};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::Applied;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::store::Store;
use psibase_client_plugin::{account, method, Connection, MethodNumber, Page};
use relay_client_api::{Carried, Described};
use relay_core::{CheckpointClaim, EventsClaim, Record};
use std::collections::BTreeMap;
use tokens_client_api::TokenInfo;

/// What an action is called: its service's number and its method's.
type Called = (AccountNumber, MethodNumber);

// The bridge's own methods, and the two of the token service the wallet adds.
const OPEN: MethodNumber = method!("open");
const SEND: MethodNumber = method!("send");
const RECEIVE: MethodNumber = method!("receive");
const REFUND: MethodNumber = method!("refund");
const LISTEN: MethodNumber = method!("listen");
const BRIDGE_OPEN: Called = (logic::BRIDGE_ACCOUNT, OPEN);
const BRIDGE_SEND: Called = (logic::BRIDGE_ACCOUNT, SEND);
const BRIDGE_RECEIVE: Called = (logic::BRIDGE_ACCOUNT, RECEIVE);
const BRIDGE_REFUND: Called = (logic::BRIDGE_ACCOUNT, REFUND);
const TOKENS: AccountNumber = account!("tokens");
const TOKENS_TRANSFER: Called = (TOKENS, method!("transfer"));
const TOKENS_ACCEPT: Called = (TOKENS, method!("accept"));

/// The id the host states of its `n`-th transaction: the number, in the
/// id's last bytes.
fn tx_id(n: usize) -> [u8; 32] {
    let mut id = [0; 32];
    id[24..].copy_from_slice(&(n as u64).to_be_bytes());
    id
}

const VIEW: &str = "bridge/view";

fn chain(byte: u8) -> String {
    logic::hex(&[byte; 32])
}
/// This chain, the chain transfers go to and come from, and a third.
fn here() -> String {
    chain(0xaa)
}
fn there() -> String {
    chain(0xbb)
}
fn third() -> String {
    chain(0xcc)
}

fn account(name: &str) -> AccountNumber {
    AccountNumber::from_exact(name).unwrap()
}

/// A token of this chain as the wallet knows it: `label` is what the
/// wallet calls it.
fn token(id: u32, label: &str, unrecallable: bool, uncancellable: bool) -> TokenInfo {
    TokenInfo {
        id,
        precision: 2,
        label: label.to_string(),
        unrecallable,
        uncancellable,
        max_issued: "10000000.00".to_string(),
        ..TokenInfo::default()
    }
}

/// The channel this chain's producers endorsed for a chain: its id (hex).
fn channel_of(chain: &str) -> String {
    format!("c0{}", &chain[2..])
}
fn channel_bytes(chain: &str) -> [u8; 32] {
    logic::chain_id(&channel_of(chain)).unwrap()
}

/// A Lock's body: `amount` of token `home_token` of chain `home`, from
/// `sender` there to `receiver`.
/// A message with its proof as the played relay hands one over: which
/// chain it is from and its number.
fn given(from: &str, seq: u64) -> Vec<u8> {
    psio::to_pssz(&(from.to_string(), seq))
}

fn lock(home: u8, home_token: u32, amount: u64, receiver: &str, sender: &str) -> Vec<u8> {
    let lock = Lock {
        token: TokenRef {
            home: [home; 32],
            token: home_token,
        },
        precision: 2,
        maxIssued: 1_000_000_000,
        amount,
        receiver: account(receiver).value,
        name: bridge_core::payload::NO_NAME,
        issuer: 0,
        sender: Some(account(sender).value),
    };
    payload::pack(&BridgePayload::Lock(lock)).unwrap()
}

/// A Return's body.
fn ret(home: u8, home_token: u32, amount: u64, receiver: &str, sender: &str) -> Vec<u8> {
    payload::pack(&BridgePayload::Return(Return {
        token: TokenRef {
            home: [home; 32],
            token: home_token,
        },
        amount,
        receiver: account(receiver).value,
        sender: Some(account(sender).value),
    }))
    .unwrap()
}

/// A body as a link carries it.
fn text(body: &[u8]) -> String {
    logic::body_text(body)
}

/// The words of relay's plugin where it cannot prove (`relay_client_api::failure`).
const NO_PROVIDER: &str =
    "no-provider: no provider of that chain is entered: enter one in the Relay app";
const NOT_ALLOWED: &str = "not-allowed: node.chain-b.example is not on your list of outside hosts for bridge and relay: allow it first";
const NOT_READY: &str = "not-ready: that chain has not sent it, or its proof is not ready yet";
const RELAY_NO_CHANNEL: &str =
    "no-channel: the bridge has declared no channel for that chain: nothing from it counts yet";

/// What a receive of one's own transfer says: it is held, and where to take it.
const HELD_12: &str = "Received: 10.00 #12 is held for you by the bridge. Take it into your balance under “Received, not yet in your balance”.";

/// The bridge plugin's own sentences.
const NO_CHANNEL: &str = "This chain does not accept transfers from that chain: its producers have endorsed no channel for it.";
const NO_LINK: &str = "This page does not have that transfer's link, and it is received only with it. Its sender has the link.";
const NOT_ITS_LINK: &str =
    "This link is not that transfer's: it may be the link of another transfer.";
const EXPIRED: &str = "It was not received in time and has expired here. It can be voided now; its sender then takes it back on the chain it was sent from.";
const LOST: &str =
    "It was not received in time, and the time in which it could be voided has passed too.";
const THIS_CHAIN: &str = "that is this chain: a transfer arrives from another chain";
const NOT_AN_ID: &str = "a chain is named by its id: 64 hex digits";

/// A transfer this chain's bridge sent: its `sent` event.
#[derive(Clone)]
struct SentEvent {
    seq: u64,
    to: String,
    token: u32,
    units: u64,
    receiver: String,
    locked: bool,
    body: Vec<u8>,
}

/// A record another chain sent here, as the relay app's plugin knows it
/// through a provider of that chain.
#[derive(Clone)]
struct Incoming {
    record: Record,
    /// This chain does not hold the record's checkpoint yet: its claim comes too.
    with_checkpoint: bool,
    /// "ready", "waiting", "expired", "lost"; or "voided" (here).
    state: &'static str,
    /// This chain's relay has accepted it.
    received: bool,
}

/// A void the bridge recorded: the bridge's `voided` rows.
#[derive(Clone, Debug, PartialEq, Eq)]
struct VoidRow {
    channel: String,
    seq: u64,
    body_hash: [u8; 32],
    refunded: bool,
}

/// Relay's plugin and its `described`: it answers; it has no such
/// method yet; or it fails, with these words.
enum Describes {
    Says,
    NoSuchMethod,
    Fails(String),
}

/// The wallet's three answers to `request_payment` (its rules are its
/// own: the bridge sees only which of them it gets).
/// The wallet's answers to `accept_into`.
#[derive(Clone, Debug, PartialEq)]
enum Accepts {
    Held,
    Added,
    Declined,
    NeedsUser(String),
}

#[derive(Clone, Debug, PartialEq)]
enum Pays {
    /// A permission covers it, or the user approved exactly this request:
    /// the wallet adds ITS transfer to the transaction and answers true.
    Covered,
    /// Nothing covers it: recorded, and the failure `needs-user` with the
    /// request's id, in these words exactly. Nothing is added.
    NeedsUser(String),
    /// The user declined this request: false. Nothing is added.
    Declined,
    /// Any other failure of the wallet's, in these words.
    Fails(String),
}

struct Host {
    store: Store,
    /// What this device keeps cannot be read, or cannot be written: every
    /// `table_get`, or every `table_apply`, is refused with these words.
    gets_fail: Option<String>,
    writes_fail: Option<String>,
    user: String,
    // ---- the wallet ----
    tokens: Vec<TokenInfo>,
    /// The signed-in account's own balances: (token, as a person writes it).
    balances: Vec<(u32, String)>,
    /// The user let the bridge read them; what the user answers when
    /// asked; and what asking fails with, if it does.
    read_granted: bool,
    read_answer: &'static str,
    read_fails: Option<String>,
    /// What the wallet answers the bridge's `request_payment`: see [`Pays`].
    pays: Pays,
    /// Every `request_payment` the wallet was sent: (token, amount as asked, the transaction the bridge had open).
    payments_asked: Vec<(u32, String, u64)>,
    /// A text the wallet's `find_token` refuses, with its words.
    find_refused: Option<(String, String)>,
    /// Every text the wallet's `find_token` was asked.
    finds: Vec<String>,
    balances_asked: usize,
    read_asked: usize,
    /// Every token the wallet's `token` was asked about, in order: one
    /// entry a call.
    tokens_asked: Vec<u32>,
    // ---- the bridge's query service ----
    /// (home chain, home token, the wrapped token here).
    wrapped: Vec<(String, u32, u32)>,
    /// A wrapped token → the bridge's other token that has the name it would have.
    same_name: BTreeMap<u32, u32>,
    /// The memo of each take the wallet was asked for.
    take_memos: Vec<String>,
    /// The bridge's `network` query, played: its rows as JSON (the tokens that crossed).
    networks_json: String,
    /// What relay's plugin lists of the networks this one knows.
    relay_networks: Vec<relay_client_api::Network>,
    /// What the relay app answers when asked for a connection to the network at an address (none: it has none), and what it was asked.
    relay_needs: BTreeMap<String, Option<relay_client_api::Network>>,
    relay_asked: Vec<(String, String)>,
    /// The channels whose picture relay's plugin was asked for.
    relay_logo_asked: Vec<Vec<u8>>,
    opened: Vec<u32>,
    endorsed: Vec<String>,
    /// What the bridge holds for the signed-in account, by token. A
    /// token here with nothing is one the bridge can hold and the
    /// account has none of: the service asks about it and passes it over.
    deposits: BTreeMap<u32, u64>,
    /// The most tokens one page of `deposits` asks about (the service's
    /// `MAX_SCAN`).
    scan_most: usize,
    /// Tokens a page of `deposits` names on TWO rows: a service that
    /// reads the wrapped tokens and those opened to deposits as two
    /// lists, with a token in both, answers so.
    twice: Vec<u32>,
    vaults: BTreeMap<(u32, String), u64>,
    /// The `sent` events, the oldest first.
    sent_events: Vec<SentEvent>,
    voids: Vec<VoidRow>,
    /// A body (hex) the bridge would refuse now, and the reason's number.
    would_refuse: BTreeMap<String, u8>,
    /// The number the next wrapped token gets when a receive makes one.
    next_wrapped: u32,
    // ---- relay's plugin ----
    /// The chains the bridge here has declared a channel for
    /// (`relay.listen`, which the bridge's `listen`, `send` and first
    /// `receive` do).
    channels: Vec<String>,
    incoming: BTreeMap<(String, u64), Incoming>,
    /// A provider of the other chains is entered in the relay app.
    provider: bool,
    /// The relay app's plugin fails every request: with these words.
    relay_fails: Option<String>,
    /// It fails only `prove_into`: with these words.
    prove_fails: Option<String>,
    /// What `prove_into` finds the record to be by then, if not what
    /// `carried` said a moment before.
    prove_finds: Option<&'static str>,
    /// What the plugin asked relay to prove, and into which transaction.
    proofs_asked: Vec<(u64, String, u64)>,
    /// What each host outside the network answers (its body); and what was asked of which.
    outside: BTreeMap<String, String>,
    outside_asked: Vec<(String, String, String, String)>,
    /// What the wallet answers a `take` (its acceptance and its movement home), and what it was asked.
    accepts: Accepts,
    takes: Pays,
    accepts_asked: Vec<u32>,
    takes_asked: Vec<(u32, String, u64)>,
    /// Where the wallet says a token can be paid from, besides the balance; and where the send in hand names.
    sources: Vec<(u32, tokens_client_api::Source)>,
    paid_from: tokens_client_api::Address,
    /// The proofs the plugin handed relay to attach (`prove_from`), and into which transaction.
    proofs_given: Vec<(u64, Vec<u8>)>,
    /// What the plugin asked relay to export (`export_proof`).
    exports_asked: Vec<(String, u64, u32)>,
    /// What relay's plugin proved into each open transaction.
    proven: BTreeMap<u64, logic::Proven>,
    /// What the plugin asked relay to void.
    voids_asked: Vec<(String, u64)>,
    /// The provider relay's plugin keeps for each chain, and what it was
    /// asked of them: (method, chain, root).
    providers: BTreeMap<String, String>,
    provider_asked: Vec<(String, String, String)>,
    /// What each chain has proven of its name: (name, when, the other
    /// channels here that hold the same name). And whether relay's plugin
    /// can say (`described`).
    names: BTreeMap<String, (String, i64, Vec<String>)>,
    describes: Describes,
    described_asked: Vec<String>,
    /// The chains whose name relay's plugin was asked to prove; and what that fails with, if it does.
    names_asked: Vec<String>,
    name_fails: Option<String>,
    // ---- transactions ----
    open: BTreeMap<u64, Vec<Act>>,
    /// How many opened transactions the plugin dropped.
    dropped: usize,
    /// The transactions applied, in order; and which of them carried a proof.
    applied: Vec<Vec<Act>>,
    carried_proof: Vec<bool>,
    /// The refusal of the n-th submit from now, if it is refused.
    refusals: Vec<Option<String>>,
    queries: Vec<String>,
    events: Vec<String>,
    next: u64,
}

impl Host {
    fn start() -> Host {
        Host::start_as("alice")
    }

    fn start_as(user: &str) -> Host {
        broker::reset();
        let mut host = Host {
            store: Store::default(),
            gets_fail: None,
            writes_fail: None,
            user: user.to_string(),
            tokens: vec![
                token(7, "cfe", true, true),
                token(8, "tea", true, true),
                token(9, "#9", false, true),
                token(10, "CNC", true, false),
                token(12, "#12", true, true),
            ],
            balances: Vec::new(),
            read_granted: true,
            read_answer: "granted",
            read_fails: None,
            pays: Pays::Covered,
            payments_asked: Vec::new(),
            find_refused: None,
            finds: Vec::new(),
            balances_asked: 0,
            read_asked: 0,
            tokens_asked: Vec::new(),
            wrapped: Vec::new(),
            same_name: BTreeMap::new(),
            take_memos: Vec::new(),
            networks_json: "[]".to_string(),
            relay_networks: Vec::new(),
            relay_needs: BTreeMap::new(),
            relay_asked: Vec::new(),
            relay_logo_asked: Vec::new(),
            opened: Vec::new(),
            endorsed: vec![there(), third()],
            deposits: BTreeMap::new(),
            scan_most: PLAYED_MAX_SCAN,
            twice: Vec::new(),
            vaults: BTreeMap::new(),
            sent_events: Vec::new(),
            voids: Vec::new(),
            would_refuse: BTreeMap::new(),
            next_wrapped: 12,
            channels: vec![there(), third()],
            incoming: BTreeMap::new(),
            provider: true,
            relay_fails: None,
            prove_fails: None,
            prove_finds: None,
            proofs_asked: Vec::new(),
            outside: BTreeMap::new(),
            outside_asked: Vec::new(),
            accepts: Accepts::Held,
            takes: Pays::Covered,
            accepts_asked: Vec::new(),
            takes_asked: Vec::new(),
            sources: Vec::new(),
            paid_from: Default::default(),
            proofs_given: Vec::new(),
            exports_asked: Vec::new(),
            proven: BTreeMap::new(),
            voids_asked: Vec::new(),
            providers: BTreeMap::new(),
            provider_asked: Vec::new(),
            names: BTreeMap::new(),
            describes: Describes::Says,
            described_asked: Vec::new(),
            names_asked: Vec::new(),
            name_fails: None,
            open: BTreeMap::new(),
            dropped: 0,
            applied: Vec::new(),
            carried_proof: Vec::new(),
            refusals: Vec::new(),
            queries: Vec::new(),
            events: Vec::new(),
            next: 10,
        };
        broker::login(plugin, user, "bridge", &here());
        host.serve(None);
        host
    }

    /// The bridge of chain `from` sent this chain a transfer with this
    /// body, as number `seq`: relay's plugin can prove it. Its record.
    fn arriving(&mut self, from: &str, seq: u64, body: &[u8]) -> Record {
        self.arriving_from(from, seq, "bridge", body)
    }

    /// The same, sent by any service of that chain (`relay`: a notice).
    fn arriving_from(&mut self, from: &str, seq: u64, service: &str, body: &[u8]) -> Record {
        let record = Record {
            fromChain: logic::chain_id(from).unwrap().into(),
            toChain: logic::chain_id(&here()).unwrap().into(),
            seq,
            fromService: account(service),
            toService: account("bridge"),
            expires: 1_900_000_000,
            bodyHash: sha256(body),
        };
        // (Every second record's checkpoint is one this chain holds already.)
        self.incoming.insert(
            (from.to_string(), seq),
            Incoming {
                record: record.clone(),
                with_checkpoint: seq % 2 == 0,
                state: "ready",
                received: false,
            },
        );
        record
    }

    /// THE NOTICE chain `from`'s relay sends: this chain's transfer
    /// `voided_seq` to it, with this body, was voided there. The notice
    /// is that chain's record number `seq`.
    fn notice_arriving(
        &mut self,
        from: &str,
        seq: u64,
        voided_seq: u64,
        voided_body: &[u8],
    ) -> Record {
        self.arriving_from(
            from,
            seq,
            "relay",
            &logic::notice_body(voided_seq, voided_body),
        )
    }

    /// What relay's plugin answers for a record it can prove: the claims
    /// and the record, as `logic` reads them.
    fn proof_of(&self, from: &str, seq: u64) -> logic::Proven {
        let incoming = &self.incoming[&(from.to_string(), seq)];
        let chain = incoming.record.fromChain;
        let range_root = sha256(&seq.to_le_bytes());
        logic::Proven {
            channel: channel_bytes(from).into(),
            checkpoint: incoming.with_checkpoint.then(|| CheckpointClaim {
                chain,
                fromConsensus: [1; 32].into(),
                toConsensus: [1; 32].into(),
                changes: 0,
                checkpoint: 40,
                rangeRoot: range_root,
            }),
            events: EventsClaim {
                chain,
                checkpoint: 40,
                rangeRoot: range_root,
                leaves: vec![sha256(&psio::to_pssz(&incoming.record))],
            },
            record: incoming.record.clone(),
        }
    }

    fn home_json(&self, row: &(String, u32, u32)) -> String {
        format!(
            r#"{{"homeChain":"{}","homeToken":{},"token":{},"sameName":{}}}"#,
            row.0,
            row.1,
            row.2,
            self.same_name.get(&row.2).copied().unwrap_or(0)
        )
    }

    /// What a body says, as the bridge's service reads it.
    fn said_json(&self, bytes: &[u8]) -> String {
        let name = |number: u64| AccountNumber::new(number).to_string();
        match payload::unpack(bytes) {
            Some(BridgePayload::Lock(lock)) => {
                let home = logic::hex(&lock.token.home);
                let token = self.wrapped.iter().find(|row| row.0 == home && row.1 == lock.token.token).map_or("null".to_string(), |row| row.2.to_string());
                format!(r#""kind":"lock","homeChain":"{home}","homeToken":{},"token":{token},"amount":"{}","receiver":"{}""#, lock.token.token, lock.amount, name(lock.receiver))
            }
            Some(BridgePayload::Return(ret)) => {
                format!(r#""kind":"return","homeChain":"{}","homeToken":{},"token":{},"amount":"{}","receiver":"{}""#, logic::hex(&ret.token.home), ret.token.token, ret.token.token, ret.amount, name(ret.receiver))
            }
            None => r#""kind":null,"homeChain":null,"homeToken":null,"token":null,"amount":null,"receiver":null"#.to_string(),
        }
    }

    /// The bridge's `judged`: what `receive` would do now with a body
    /// from a service of a chain.
    fn judged_json(&self, from_chain: &str, from_service: &str, body: &[u8]) -> String {
        let (would, why) = if !self.endorsed.iter().any(|chain| chain == from_chain) {
            ("no-channel", 0)
        } else if let Some(why) = self.would_refuse.get(&logic::hex(body)) {
            ("refused", *why)
        } else if from_service == "relay" {
            match payload::unpack_voided(body) {
                Some(_) => ("recorded", 0),
                None => ("refused", reason::MALFORMED),
            }
        } else if from_service != "bridge" {
            ("refused", reason::NOT_BRIDGE)
        } else if payload::unpack(body).is_none() {
            ("refused", reason::MALFORMED)
        } else {
            ("received", 0)
        };
        let words = if why == 0 { "" } else { reason::words(why) };
        format!(
            r#"{{"would":"{would}","reason":{why},"why":"{words}",{}}}"#,
            self.said_json(body)
        )
    }

    /// The bridge's query service, played: the fields the plugin asks.
    fn answer_query(&mut self, query: &str) -> String {
        self.queries.push(query.to_string());
        let number = |text: &str, name: &str| -> u64 {
            text.split_once(name)
                .unwrap()
                .1
                .split(|c: char| !c.is_ascii_digit())
                .next()
                .unwrap()
                .parse()
                .unwrap()
        };
        let quoted = |text: &str, name: &str| -> String {
            text.split_once(name)
                .unwrap()
                .1
                .split('"')
                .next()
                .unwrap()
                .to_string()
        };
        let unhex = |text: &str| -> Vec<u8> {
            (0..text.len() / 2)
                .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
                .collect()
        };
        let mut fields = Vec::new();
        if query.contains("home(localToken: ") {
            let token = number(query, "home(localToken: ") as u32;
            let home = self
                .wrapped
                .iter()
                .find(|row| row.2 == token)
                .map_or("null".to_string(), |row| self.home_json(row));
            fields.push(format!(r#""home":{home}"#));
        }
        if query.contains("opened(token: ") {
            let token = number(query, "opened(token: ") as u32;
            fields.push(format!(
                r#""opened":{}"#,
                self.opened.contains(&token) || self.wrapped.iter().any(|row| row.2 == token)
            ));
        }
        if query.contains("endorsed(chain: \"") {
            fields.push(format!(
                r#""endorsed":{}"#,
                self.endorsed.contains(&quoted(query, "endorsed(chain: \""))
            ));
        }
        if query.contains("wrapped(homeChain: \"") {
            let (chain, token) = (
                quoted(query, "wrapped(homeChain: \""),
                number(query, "homeToken: ") as u32,
            );
            let found = self
                .wrapped
                .iter()
                .find(|row| row.0 == chain && row.1 == token)
                .map_or("null".to_string(), |row| row.2.to_string());
            fields.push(format!(r#""wrapped":{found}"#));
        }
        if query.contains("channel(chain: \"") {
            let chain = quoted(query, "channel(chain: \"");
            fields.push(format!(
                r#""channel":{}"#,
                if self.endorsed.contains(&chain) {
                    format!("\"{}\"", channel_of(&chain))
                } else {
                    "null".to_string()
                }
            ));
        }
        // What this chain's bridge would say of one of its own tokens in a transfer: here, no name and no issuer read.
        if query.contains("named(token: ") {
            fields.push(r#""named":{"name":"","issuer":""}"#.to_string());
        }
        if query.contains("follows(chain: \"") {
            let chain = quoted(query, "follows(chain: \"");
            fields.push(format!(
                r#""follows":{}"#,
                if self.endorsed.contains(&chain) {
                    "3"
                } else {
                    "null"
                }
            ));
        }
        if query.contains("judged(fromChain: \"") {
            let (from_chain, from_service, body) = (
                quoted(query, "judged(fromChain: \""),
                quoted(query, "fromService: \""),
                unhex(&quoted(query, "body: \"")),
            );
            fields.push(format!(
                r#""judged":{}"#,
                self.judged_json(&from_chain, &from_service, &body)
            ));
        }
        if query.contains("voided(channel: \"") {
            let (channel, first) = (
                quoted(query, "voided(channel: \""),
                quoted(query, "first: \"").parse::<u64>().unwrap(),
            );
            let rows: Vec<String> = self
                .voids
                .iter()
                .filter(|row| row.channel == channel && row.seq >= first)
                .take(50)
                .map(|row| {
                    format!(
                        r#"{{"seq":"{}","bodyHash":"{}","refunded":{}}}"#,
                        row.seq,
                        logic::hex(&row.body_hash),
                        row.refunded
                    )
                })
                .collect();
            fields.push(format!(r#""voided":[{}]"#, rows.join(",")));
        }
        if query.contains("query { crossed }") {
            let rows: Vec<serde_json::Value> = serde_json::from_str(&self.networks_json).unwrap();
            fields.push(format!(
                r#""crossed":[{}]"#,
                rows.iter()
                    .filter(|row| row["tokens"].as_array().is_some_and(|t| !t.is_empty()))
                    .map(|row| row["chain"].to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            ));
        }
        for (i, part) in query.split(": network(chain: \"").skip(1).enumerate() {
            let chain = part.split('"').next().unwrap();
            let rows: Vec<serde_json::Value> = serde_json::from_str(&self.networks_json).unwrap();
            let row = rows
                .iter()
                .find(|row| row["chain"] == chain)
                .map(|row| row.to_string())
                .unwrap_or("null".to_string());
            fields.push(format!(r#""n{i}":{row}"#));
        }
        // The wrapped tokens, as the service gives them: in the order of
        // their numbers here, after `after`, as many as `first` is read as.
        if query.contains("wrappedTokens") {
            let asked = query
                .split_once("wrappedTokens(")
                .map_or("", |(_, rest)| rest.split(')').next().unwrap());
            let (first, after) = page_asked(asked);
            let mut rows: Vec<&(String, u32, u32)> = self.wrapped.iter().collect();
            rows.sort_by_key(|row| row.2);
            fields.push(format!(
                r#""wrappedTokens":[{}]"#,
                rows.into_iter()
                    .filter(|row| after.map_or(true, |after| row.2 > after))
                    .take(played_rows(first, PLAYED_MAX_WRAPPED))
                    .map(|row| self.home_json(row))
                    .collect::<Vec<_>>()
                    .join(",")
            ));
        }
        for (i, part) in query.split(": vault(token: ").skip(1).enumerate() {
            let token: u32 = part.split(',').next().unwrap().parse().unwrap();
            let chain = quoted(part, "chain: \"");
            fields.push(format!(
                r#""v{i}":"{}""#,
                self.vaults.get(&(token, chain)).copied().unwrap_or(0)
            ));
        }
        for (i, part) in query.split(": deposit(user: \"").skip(1).enumerate() {
            if !part.starts_with(&format!("{}\"", self.user)) {
                return r#"{"errors":[{"message":"permission denied: these are another account's own"}]}"#.to_string();
            }
            let token = number(part, "token: ") as u32;
            fields.push(format!(
                r#""d{i}":"{}""#,
                self.deposits.get(&token).copied().unwrap_or(0)
            ));
        }
        if query.contains(" deposits(user: \"") {
            if quoted(query, " deposits(user: \"") != self.user {
                return r#"{"errors":[{"message":"permission denied: these are another account's own"}]}"#.to_string();
            }
            // ONE PAGE, by the service's rule: the tokens after `after`
            // in the order of their numbers, one with nothing passed
            // over; it stops at the row after the page's last (a next
            // page), at the end (none), or at the most tokens one page
            // asks about (there may be one), and says where it stopped.
            let asked = query
                .split_once(" deposits(")
                .unwrap()
                .1
                .split(')')
                .next()
                .unwrap();
            let (first, after) = page_asked(asked);
            let first = played_rows(first, PLAYED_MAX_PAGE);
            let (mut rows, mut more, mut end, mut looked) = (Vec::new(), false, None, 0);
            for (token, units) in self
                .deposits
                .iter()
                .filter(|(token, _)| after.map_or(true, |after| **token > after))
            {
                if looked == self.scan_most {
                    more = true;
                    break;
                }
                looked += 1;
                if *units > 0 {
                    if rows.len() == first {
                        more = true;
                        break;
                    }
                    let row = format!(
                        r#"{{"token":{token},"amount":"{units}","wrapped":{}}}"#,
                        self.wrapped.iter().any(|row| row.2 == *token)
                    );
                    if self.twice.contains(token) {
                        rows.push(row.clone());
                    }
                    rows.push(row);
                }
                end = Some(*token);
            }
            fields.push(format!(
                r#""deposits":{{"rows":[{}],"hasNextPage":{more},"endCursor":{}}}"#,
                rows.join(","),
                end.map_or("null".to_string(), |token| token.to_string())
            ));
        }
        if query.contains("sentBy(user: \"") {
            let first = number(query, "first: ") as usize;
            let rows: Vec<String> = self
                .sent_events
                .iter()
                .rev()
                .take(first)
                .map(|e| format!(r#"{{"seq":"{}","toChain":"{}","token":{},"amount":"{}","receiver":"{}","locked":{},"body":"{}"}}"#, e.seq, e.to, e.token, e.units, e.receiver, e.locked, logic::hex(&e.body)))
                .collect();
            fields.push(format!(r#""sentBy":[{}]"#, rows.join(",")));
        }
        assert!(
            !fields.is_empty(),
            "a query the played service does not know: {query}"
        );
        format!("{{\"data\":{{{}}}}}", fields.join(","))
    }

    /// The wallet's plugin, played: what the real one answers and adds.
    fn wallet(&mut self, envelope: &Envelope) -> (&'static str, Vec<u8>) {
        use bridge_client_plugin::wallet::args as w;
        let me = account(&self.user);
        let bridge = account("bridge");
        let fail = |text: &str| (ERROR, psio::to_pssz(&text.to_string()));
        match envelope.method.as_str() {
            "find_token" => {
                let a: w::find_token = psio::from_pssz(&envelope.body).unwrap();
                self.finds.push(a.name.clone());
                if let Some((_, words)) = self
                    .find_refused
                    .as_ref()
                    .filter(|(text, _)| *text == a.name)
                {
                    return fail(words);
                }
                let name = a.name.trim_start_matches('#').to_lowercase();
                // (As the wallet labels it: `x.x` is the token called `x`.)
                let name = match name.split_once('.') {
                    Some((issuer, own)) if issuer == own => own.to_string(),
                    _ => name,
                };
                (
                    OK,
                    psio::to_pssz(
                        &self
                            .tokens
                            .iter()
                            .find(|t| t.id.to_string() == name || t.label.to_lowercase() == name)
                            .cloned(),
                    ),
                )
            }
            "token" => {
                let a: w::token = psio::from_pssz(&envelope.body).unwrap();
                self.tokens_asked.push(a.id);
                (
                    OK,
                    psio::to_pssz(&self.tokens.iter().find(|t| t.id == a.id).cloned()),
                )
            }
            "to_units" => {
                let a: w::to_units = psio::from_pssz(&envelope.body).unwrap();
                let precision = self
                    .tokens
                    .iter()
                    .find(|t| t.id == a.token)
                    .unwrap()
                    .precision;
                match tokens_core::decimal::parse(&a.amount, precision) {
                    Some(units) => (OK, psio::to_pssz(&units)),
                    None => fail(&format!("“{}” is not an amount", a.amount)),
                }
            }
            // THE BRIDGE NEVER BUILDS OR ORDERS THE USER'S TRANSFER INTO THE
            // DEPOSIT WITHOUT THE WALLET'S RULES: it asks with `request_payment`.
            "deposit_into" => panic!(
                "the bridge called the wallet's deposit_into: a send asks with request_payment"
            ),
            "request_payment" => {
                let a: w::request_payment = psio::from_pssz(&envelope.body).unwrap();
                // EVERY ARGUMENT, as the wallet would read it.
                let tx = self.asked_into();
                let info = self
                    .tokens
                    .iter()
                    .find(|t| t.id == a.token)
                    .expect("a token the wallet knows")
                    .clone();
                let units = tokens_core::decimal::parse(&a.amount, info.precision)
                    .expect("the amount is a decimal of the token's");
                assert_eq!(
                    a.amount,
                    tokens_core::decimal::format(units, info.precision),
                    "the amount is written with the token's places"
                );
                // HOME: out of what the bridge holds for the user into their own balance (`take`).
                if a.from.trustee == "bridge" {
                    assert_eq!(
                        a.from,
                        tokens_client_api::Address {
                            trustee: "bridge".to_string(),
                            beneficiary: self.user.clone(),
                            kind: 16,
                            tag: 0,
                            name: String::new()
                        },
                        "from: what the bridge holds for the user"
                    );
                    assert_eq!(
                        a.to,
                        tokens_client_api::Address {
                            trustee: self.user.clone(),
                            beneficiary: self.user.clone(),
                            kind: 0,
                            tag: 0,
                            name: String::new()
                        },
                        "to: the user's own balance, and nowhere else"
                    );
                    // (Named by the network it came from where that has a confirmed name here: `the_take_names_the_network`.)
                    assert!(
                        a.memo == logic::memo::RECEIVED || a.memo.starts_with("received from "),
                        "the take's memo: {}",
                        a.memo
                    );
                    self.take_memos.push(a.memo.clone());
                    assert_eq!(
                        a.standing, None,
                        "no standing permission is asked for this direction"
                    );
                    assert_eq!(a.back, bridge_client_plugin::api::back_to_take(a.token));
                    self.takes_asked.push((a.token, a.amount.clone(), tx));
                    return match self.takes.clone() {
                        Pays::Covered => {
                            let from = Address {
                                trustee: bridge,
                                beneficiary: me,
                                kind: psibase::services::tokens::Kind(16),
                                tag: psibase::services::tokens::Tag::NONE,
                            };
                            let action = Tokens::pack().transfer(
                                a.token,
                                from,
                                Address::own(me),
                                Quantity::new(units),
                                Memo::new(a.memo).unwrap(),
                                vec![],
                                psibase::services::tokens::TransferFlags::NONE,
                                psibase::services::tokens::Terms::NONE,
                            );
                            self.open.get_mut(&tx).unwrap().push(Act {
                                service: TOKENS,
                                method: action.method,
                                data: action.rawData,
                            });
                            (OK, psio::to_pssz(&true))
                        }
                        Pays::Declined => (OK, psio::to_pssz(&false)),
                        Pays::NeedsUser(words) | Pays::Fails(words) => fail(&words),
                    };
                }
                assert_eq!(a.from, self.paid_from, "from: all empty for the user's own balance, else the place of theirs the view named");
                assert_eq!(
                    a.to,
                    tokens_client_api::Address {
                        trustee: "bridge".to_string(),
                        beneficiary: self.user.clone(),
                        kind: 16,
                        tag: 0,
                        name: String::new()
                    },
                    "to: what the bridge holds for the user"
                );
                assert_eq!(a.memo, logic::memo::TO_SEND);
                assert_eq!(
                    a.standing,
                    Some(tokens_client_api::Limits {
                        each: a.amount.clone(),
                        total: a.amount.clone(),
                        days: 30
                    }),
                    "the proposal: this amount, each and in 30 days"
                );
                assert_eq!(a.back, "/?back=send");
                assert_eq!(a.back, bridge_client_plugin::BACK_TO_SEND);
                self.payments_asked.push((a.token, a.amount.clone(), tx));
                match self.pays.clone() {
                    Pays::Covered => {
                        let to = Address {
                            trustee: bridge,
                            beneficiary: me,
                            kind: psibase::services::tokens::Kind(a.to.kind),
                            tag: psibase::services::tokens::Tag::NONE,
                        };
                        let action = Tokens::pack().transfer(
                            a.token,
                            Address::own(me),
                            to,
                            Quantity::new(units),
                            Memo::new(a.memo).unwrap(),
                            vec![],
                            psibase::services::tokens::TransferFlags::NONE,
                            psibase::services::tokens::Terms::NONE,
                        );
                        self.open.get_mut(&tx).unwrap().push(Act {
                            service: TOKENS,
                            method: action.method,
                            data: action.rawData,
                        });
                        (OK, psio::to_pssz(&true))
                    }
                    Pays::Declined => (OK, psio::to_pssz(&false)),
                    Pays::NeedsUser(words) | Pays::Fails(words) => fail(&words),
                }
            }
            "to_decimal" => {
                let a: w::to_decimal = psio::from_pssz(&envelope.body).unwrap();
                let precision = self
                    .tokens
                    .iter()
                    .find(|t| t.id == a.token)
                    .unwrap()
                    .precision;
                (
                    OK,
                    psio::to_pssz(&tokens_core::decimal::format(a.units, precision)),
                )
            }
            // The user's own balances, for an app the user let read them.
            "sources_of_user" => {
                if !self.read_granted {
                    return fail("not-granted: bridge may not read your balances: it has not asked, or you said no");
                }
                let a: w::sources_of_user = psio::from_pssz(&envelope.body).unwrap();
                let own = self
                    .balances
                    .iter()
                    .find(|(token, _)| *token == a.token)
                    .map(|(_, balance)| balance.clone())
                    .unwrap_or_else(|| "0".to_string());
                let mut sources = vec![tokens_client_api::Source {
                    what: "balance".to_string(),
                    amount: own,
                    ..Default::default()
                }];
                sources.extend(
                    self.sources
                        .iter()
                        .filter(|(token, _)| *token == a.token)
                        .map(|(_, source)| source.clone()),
                );
                (OK, psio::to_pssz(&sources))
            }
            "balances_of_user" => {
                self.balances_asked += 1;
                if !self.read_granted {
                    return fail("not-granted: bridge may not read your balances: it has not asked, or you said no");
                }
                let edges = self
                    .balances
                    .iter()
                    .enumerate()
                    .map(|(i, (token_id, balance))| {
                        let info = self.tokens.iter().find(|t| t.id == *token_id);
                        psibase_client_plugin::Edge {
                            cursor: format!("C{i}"),
                            node: tokens_client_api::UserBalance {
                                token_id: *token_id,
                                precision: info.map_or(0, |t| t.precision),
                                balance: balance.clone(),
                                ..Default::default()
                            },
                        }
                    });
                (
                    OK,
                    psio::to_pssz(&Connection {
                        edges: edges.collect(),
                        page_info: Default::default(),
                        block: 0,
                    }),
                )
            }
            // The user is asked, in the wallet's own view, whether the app may read.
            "request_read" => {
                self.read_asked += 1;
                if let Some(why) = &self.read_fails {
                    return fail(why);
                }
                self.read_granted = self.read_answer == "granted";
                (OK, psio::to_pssz(&self.read_answer.to_string()))
            }
            // THE USER'S ACCEPTANCE OF A TOKEN, asked of the wallet: held
            // already (nothing added), or approved (the wallet adds its
            // `accept`), or declined, or the user has to decide.
            "accept_into" => {
                let a: w::accept_into = psio::from_pssz(&envelope.body).unwrap();
                let tx = self.asked_into();
                assert_eq!(a.back, bridge_client_plugin::api::back_to_take(a.token));
                self.accepts_asked.push(a.token);
                match self.accepts.clone() {
                    Accepts::Held => (OK, psio::to_pssz(&"held".to_string())),
                    Accepts::Added => {
                        let action = Tokens::pack().accept(a.token);
                        self.open.get_mut(&tx).unwrap().push(Act {
                            service: TOKENS,
                            method: action.method,
                            data: action.rawData,
                        });
                        // (Held from then on.)
                        self.accepts = Accepts::Held;
                        (OK, psio::to_pssz(&"added".to_string()))
                    }
                    Accepts::Declined => (OK, psio::to_pssz(&"declined".to_string())),
                    Accepts::NeedsUser(words) => fail(&words),
                }
            }
            other => fail(&format!("no such method: {other}")),
        }
    }

    /// The relay app's plugin, played (`relay.carrier`): how far a record
    /// is, its proof into a transaction of the caller's, and the void.
    fn carry(&mut self, envelope: &Envelope) -> (&'static str, Vec<u8>) {
        use relay_client_api::api::args as c;
        use relay_client_api::state as said;
        let fail = |text: &str| (ERROR, psio::to_pssz(&text.to_string()));
        if let Some(why) = &self.relay_fails {
            return fail(why);
        }
        let answer = |state: &str| {
            (
                OK,
                psio::to_pssz(&Carried {
                    state: state.to_string(),
                    ..Carried::default()
                }),
            )
        };
        match envelope.method.as_str() {
            "carried" => {
                let a: c::carried = psio::from_pssz(&envelope.body).unwrap();
                let from_chain = logic::hex(&a.from_chain);
                let to_chain = logic::hex(&a.to_chain);
                if to_chain.clone() == here() {
                    // The receiving chain: received or voided here (its
                    // own word); else, WHETHER OR NOT THE BRIDGE HAS
                    // DECLARED A CHANNEL for that chain (the real plugin's
                    // `carried_here` goes on to the provider without one), with a provider of the sending
                    // chain, how far it is, who sent it and its body's
                    // hash; else only that it was not received.
                    match self.incoming.get(&(from_chain.clone(), a.seq)) {
                        Some(incoming) if incoming.received => answer(said::RECEIVED),
                        Some(incoming) if incoming.state == said::VOIDED => answer(said::VOIDED),
                        _ if !self.provider => answer(said::NOT_RECEIVED),
                        None => answer(said::NOT_SENT),
                        Some(incoming) => (
                            OK,
                            psio::to_pssz(&Carried {
                                state: incoming.state.to_string(),
                                ready_at_block: 0,
                                from_service: incoming.record.fromService.to_string(),
                                body_hash: incoming.record.bodyHash.to_vec(),
                                expires: incoming.record.expires,
                            }),
                        ),
                    }
                } else if from_chain.clone() == here() {
                    // The sending chain: sent, or not.
                    let sent = self
                        .sent_events
                        .iter()
                        .filter(|event| event.to == to_chain.clone())
                        .count() as u64;
                    answer(if a.seq < sent {
                        said::SENT
                    } else {
                        said::NOT_SENT
                    })
                } else {
                    fail("neither of those chains is this one: this page can say nothing of a message between two other chains")
                }
            }
            "prove_into" => {
                let a: c::prove_into = psio::from_pssz(&envelope.body).unwrap();
                let from_chain = logic::hex(&a.from_chain);
                let tx = self.asked_into();
                self.proofs_asked.push((tx, from_chain.clone(), a.seq));
                // The bridge names no channel: relay's plugin chooses.
                assert_eq!(
                    a.channel, None,
                    "the bridge's plugin passes no channel to prove_into"
                );
                if let Some(why) = &self.prove_fails {
                    return fail(why);
                }
                if !self.provider {
                    return fail(NO_PROVIDER);
                }
                // A record is proven for the channel the calling app's
                // service has declared for that chain; where it has
                // declared none, for the one this chain's producers
                // endorsed. Neither: relay's no-channel.
                if !self.channels.contains(&from_chain) && !self.endorsed.contains(&from_chain) {
                    return fail(RELAY_NO_CHANNEL);
                }
                let Some(incoming) = self.incoming.get(&(from_chain.clone(), a.seq)) else {
                    return fail(NOT_READY);
                };
                match self.prove_finds.unwrap_or(incoming.state) {
                    "waiting" => fail(NOT_READY),
                    // Nothing is proven of what can no longer be received.
                    // (And a word the interface does not list, should relay ever say one.)
                    gone @ ("expired" | "lost" | "received" | "voided" | "some-new-word") => (
                        OK,
                        psio::to_pssz(&relay_client_api::Proven {
                            state: gone.to_string(),
                            ..Default::default()
                        }),
                    ),
                    _ => {
                        // The evidence is attached to the caller's
                        // transaction by relay's plugin: noted here.
                        let proof = self.proof_of(&from_chain, a.seq);
                        let answer = relay_client_api::Proven {
                            state: said::READY.to_string(),
                            channel: proof.channel.to_vec(),
                            checkpoint: proof.checkpoint.as_ref().map(psio::to_pssz),
                            events: psio::to_pssz(&proof.events),
                            record: psio::to_pssz(&proof.record),
                        };
                        self.proven.insert(tx, proof);
                        (OK, psio::to_pssz(&answer))
                    }
                }
            }
            // A PROOF HANDED OVER: nobody outside is asked, so no provider
            // is needed. (Played: the bytes name the chain and the number.)
            "prove_from" => {
                let a: c::prove_from = psio::from_pssz(&envelope.body).unwrap();
                let tx = self.asked_into();
                assert_eq!(
                    a.channel, None,
                    "the bridge's plugin passes no channel to prove_from"
                );
                self.proofs_given.push((tx, a.proof.clone()));
                if let Some(why) = &self.prove_fails {
                    return fail(why);
                }
                let Ok((from_chain, seq)) = psio::from_pssz::<(String, u64)>(&a.proof) else {
                    return fail("those bytes are not a message with its proof");
                };
                if !self.channels.contains(&from_chain) && !self.endorsed.contains(&from_chain) {
                    return fail(RELAY_NO_CHANNEL);
                }
                if !self.incoming.contains_key(&(from_chain.clone(), seq)) {
                    return fail(NOT_READY);
                }
                let proof = self.proof_of(&from_chain, seq);
                let answer = relay_client_api::Proven {
                    state: said::READY.to_string(),
                    channel: proof.channel.to_vec(),
                    checkpoint: proof.checkpoint.as_ref().map(psio::to_pssz),
                    events: psio::to_pssz(&proof.events),
                    record: psio::to_pssz(&proof.record),
                };
                self.proven.insert(tx, proof);
                (OK, psio::to_pssz(&answer))
            }
            "export_proof" => {
                let a: c::export_proof = psio::from_pssz(&envelope.body).unwrap();
                let to_chain = logic::hex(&a.to_chain);
                self.exports_asked
                    .push((to_chain.clone(), a.seq, a.changes_known));
                (OK, psio::to_pssz(&given(&here(), a.seq)))
            }
            "void" => {
                let a: c::void = psio::from_pssz(&envelope.body).unwrap();
                let from_chain = logic::hex(&a.from_chain);
                self.voids_asked.push((from_chain.clone(), a.seq));
                (OK, Vec::new())
            }
            // What relay's plugin says of a chain: the name it has proven,
            // the chains here that use the same name, and the provider.
            "described" => {
                let a: c::described = psio::from_pssz(&envelope.body).unwrap();
                let from_chain = logic::hex(&a.from_chain);
                let channel = a.channel.as_deref().map(logic::hex);
                // THE CHANNEL IS NAMED, and it is the one this chain's
                // producers endorsed for that chain: never none.
                assert_eq!(
                    channel.clone(),
                    Some(channel_of(&from_chain)),
                    "the bridge's plugin names the endorsed channel"
                );
                assert!(
                    self.endorsed.contains(&from_chain),
                    "relay is asked only of a chain with an endorsed channel"
                );
                self.described_asked.push(from_chain.clone());
                match &self.describes {
                    Describes::NoSuchMethod => fail("no such method: described"),
                    Describes::Fails(why) => fail(why),
                    Describes::Says => {
                        let (name, name_time, same_name) =
                            self.names.get(&from_chain).cloned().unwrap_or_default();
                        let bytes = |hex: &String| logic::chain_id(hex).unwrap().to_vec();
                        let said = Described {
                            channel: bytes(&channel_of(&from_chain)),
                            chain: bytes(&from_chain),
                            name,
                            profile: Vec::new(),
                            name_time,
                            same_name: same_name.iter().map(bytes).collect(),
                            provider: self.providers.get(&from_chain).cloned().unwrap_or_default(),
                        };
                        (OK, psio::to_pssz(&said))
                    }
                }
            }
            // PROVES WHAT A CHAIN CALLS ITSELF on a channel: relay's own
            // transaction, which its plugin submits.
            "set_name" => {
                let a: c::set_name = psio::from_pssz(&envelope.body).unwrap();
                let from_chain = logic::hex(&a.from_chain);
                let channel = a.channel.as_deref().map(logic::hex);
                assert_eq!(
                    channel.clone(),
                    Some(channel_of(&from_chain)),
                    "the bridge's plugin names the endorsed channel"
                );
                self.names_asked.push(from_chain.clone());
                if let Some(why) = &self.name_fails {
                    return fail(why);
                }
                self.names.insert(
                    from_chain.clone(),
                    ("network".to_string(), 1_797_000_000, Vec::new()),
                );
                (OK, Vec::new())
            }
            // The provider of a chain, kept by relay's plugin for the
            // calling app's pages.
            "provider" => {
                let a: c::provider = psio::from_pssz(&envelope.body).unwrap();
                let chain = logic::hex(&a.chain);
                self.provider_asked
                    .push(("provider".to_string(), chain.clone(), String::new()));
                (
                    OK,
                    psio::to_pssz(&self.providers.get(&chain).cloned().unwrap_or_default()),
                )
            }
            "set_provider" => {
                let a: c::set_provider = psio::from_pssz(&envelope.body).unwrap();
                let chain = logic::hex(&a.chain);
                self.provider_asked.push((
                    "set_provider".to_string(),
                    chain.clone(),
                    a.root.clone(),
                ));
                if a.root.contains(' ') {
                    return fail(
                        "that is not a host: give the root host of a network that runs that chain",
                    );
                }
                match a.root.is_empty() {
                    true => self.providers.remove(&chain),
                    false => self.providers.insert(chain.clone(), a.root),
                };
                (OK, Vec::new())
            }
            // THE NETWORKS RELAY KNOWS, and whether it has a connection to the network at an address.
            "networks" => {
                let a: c::networks = psio::from_pssz(&envelope.body).unwrap();
                assert!(a.first <= 100, "at most a hundred are asked for at a time");
                (
                    OK,
                    psio::to_pssz(&relay_client_api::Networks {
                        rows: self.relay_networks.clone(),
                        more: false,
                    }),
                )
            }
            "logo" => {
                let a: c::logo = psio::from_pssz(&envelope.body).unwrap();
                self.relay_logo_asked.push(a.channel.clone());
                (
                    OK,
                    psio::to_pssz(&relay_client_api::Logo {
                        image: vec![0x89, 0x50, 0x4e, 0x47],
                        content_type: "image/png".to_string(),
                    }),
                )
            }
            "need" => {
                let a: c::need = psio::from_pssz(&envelope.body).unwrap();
                self.relay_asked.push((a.address.clone(), a.back.clone()));
                match self.relay_needs.get(&a.address) {
                    Some(Some(network)) => (OK, psio::to_pssz(network)),
                    _ => fail(&format!("needs-user: relay r1: There is no connection to {} yet. Relay can make one: it will ask you.", a.address)),
                }
            }
            other => panic!("the plugin asked the relay app for {other}"),
        }
    }

    /// A transfer is applied: into its receiver's deposit; a Lock of a
    /// token that has no wrapped form here makes one.
    fn arrives(&mut self, bytes: &[u8]) {
        let (token, units, receiver) = match payload::unpack(bytes).unwrap() {
            BridgePayload::Lock(lock) => {
                let home = logic::hex(&lock.token.home);
                let token = match self
                    .wrapped
                    .iter()
                    .find(|row| row.0 == home && row.1 == lock.token.token)
                {
                    Some(row) => row.2,
                    None => {
                        self.wrapped
                            .push((home, lock.token.token, self.next_wrapped));
                        self.next_wrapped
                    }
                };
                (token, lock.amount, lock.receiver)
            }
            BridgePayload::Return(ret) => (ret.token.token, ret.amount, ret.receiver),
        };
        if AccountNumber::new(receiver).to_string() == self.user {
            *self.deposits.entry(token).or_default() += units;
        }
    }

    /// A voided transfer of this chain is given back: into its sender's deposit.
    fn refunded(&mut self, bytes: &[u8]) {
        let (token, units, sender) = match payload::unpack(bytes).unwrap() {
            BridgePayload::Lock(lock) => (lock.token.token, lock.amount, lock.sender),
            BridgePayload::Return(ret) => {
                let home = logic::hex(&ret.token.home);
                (
                    self.wrapped
                        .iter()
                        .find(|row| row.0 == home && row.1 == ret.token.token)
                        .expect("a wrapped token here")
                        .2,
                    ret.amount,
                    ret.sender,
                )
            }
        };
        if sender.map(|sender| AccountNumber::new(sender).to_string()) == Some(self.user.clone()) {
            *self.deposits.entry(token).or_default() += units;
        }
    }

    /// The transaction the bridge's plugin has open when it asks another
    /// app's plugin: the one the broker names to that plugin
    /// (`tx_callers`). It asks with exactly one of its own open.
    #[track_caller]
    fn asked_into(&self) -> u64 {
        assert_eq!(
            self.open.len(),
            1,
            "the bridge asks another plugin with one transaction of its own open"
        );
        *self.open.keys().next().unwrap()
    }

    fn submit(&mut self, handle: u64) -> (&'static str, Vec<u8>) {
        let actions = self.open.remove(&handle).expect("an open transaction");
        let proven = self.proven.remove(&handle);
        // THE HOST'S RULE: a proof goes only in a transaction whose
        // actions are all the app's own. And relay's own actions are
        // never in a transaction of this plugin's.
        assert!(
            actions.iter().all(|a| a.service != account!("relay")),
            "nothing of relay's is in a transaction of this plugin's"
        );
        if proven.is_some() {
            assert!(
                actions.iter().all(|a| a.service == logic::BRIDGE_ACCOUNT),
                "a transaction that carries a proof has only the bridge's own actions: {:?}",
                actions
                    .iter()
                    .map(|a| format!("{}.{}", a.service, a.method))
                    .collect::<Vec<_>>()
            );
        }
        for action in actions
            .iter()
            .filter(|a| (a.service, a.method) == BRIDGE_RECEIVE)
        {
            // What the chain reads: the typed arguments, which must be
            // the channel, the claims and the record relay answered for
            // THIS transaction, and a body with the record's hash.
            let (channel, checkpoint, events, record, body): (
                Checksum256,
                Option<CheckpointClaim>,
                EventsClaim,
                Record,
                Vec<u8>,
            ) = psio::from_pssz(&action.data).expect("bridge.receive's arguments");
            let proven = proven
                .as_ref()
                .expect("bridge.receive is in a transaction relay proved into");
            assert_eq!(
                (&channel, &checkpoint, &events, &record),
                (
                    &proven.channel,
                    &proven.checkpoint,
                    &proven.events,
                    &proven.record
                ),
                "the claims and the record relay answered"
            );
            assert_eq!(
                sha256(&body),
                record.bodyHash,
                "the plugin checks the body before anything is signed"
            );
        }
        if !self.refusals.is_empty() {
            if let Some(why) = self.refusals.remove(0) {
                return (ERROR, psio::to_pssz(&why));
            }
        }
        // What the chain does with it, as far as the plugin reads it back.
        for action in actions
            .iter()
            .filter(|a| a.service == logic::BRIDGE_ACCOUNT)
        {
            match action.method {
                RECEIVE => {
                    let (_, _, _, record, body): (
                        Checksum256,
                        Option<CheckpointClaim>,
                        EventsClaim,
                        Record,
                        Vec<u8>,
                    ) = psio::from_pssz(&action.data).unwrap();
                    let from = logic::hex(&record.fromChain[..]);
                    // The bridge's `receive` declares the endorsed channel
                    // for that chain to relay before it accepts.
                    if !self.channels.contains(&from) {
                        self.channels.push(from.clone());
                    }
                    let incoming = self
                        .incoming
                        .get_mut(&(from.clone(), record.seq))
                        .expect("a record relay knows");
                    // Processed already: the bridge answers false, and nothing is done.
                    if std::mem::replace(&mut incoming.received, true) {
                        continue;
                    }
                    if record.fromService == account("relay") {
                        let voided = payload::unpack_voided(&body).expect("a notice's body");
                        if !self
                            .voids
                            .iter()
                            .any(|row| row.channel == channel_of(&from) && row.seq == voided.seq)
                        {
                            self.voids.push(VoidRow {
                                channel: channel_of(&from),
                                seq: voided.seq,
                                body_hash: voided.bodyHash,
                                refunded: false,
                            });
                        }
                    } else {
                        self.arrives(&body);
                    }
                }
                REFUND => {
                    let (channel, seq, body): (Checksum256, u64, Vec<u8>) =
                        psio::from_pssz(&action.data).expect("bridge.refund's arguments");
                    let at = self
                        .voids
                        .iter()
                        .position(|row| row.channel == logic::hex(&channel[..]) && row.seq == seq)
                        .expect("the plugin asks a refund only of what was voided");
                    assert_eq!(
                        sha256(&body),
                        self.voids[at].body_hash,
                        "the body the notice named"
                    );
                    if !std::mem::replace(&mut self.voids[at].refunded, true) {
                        self.refunded(&body);
                    }
                }
                // (The plugin has no need of `bridge.listen`: the bridge's
                // `receive` declares its channel itself.)
                LISTEN => panic!("the plugin added bridge.listen"),
                OPEN | SEND => {}
                other => panic!("the plugin added bridge.{other}"),
            }
        }
        // (After the bridge's part: a take in the same transaction takes what was just given back.)
        // (A TAKE: the wallet's transfer alone, out of what the bridge holds. A send's transfer comes with the bridge's `send`.)
        if actions
            .iter()
            .any(|a| (a.service, a.method) == TOKENS_TRANSFER)
            && !actions.iter().any(|a| a.service == logic::BRIDGE_ACCOUNT)
        {
            self.deposits.clear();
        }
        self.applied.push(actions);
        self.carried_proof.push(proven.is_some());
        (
            OK,
            psio::to_pssz(&Applied {
                id: Some(tx_id(self.applied.len())),
                block: None,
                answers: None,
            }),
        )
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
                if envelope.to == VIEWS {
                    self.events.push(envelope.method.clone());
                }
                if envelope.in_reply_to.is_some() || envelope.request == 0 {
                    continue;
                }
                let (method, body) = match envelope.to.as_str() {
                    "tokens" => self.wallet(&envelope),
                    "relay" => self.carry(&envelope),
                    HOST => match envelope.method.as_str() {
                        "table_get" => {
                            let a: args::table_get = psio::from_pssz(&envelope.body).unwrap();
                            // (What this device keeps cannot be read,
                            // where a test says so.)
                            match &self.gets_fail {
                                Some(why) => (ERROR, psio::to_pssz(why)),
                                None => (
                                    OK,
                                    psio::to_pssz(&self.store.get(&a.table, &a.key).unwrap()),
                                ),
                            }
                        }
                        "table_scan" => {
                            let a: args::table_scan = psio::from_pssz(&envelope.body).unwrap();
                            (
                                OK,
                                psio::to_pssz(&self.store.scan(&a.table, &a.page).unwrap()),
                            )
                        }
                        "table_apply" => {
                            let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
                            // (Nor written, where a test says so.)
                            match &self.writes_fail {
                                Some(why) => (ERROR, psio::to_pssz(why)),
                                None => (OK, psio::to_pssz(&self.store.apply(&a.writes).unwrap())),
                            }
                        }
                        "query" => {
                            let a: args::query = psio::from_pssz(&envelope.body).unwrap();
                            let query = String::from_utf8(a.request.body).unwrap();
                            (OK, psio::to_pssz(&self.answer_query(&query).into_bytes()))
                        }
                        // A HOST OUTSIDE THE NETWORK: what this test says that host answers, or that it is not on the user's list.
                        "outside" => {
                            let a: args::outside = psio::from_pssz(&envelope.body).unwrap();
                            self.outside_asked.push((
                                a.host.clone(),
                                a.request.method.clone(),
                                a.request.path.clone(),
                                String::from_utf8_lossy(&a.request.body).to_string(),
                            ));
                            match self.outside.get(&a.host) {
                                Some(body) => (OK, psio::to_pssz(&psibase_client_plugin::host::OutsideResponse { status: 200, content_type: "application/json".to_string(), body: body.clone().into_bytes() })),
                                None => (ERROR, psio::to_pssz(&format!("not-allowed: bridge may not contact {}: it is not on your list of outside hosts", a.host))),
                            }
                        }
                        "tx_open" => {
                            self.next += 1;
                            self.open.insert(self.next, Vec::new());
                            (OK, psio::to_pssz(&self.next))
                        }
                        "tx_add" => {
                            // The broker's rule: a plugin adds its own service's actions
                            // (an action that names a service is that service's).
                            let a: args::tx_add = psio::from_pssz(&envelope.body).unwrap();
                            let ours = a.actions.into_iter().map(|action| Act {
                                service: action.service.unwrap_or(logic::BRIDGE_ACCOUNT),
                                method: action.method,
                                data: action.data,
                            });
                            self.open
                                .get_mut(&a.handle)
                                .expect("an open transaction")
                                .extend(ours);
                            (OK, Vec::new())
                        }
                        "tx_submit" => {
                            let a: args::tx_submit = psio::from_pssz(&envelope.body).unwrap();
                            self.submit(a.handle)
                        }
                        "tx_drop" => {
                            // Forgotten: nothing of it is signed, and
                            // what relay proved into it goes with it.
                            let a: args::tx_drop = psio::from_pssz(&envelope.body).unwrap();
                            self.open
                                .remove(&a.handle)
                                .expect("an open transaction is dropped");
                            self.proven.remove(&a.handle);
                            self.dropped += 1;
                            (OK, Vec::new())
                        }
                        other => panic!("the plugin asked the host for {other}"),
                    },
                    other => panic!("the plugin sent a request to {other}"),
                };
                broker::reply(plugin, envelope.request, method, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    fn call_on(
        &mut self,
        origin: &str,
        from: &str,
        method: &str,
        body: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
        self.next += 1;
        let request = self.next;
        let envelope = Envelope {
            instance: rt::instance(),
            request,
            from: from.to_string(),
            origin: Some(origin.to_string()),
            method: method.to_string(),
            body,
            ..Envelope::default()
        };
        rt::deliver(envelope, plugin);
        let reply = self.serve(Some(request)).expect("an answer");
        if reply.method == OK {
            Ok(reply.body)
        } else {
            Err(psio::from_pssz::<String>(&reply.body).unwrap())
        }
    }

    /// A request of the bridge's own view.
    fn view(&mut self, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.call_on("bridge", VIEW, method, body)
    }

    fn send(
        &mut self,
        token: &str,
        amount: &str,
        to: &str,
        receiver: &str,
        days: u16,
    ) -> Result<SendReceipt, String> {
        self.send_from(token, amount, to, receiver, days, PaidFrom::default())
    }

    fn send_from(
        &mut self,
        token: &str,
        amount: &str,
        to: &str,
        receiver: &str,
        days: u16,
        from: PaidFrom,
    ) -> Result<SendReceipt, String> {
        self.paid_from = match from.trustee.as_str() {
            "" => tokens_client_api::Address::default(),
            trustee => tokens_client_api::Address {
                trustee: trustee.to_string(),
                beneficiary: self.user.clone(),
                kind: from.kind,
                tag: from.tag,
                name: String::new(),
            },
        };
        let body = psio::to_pssz(&(
            token.to_string(),
            amount.to_string(),
            to.to_string(),
            receiver.to_string(),
            days,
            from,
        ));
        self.view("send", body)
            .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }

    fn sent(&mut self) -> Vec<Progress> {
        let page = self.sent_page(Page::first(20));
        page.edges.into_iter().map(|e| e.node).collect()
    }

    /// One page of what was sent, as the plugin answers it.
    fn sent_page(&mut self, page: Page) -> Connection<Progress> {
        psio::from_pssz(&self.view("sent", psio::to_pssz(&(page,))).unwrap()).unwrap()
    }

    fn status(&mut self, to: &str, seq: u64) -> Result<Progress, String> {
        self.view("status", psio::to_pssz(&(to.to_string(), seq)))
            .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }

    fn take_back(&mut self, to: &str, seq: u64) -> Result<Receipt, String> {
        self.view("take_back", psio::to_pssz(&(to.to_string(), seq)))
            .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }

    /// `body`: as a link carries it; empty: not given.
    fn transfer(&mut self, from: &str, seq: u64, body: &str) -> Result<Waiting, String> {
        self.view(
            "transfer",
            psio::to_pssz(&(from.to_string(), seq, body.to_string())),
        )
        .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }

    fn add_link(&mut self, from: &str, seq: u64, body: &str) -> Result<Waiting, String> {
        self.view(
            "add_link",
            psio::to_pssz(&(from.to_string(), seq, body.to_string())),
        )
        .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }

    fn waiting(&mut self) -> Vec<Waiting> {
        let page: Connection<Waiting> = psio::from_pssz(
            &self
                .view("waiting", psio::to_pssz(&(Page::first(100),)))
                .unwrap(),
        )
        .unwrap();
        page.edges.into_iter().map(|e| e.node).collect()
    }

    fn receive_given(
        &mut self,
        from: &str,
        seq: u64,
        body: &str,
        proof: &[u8],
    ) -> Result<Received, String> {
        self.view(
            "receive_given",
            psio::to_pssz(&(from.to_string(), seq, body.to_string(), proof.to_vec())),
        )
        .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }

    fn receive(&mut self, from: &str, seq: u64, body: &str) -> Result<Received, String> {
        self.view(
            "receive",
            psio::to_pssz(&(from.to_string(), seq, body.to_string())),
        )
        .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }

    fn void(&mut self, from: &str, seq: u64) -> Result<(), String> {
        self.view("void", psio::to_pssz(&(from.to_string(), seq)))
            .map(drop)
    }

    /// The provider of a chain, as the bridge's own view asks and sets it.
    fn provider(&mut self, chain: &str) -> Result<String, String> {
        self.view("provider", psio::to_pssz(&(chain.to_string(),)))
            .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }

    fn set_provider(&mut self, chain: &str, root: &str) -> Result<(), String> {
        self.view(
            "set_provider",
            psio::to_pssz(&(chain.to_string(), root.to_string())),
        )
        .map(drop)
    }

    /// Another chain as it is shown: one, and those this device knows.
    fn chain(&mut self, chain: &str) -> Result<ChainSeen, String> {
        self.view("chain", psio::to_pssz(&(chain.to_string(),)))
            .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }

    fn chains(&mut self) -> Result<Vec<ChainSeen>, String> {
        self.view("chains", psio::to_pssz(&()))
            .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }

    /// The tokens the signed-in account can send, as the bridge's own view asks.
    fn sendable(&mut self) -> Result<Vec<Sendable>, String> {
        self.view("sendable", psio::to_pssz(&()))
            .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }

    fn ask_balances(&mut self) -> Result<String, String> {
        self.view("ask_balances", psio::to_pssz(&()))
            .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }

    /// What is in the deposit: the first page of it.
    fn deposits(&mut self) -> Vec<Deposit> {
        let page = self.deposits_page(Page::first(100)).unwrap();
        page.edges.into_iter().map(|e| e.node).collect()
    }

    fn deposits_page(&mut self, page: Page) -> Result<Connection<Deposit>, String> {
        self.view("deposits", psio::to_pssz(&(page,)))
            .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }

    fn take(&mut self, token: u32) -> Result<Receipt, String> {
        self.view("take", psio::to_pssz(&(token,)))
            .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }

    /// The first page of the wrapped tokens, and what is locked.
    fn holdings(&mut self) -> Holdings {
        self.holdings_page(Page::first(100)).unwrap()
    }

    fn holdings_page(&mut self, page: Page) -> Result<Holdings, String> {
        self.view("holdings", psio::to_pssz(&(page,)))
            .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }

    /// THE BODY THE BRIDGE'S SERVICE GIVES a transfer the signed-in
    /// account sends: a Lock of a token of this chain, a Return of a
    /// wrapped one.
    fn body_of_send(&self, id: u32, units: u64, receiver: &str) -> Vec<u8> {
        match self.wrapped.iter().find(|row| row.2 == id) {
            None => lock(0xaa, id, units, receiver, &self.user),
            Some(row) => payload::pack(&BridgePayload::Return(Return {
                token: TokenRef {
                    home: logic::chain_id(&row.0).unwrap(),
                    token: row.1,
                },
                amount: units,
                receiver: account(receiver).value,
                sender: Some(account(&self.user).value),
            }))
            .unwrap(),
        }
    }

    /// A send that is applied: the service's `sent` event of it, with its
    /// body, follows.
    fn sends(
        &mut self,
        token: &str,
        id: u32,
        amount: &str,
        units: u64,
        to: &str,
        receiver: &str,
        days: u16,
    ) -> SendReceipt {
        self.tries(token, id, amount, units, to, receiver, days)
            .unwrap()
    }

    /// The same, with what the plugin answers: a send the chain applies,
    /// which the plugin may still answer with a refusal.
    fn tries(
        &mut self,
        token: &str,
        id: u32,
        amount: &str,
        units: u64,
        to: &str,
        receiver: &str,
        days: u16,
    ) -> Result<SendReceipt, String> {
        let seq = self
            .sent_events
            .iter()
            .filter(|event| event.to == to)
            .count() as u64;
        let locked = !self.wrapped.iter().any(|row| row.2 == id);
        let body = self.body_of_send(id, units, receiver);
        self.sent_events.push(SentEvent {
            seq,
            to: to.to_string(),
            token: id,
            units,
            receiver: receiver.to_string(),
            locked,
            body,
        });
        self.send(token, amount, to, receiver, days)
    }

    /// What the actions of each transaction applied are called.
    fn called(&self) -> Vec<Vec<Called>> {
        self.applied
            .iter()
            .map(|actions| actions.iter().map(|a| (a.service, a.method)).collect())
            .collect()
    }

    /// The same by their names, for a person who reads a failure.
    fn names(&self) -> Vec<Vec<String>> {
        self.applied
            .iter()
            .map(|actions| {
                actions
                    .iter()
                    .map(|a| format!("{}.{}", a.service, a.method))
                    .collect()
            })
            .collect()
    }

    /// Nothing was signed.
    #[track_caller]
    fn nothing_signed(&self) {
        assert!(
            self.applied.is_empty(),
            "something was signed: {:?}",
            self.names()
        );
    }

    /// `receive` is refused with these words; nothing more was signed;
    /// and NO OPENED TRANSACTION IS LEFT, nor a proof without one.
    #[track_caller]
    fn no_receive(&mut self, from: &str, seq: u64, body: &str, words: &str) {
        let before = self.applied.len();
        assert_eq!(self.receive(from, seq, body), Err(words.to_string()));
        assert_eq!(
            self.applied.len(),
            before,
            "a refused receive signed something: {:?}",
            self.names()
        );
        assert!(
            self.open.is_empty() && self.proven.is_empty(),
            "a refused receive left a transaction open"
        );
    }
}

/// THE PLAYED SERVICE'S BOUNDS, as the bridge's query service has them
/// (its `MAX_PAGE`, `MAX_WRAPPED` and `MAX_SCAN`): the most rows of a
/// page of deposits, the most wrapped tokens of one answer, and the most
/// tokens one page of deposits asks about. The service is played here, not
/// run: a test below holds each figure to the service's own source.
const PLAYED_MAX_PAGE: usize = 100;
const PLAYED_MAX_WRAPPED: usize = 101;
const PLAYED_MAX_SCAN: usize = 400;

/// How many rows a played field gives at most for the `first` it was
/// asked with, by the service's rule (its `rows_asked`): its most where
/// none or more is named, one where 0 is.
fn played_rows(first: Option<usize>, most: usize) -> usize {
    first.map_or(most, |n| n.clamp(1, most))
}

/// A paged field's `first` and `after`, read out of its arguments.
fn page_asked(arguments: &str) -> (Option<usize>, Option<u32>) {
    let number = |name: &str| {
        arguments.split_once(name).map(|(_, rest)| {
            rest.split(|c: char| !c.is_ascii_digit())
                .next()
                .unwrap()
                .to_string()
        })
    };
    (
        number("first: ").map(|text| text.parse().unwrap()),
        number("after: ").map(|text| text.parse().unwrap()),
    )
}

const NOT_YET: &str = "That transfer cannot be taken back yet: it has not been voided on the other chain, or this chain has not been told. Until it expires it can still be received there.";

/// The body a link carries: what follows `&body=`.
fn body_in(link: &str) -> Vec<u8> {
    logic::body_of(link.split_once("&body=").expect("a link has a body").1)
        .expect("a link's body is read back")
}

// ---- send ----

#[test]
fn a_token_never_sent_before_is_opened_deposited_and_sent_in_one_transaction_and_the_link_carries_the_body(
) {
    let mut host = Host::start();
    let receipt = host.sends("cfe", 7, "10", 1000, &there(), "bob", 7);
    // ONE transaction, and exactly the list the chain tests push.
    let expected = logic::send_actions(
        account("alice"),
        7,
        1000,
        &[0xbb; 32],
        account("bob"),
        7,
        false,
    );
    assert_eq!(host.applied, vec![expected]);
    assert_eq!(host.called(), [[BRIDGE_OPEN, TOKENS_TRANSFER, BRIDGE_SEND]]);
    assert_eq!(receipt.seq, Some(0));
    assert_eq!(
        receipt.text,
        "10.00 cfe is held here. bob receives the same amount on the other network, which can be sent back at any time. It is on its way, as number 0, and can be received there for 7 days. Keep the link: it is what the transfer is received with."
    );
    assert_eq!(host.events, ["transfers_changed"]);

    // THE LINK CARRIES THE BODY: the bytes of the service's `sent` event.
    let body = host.sent_events[0].body.clone();
    assert_eq!(
        receipt.link,
        format!("/receive?from={}&n=0&body={}", here(), text(&body))
    );
    assert_eq!(body_in(&receipt.link), body);
    assert_eq!(
        payload::unpack(&body_in(&receipt.link)),
        payload::unpack(&lock(0xaa, 7, 1000, "bob", "alice"))
    );
    assert!(
        receipt.link["/receive?".len()..]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "=&-_".contains(c)),
        "nothing in the link needs escaping: {}",
        receipt.link
    );

    // It is kept on this device WITH ITS BODY, and shown with what this
    // chain's relay says: sent.
    let sent = host.sent();
    assert_eq!(sent.len(), 1);
    let row = &sent[0];
    assert_eq!(
        (
            row.to_chain.clone(),
            row.seq,
            row.token,
            row.token_name.as_str(),
            row.amount.as_str(),
            row.units,
            row.receiver.as_str(),
            row.locked
        ),
        (there(), 0, 7, "cfe", "10.00", 1000, "bob", true)
    );
    assert_eq!(
        (
            row.state.as_str(),
            row.problem.as_str(),
            row.link.as_str(),
            row.has_body
        ),
        (state::SENT, "", receipt.link.as_str(), true)
    );
    // THE RECEIPT NAMES THE TRANSFER AS ITS ROW DOES: by the chain it
    // went to and its number there.
    assert_eq!(
        (receipt.to_chain.as_str(), receipt.seq),
        (row.to_chain.as_str(), Some(row.seq))
    );
}

#[test]
fn a_token_sent_before_is_not_opened_again_and_a_second_send_gets_the_next_number() {
    let mut host = Host::start();
    host.opened.push(7);
    let first = host.sends("#7", 7, "2.5", 250, &there(), "bob", 1);
    let second = host.sends("7", 7, "2.5", 250, &there(), "bob", 22);
    assert_eq!(
        host.applied,
        vec![
            logic::send_actions(
                account("alice"),
                7,
                250,
                &[0xbb; 32],
                account("bob"),
                1,
                true
            ),
            logic::send_actions(
                account("alice"),
                7,
                250,
                &[0xbb; 32],
                account("bob"),
                22,
                true
            )
        ]
    );
    assert_eq!(
        host.called(),
        [
            [TOKENS_TRANSFER, BRIDGE_SEND],
            [TOKENS_TRANSFER, BRIDGE_SEND]
        ]
    );
    // The same token, amount, chain and receiver twice: each is its own transfer.
    assert_eq!((first.seq, second.seq), (Some(0), Some(1)));
    assert_eq!(host.sent().len(), 2);
    // One day is said as one day.
    assert!(first.text.ends_with("It is on its way, as number 0, and can be received there for 1 day. Keep the link: it is what the transfer is received with."), "{}", first.text);
    assert!(
        second
            .text
            .contains("as number 1, and can be received there for 22 days."),
        "{}",
        second.text
    );
}

#[test]
fn a_wrapped_token_is_sent_home_without_opening_and_the_words_say_so() {
    let mut host = Host::start();
    host.wrapped.push((there(), 3, 12));
    let receipt = host.sends("12", 12, "4", 400, &there(), "carol", 7);
    assert_eq!(
        host.applied,
        vec![logic::send_actions(
            account("alice"),
            12,
            400,
            &[0xbb; 32],
            account("carol"),
            7,
            true
        )]
    );
    assert_eq!(
        receipt.text,
        "4.00 #12 is on its way home. carol receives 4.00 of the original on its home network. It is on its way, as number 0, and can be received there for 7 days. Keep the link: it is what the transfer is received with."
    );
    assert_eq!(body_in(&receipt.link), ret(0xbb, 3, 400, "carol", "alice"));
    let sent = host.sent();
    assert_eq!(
        (
            sent[0].locked,
            sent[0].token_name.as_str(),
            sent[0].has_body
        ),
        (false, "#12", true)
    );
}

#[test]
fn send_refuses_before_anything_is_signed_what_the_service_would_refuse() {
    let mut host = Host::start();
    host.wrapped.push((there(), 3, 12));
    host.endorsed = vec![there()];
    let unknown = chain(0xdd);
    let days = "a transfer is given 1 to 22 days to be received";
    let cases: Vec<(&str, &str, String, &str, u16, &str)> = vec![
        ("12", "1", third(), "bob", 7, "this chain's producers have endorsed no channel to that chain, and bridge uses no other"),
        ("cfe", "0", there(), "bob", 7, "amount must be more than zero"),
        ("cfe", "0.00", there(), "bob", 7, "amount must be more than zero"),
        ("cfe", " ", there(), "bob", 7, "say how much to send"),
        ("", "1", there(), "bob", 7, "name the token to send"),
        ("cfe", "1", here(), "bob", 7, "that is this chain: name another chain"),
        ("cfe", "1", there(), "", 7, "name the account that is to receive"),
        ("cfe", "1", there(), "Not An Account!", 7, "name the account that is to receive"),
        ("cfe", "1", unknown, "bob", 7, "this chain's producers have endorsed no channel to that chain, and bridge uses no other"),
        ("9", "1", there(), "bob", 7, "only a token its issuer can no longer take back (unrecallable) can be sent to another chain"),
        ("cnc", "1", there(), "bob", 7, "only a token its issuer can no longer cancel (uncancellable) can be sent to another chain"),
        ("cfe", "1", there(), "bob", 0, days),
        ("cfe", "1", there(), "bob", 23, days),
        ("cfe", "1", there(), "bob", 30, days),
        ("nope", "1", there(), "bob", 7, "there is no token nope"),
        ("cfe", "1", "bbbb".to_string(), "bob", 7, NOT_AN_ID),
        ("cfe", "ten", there(), "bob", 7, "“ten” is not an amount"),
    ];
    for (token, amount, to, receiver, days, words) in cases {
        assert_eq!(
            host.send(token, amount, &to, receiver, days),
            Err(words.to_string()),
            "{token} {amount} {receiver} {days}"
        );
    }
    // The wrapped token, to a chain that IS endorsed and is not its home.
    host.endorsed.push(third());
    assert_eq!(
        host.send("12", "1", &third(), "bob", 7),
        Err("a wrapped token can be sent only to its home chain".to_string())
    );
    assert!(
        host.applied.is_empty() && host.open.is_empty(),
        "nothing was signed, and no transaction was opened"
    );
    assert!(host.sent().is_empty());
}

#[test]
fn a_refusal_of_the_chain_is_said_in_the_services_own_words() {
    let mut host = Host::start();
    host.refusals = vec![Some("chain: insufficient balance".to_string())];
    assert_eq!(
        host.send("cfe", "10", &there(), "bob", 7),
        Err("chain: insufficient balance".to_string())
    );
    assert!(
        host.sent().is_empty(),
        "nothing is kept of a transfer that was not sent"
    );
    // The user says no to the transaction.
    host.refusals = vec![Some(
        "declined: you did not approve the transaction".to_string(),
    )];
    assert_eq!(
        host.send("cfe", "10", &there(), "bob", 7),
        Err("declined: you did not approve the transaction".to_string())
    );
    host.nothing_signed();
}

#[test]
fn a_send_whose_number_cannot_be_read_yet_says_so() {
    let mut host = Host::start();
    // Applied, and the service's event of it is not in the history yet.
    let receipt = host.send("cfe", "10", &there(), "bob", 7).unwrap();
    assert_eq!(receipt.seq, None);
    assert_eq!(receipt.to_chain, there());
    assert!(receipt.link.is_empty());
    assert!(receipt.text.ends_with("which can be sent back at any time. It is on its way; its number could not be read yet. This device could not keep it in its list of what you sent, so it is not shown there."), "{}", receipt.text);
    assert_eq!(host.applied.len(), 1);
    assert!(
        host.sent().is_empty(),
        "without its number and its body nothing is kept of it on this device"
    );
}

/// WHAT WAS SENT IS LISTED THE NEWEST FIRST, by when this device sent
/// it, a page at a time. It is kept by chain and number, and that is no
/// order of time across two chains: the list is not read in that order,
/// and no page reads the whole of it.
#[test]
fn what_was_sent_is_listed_the_newest_first_a_page_at_a_time() {
    let at: u64 = 1_797_000_000;
    let mut host = Host::start();
    host.endorsed.push(third());
    // Four transfers, each a minute after the one before: to the one
    // chain, to the other, and to the first again, twice in one second.
    broker::set_now(at * 1000);
    host.sends("cfe", 7, "10", 1000, &there(), "bob", 7);
    broker::set_now((at + 60) * 1000);
    host.sends("cfe", 7, "10", 1000, &third(), "bob", 7);
    broker::set_now((at + 120) * 1000);
    host.sends("cfe", 7, "10", 1000, &there(), "bob", 7);
    host.sends("cfe", 7, "10", 1000, &there(), "bob", 7);
    let named = |page: &Connection<Progress>| -> Vec<(String, u64)> {
        page.edges
            .iter()
            .map(|edge| (edge.node.to_chain.clone(), edge.node.seq))
            .collect()
    };
    // The first page: the newest two. More follow, none come before.
    let first = host.sent_page(Page::first(2));
    assert_eq!(named(&first), [(there(), 2), (there(), 1)]);
    assert_eq!(
        (
            first.page_info.has_next_page,
            first.page_info.has_previous_page
        ),
        (true, false)
    );
    // The page after it: the older two, and the list ends.
    let next = host.sent_page(Page::after(2, first.page_info.end_cursor.clone()));
    assert_eq!(named(&next), [(third(), 0), (there(), 0)]);
    assert_eq!(
        (
            next.page_info.has_next_page,
            next.page_info.has_previous_page
        ),
        (false, true)
    );
    // From the other end: the oldest, and what is newer than it. (A
    // page is in the list's order whichever end it is asked from.)
    let last = host.sent_page(Page::last(1));
    assert_eq!(named(&last), [(there(), 0)]);
    assert_eq!(
        (
            last.page_info.has_next_page,
            last.page_info.has_previous_page
        ),
        (false, true)
    );
    let before = host.sent_page(Page::before(2, last.page_info.start_cursor.clone()));
    assert_eq!(named(&before), [(there(), 1), (third(), 0)]);
    // A transfer is still found by its chain and number, and marked as
    // arrived in its place.
    assert_eq!(host.status(&third(), 0).unwrap().seq, 0);
    host.view("arrived", psio::to_pssz(&(there(), 0u64, String::new())))
        .unwrap();
    let all: Vec<(u64, bool)> = host
        .sent()
        .iter()
        .map(|row| (row.seq, row.arrived))
        .collect();
    assert_eq!(all, [(2, false), (1, false), (0, false), (0, true)]);
}

/// A CURSOR IS WHAT AN EARLIER ANSWER HANDED OUT: the hex of a row's
/// key. Anything else handed to a list this device keeps names no place
/// in it, and is refused in this plugin's words: no text at all, text
/// that is no key's hex, and a key longer than a table takes (1024
/// bytes; the keys this plugin writes are far shorter).
#[test]
fn what_is_no_cursor_of_a_list_this_device_keeps_is_refused_in_words() {
    let mut host = Host::start();
    host.sends("cfe", 7, "10", 1000, &there(), "bob", 7);
    host.sends("cfe", 7, "10", 1000, &there(), "bob", 7);
    let too_long = "ab".repeat(1025);
    for cursor in ["", "zz", "0", "AB", too_long.as_str()] {
        for (list, page) in [
            ("sent", Page::after(2, cursor)),
            ("sent", Page::before(2, cursor)),
            ("waiting", Page::after(2, cursor)),
            ("waiting", Page::before(2, cursor)),
        ] {
            assert_eq!(
                host.view(list, psio::to_pssz(&(page,))),
                Err("not a cursor of this list".to_string()),
                "{list}, the cursor “{}”",
                &cursor[..cursor.len().min(8)]
            );
        }
    }
    // A key of the most bytes a table takes is a cursor. This one
    // stands before the newest: nothing comes before it, and the list
    // follows it.
    let longest = "ff".repeat(1024);
    assert!(host
        .sent_page(Page::before(2, longest.clone()))
        .edges
        .is_empty());
    assert_eq!(host.sent_page(Page::after(2, longest)).edges.len(), 2);
    // And what an answer handed out is taken: the older of the two.
    let first = host.sent_page(Page::first(1));
    let next = host.sent_page(Page::after(1, first.page_info.end_cursor.clone()));
    assert_eq!(
        (first.edges[0].node.seq, next.edges[0].node.seq),
        (1, 0),
        "the newest, then the one before it"
    );
}

/// ONCE THE TRANSACTION IS APPLIED THE ANSWER IS NEVER A REFUSAL. A
/// person told that a send was refused sends again, and the first
/// transfer is on its way all the same. Where this device cannot keep
/// the transfer, the receipt comes back with its number and its link,
/// and says in a sentence what could not be done.
#[test]
fn a_send_that_was_applied_is_not_refused_where_this_device_cannot_keep_it() {
    const NOT_KEPT: &str =
        " This device could not keep it in its list of what you sent, so it is not shown there.";
    let mut host = Host::start();
    // What this device keeps cannot be written.
    host.writes_fail = Some("the store is full".to_string());
    let answer = host.tries("cfe", 7, "10", 1000, &there(), "bob", 7);
    assert_eq!(host.applied.len(), 1, "it was sent");
    let receipt = answer.expect("a send that was applied is not answered with a refusal");
    let body = host.sent_events[0].body.clone();
    assert_eq!(
        (receipt.to_chain.clone(), receipt.seq, receipt.link.clone()),
        (
            there(),
            Some(0),
            format!("/receive?from={}&n=0&body={}", here(), text(&body))
        )
    );
    assert_eq!(
        receipt.text,
        format!("10.00 cfe is held here. bob receives the same amount on the other network, which can be sent back at any time. It is on its way, as number 0, and can be received there for 7 days. Keep the link: it is what the transfer is received with.{NOT_KEPT}")
    );
    // (The views are told that something changed, as after any send.)
    assert_eq!(host.events, ["transfers_changed"]);
    host.writes_fail = None;
    assert!(
        host.sent().is_empty(),
        "it was not kept, as the receipt says"
    );

    // What this device keeps cannot be READ: whether a like transfer
    // is kept here already cannot be told, so neither can this one's
    // number. Sent all the same, and said so.
    host.gets_fail = Some("the store cannot be read".to_string());
    let answer = host.tries("cfe", 7, "10", 1000, &there(), "bob", 7);
    assert_eq!(host.applied.len(), 2, "it was sent");
    let receipt = answer.expect("a send that was applied is not answered with a refusal");
    assert_eq!((receipt.seq, receipt.link.as_str()), (None, ""));
    assert!(receipt.text.ends_with("which can be sent back at any time. It is on its way; its number could not be read yet. This device could not keep it in its list of what you sent, so it is not shown there."), "{}", receipt.text);
    host.gets_fail = None;
    assert!(host.sent().is_empty());
}

// ---- the body as a link carries it ----

#[test]
fn a_body_goes_into_a_link_and_comes_back_whatever_its_length() {
    for length in 0..=70usize {
        let body: Vec<u8> = (0..length)
            .map(|i| (i * 37 + length * 11 + 200) as u8)
            .collect();
        let written = logic::body_text(&body);
        // No padding, and only letters, digits, `-` and `_`.
        assert_eq!(written.len(), (length * 4).div_ceil(3), "length {length}");
        assert!(
            written
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'),
            "{written}"
        );
        assert_eq!(
            logic::body_of(&written),
            Some(body.clone()),
            "length {length}"
        );
        // White space around it (a link copied with a space) is nothing.
        assert_eq!(logic::body_of(&format!(" {written}\n")), Some(body));
    }
    assert_eq!(
        logic::body_text(&[0xfb, 0xff]),
        "-_8",
        "the alphabet a link needs no escaping for"
    );
    assert_eq!(logic::body_of("-_8"), Some(vec![0xfb, 0xff]));
    // The real bodies.
    for body in [
        lock(0xaa, 7, 1000, "bob", "alice"),
        ret(0xbb, 3, 400, "carol", "alice"),
        logic::notice_body(42, b"x"),
    ] {
        assert_eq!(logic::body_of(&logic::body_text(&body)), Some(body));
    }
}

#[test]
fn text_that_is_not_a_body_is_not_read_as_one() {
    // A character outside the alphabet: the padding and the two
    // characters of the other base64; a space within.
    for bad in ["ab+d", "ab/d", "QQ==", "QUI=", "ab d", "abc\u{e9}"] {
        assert_eq!(logic::body_of(bad), None, "{bad}");
    }
    // A length no bytes give: one more than a multiple of four.
    for bad in ["A", "AAAAA", "AAAAAAAAA"] {
        assert_eq!(logic::body_of(bad), None, "{bad}");
    }
    // What is left over in the last character must be nothing: "AQ" is
    // one byte (1); "AR" would be the same byte with a bit left over.
    assert_eq!(logic::body_of("AQ"), Some(vec![1]));
    assert_eq!(logic::body_of("AR"), None);
    assert_eq!(logic::body_of("AAE"), Some(vec![0, 1]));
    assert_eq!(logic::body_of("AAF"), None);
    // Longer than a body can be.
    assert_eq!(logic::body_of(&"A".repeat(2800)), Some(vec![0; 2100]));
    assert_eq!(logic::body_of(&"A".repeat(2804)), None);

    // And what a person pasted that is not a body is refused in words.
    let mut host = Host::start_as("bob");
    for call in ["transfer", "add_link", "receive"] {
        assert_eq!(
            host.view(
                call,
                psio::to_pssz(&(there(), 0u64, "not a body!".to_string()))
            ),
            Err("that is not a transfer's body: copy the whole link".to_string()),
            "{call}"
        );
    }
    host.nothing_signed();
}

// ---- the app's own views, signed in ----

#[test]
fn commands_are_the_apps_own_views_and_need_somebody_signed_in() {
    let mut host = Host::start();
    let send = psio::to_pssz(&(
        "cfe".to_string(),
        "1".to_string(),
        there(),
        "bob".to_string(),
        7u16,
        PaidFrom::default(),
    ));
    let named = psio::to_pssz(&(there(), 0u64));
    let with_body = psio::to_pssz(&(there(), 0u64, String::new()));
    // Another app's plugin, and another app's view.
    let not_ours = Err("this is for the Bridge app's own view".to_string());
    assert_eq!(host.call_on("shop", "shop", "send", send.clone()), not_ours);
    assert_eq!(
        host.call_on("shop", "shop/view", "take", psio::to_pssz(&(7u32,))),
        not_ours
    );
    assert_eq!(
        host.call_on("shop", "shop", "receive", with_body.clone()),
        not_ours
    );
    assert_eq!(
        host.call_on("shop", "shop/view", "take_back", named.clone()),
        not_ours
    );
    assert_eq!(
        host.call_on("shop", "shop/view", "void", named.clone()),
        not_ours
    );
    assert_eq!(
        host.call_on("shop", "shop/view", "transfer", with_body.clone()),
        not_ours
    );
    assert_eq!(
        host.call_on(
            "shop",
            "shop/view",
            "holdings",
            psio::to_pssz(&(Page::first(20),))
        ),
        not_ours
    );
    host.nothing_signed();
    assert!(host.proofs_asked.is_empty() && host.voids_asked.is_empty());

    let mut host = Host::start_as("");
    let sign_in = Err("not-signed-in: sign in first".to_string());
    assert_eq!(host.view("send", send), sign_in);
    assert_eq!(host.view("receive", with_body.clone()), sign_in);
    assert_eq!(host.view("add_link", with_body.clone()), sign_in);
    assert_eq!(host.view("take_back", named.clone()), sign_in);
    assert_eq!(host.view("void", named), sign_in);
    assert_eq!(
        host.view("deposits", psio::to_pssz(&(Page::first(20),))),
        sign_in
    );
    assert_eq!(host.view("take", psio::to_pssz(&(7u32,))), sign_in);
    assert_eq!(
        host.view("sent", psio::to_pssz(&(Page::first(20),))),
        sign_in
    );
    // A TRANSFER NAMED BY A LINK IS SHOWN WHOEVER IS SIGNED IN, or nobody:
    // with its body, what it says.
    host.wrapped.push((there(), 3, 12));
    host.arriving(&there(), 0, &lock(0xbb, 3, 1000, "bob", "carol"));
    let shown = host
        .transfer(&there(), 0, &text(&lock(0xbb, 3, 1000, "bob", "carol")))
        .unwrap();
    assert_eq!(
        shown,
        Waiting {
            from_chain: there(),
            seq: 0,
            state: state::READY.to_string(),
            has_body: true,
            token: 12,
            token_name: "#12".to_string(),
            amount: "10.00".to_string(),
            units: 1000,
            receiver: "bob".to_string(),
            ..Waiting::default()
        }
    );
    // And the wrapped tokens here are shown to anybody.
    assert_eq!(host.holdings().wrapped.edges.len(), 1);
    host.nothing_signed();
    assert!(host.proofs_asked.is_empty());
}

// ---- on its way ----

#[test]
fn a_transfer_sent_is_said_as_sent_and_no_more_is_known_on_the_sending_chain() {
    let mut host = Host::start();
    let receipt = host.sends("cfe", 7, "10", 1000, &there(), "bob", 7);
    let sent = host.status(&there(), 0).unwrap();
    assert_eq!(
        (sent.state.as_str(), sent.problem.as_str()),
        (state::SENT, "")
    );
    assert_eq!(
        (
            sent.amount.as_str(),
            sent.token_name.as_str(),
            sent.receiver.as_str(),
            sent.link.clone(),
            sent.has_body
        ),
        ("10.00", "cfe", "bob", receipt.link.clone(), true)
    );
    // THE BRIDGE IS ASKED FIRST whether it was voided: its channel for
    // that chain, and its voids on that channel from this number.
    assert!(host
        .queries
        .iter()
        .any(|q| q.contains(&format!(r#"channel(chain: "{}")"#, there()))));
    assert!(
        host.queries.iter().any(|q| q.contains(&format!(
            r#"voided(channel: "{}", first: "0")"#,
            channel_of(&there())
        ))),
        "{:?}",
        host.queries
    );

    // A transfer kept on this device that this chain's relay does not know.
    host.sent_events.clear();
    assert_eq!(host.status(&there(), 0).unwrap().state, state::NOT_SENT);

    // The relay app cannot be asked: the transfer is still shown, with its link.
    host.relay_fails = Some("no such app: relay".to_string());
    let unknown = host.status(&there(), 0).unwrap();
    assert_eq!(
        (unknown.state.as_str(), unknown.problem.as_str()),
        (state::UNKNOWN, "no such app: relay")
    );
    assert_eq!(
        (unknown.amount.as_str(), unknown.link, unknown.has_body),
        ("10.00", receipt.link, true)
    );

    // No channel is endorsed for that chain any more: nothing can have
    // been voided on one, and relay's word is given.
    host.relay_fails = None;
    host.endorsed.clear();
    assert_eq!(host.status(&there(), 0).unwrap().state, state::NOT_SENT);

    assert_eq!(
        host.status(&there(), 5),
        Err("no transfer number 5 to that chain was sent from this device".to_string())
    );
    assert_eq!(host.status("bbbb", 0), Err(NOT_AN_ID.to_string()));
    assert!(
        host.proofs_asked.is_empty() && host.voids_asked.is_empty(),
        "looking proves and voids nothing"
    );
    assert_eq!(host.applied.len(), 1, "only the send was signed");
}

// ---- a transfer from another chain, and the links kept ----

#[test]
fn a_transfer_from_another_chain_is_shown_with_how_far_it_is_and_what_its_body_says() {
    let mut host = Host::start_as("bob");
    host.wrapped.push((there(), 3, 12));
    let body = lock(0xbb, 3, 1000, "bob", "carol");
    // That chain sent no such transfer (its provider's word).
    let nothing = host.transfer(&there(), 9, "").unwrap();
    assert_eq!(
        nothing,
        Waiting {
            from_chain: there(),
            seq: 9,
            state: state::NOT_SENT.to_string(),
            ..Waiting::default()
        }
    );
    // Sent, and it can be received. WITHOUT ITS BODY nothing of it is said.
    host.arriving(&there(), 9, &body);
    let bare = host.transfer(&there(), 9, "").unwrap();
    assert_eq!(
        bare,
        Waiting {
            from_chain: there(),
            seq: 9,
            state: state::READY.to_string(),
            ..Waiting::default()
        }
    );
    // WITH ITS BODY: the token here, the amount, the receiver.
    let shown = host.transfer(&there(), 9, &text(&body)).unwrap();
    assert_eq!(
        (
            shown.has_body,
            shown.kept,
            shown.token,
            shown.token_name.as_str(),
            shown.amount.as_str(),
            shown.units,
            shown.receiver.as_str(),
            shown.refused.as_str()
        ),
        (true, false, 12, "#12", "10.00", 1000, "bob", "")
    );
    // A token of this chain coming home.
    let home = host
        .transfer(&there(), 9, &text(&ret(0xaa, 7, 400, "bob", "carol")))
        .unwrap();
    assert_eq!(
        (
            home.token,
            home.token_name.as_str(),
            home.amount.as_str(),
            home.receiver.as_str()
        ),
        (7, "cfe", "4.00", "bob")
    );
    // A wrapped token that has never arrived here: no token yet; the
    // amount is written with the decimal places the transfer itself says
    // the token has (two).
    let first = host
        .transfer(&there(), 9, &text(&lock(0xbb, 4, 700, "bob", "carol")))
        .unwrap();
    assert_eq!(
        (
            first.token,
            first.token_name.as_str(),
            first.amount.as_str(),
            first.units
        ),
        (0, "unnamed token", "7.00", 700)
    );
    // WHAT THE BRIDGE WOULD REFUSE NOW is said, in the service's words.
    let to_nobody = lock(0xbb, 3, 5, "nobody", "carol");
    host.would_refuse
        .insert(logic::hex(&to_nobody), reason::NO_ACCOUNT);
    assert_eq!(
        host.transfer(&there(), 9, &text(&to_nobody))
            .unwrap()
            .refused,
        "its receiver is not an account here"
    );
    assert_eq!(
        host.transfer(&there(), 9, &text(&[1, 2, 3]))
            .unwrap()
            .refused,
        "this is not a transfer"
    );
    // Each state relay's plugin can say.
    for said in [state::WAITING, state::EXPIRED, state::LOST, state::VOIDED] {
        host.incoming.get_mut(&(there(), 9)).unwrap().state = said;
        assert_eq!(host.transfer(&there(), 9, "").unwrap().state, said);
    }
    host.incoming.get_mut(&(there(), 9)).unwrap().received = true;
    assert_eq!(
        host.transfer(&there(), 9, "").unwrap().state,
        state::RECEIVED
    );

    // A chain the bridge has declared no channel for: relay's plugin
    // still says what that chain's provider says.
    assert_eq!(
        host.transfer(&chain(0xdd), 0, "").unwrap().state,
        state::NOT_SENT
    );
    // With a body from a chain no channel is endorsed for: the bridge's own sentence.
    assert_eq!(
        host.transfer(&chain(0xdd), 0, &text(&body))
            .unwrap()
            .refused,
        NO_CHANNEL
    );
    // The relay app cannot be asked: what the body says is still shown.
    host.relay_fails = Some(NO_PROVIDER.to_string());
    let unknown = host.transfer(&there(), 2, &text(&body)).unwrap();
    assert_eq!(
        (
            unknown.state.as_str(),
            unknown.problem.as_str(),
            unknown.amount.as_str()
        ),
        (state::UNKNOWN, NO_PROVIDER, "10.00")
    );
    // No provider of that chain is entered: only that it is not received here.
    host.relay_fails = None;
    host.provider = false;
    assert_eq!(
        host.transfer(&there(), 2, "").unwrap().state,
        state::NOT_RECEIVED
    );
    // What is not a transfer from another chain is refused in words.
    assert_eq!(host.transfer(&here(), 0, ""), Err(THIS_CHAIN.to_string()));
    assert_eq!(host.transfer("bbbb", 0, ""), Err(NOT_AN_ID.to_string()));
    host.nothing_signed();
    assert!(host.proofs_asked.is_empty(), "looking proves nothing");
}

#[test]
fn the_transfers_a_user_was_given_are_kept_with_their_bodies_until_received_or_forgotten() {
    let mut host = Host::start_as("bob");
    host.wrapped.push((there(), 3, 12));
    let body = lock(0xbb, 3, 1000, "bob", "carol");
    host.arriving(&there(), 0, &body);
    host.arriving(&there(), 1, &body);
    assert!(host.waiting().is_empty());

    // WITH ITS BODY: kept, and shown with what the body says.
    let kept = host.add_link(&there(), 0, &text(&body)).unwrap();
    assert_eq!(
        (
            kept.kept,
            kept.has_body,
            kept.amount.as_str(),
            kept.receiver.as_str()
        ),
        (true, true, "10.00", "bob")
    );
    // WITHOUT: kept as what was entered.
    let bare = host.add_link(&there(), 1, "").unwrap();
    assert_eq!(
        bare,
        Waiting {
            from_chain: there(),
            seq: 1,
            state: state::READY.to_string(),
            kept: true,
            ..Waiting::default()
        }
    );
    // The same again changes nothing.
    host.add_link(&there(), 1, "").unwrap();
    assert_eq!(
        host.events
            .iter()
            .filter(|e| *e == "transfers_changed")
            .count(),
        2,
        "told once for each that was new"
    );
    assert_eq!(
        host.waiting()
            .iter()
            .map(|w| (w.seq, w.kept, w.has_body, w.amount.as_str()))
            .collect::<Vec<_>>(),
        [(0, true, true, "10.00"), (1, true, false, "")]
    );
    // The kept one is shown with its body though none is given.
    assert_eq!(host.transfer(&there(), 0, "").unwrap().amount, "10.00");

    // THE BODY ADDED LATER to a link kept without one.
    let later = host.add_link(&there(), 1, &text(&body)).unwrap();
    assert_eq!((later.kept, later.has_body), (true, true));
    assert_eq!(
        host.waiting()
            .iter()
            .map(|w| (
                w.seq,
                w.has_body,
                w.token_name.as_str(),
                w.amount.as_str(),
                w.receiver.as_str()
            ))
            .collect::<Vec<_>>(),
        [
            (0, true, "#12", "10.00", "bob"),
            (1, true, "#12", "10.00", "bob")
        ]
    );
    // A body it has is not replaced by another, nor by none.
    host.add_link(&there(), 1, &text(&lock(0xbb, 3, 5, "bob", "carol")))
        .unwrap();
    host.add_link(&there(), 1, "").unwrap();
    assert_eq!(host.waiting()[1].amount, "10.00");

    assert_eq!(host.add_link(&here(), 0, ""), Err(THIS_CHAIN.to_string()));
    assert_eq!(host.add_link("bbbb", 0, ""), Err(NOT_AN_ID.to_string()));

    // FORGOTTEN.
    host.view("forget_link", psio::to_pssz(&(there(), 1u64)))
        .unwrap();
    assert_eq!(
        host.waiting().iter().map(|w| w.seq).collect::<Vec<_>>(),
        [0]
    );
    // RECEIVED, with the body kept with the link: it is off the list.
    host.receive(&there(), 0, "").unwrap();
    assert!(host.waiting().is_empty());
    assert_eq!(host.called(), [vec![BRIDGE_RECEIVE]]);
}

#[test]
fn a_device_keeps_at_most_a_hundred_links() {
    let mut host = Host::start_as("bob");
    for seq in 0..MAX_LINKS as u64 {
        assert!(host.add_link(&there(), seq, "").unwrap().kept, "{seq}");
    }
    assert_eq!(MAX_LINKS, 100);
    assert_eq!(
        host.add_link(&there(), 100, ""),
        Err(
            "100 transfers are kept here, and that is the most: receive or forget one first"
                .to_string()
        )
    );
    assert_eq!(host.waiting().len(), 100);
    // One kept already is still found, and takes a body.
    assert!(
        host.add_link(&there(), 5, &text(&lock(0xbb, 3, 1000, "bob", "carol")))
            .unwrap()
            .has_body
    );
    // Forget one: the next is kept.
    host.view(
        "forget_link",
        psio::to_pssz(&(there(), 0u64, String::new())),
    )
    .unwrap();
    assert!(host.add_link(&there(), 100, "").unwrap().kept);
    host.nothing_signed();
}

// ---- receive ----

#[test]
fn the_bridge_recognizes_the_signed_in_users_hashed_receiver() {
    let name = "abcdefghijklmnopqrstuvwx";
    assert!(account(name).is_hashed());
    let mut host = Host::start_as(name);
    host.wrapped.push((there(), 3, 12));
    let body = lock(0xbb, 3, 1000, name, "carol");
    host.arriving(&there(), 4, &body);
    let received = host.receive(&there(), 4, &text(&body)).unwrap();
    assert_eq!(received.text, HELD_12);
}

#[test]
fn receiving_ones_own_transfer_is_one_transaction_into_what_the_bridge_holds_and_take_brings_it_home(
) {
    let mut host = Host::start_as("bob");
    host.wrapped.push((there(), 3, 12));
    let body = lock(0xbb, 3, 1000, "bob", "carol");
    let record = host.arriving(&there(), 4, &body);
    let proof = host.proof_of(&there(), 4);
    assert!(proof.checkpoint.is_some() && proof.record == record);
    let received = host.receive(&there(), 4, &text(&body)).unwrap();
    // ONE TRANSACTION: the bridge's `receive`, ALONE, with the claims and
    // the record relay proved into that very transaction, and the body.
    // It is then held for him by the bridge: the wallet is not asked here.
    assert_eq!(host.applied, vec![vec![logic::receive(&proof, &body)]]);
    assert_eq!(host.called(), [vec![BRIDGE_RECEIVE]]);
    assert_eq!(host.carried_proof, [true]);
    assert_eq!(
        host.proofs_asked
            .iter()
            .map(|(_, from, seq)| (from.clone(), *seq))
            .collect::<Vec<_>>(),
        [(there(), 4)],
        "relay is asked once, for that chain and number"
    );
    assert_eq!((received.text.as_str(), received.taken), (HELD_12, false));
    assert!(
        host.accepts_asked.is_empty() && host.takes_asked.is_empty(),
        "the wallet is asked nothing by a receive"
    );
    assert!(!host.deposits().is_empty() && host.open.is_empty());
    assert_eq!(host.events, ["transfers_changed"]);
    // TAKE brings it home: the wallet's transfer out of what the bridge holds, in a transaction of its own.
    host.take(12).unwrap();
    assert_eq!(
        host.applied[1],
        logic::take_actions(account("bob"), 12, 1000)[1..]
    );
    assert_eq!(
        host.carried_proof,
        [true, false],
        "the proof is in the first and not in the second"
    );
    assert!(host.deposits().is_empty());
    host.applied.truncate(1);
    // The arguments, read back as the service reads them.
    let (channel, checkpoint, events, read, bytes): (
        Checksum256,
        Option<CheckpointClaim>,
        EventsClaim,
        Record,
        Vec<u8>,
    ) = psio::from_pssz(&host.applied[0][0].data).unwrap();
    assert_eq!(
        (channel, checkpoint, events, read, bytes),
        (
            channel_bytes(&there()).into(),
            proof.checkpoint.clone(),
            proof.events.clone(),
            record,
            body
        )
    );

    // A TOKEN OF THIS CHAIN COMING HOME: the same. (This record's
    // checkpoint is held here already: no checkpoint claim.)
    let body = ret(0xaa, 7, 400, "bob", "carol");
    host.arriving(&there(), 5, &body);
    let proof = host.proof_of(&there(), 5);
    assert!(proof.checkpoint.is_none());
    let received = host.receive(&there(), 5, &text(&body)).unwrap();
    assert_eq!((received.text.as_str(), received.taken), ("Received: 4.00 cfe is held for you by the bridge. Take it into your balance under “Received, not yet in your balance”.", false));
    assert_eq!(host.applied[1..], [vec![logic::receive(&proof, &body)]]);
}

#[test]
fn a_wrapped_tokens_first_arrival_is_the_same_one_transaction_and_it_is_held_for_the_receiver() {
    let mut host = Host::start_as("bob");
    let body = lock(0xbb, 3, 1000, "bob", "carol");
    host.arriving(&there(), 0, &body);
    // No wrapped token of it is here: before, the page can name none.
    let before = host.transfer(&there(), 0, &text(&body)).unwrap();
    assert_eq!(
        (before.token, before.token_name.as_str()),
        (0, "unnamed token")
    );
    // The receive makes it (number 12).
    let proof = host.proof_of(&there(), 0);
    let received = host.receive(&there(), 0, &text(&body)).unwrap();
    assert_eq!(host.applied, vec![vec![logic::receive(&proof, &body)]]);
    // The person is told what any arrival tells them.
    assert_eq!((received.text.as_str(), received.taken), (HELD_12, false));
    assert!(!host.deposits().is_empty());
    assert_eq!(host.wrapped, [(there(), 3, 12)]);
}

#[test]
fn receiving_for_somebody_else_is_one_transaction_and_says_who_it_waits_for() {
    let mut host = Host::start_as("carol");
    host.wrapped.push((there(), 3, 12));
    let body = lock(0xbb, 3, 1000, "bob", "dave");
    host.arriving(&there(), 0, &body);
    let proof = host.proof_of(&there(), 0);
    let received = host.receive(&there(), 0, &text(&body)).unwrap();
    assert_eq!(host.applied, vec![vec![logic::receive(&proof, &body)]]);
    assert_eq!(
        (received.text.as_str(), received.taken),
        (
            "Received: 10.00 #12 is waiting for bob, who takes it into their balance.",
            false
        )
    );
    assert!(host.deposits().is_empty(), "nothing of carol's");
    // The first arrival of a token, for somebody else: named once it is made.
    let body = lock(0xbb, 4, 700, "bob", "dave");
    host.arriving(&there(), 1, &body);
    host.next_wrapped = 8;
    let received = host.receive(&there(), 1, &text(&body)).unwrap();
    assert_eq!(
        received.text,
        "Received: 7.00 tea is waiting for bob, who takes it into their balance."
    );
    assert_eq!(host.called(), [[BRIDGE_RECEIVE], [BRIDGE_RECEIVE]]);
}

#[test]
fn receive_asks_how_far_the_transfer_is_first_and_says_each_state_with_nothing_opened() {
    let mut host = Host::start_as("bob");
    host.wrapped.push((there(), 3, 12));
    let body = lock(0xbb, 3, 1000, "bob", "carol");
    host.arriving(&there(), 0, &body);
    host.add_link(&there(), 0, &text(&body)).unwrap();
    let cases = [
        ("voided", "It was not received in time and was voided here. Its sender takes it back on the chain it was sent from."),
        ("expired", EXPIRED),
        ("lost", LOST),
        ("waiting", "It was sent only a moment ago. It can be received shortly: try again."),
    ];
    for (said, words) in cases {
        host.incoming.get_mut(&(there(), 0)).unwrap().state = said;
        host.no_receive(&there(), 0, "", words);
    }
    // That chain sent no number 7.
    host.no_receive(
        &there(),
        7,
        &text(&body),
        "That chain knows no such transfer.",
    );
    // NOTHING WAS OPENED for any of it, and relay was not asked for a proof.
    assert!(
        host.proofs_asked.is_empty() && host.dropped == 0,
        "nothing was opened"
    );
    assert_eq!(host.waiting().len(), 1, "the link is still kept");

    // What is not a transfer from another chain is not asked of relay at all.
    host.no_receive(&here(), 0, &text(&body), THIS_CHAIN);
    host.no_receive("bbbb", 0, &text(&body), NOT_AN_ID);
    // A failure of relay's plugin, asked how far it is: unchanged.
    for words in [NOT_ALLOWED, "no such app: relay"] {
        host.relay_fails = Some(words.to_string());
        host.no_receive(&there(), 0, "", words);
    }
    host.nothing_signed();
    assert!(host.proofs_asked.is_empty());
}

#[test]
fn a_transfer_received_already_is_said_so_and_nothing_is_signed() {
    // Somebody else received the transfer a moment ago (anybody may).
    let mut host = Host::start_as("bob");
    host.wrapped.push((there(), 3, 12));
    let body = lock(0xbb, 3, 1000, "bob", "carol");
    host.arriving(&there(), 0, &body);
    host.add_link(&there(), 0, &text(&body)).unwrap();
    host.incoming.get_mut(&(there(), 0)).unwrap().received = true;
    host.deposits.insert(12, 1000);
    let received = host.receive(&there(), 0, "").unwrap();
    assert_eq!((received.text.as_str(), received.taken), ("It was received here already. What arrived for you and is not yet in your balance shows under “Received, not yet in your balance”.", false));
    // NOTHING IS SIGNED, opened or proven; and the link is forgotten.
    host.nothing_signed();
    assert!(host.open.is_empty() && host.proofs_asked.is_empty() && host.dropped == 0);
    assert!(host.waiting().is_empty());
    assert_eq!(
        host.events
            .iter()
            .filter(|e| *e == "transfers_changed")
            .count(),
        2,
        "the link kept, and the link forgotten"
    );
    // What arrived is where the sentence says: in the deposit, and `take` takes it.
    assert_eq!(
        host.deposits(),
        vec![Deposit {
            token: 12,
            token_name: "#12".to_string(),
            amount: "10.00".to_string(),
            units: 1000
        }]
    );
    // (Its network has a confirmed name here: the take's memo names it, as the arrival's did.)
    host.names
        .insert(there(), ("ChainB".to_string(), 1_797_000_000, Vec::new()));
    assert_eq!(host.take(12).unwrap().text, "10.00 #12 is in your balance.");
    assert_eq!(
        host.take_memos.last().map(String::as_str),
        Some("received from ChainB")
    );
    // With no link at all, and whoever it was for: the same answer.
    assert!(host
        .receive(&there(), 0, "")
        .unwrap()
        .text
        .starts_with("It was received here already."));
    assert_eq!(host.applied.len(), 1, "only the take");
}

#[test]
fn a_transfer_with_no_link_is_refused_before_anything_is_opened() {
    let mut host = Host::start_as("bob");
    host.wrapped.push((there(), 3, 12));
    let body = lock(0xbb, 3, 1000, "bob", "carol");
    host.arriving(&there(), 0, &body);
    // THE RELAY APP SAYS WHO SENT IT: the other chain's bridge. A
    // transfer, then, and this page has no link of it: not given, none
    // kept, or one kept without its body.
    host.no_receive(&there(), 0, "", NO_LINK);
    host.add_link(&there(), 0, "").unwrap();
    host.no_receive(&there(), 0, "", NO_LINK);
    assert!(
        host.proofs_asked.is_empty() && host.dropped == 0,
        "nothing was opened, and no proof was fetched"
    );
    host.nothing_signed();

    // WHO SENT IT IS NOT KNOWN (no provider of that chain is entered):
    // it may be a notice, so the plugin goes on, and relay's plugin says
    // what is missing. The transaction it opened for the proof is dropped.
    // (What becomes of the transaction it opened for the proof is the
    // next test but one's.)
    host.provider = false;
    assert_eq!(host.receive(&there(), 0, ""), Err(NO_PROVIDER.to_string()));
    assert_eq!(host.proofs_asked.len(), 1, "relay was asked for the proof");
    host.provider = true;
    host.open.clear();
    host.proven.clear();

    // A RECORD FROM SOME OTHER SERVICE of that chain, with no link: a transfer's sentence.
    host.arriving_from(&there(), 1, "mallory", &body);
    host.no_receive(&there(), 1, "", NO_LINK);
    // With a body: proven, and the bridge would refuse it.
    host.no_receive(
        &there(),
        1,
        &text(&body),
        "The bridge would refuse it: it was not sent by the bridge of the chain it came from.",
    );
    host.nothing_signed();
}

#[test]
fn receive_refuses_after_the_proof_what_the_chain_would_refuse_and_drops_its_transaction() {
    let mut host = Host::start_as("bob");
    host.wrapped.push((there(), 3, 12));
    let body = lock(0xbb, 3, 1000, "bob", "carol");
    host.arriving(&there(), 0, &body);
    host.add_link(&there(), 0, "").unwrap();

    // A LINK THAT IS NOT THIS TRANSFER'S: a larger amount, another
    // receiver, one byte changed, a byte more.
    let mut one_byte = body.clone();
    *one_byte.last_mut().unwrap() ^= 1;
    let mut longer = body.clone();
    longer.push(0);
    for other in [
        lock(0xbb, 3, 100_000, "bob", "carol"),
        lock(0xbb, 3, 1000, "mallory", "carol"),
        one_byte,
        longer,
    ] {
        host.no_receive(&there(), 0, &text(&other), NOT_ITS_LINK);
    }
    assert_eq!(
        host.dropped, 4,
        "each time the transaction opened for the proof was dropped"
    );

    // THE BRIDGE WOULD REFUSE IT: the reason's words.
    host.would_refuse
        .insert(logic::hex(&body), reason::NO_ACCOUNT);
    host.no_receive(
        &there(),
        0,
        &text(&body),
        "The bridge would refuse it: its receiver is not an account here.",
    );
    host.would_refuse.insert(logic::hex(&body), reason::FROZEN);
    host.no_receive(
        &there(),
        0,
        &text(&body),
        "The bridge would refuse it: the token's issuer has frozen it.",
    );
    host.would_refuse.clear();
    assert_eq!(host.dropped, 6);

    // IT EXPIRED (or its void window passed) between the two questions.
    host.prove_finds = Some("expired");
    host.no_receive(&there(), 0, &text(&body), EXPIRED);
    host.prove_finds = Some("lost");
    host.no_receive(&there(), 0, &text(&body), LOST);
    // ANY OTHER STATE THAT IS NOT "ready" (relay's interface lists
    // ready, expired and lost; this is for a word it does not list):
    // refused, with relay's word, and the transaction dropped.
    for (n, said) in ["received", "voided", "some-new-word"]
        .into_iter()
        .enumerate()
    {
        host.prove_finds = Some(said);
        host.no_receive(
            &there(),
            0,
            &text(&body),
            &format!("The relay app cannot prove that transfer now: it says it is “{said}”."),
        );
        assert_eq!(
            host.dropped,
            9 + n,
            "{said}: the opened transaction was dropped"
        );
        assert!(host.open.is_empty(), "{said}: no transaction is left open");
    }
    host.prove_finds = None;
    assert_eq!(host.dropped, 11);

    // NOTHING WAS SIGNED in any of it, and the link is still kept.
    host.nothing_signed();
    assert_eq!(host.waiting().len(), 1);
    // And then it is received with its true body.
    assert_eq!(
        host.receive(&there(), 0, &text(&body)).unwrap().text,
        HELD_12
    );
    assert!(host.open.is_empty());
}

#[test]
fn when_relay_cannot_prove_it_its_failure_is_the_answer_and_the_opened_transaction_is_dropped() {
    let mut host = Host::start_as("bob");
    host.wrapped.push((there(), 3, 12));
    let body = lock(0xbb, 3, 1000, "bob", "carol");
    host.arriving(&there(), 0, &body);
    // RELAY CANNOT PROVE IT: its failure, unchanged; and nothing is left open.
    for (n, words) in [NO_PROVIDER, NOT_ALLOWED, NOT_READY, "no such app: relay"]
        .into_iter()
        .enumerate()
    {
        host.prove_fails = Some(words.to_string());
        host.no_receive(&there(), 0, &text(&body), words);
        assert_eq!(host.dropped, n + 1);
    }
    host.nothing_signed();
}

// ---- the first transfer from a chain ----

#[test]
fn the_first_transfer_from_a_chain_is_the_same_one_transaction_as_any_other() {
    let mut host = Host::start_as("bob");
    // The bridge here has never sent to that chain nor received from it:
    // it has declared no channel. This chain's producers have endorsed
    // one, and relay's plugin proves for that.
    host.channels.clear();
    let body = lock(0xbb, 3, 1000, "bob", "carol");
    let record = host.arriving(&there(), 0, &body);
    assert_eq!(
        host.transfer(&there(), 0, &text(&body)).unwrap().state,
        state::READY
    );
    let received = host.receive(&there(), 0, &text(&body)).unwrap();
    // EXACTLY ONE: the bridge's `receive` alone, with the proof. NO
    // `listen` ANYWHERE (the played chain refuses one).
    let proof = host.proof_of(&there(), 0);
    assert_eq!(host.applied, vec![vec![logic::receive(&proof, &body)]]);
    assert_eq!(host.called(), [vec![BRIDGE_RECEIVE]]);
    assert_eq!(host.carried_proof, [true]);
    assert_eq!(proof.record, record);
    // Relay was asked once, with no channel named, and nothing was dropped.
    assert_eq!(
        host.proofs_asked
            .iter()
            .map(|(_, from, seq)| (from.clone(), *seq))
            .collect::<Vec<_>>(),
        [(there(), 0)]
    );
    assert_eq!(host.dropped, 0);
    assert!(host.open.is_empty() && host.proven.is_empty());
    assert_eq!((received.text.as_str(), received.taken), (HELD_12, false));
    // (The bridge's `receive` declared the channel.)
    assert_eq!(host.channels, [there()]);
}

#[test]
fn a_transfer_from_a_chain_with_neither_a_declared_nor_an_endorsed_channel_is_refused_in_the_bridges_words(
) {
    let mut host = Host::start_as("bob");
    host.channels.clear();
    host.endorsed.clear();
    let body = lock(0xbb, 3, 1000, "bob", "carol");
    host.arriving(&there(), 0, &body);
    // (Its body says what the bridge would refuse, before any press.)
    assert_eq!(
        host.transfer(&there(), 0, &text(&body)).unwrap().refused,
        NO_CHANNEL
    );
    // Relay's plugin fails with its "no-channel: …": the person is told
    // in the bridge's own sentence, not relay's.
    host.no_receive(&there(), 0, &text(&body), NO_CHANNEL);
    assert_eq!(
        (host.proofs_asked.len(), host.dropped),
        (1, 1),
        "relay was asked; the transaction opened for the proof was dropped"
    );
    host.nothing_signed();
    // Endorsed since: received, with no more ado.
    host.endorsed.push(there());
    host.receive(&there(), 0, &text(&body)).unwrap();
    assert_eq!(host.called(), [vec![BRIDGE_RECEIVE]]);
}

#[test]
fn a_refused_first_transaction_is_said_in_the_chains_words_and_the_link_stays() {
    let mut host = Host::start_as("bob");
    host.wrapped.push((there(), 3, 12));
    let body = lock(0xbb, 3, 1000, "bob", "carol");
    host.arriving(&there(), 0, &body);
    host.add_link(&there(), 0, &text(&body)).unwrap();
    // The chain refuses the receive (the vault frozen since the page asked, say).
    host.refusals = vec![Some("chain: the token's issuer has frozen it".to_string())];
    assert_eq!(
        host.receive(&there(), 0, ""),
        Err("chain: the token's issuer has frozen it".to_string())
    );
    // The user says no.
    host.refusals = vec![Some(
        "declined: you did not approve the transaction".to_string(),
    )];
    assert_eq!(
        host.receive(&there(), 0, ""),
        Err("declined: you did not approve the transaction".to_string())
    );
    host.nothing_signed();
    assert!(host.open.is_empty() && host.proven.is_empty());
    assert_eq!(host.waiting().len(), 1, "it still waits");
}

// ---- void, the notice, and taking back ----// ---- void, the notice, and taking back ----

#[test]
fn void_asks_the_relay_app_and_signs_nothing_itself() {
    let mut host = Host::start_as("bob");
    assert_eq!(host.void(&there(), 4), Ok(()));
    assert_eq!(
        host.voids_asked,
        [(there(), 4)],
        "relay's plugin is asked, with the chain and the number"
    );
    host.nothing_signed();
    assert!(
        host.open.is_empty(),
        "the bridge's plugin opens no transaction for it"
    );
    assert_eq!(host.events, ["transfers_changed"]);
    // This chain as the sending chain; what is not a chain's id.
    assert_eq!(host.void(&here(), 4), Err(THIS_CHAIN.to_string()));
    assert_eq!(host.void("bbbb", 4), Err(NOT_AN_ID.to_string()));
    // Relay's own refusal, unchanged.
    host.relay_fails = Some(NO_PROVIDER.to_string());
    assert_eq!(host.void(&there(), 5), Err(NO_PROVIDER.to_string()));
    assert_eq!(host.voids_asked.len(), 1);
    assert_eq!(host.events.len(), 1);
}

#[test]
fn a_notice_is_received_by_its_number_and_the_transfer_is_then_taken_back_once() {
    let mut host = Host::start();
    host.sends("cfe", 7, "10", 1000, &there(), "bob", 1);
    let body = host.sent_events[0].body.clone();
    let on_there = channel_bytes(&there());
    // Not voided: nothing to take back.
    assert_eq!(host.take_back(&there(), 0), Err(NOT_YET.to_string()));
    assert_eq!(host.status(&there(), 0).unwrap().state, state::SENT);

    // It expired there and was voided. THE NOTICE is that chain's record
    // number 3, from its relay. Received by that number, WITH NO BODY: the
    // plugin rebuilds it from the transfer this device sent.
    host.notice_arriving(&there(), 3, 0, &body);
    let proof = host.proof_of(&there(), 3);
    let received = host.receive(&there(), 3, "").unwrap();
    assert_eq!(
        host.applied[1],
        vec![logic::receive(&proof, &logic::notice_body(0, &body))]
    );
    assert_eq!(
        host.applied.len(),
        2,
        "one transaction: nothing arrives with a notice"
    );
    assert_eq!((received.text.as_str(), received.taken), ("This chain now knows: your transfer number 0 was not received on the other chain in time. Take it back under “On its way”.", false));
    assert_eq!(
        host.voids,
        [VoidRow {
            channel: channel_of(&there()),
            seq: 0,
            body_hash: sha256(&body).into(),
            refunded: false
        }]
    );

    // SENT now shows it can be taken back.
    assert_eq!(host.sent()[0].state, state::CAN_TAKE_BACK);
    assert_eq!(
        host.status(&there(), 0).unwrap().state,
        state::CAN_TAKE_BACK
    );

    // THE NOTICE TOLD AGAIN (relay sends another record, number 4, which
    // this chain has not received): this chain knows already. Nothing is
    // signed, and nothing is left open.
    host.notice_arriving(&there(), 4, 0, &body);
    let again = host.receive(&there(), 4, "").unwrap();
    assert_eq!((again.text.as_str(), again.taken), ("This chain knows already that transfer number 0 was not received on the other chain in time. Take it back under “On its way”.", false));
    assert_eq!(host.applied.len(), 2);
    assert!(host.open.is_empty() && host.proven.is_empty() && host.dropped == 1);

    // TAKE BACK: ONE transaction: the bridge's refund WITH THE ORIGINAL
    // BODY, and nothing of the wallet's. It is then held for her by the bridge.
    let taken = host.take_back(&there(), 0).unwrap();
    assert_eq!(host.applied[2], vec![logic::refund(&on_there, 0, &body)]);
    assert_eq!(host.called()[2], [BRIDGE_REFUND]);
    assert_eq!(host.carried_proof, [false, true, false]);
    let (channel, seq, bytes): (Checksum256, u64, Vec<u8>) =
        psio::from_pssz(&host.applied[2][0].data).unwrap();
    assert_eq!((channel, seq, bytes), (on_there.into(), 0, body.clone()));
    assert_eq!(taken.text, "Given back: 10.00 cfe is held for you by the bridge. Take it into your balance under “Received, not yet in your balance”.");
    assert_eq!(
        host.deposits(),
        vec![Deposit {
            token: 7,
            token_name: "cfe".to_string(),
            amount: "10.00".to_string(),
            units: 1000
        }]
    );
    assert!(
        host.accepts_asked.is_empty() && host.takes_asked.is_empty(),
        "the wallet is asked nothing by a take back"
    );
    assert_eq!(host.status(&there(), 0).unwrap().state, state::TAKEN_BACK);
    // ONCE.
    assert_eq!(
        host.take_back(&there(), 0),
        Err("that transfer was taken back already".to_string())
    );
    assert_eq!(host.applied.len(), 3);
    // Told again after it was taken back: said so, and nothing is signed.
    assert_eq!(host.receive(&there(), 4, "").unwrap().text, "This chain knows already that transfer number 0 was not received on the other chain in time. It was taken back.");
    assert_eq!(host.applied.len(), 3);
    assert!(host.open.is_empty() && host.proven.is_empty());
    assert_eq!(host.status(&there(), 0).unwrap().state, state::TAKEN_BACK);
    assert_eq!(host.voids.len(), 1);
}

#[test]
fn take_back_refuses_before_anything_is_signed_what_cannot_be_taken_back() {
    let mut host = Host::start();
    host.sends("cfe", 7, "10", 1000, &there(), "bob", 1);
    let body = host.sent_events[0].body.clone();
    // Not sent from this device.
    assert_eq!(
        host.take_back(&there(), 5),
        Err("no transfer number 5 to that chain was sent from this device".to_string())
    );
    assert_eq!(host.take_back("bbbb", 0), Err(NOT_AN_ID.to_string()));
    // Not voided, or this chain has not been told.
    assert_eq!(host.take_back(&there(), 0), Err(NOT_YET.to_string()));
    // Voided, and no channel is endorsed for that chain any more.
    host.voids.push(VoidRow {
        channel: channel_of(&there()),
        seq: 0,
        body_hash: sha256(&body).into(),
        refunded: false,
    });
    host.endorsed.clear();
    assert_eq!(host.take_back(&there(), 0), Err(NO_CHANNEL.to_string()));
    host.endorsed.push(there());
    // THIS DEVICE DOES NOT HAVE THE BODY (the service's event gave none).
    host.sent_events.push(SentEvent {
        seq: 1,
        to: there(),
        token: 7,
        units: 500,
        receiver: "bob".to_string(),
        locked: true,
        body: Vec::new(),
    });
    let receipt = host.send("cfe", "5", &there(), "bob", 1).unwrap();
    assert_eq!(
        (receipt.seq, receipt.link.clone()),
        (Some(1), format!("/receive?from={}&n=1&body=", here()))
    );
    // A link that carries nothing is not one to keep: the text does not say so.
    assert!(
        receipt
            .text
            .ends_with("It is on its way, as number 1, and can be received there for 1 day."),
        "{}",
        receipt.text
    );
    assert!(!host.status(&there(), 1).unwrap().has_body);
    host.voids.push(VoidRow {
        channel: channel_of(&there()),
        seq: 1,
        body_hash: [9; 32],
        refunded: false,
    });
    assert_eq!(
        host.status(&there(), 1).unwrap().state,
        state::CAN_TAKE_BACK
    );
    assert_eq!(
        host.take_back(&there(), 1),
        Err(
            "This device does not have that transfer's link, and it is taken back only with it."
                .to_string()
        )
    );
    assert_eq!(host.applied.len(), 2, "the two sends, and nothing else");
    // The chain refuses the refund (the vault frozen): its words, and it can still be taken back.
    host.refusals = vec![Some("chain: the token's issuer has frozen it".to_string())];
    assert_eq!(
        host.take_back(&there(), 0),
        Err("chain: the token's issuer has frozen it".to_string())
    );
    assert_eq!(
        host.status(&there(), 0).unwrap().state,
        state::CAN_TAKE_BACK
    );
    assert_eq!(host.take_back(&there(), 0).unwrap().text, "Given back: 10.00 cfe is held for you by the bridge. Take it into your balance under “Received, not yet in your balance”.");
}

#[test]
fn a_wrapped_token_sent_home_and_voided_is_taken_back_as_the_wrapped_token() {
    let mut host = Host::start();
    host.wrapped.push((there(), 3, 12));
    host.sends("12", 12, "4", 400, &there(), "carol", 1);
    let body = host.sent_events[0].body.clone();
    host.notice_arriving(&there(), 0, 0, &body);
    assert_eq!(host.receive(&there(), 0, "").unwrap().text, "This chain now knows: your transfer number 0 was not received on the other chain in time. Take it back under “On its way”.");
    let taken = host.take_back(&there(), 0).unwrap();
    assert_eq!(
        host.applied[2],
        vec![logic::refund(&channel_bytes(&there()), 0, &body)]
    );
    assert_eq!(taken.text, "Given back: 4.00 #12 is held for you by the bridge. Take it into your balance under “Received, not yet in your balance”.");
}

#[test]
fn a_notice_of_a_transfer_this_device_did_not_send_is_not_rebuilt_here() {
    let mut host = Host::start();
    host.sends("cfe", 7, "10", 1000, &there(), "bob", 1);
    // Somebody else's transfer to that chain (number 9) was voided there.
    let theirs = lock(0xaa, 7, 250, "bob", "dave");
    host.notice_arriving(&there(), 3, 9, &theirs);
    let not_ours = "That is the other chain's notice that a transfer sent from here was not received there in time. This device did not send that transfer, so it cannot pass the notice on; the device that sent it can.";
    host.no_receive(&there(), 3, "", not_ours);
    assert_eq!(host.applied.len(), 1, "only the send was signed");
    // A notice naming this device's NUMBER with another body's hash is not its notice either.
    host.notice_arriving(&there(), 4, 0, &theirs);
    host.no_receive(&there(), 4, "", not_ours);
    // WITH THE NOTICE'S BODY GIVEN, anybody has it recorded: its sender takes it back.
    let proof = host.proof_of(&there(), 3);
    let notice = logic::notice_body(9, &theirs);
    let received = host.receive(&there(), 3, &text(&notice)).unwrap();
    assert_eq!(host.applied[1], vec![logic::receive(&proof, &notice)]);
    assert_eq!((received.text.as_str(), received.taken), ("This chain now knows: a transfer was not received on the other chain in time. Its sender takes it back.", false));
    assert_eq!(
        host.status(&there(), 0).unwrap().state,
        state::SENT,
        "this device's own transfer is as it was"
    );
    // Told again, with its body given: this chain knows already; its sender takes it back.
    host.notice_arriving(&there(), 6, 9, &theirs);
    assert_eq!(host.receive(&there(), 6, &text(&notice)).unwrap().text, "This chain knows already that transfer number 9 was not received on the other chain in time. Its sender takes it back.");
    assert_eq!(host.applied.len(), 2);
    // A transfer's body beside a notice's record is not the notice's body.
    let mine = host.sent_events[0].body.clone();
    host.notice_arriving(&there(), 5, 0, &mine);
    host.no_receive(&there(), 5, &text(&mine), NOT_ITS_LINK);
}

// ---- the provider of another chain ----

#[test]
fn the_provider_of_a_chain_is_asked_of_and_kept_by_the_relay_apps_plugin() {
    let mut host = Host::start_as("bob");
    let asked =
        |method: &str, chain: String, root: &str| (method.to_string(), chain, root.to_string());
    // None is kept.
    assert_eq!(host.provider(&there()), Ok(String::new()));
    // SET: relay's plugin is given the chain's id in hex (whatever case
    // and space it was typed with) and the root, trimmed.
    assert_eq!(
        host.set_provider(
            &format!("  {}\n", there().to_uppercase()),
            "  chain-b.example \n"
        ),
        Ok(())
    );
    assert_eq!(
        host.provider(&there().to_uppercase()),
        Ok("chain-b.example".to_string())
    );
    assert_eq!(
        host.provider_asked,
        [
            asked("provider", there(), ""),
            asked("set_provider", there(), "chain-b.example"),
            asked("provider", there(), "")
        ]
    );
    assert_eq!(
        host.events,
        ["transfers_changed"],
        "the views read again once a provider is kept"
    );
    // An empty root: none is kept any more.
    assert_eq!(host.set_provider(&there(), "   "), Ok(()));
    assert_eq!(
        host.provider_asked.last(),
        Some(&asked("set_provider", there(), ""))
    );
    assert_eq!(host.provider(&there()), Ok(String::new()));
    assert_eq!(host.events.len(), 2);

    // RELAY'S REFUSAL is passed on in its words, and nothing is told.
    assert_eq!(
        host.set_provider(&there(), "not a host"),
        Err("that is not a host: give the root host of a network that runs that chain".to_string())
    );
    host.relay_fails = Some(NOT_ALLOWED.to_string());
    assert_eq!(host.provider(&there()), Err(NOT_ALLOWED.to_string()));
    assert_eq!(
        host.set_provider(&there(), "chain-b.example"),
        Err(NOT_ALLOWED.to_string())
    );
    assert_eq!(host.events.len(), 2);
    host.relay_fails = None;
    // What is not a chain's id is not asked of relay at all.
    let before = host.provider_asked.len();
    assert_eq!(host.provider("bbbb"), Err(NOT_AN_ID.to_string()));
    assert_eq!(
        host.set_provider("bbbb", "chain-b.example"),
        Err(NOT_AN_ID.to_string())
    );
    assert_eq!(host.provider_asked.len(), before);
    // Nothing of it is a transaction.
    host.nothing_signed();
    assert!(host.open.is_empty());

    // WHO MAY: the bridge's own view; to set, somebody signed in.
    let named = psio::to_pssz(&(there(),));
    let set = psio::to_pssz(&(there(), "chain-b.example".to_string()));
    let not_ours = Err("this is for the Bridge app's own view".to_string());
    assert_eq!(
        host.call_on("shop", "shop/view", "provider", named.clone()),
        not_ours
    );
    assert_eq!(
        host.call_on("shop", "shop", "set_provider", set.clone()),
        not_ours
    );
    let mut host = Host::start_as("");
    assert_eq!(
        host.view("provider", named)
            .map(|bytes| psio::from_pssz::<String>(&bytes).unwrap()),
        Ok(String::new()),
        "anybody may look"
    );
    assert_eq!(
        host.view("set_provider", set),
        Err("not-signed-in: sign in first".to_string())
    );
    assert_eq!(host.provider_asked.len(), 1);
}

// ---- the tokens a person can send ----

#[test]
fn the_tokens_a_person_can_send_are_the_wallets_balances_each_with_whether_the_bridge_takes_it() {
    let mut host = Host::start();
    // Token 12 is a wrapped token here (its home is `there`); 9 its issuer
    // can still take back; 10 its issuer can still cancel; 8 is held at nothing.
    host.wrapped.push((there(), 3, 12));
    host.balances = vec![
        (7, "120.00".to_string()),
        (9, "5.00".to_string()),
        (10, "1.50".to_string()),
        (12, "3.00".to_string()),
        (8, "0.00".to_string()),
    ];
    let listed = host.sendable().unwrap();
    let one = |token: u32, name: &str, balance: &str, why: &str, home: &str| Sendable {
        token,
        token_name: name.to_string(),
        balance: balance.to_string(),
        can_send: why.is_empty(),
        why: why.to_string(),
        home_chain: home.to_string(),
        sources: vec![Source {
            what: "balance".to_string(),
            amount: balance.to_string(),
            ..Default::default()
        }],
    };
    assert_eq!(
        listed,
        [
            // A token of this chain its issuer has let go of: it can be sent.
            one(7, "cfe", "120.00", "", ""),
            // The core's own sentences for the two it refuses.
            one(
                9,
                "#9",
                "5.00",
                &bridge_core::Error::Recallable.message(),
                ""
            ),
            one(
                10,
                "CNC",
                "1.50",
                &bridge_core::Error::Cancellable.message(),
                ""
            ),
            // A wrapped token: sendable, and only to its home chain.
            one(12, "#12", "3.00", "", &there()),
        ],
        "a balance of nothing is left out"
    );
    assert_eq!(listed[1].why, "only a token its issuer can no longer take back (unrecallable) can be sent to another chain");
    assert_eq!(
        listed[2].why,
        "only a token its issuer can no longer cancel (uncancellable) can be sent to another chain"
    );
    // THE BALANCES ARE THE WALLET'S: asked once; the bridge's service is
    // asked only where each token comes from.
    assert_eq!(host.balances_asked, 1);
    assert!(
        host.queries.iter().all(|q| q.contains("home(localToken: ")),
        "{:?}",
        host.queries
    );
    host.nothing_signed();
    assert!(host.open.is_empty());
    // Nothing held: nothing listed.
    host.balances.clear();
    assert_eq!(host.sendable(), Ok(Vec::new()));
}

#[test]
fn until_the_wallet_lets_the_bridge_read_the_balances_the_list_fails_with_the_wallets_kind_and_the_person_is_asked(
) {
    let mut host = Host::start();
    host.balances = vec![(7, "120.00".to_string())];
    host.read_granted = false;
    // NOT GRANTED: the wallet's failure, with its kind before it, unchanged.
    let refused = host.sendable().unwrap_err();
    assert_eq!(
        refused,
        "not-granted: bridge may not read your balances: it has not asked, or you said no"
    );
    assert!(refused.starts_with(&format!("{}: ", tokens_client_api::read::NOT_GRANTED)));
    assert!(host.queries.is_empty(), "nothing else is asked");
    // ASKED: the wallet's `request_read`, and its answer as it is.
    host.read_answer = "refused";
    assert_eq!(host.ask_balances(), Ok("refused".to_string()));
    assert!(host.sendable().is_err());
    host.read_answer = "granted";
    assert_eq!(host.ask_balances(), Ok("granted".to_string()));
    assert_eq!(host.read_asked, 2);
    assert_eq!(host.sendable().unwrap().len(), 1);
    // While the wallet's view asks the person, its failure passes through.
    host.read_fails = Some("needs-user: tokens 41: decide in the wallet".to_string());
    assert_eq!(
        host.ask_balances(),
        Err("needs-user: tokens 41: decide in the wallet".to_string())
    );
    host.nothing_signed();

    // WHO MAY: the bridge's own view, with somebody signed in.
    let not_ours = Err("this is for the Bridge app's own view".to_string());
    assert_eq!(
        host.call_on("shop", "shop/view", "sendable", psio::to_pssz(&())),
        not_ours
    );
    assert_eq!(
        host.call_on("shop", "shop", "ask_balances", psio::to_pssz(&())),
        not_ours
    );
    let mut host = Host::start_as("");
    assert_eq!(
        host.sendable(),
        Err("not-signed-in: sign in first".to_string())
    );
    assert_eq!(
        host.ask_balances(),
        Err("not-signed-in: sign in first".to_string())
    );
    assert_eq!((host.balances_asked, host.read_asked), (0, 0));
}

// ---- until when a transfer can be received ----

#[test]
fn a_transfer_sent_says_until_when_it_can_be_received_and_whether_that_has_passed() {
    const DAY: u64 = 86_400;
    let sent_at: u64 = 1_797_000_000;
    let mut host = Host::start();
    // (The device's clock, which the harness sets.)
    broker::set_now(sent_at * 1000);
    host.sends("cfe", 7, "10", 1000, &there(), "bob", 3);
    host.sends("cfe", 7, "5", 500, &there(), "bob", 22);
    // UNTIL: when this device sent it, plus the days it was given.
    // (The newest first: of two sent in one second, the later number.)
    let rows = host.sent();
    assert_eq!(
        rows.iter()
            .map(|row| (row.seq, row.expires, row.expired))
            .collect::<Vec<_>>(),
        [
            (1, (sent_at + 22 * DAY) as i64, false),
            (0, (sent_at + 3 * DAY) as i64, false)
        ]
    );
    // One second before the first's time: not yet. At it: expired; the other not.
    broker::set_now((sent_at + 3 * DAY) * 1000 - 1);
    assert!(!host.status(&there(), 0).unwrap().expired);
    broker::set_now((sent_at + 3 * DAY) * 1000);
    let first = host.status(&there(), 0).unwrap();
    assert_eq!(
        (first.expires, first.expired, first.state.as_str()),
        ((sent_at + 3 * DAY) as i64, true, state::SENT)
    );
    assert!(!host.status(&there(), 1).unwrap().expired);
    // EXPIRED IS NOT VOIDED: it cannot be taken back until this chain is told.
    assert_eq!(host.take_back(&there(), 0), Err("That transfer cannot be taken back yet: it has not been voided on the other chain, or this chain has not been told. Until it expires it can still be received there.".to_string()));
    // Told (the void recorded): it can be taken back, and the time stays what it was.
    let body = host.sent_events[0].body.clone();
    host.voids.push(VoidRow {
        channel: channel_of(&there()),
        seq: 0,
        body_hash: sha256(&body).into(),
        refunded: false,
    });
    let voided = host.status(&there(), 0).unwrap();
    assert_eq!(
        (voided.state.as_str(), voided.expires, voided.expired),
        (state::CAN_TAKE_BACK, (sent_at + 3 * DAY) as i64, true)
    );
    assert_eq!(host.applied.len(), 2, "only the two sends were signed");
}

// ---- another chain, as it is shown ----

#[test]
fn a_chain_is_shown_by_the_name_it_has_proven_and_the_provider_entered() {
    let mut host = Host::start_as("bob");
    host.providers
        .insert(there(), "chain-b.example".to_string());
    // NOTHING PROVEN YET: no name, and the provider.
    assert_eq!(
        host.chain(&there()),
        Ok(ChainSeen {
            chain: there(),
            provider: "chain-b.example".to_string(),
            ..ChainSeen::default()
        })
    );
    // A NAME PROVEN, and when (the other chain's clock).
    host.names
        .insert(there(), ("ChainB".to_string(), 1_797_000_000, Vec::new()));
    let seen = host
        .chain(&format!(" {}\n", there().to_uppercase()))
        .unwrap();
    assert_eq!(
        seen,
        ChainSeen {
            chain: there(),
            name: "ChainB".to_string(),
            name_time: 1_797_000_000,
            same_name: false,
            provider: "chain-b.example".to_string(),
            problem: String::new()
        }
    );
    // ANOTHER CHAIN HERE USES THE SAME NAME: said, so that a page never
    // shows the name alone.
    host.names.insert(
        there(),
        (
            "ChainB".to_string(),
            1_797_000_000,
            vec![channel_of(&third())],
        ),
    );
    assert!(host.chain(&there()).unwrap().same_name);
    // With no provider entered: none.
    host.providers.clear();
    assert_eq!(host.chain(&there()).unwrap().provider, "");
    // Relay's plugin was asked of that chain, by its id in hex, ON THE
    // CHANNEL THIS CHAIN'S PRODUCERS ENDORSED FOR IT (the played relay
    // asserts it: never none); the provider came with its answer, not by
    // a second question.
    assert!(host
        .queries
        .iter()
        .any(|q| q.contains(&format!(r#"channel(chain: "{}")"#, there()))));
    assert_eq!(host.described_asked, vec![there(); 4]);
    assert!(host.provider_asked.is_empty());
    // What is not a chain's id is not asked of relay at all.
    assert_eq!(host.chain("bbbb"), Err(NOT_AN_ID.to_string()));
    assert_eq!(host.described_asked.len(), 4);
    host.nothing_signed();
    assert!(host.open.is_empty());
}

#[test]
fn where_the_relay_app_cannot_say_a_chains_name_its_provider_is_still_read() {
    let mut host = Host::start_as("bob");
    host.providers
        .insert(there(), "chain-b.example".to_string());
    host.names
        .insert(there(), ("ChainB".to_string(), 1_797_000_000, Vec::new()));
    // NO CHANNEL IS ENDORSED FOR THAT CHAIN: relay is not asked what it
    // calls itself (there is no channel to ask on); the bridge's own
    // sentence is the problem, and the provider is read alone.
    host.endorsed = vec![third()];
    let seen = host.chain(&there()).unwrap();
    assert_eq!(
        (
            seen.name.as_str(),
            seen.provider.as_str(),
            seen.problem.as_str()
        ),
        ("", "chain-b.example", NO_CHANNEL)
    );
    assert!(host.described_asked.is_empty());
    assert_eq!(
        host.provider_asked,
        [("provider".to_string(), there(), String::new())]
    );
    host.endorsed.push(there());
    // An older relay app's plugin, which has no such call: its sentence, and the provider.
    host.describes = Describes::NoSuchMethod;
    let seen = host.chain(&there()).unwrap();
    assert_eq!(
        (
            seen.name.as_str(),
            seen.provider.as_str(),
            seen.problem.as_str()
        ),
        ("", "chain-b.example", "no such method: described")
    );
    // IT FAILS: its sentence is the problem (without the kind of failure
    // before it), and the provider is still read.
    host.describes = Describes::Fails(
        "no-channel: the bridge has declared no channel for that chain".to_string(),
    );
    let seen = host.chain(&there()).unwrap();
    assert_eq!(
        (
            seen.name.as_str(),
            seen.provider.as_str(),
            seen.problem.as_str()
        ),
        (
            "",
            "chain-b.example",
            "no-channel: the bridge has declared no channel for that chain"
        )
    );
    host.describes = Describes::Fails(
        "not-allowed: relay.chain-b.example is not on your list of outside hosts".to_string(),
    );
    assert_eq!(
        host.chain(&there()).unwrap().problem,
        "relay.chain-b.example is not on your list of outside hosts"
    );
    // The relay app is not there at all: the problem, and no provider.
    host.relay_fails = Some("no such app: relay".to_string());
    let seen = host.chain(&there()).unwrap();
    assert_eq!(
        (
            seen.chain.clone(),
            seen.provider.as_str(),
            seen.problem.as_str()
        ),
        (there(), "", "no such app: relay")
    );
}

#[test]
fn the_chains_a_device_knows_are_those_it_sent_to_and_those_a_kept_link_is_from() {
    let mut host = Host::start();
    assert_eq!(host.chains(), Ok(Vec::new()), "none yet");
    assert!(host.described_asked.is_empty());
    // Sent to one chain (twice), a link kept from another, and one from the first.
    host.sends("cfe", 7, "10", 1000, &there(), "bob", 7);
    host.sends("cfe", 7, "5", 500, &there(), "bob", 7);
    host.add_link(&third(), 3, "").unwrap();
    host.add_link(&there(), 9, "").unwrap();
    host.providers
        .insert(there(), "chain-b.example".to_string());
    host.names
        .insert(third(), ("ChainC".to_string(), 1_797_000_000, Vec::new()));
    let listed = host.chains().unwrap();
    // EACH ONCE: those sent to first, then those a link is from.
    assert_eq!(
        listed,
        [
            ChainSeen {
                chain: there(),
                provider: "chain-b.example".to_string(),
                ..ChainSeen::default()
            },
            ChainSeen {
                chain: third(),
                name: "ChainC".to_string(),
                name_time: 1_797_000_000,
                ..ChainSeen::default()
            },
        ]
    );
    assert_eq!(host.described_asked, [there(), third()]);
    // A link forgotten: its chain is no longer listed.
    host.view("forget_link", psio::to_pssz(&(third(), 3u64)))
        .unwrap();
    assert_eq!(
        host.chains()
            .unwrap()
            .iter()
            .map(|seen| seen.chain.clone())
            .collect::<Vec<_>>(),
        [there()]
    );
    // One that relay's plugin cannot describe is still listed, with why.
    host.describes = Describes::Fails("no such app: relay".to_string());
    host.relay_fails = Some("no such app: relay".to_string());
    assert_eq!(
        host.chains(),
        Ok(vec![ChainSeen {
            chain: there(),
            problem: "no such app: relay".to_string(),
            ..ChainSeen::default()
        }])
    );
    assert_eq!(host.applied.len(), 2, "only the two sends were signed");
}

#[test]
fn chains_are_for_the_bridges_own_view_and_nobody_signed_in_has_none() {
    let mut host = Host::start();
    host.sends("cfe", 7, "10", 1000, &there(), "bob", 7);
    // Another app's view is refused both.
    let not_ours = Err("this is for the Bridge app's own view".to_string());
    assert_eq!(
        host.call_on("shop", "shop/view", "chains", psio::to_pssz(&())),
        not_ours
    );
    assert_eq!(
        host.call_on("shop", "shop", "chain", psio::to_pssz(&(there(),))),
        not_ours
    );
    assert!(host.described_asked.is_empty());

    // NOBODY SIGNED IN: the list is empty (it is an account's own, kept
    // on this device), and relay is not asked. One chain, named by its
    // id (a link opened and not kept names one), is shown to anybody.
    let mut host = Host::start_as("");
    host.providers
        .insert(there(), "chain-b.example".to_string());
    assert_eq!(host.chains(), Ok(Vec::new()));
    assert!(host.described_asked.is_empty());
    assert_eq!(host.chain(&there()).unwrap().provider, "chain-b.example");
}

#[test]
fn a_chains_name_is_proven_by_the_relay_app_on_the_endorsed_channel() {
    let mut host = Host::start_as("bob");
    host.providers
        .insert(there(), "chain-b.example".to_string());
    assert_eq!(host.chain(&there()).unwrap().name, "");
    // PROVE ITS NAME: relay's plugin is asked, with the chain (hex,
    // whatever case it was given in) and the endorsed channel (the played
    // relay asserts it); it submits its own transaction, the bridge none.
    assert_eq!(
        host.view(
            "prove_name",
            psio::to_pssz(&(format!(" {} ", there().to_uppercase()),))
        )
        .map(drop),
        Ok(())
    );
    assert_eq!(host.names_asked, [there()]);
    host.nothing_signed();
    assert!(host.open.is_empty());
    assert_eq!(host.events, ["transfers_changed"]);
    // And the chain is then shown by it.
    let seen = host.chain(&there()).unwrap();
    assert_eq!(
        (seen.name.as_str(), seen.name_time),
        ("network", 1_797_000_000)
    );
    // RELAY'S FAILURES, UNCHANGED: nothing to prove yet; a host that is not allowed.
    for words in [
        "not-ready: that chain has proven no name on this channel yet",
        NOT_ALLOWED,
        NO_PROVIDER,
    ] {
        host.name_fails = Some(words.to_string());
        assert_eq!(
            host.view("prove_name", psio::to_pssz(&(there(),)))
                .map(drop),
            Err(words.to_string())
        );
    }
    assert_eq!(host.events.len(), 1, "a refused one tells nobody");
    // No channel endorsed for that chain: the bridge's sentence, and relay is not asked.
    host.name_fails = None;
    host.endorsed.clear();
    let asked = host.names_asked.len();
    assert_eq!(
        host.view("prove_name", psio::to_pssz(&(there(),)))
            .map(drop),
        Err(NO_CHANNEL.to_string())
    );
    assert_eq!(
        host.view("prove_name", psio::to_pssz(&("bbbb".to_string(),)))
            .map(drop),
        Err(NOT_AN_ID.to_string())
    );
    assert_eq!(host.names_asked.len(), asked);
    // WHO MAY: the bridge's own view, with somebody signed in.
    assert_eq!(
        host.call_on(
            "shop",
            "shop/view",
            "prove_name",
            psio::to_pssz(&(there(),))
        ),
        Err("this is for the Bridge app's own view".to_string())
    );
    let mut host = Host::start_as("");
    assert_eq!(
        host.view("prove_name", psio::to_pssz(&(there(),)))
            .map(drop),
        Err("not-signed-in: sign in first".to_string())
    );
    assert!(host.names_asked.is_empty());
}

// ---- the wallet is ASKED for the transfer (the skill's "Asking another app for something") ----

#[test]
fn send_asks_the_wallet_and_with_its_yes_it_is_one_transaction_of_both_apps() {
    // STEPS 1, 2 (a permission covers it) and 7: the wallet adds ITS OWN
    // transfer to the bridge's transaction and says yes; ONE transaction.
    let mut host = Host::start();
    let receipt = host.sends("cfe", 7, "10", 1000, &there(), "bob", 7);
    assert_eq!(host.payments_asked.len(), 1);
    assert_eq!(
        (host.payments_asked[0].0, host.payments_asked[0].1.as_str()),
        (7, "10.00")
    );
    assert_eq!(host.called(), [[BRIDGE_OPEN, TOKENS_TRANSFER, BRIDGE_SEND]]);
    assert_eq!(
        host.applied,
        vec![logic::send_actions(
            account("alice"),
            7,
            1000,
            &[0xbb; 32],
            account("bob"),
            7,
            false
        )]
    );
    assert_eq!((host.dropped, host.open.len()), (0, 0));
    assert_eq!(receipt.seq, Some(0));
    // Open already: the wallet is asked all the same, and `open` is not in it.
    host.opened.push(7);
    host.sends("7", 7, "2.5", 250, &there(), "bob", 3);
    assert_eq!(host.called()[1], [TOKENS_TRANSFER, BRIDGE_SEND]);
    assert_eq!(
        host.payments_asked[1].1, "2.50",
        "the amount goes to the wallet with the token's places"
    );
    // What the bridge refuses itself is refused BEFORE the wallet is asked.
    assert_eq!(
        host.send("cfe", "0", &there(), "bob", 7),
        Err("amount must be more than zero".to_string())
    );
    assert_eq!(host.send("9", "1", &there(), "bob", 7), Err("only a token its issuer can no longer take back (unrecallable) can be sent to another chain".to_string()));
    assert_eq!(host.payments_asked.len(), 2);
}

#[test]
fn where_the_wallet_needs_the_person_nothing_is_signed_and_its_failure_is_passed_up_as_it_is() {
    // STEP 2 (no permission) and STEP 3: the wallet recorded the request
    // and refuses `needs-user` with its id. The bridge adds nothing to
    // that: the page reads the app and the id out of these very words.
    let mut host = Host::start();
    let wallets = "needs-user: tokens Zq3_k-81AbCdEfGh: bridge asks to move 10.00 cfe: that is yours to decide, in tokens";
    host.pays = Pays::NeedsUser(wallets.to_string());
    assert_eq!(
        host.send("cfe", "10", &there(), "bob", 7),
        Err(wallets.to_string()),
        "byte for byte, kind and id and words"
    );
    host.nothing_signed();
    assert_eq!(
        (host.dropped, host.open.len()),
        (1, 0),
        "the transaction the bridge opened (its `open` already in it) is dropped"
    );
    assert!(
        host.sent().is_empty() && host.events.is_empty(),
        "nothing is kept as sent, and no view is told of a transfer"
    );
    // The failure keeps ITS KIND for a view that asks.
    let failure = psibase_client_plugin::Error::new(wallets);
    assert_eq!(failure.kind(), psibase_client_plugin::kind::NEEDS_USER);
    assert_eq!(
        failure.needed(),
        Some(("tokens", "Zq3_k-81AbCdEfGh")),
        "the app to go to and the request's id"
    );

    // STEP 7: THE PERSON APPROVED IN THE WALLET; asked again, the same:
    // the wallet adds its action and it is ONE transaction.
    host.pays = Pays::Covered;
    let receipt = host.sends("cfe", 7, "10", 1000, &there(), "bob", 7);
    assert_eq!(host.payments_asked.len(), 2);
    assert_eq!(
        (host.payments_asked[0].0, &host.payments_asked[0].1),
        (host.payments_asked[1].0, &host.payments_asked[1].1),
        "the same request, asked again"
    );
    assert_eq!(host.called(), [[BRIDGE_OPEN, TOKENS_TRANSFER, BRIDGE_SEND]]);
    assert_eq!(receipt.seq, Some(0));
    assert_eq!(host.sent().len(), 1);
    assert_eq!(host.dropped, 1);

    // ANY OTHER FAILURE of the wallet's is passed up the same way, and the transaction dropped.
    host.pays = Pays::Fails("bridge has 8 requests waiting for alice in the wallet already: no more are taken until those are decided or run out".to_string());
    assert_eq!(host.send("cfe", "1", &there(), "bob", 7), Err("bridge has 8 requests waiting for alice in the wallet already: no more are taken until those are decided or run out".to_string()));
    assert_eq!(
        (host.applied.len(), host.dropped, host.open.len()),
        (1, 2, 0)
    );
}

#[test]
fn a_no_in_the_wallet_is_declined_in_one_sentence_and_nothing_is_sent() {
    // The skill: "A decline is remembered for that request only. A must
    // take no without asking again in a loop."
    let mut host = Host::start();
    host.pays = Pays::Declined;
    assert_eq!(
        host.send("cfe", "10", &there(), "bob", 7),
        Err("declined: You declined it in your wallet. Nothing was sent.".to_string())
    );
    host.nothing_signed();
    assert_eq!(
        (host.payments_asked.len(), host.dropped, host.open.len()),
        (1, 1, 0),
        "asked ONCE; the opened transaction dropped"
    );
    assert!(host.sent().is_empty() && host.events.is_empty());
}

#[test]
fn take_back_gives_a_voided_transfer_back_into_what_the_bridge_holds_with_the_bridges_action_alone()
{
    let mut host = Host::start();
    host.sends("cfe", 7, "10", 1000, &there(), "bob", 1);
    let body = host.sent_events[0].body.clone();
    let call = |host: &mut Host, to: &str, seq: u64| -> Result<Receipt, String> {
        host.view("take_back", psio::to_pssz(&(to.to_string(), seq)))
            .map(|bytes| psio::from_pssz(&bytes).unwrap())
    };
    // Not voided: refused.
    assert_eq!(call(&mut host, &there(), 0), Err("That transfer cannot be taken back yet: it has not been voided on the other chain, or this chain has not been told. Until it expires it can still be received there.".to_string()));
    host.voids.push(VoidRow {
        channel: channel_of(&there()),
        seq: 0,
        body_hash: sha256(&body).into(),
        refunded: false,
    });
    // ONE transaction: the bridge's `refund` ALONE, with the transfer's
    // own body. Nothing of the wallet's.
    let given = call(&mut host, &there(), 0).unwrap();
    assert_eq!(
        host.applied[1],
        vec![logic::refund(&channel_bytes(&there()), 0, &body)]
    );
    assert_eq!(host.called()[1], [BRIDGE_REFUND]);
    assert_eq!(given.text, "Given back: 10.00 cfe is held for you by the bridge. Take it into your balance under “Received, not yet in your balance”.");
    // IT IS IN THE DEPOSIT, where the person sees it and takes it out.
    assert_eq!(
        host.deposits(),
        vec![Deposit {
            token: 7,
            token_name: "cfe".to_string(),
            amount: "10.00".to_string(),
            units: 1000
        }]
    );
    assert_eq!(host.status(&there(), 0).unwrap().state, state::TAKEN_BACK);
    assert_eq!(
        host.events
            .iter()
            .filter(|e| *e == "transfers_changed")
            .count(),
        2
    );
    // ONCE; and what is no transfer of this device's.
    assert_eq!(
        call(&mut host, &there(), 0),
        Err("that transfer was taken back already".to_string())
    );
    assert_eq!(
        call(&mut host, &there(), 5),
        Err("no transfer number 5 to that chain was sent from this device".to_string())
    );
    assert_eq!(call(&mut host, "bbbb", 0), Err(NOT_AN_ID.to_string()));
    assert_eq!(host.applied.len(), 2);
    assert_eq!(
        host.call_on(
            "shop",
            "shop/view",
            "take_back",
            psio::to_pssz(&(there(), 0u64, String::new()))
        ),
        Err("this is for the Bridge app's own view".to_string())
    );
}

#[test]
fn what_the_other_networks_page_reported_is_kept_on_the_device_and_shown_as_its_word() {
    let mut host = Host::start();
    host.sends("cfe", 7, "10", 1000, &there(), "bob", 7);
    assert!(!host.sent()[0].arrived, "never told: on its way");
    let applied = host.applied.len();
    host.view("arrived", psio::to_pssz(&(there(), 0u64, String::new())))
        .unwrap();
    assert!(host.sent()[0].arrived);
    assert_eq!(host.sent()[0].arrived_by, "");
    // WHO DELIVERED IT THERE, as that page said: an account of the other
    // network. What does not read as an account's name is not kept.
    host.view(
        "arrived",
        psio::to_pssz(&(there(), 0u64, "Not A Name".to_string())),
    )
    .unwrap();
    assert_eq!(host.sent()[0].arrived_by, "");
    host.view(
        "arrived",
        psio::to_pssz(&(there(), 0u64, "other111".to_string())),
    )
    .unwrap();
    assert_eq!(host.sent()[0].arrived_by, "other111");
    host.view("arrived", psio::to_pssz(&(there(), 0u64, String::new())))
        .unwrap();
    assert_eq!(
        host.sent()[0].arrived_by,
        "other111",
        "a later report that names nobody takes nothing away"
    );
    assert_eq!(
        host.status(&there(), 0).unwrap().state,
        state::SENT,
        "what this network itself knows is unchanged"
    );
    assert_eq!(
        host.applied.len(),
        applied,
        "nothing is signed: it is the device's note"
    );
    // Said again: nothing more. A transfer this device did not send: refused.
    host.view("arrived", psio::to_pssz(&(there(), 0u64, String::new())))
        .unwrap();
    assert_eq!(
        host.view("arrived", psio::to_pssz(&(there(), 5u64, String::new()))),
        Err("no transfer number 5 to that network was sent from this device".to_string())
    );
    assert_eq!(
        host.call_on(
            "shop",
            "shop/view",
            "arrived",
            psio::to_pssz(&(there(), 0u64, String::new()))
        ),
        Err("this is for the Bridge app's own view".to_string())
    );
}

// ---- a client with no second window: a network by its address ----

#[test]
fn a_network_is_seen_by_its_address_and_sent_to_only_once_it_is_kept() {
    let mut host = Host::start();
    let meet = |host: &mut Host, network: &str| -> Result<ChainSeen, String> {
        host.view("meet", psio::to_pssz(&(network.to_string(),)))
            .map(|bytes| psio::from_pssz(&bytes).unwrap())
    };
    let send_to = |host: &mut Host, to: &str| -> Result<SendReceipt, String> {
        host.paid_from = Default::default();
        host.view(
            "send_to",
            psio::to_pssz(&(
                "cfe".to_string(),
                "10".to_string(),
                to.to_string(),
                7u16,
                PaidFrom::default(),
            )),
        )
        .map(|bytes| psio::from_pssz(&bytes).unwrap())
    };
    // NOT SEEN YET: nothing is sent to it, and it is said what to do. Nothing was asked of anybody.
    assert_eq!(send_to(&mut host, "bob@closed.localhost"), Err("not-met: You have not sent to closed.localhost before. Look at it first (meet closed.localhost), then send.".to_string()));
    for bad in ["bob", "bob@", "@closed.localhost", "bob@a@b"] {
        assert!(send_to(&mut host, bad).is_err(), "{bad}");
    }
    assert!(host.outside_asked.is_empty());
    host.nothing_signed();
    // SEEN: the network is asked which chain it is (one request, to its relay host), and what THIS chain has of that chain is shown.
    host.outside.insert(
        "relay.closed.localhost".to_string(),
        format!(r#"{{"data":{{"chainId":"{}"}}}}"#, there()),
    );
    host.names
        .insert(there(), ("closed".to_string(), 1_797_000_000, Vec::new()));
    let seen = meet(&mut host, "Closed.Localhost").unwrap();
    assert_eq!(
        (
            seen.chain.as_str(),
            seen.name.as_str(),
            seen.provider.as_str()
        ),
        (there().as_str(), "closed", "closed.localhost")
    );
    assert_eq!(
        host.outside_asked,
        [(
            "relay.closed.localhost".to_string(),
            "POST".to_string(),
            "/graphql".to_string(),
            "query { chainId }".to_string()
        )]
    );
    // Seeing keeps nothing: it is still not sent to.
    assert!(send_to(&mut host, "bob@closed.localhost")
        .unwrap_err()
        .starts_with("not-met: "));
    // KEPT (the user saw it named): sent, as `send` to that chain.
    host.use_provider("closed.localhost", &there()).unwrap();
    send_to(&mut host, " Bob@closed.localhost ").unwrap();
    assert!(
        host.called().last().unwrap().contains(&BRIDGE_SEND),
        "{:?}",
        host.names()
    );
    assert_eq!(
        host.payments_asked.len(),
        1,
        "the wallet was asked as for any send"
    );
    // Kept: answered without asking the network again.
    assert_eq!(meet(&mut host, "closed.localhost").unwrap().chain, there());
    assert_eq!(host.outside_asked.len(), 1);

    // A network this chain has no connection to, one that says nothing, one that says it is this chain, one not on the user's list.
    host.outside.insert(
        "relay.far.example".to_string(),
        format!(r#"{{"data":{{"chainId":"{}"}}}}"#, chain(0xdd)),
    );
    assert_eq!(
        meet(&mut host, "far.example"),
        Err(
            "This network has no connection to far.example yet: nothing can be sent there."
                .to_string()
        )
    );
    host.outside
        .insert("relay.mute.example".to_string(), "{}".to_string());
    assert_eq!(
        meet(&mut host, "mute.example"),
        Err("mute.example did not say which network it is: check the address".to_string())
    );
    host.outside.insert(
        "relay.self.example".to_string(),
        format!(r#"{{"data":{{"chainId":"{}"}}}}"#, here()),
    );
    assert_eq!(
        meet(&mut host, "self.example"),
        Err("self.example is this network: a transfer goes to another".to_string())
    );
    assert!(meet(&mut host, "unlisted.example")
        .unwrap_err()
        .starts_with("not-allowed: "));
}

// ---- what the bridge says of a token ----

#[test]
fn the_bridge_says_of_a_token_what_this_chain_holds_and_nothing_it_does_not_know() {
    use bridge_client_plugin::api::About;
    let mut host = Host::start();
    host.wrapped.push((there(), 3, 12));
    host.providers.insert(there(), "chainb.example".to_string());
    let about = |host: &mut Host, token: &str| -> About {
        psio::from_pssz(
            &host
                .view("about", psio::to_pssz(&(token.to_string(),)))
                .unwrap(),
        )
        .unwrap()
    };
    // A BRIDGE TOKEN, by the number the wallet's link names it by: where it comes from, as that chain is shown, and its number there.
    let wrapped = about(&mut host, "12");
    assert_eq!(
        (
            wrapped.exists,
            wrapped.bridged,
            wrapped.token,
            wrapped.token_name.as_str(),
            wrapped.home_token
        ),
        (true, true, 12, "#12", 3)
    );
    assert_eq!(
        (wrapped.home.chain.as_str(), wrapped.home.provider.as_str()),
        (there().as_str(), "chainb.example")
    );
    // NOT KNOWN HERE: a transfer does not carry its name or its issuer there.
    assert_eq!(
        (wrapped.home_name.as_str(), wrapped.home_issuer.as_str()),
        ("", "")
    );
    assert_eq!(wrapped.same_name, "");
    // ANOTHER BRIDGE TOKEN HERE HAS THE NAME THIS ONE WOULD HAVE: said, by that token as it is shown.
    host.same_name.insert(12, 8);
    assert_eq!(about(&mut host, "12").same_name, "tea");
    host.same_name.clear();
    // A token of this chain, by its name: it is no bridge token.
    let own = about(&mut host, "cfe");
    assert_eq!(
        (own.exists, own.bridged, own.token, own.token_name.as_str()),
        (true, false, 7, "cfe")
    );
    assert_eq!(own.home, ChainSeen::default());
    // No such token, nothing, or what is no name: said as that, not as a failure.
    for none in ["nosuch", "", "   ", &"x".repeat(40)] {
        assert_eq!(about(&mut host, none), About::default());
    }
    // A BRIDGE TOKEN BY THE NAME THE BRIDGE GAVE IT, as the wallet's link to its terms has it
    // (`https://bridge.<network>/token/alpha-psi/terms` for the token the wallet calls `bridge.alpha-psi`): the
    // word is the bridge's own name of a token. (The fault, met in the browser: the word handed to the wallet as
    // a person types one, which reads it as the token `alpha-psi` of an account `alpha-psi`, so the page the
    // wallet's own link opens said "no such token".)
    host.tokens.push(token(14, "bridge.alpha-psi", true, true));
    host.wrapped.push((there(), 1, 14));
    let named = about(&mut host, "alpha-psi");
    assert_eq!(
        (
            named.exists,
            named.bridged,
            named.token,
            named.token_name.as_str(),
            named.home_token
        ),
        (true, true, 14, "bridge.alpha-psi", 1)
    );
    // (A word under which the bridge has no token is still read as the wallet reads it: `cfe` above.)
    assert_eq!(
        logic::named_by_bridge("alpha-psi").as_deref(),
        Some("bridge.alpha-psi")
    );
    for as_typed in [
        "12",
        "#12",
        "alice.gold",
        "alice.#7",
        "",
        "Gold",
        "two words",
        &"x".repeat(19),
    ] {
        assert_eq!(logic::named_by_bridge(as_typed), None, "{as_typed}");
    }
    // NOBODY NEED BE SIGNED IN, and nothing is signed.
    host.nothing_signed();
    let mut out = Host::start_as("");
    out.wrapped.push((there(), 3, 12));
    assert!(about(&mut out, "12").bridged);
}

// ---- take: the wallet is asked ----

const ACCEPT_NEEDS: &str = "needs-user: tokens Acc3pt_0123456789: bridge asks to have you hold #12: that is yours to decide, in tokens";
const HOME_NEEDS: &str = "needs-user: tokens H0me_0123456789ab: bridge asks to move 2.50 #12: that is yours to decide, in tokens";

#[test]
fn a_take_of_a_token_not_held_yet_asks_the_wallet_for_the_acceptance_first_and_passes_its_answer_up(
) {
    let mut host = Host::start_as("bob");
    host.wrapped.push((there(), 3, 12));
    host.deposits.insert(12, 250);
    // THE USER HAS TO DECIDE (asked once per token): the wallet's failure, kind and id and words, as it is.
    host.accepts = Accepts::NeedsUser(ACCEPT_NEEDS.to_string());
    assert_eq!(host.take(12), Err(ACCEPT_NEEDS.to_string()));
    assert_eq!(
        (
            host.accepts_asked.len(),
            host.takes_asked.len(),
            host.dropped,
            host.open.len()
        ),
        (1, 0, 1, 0),
        "the movement is not asked for before the acceptance is had"
    );
    host.nothing_signed();
    // APPROVED: the wallet adds its `accept`, which is A TRANSACTION OF ITS OWN, submitted then (an
    // approval is used up when the wallet adds its action); then the movement home is asked for,
    // and the user has to decide that too.
    host.accepts = Accepts::Added;
    host.takes = Pays::NeedsUser(HOME_NEEDS.to_string());
    assert_eq!(host.take(12), Err(HOME_NEEDS.to_string()));
    assert_eq!(host.called(), [[TOKENS_ACCEPT]]);
    assert_eq!(
        host.applied[0],
        logic::take_actions(account("bob"), 12, 250)[..1]
    );
    assert_eq!((host.takes_asked.len(), host.open.len()), (1, 0));
    // APPROVED TOO: held by now, so nothing more is accepted; the wallet's transfer out of what the bridge holds.
    host.takes = Pays::Covered;
    let taken = host.take(12).unwrap();
    assert_eq!(host.called(), [[TOKENS_ACCEPT], [TOKENS_TRANSFER]]);
    assert_eq!(
        host.applied[1],
        logic::take_actions(account("bob"), 12, 250)[1..]
    );
    assert_eq!(taken.text, "2.50 #12 is in your balance.");
    assert!(host.deposits().is_empty() && host.open.is_empty());
}

#[test]
fn a_no_in_the_wallet_to_a_take_is_said_once_and_it_stays_held_by_the_bridge() {
    let mut host = Host::start_as("bob");
    host.wrapped.push((there(), 3, 12));
    host.deposits.insert(12, 250);
    let declined = Err(
        "declined: You declined it in your wallet. It stays held for you by the bridge."
            .to_string(),
    );
    // No to holding the token: the movement is not asked for.
    host.accepts = Accepts::Declined;
    assert_eq!(host.take(12), declined);
    assert_eq!((host.takes_asked.len(), host.open.len()), (0, 0));
    // No to the movement.
    host.accepts = Accepts::Held;
    host.takes = Pays::Declined;
    assert_eq!(host.take(12), declined);
    host.nothing_signed();
    assert_eq!(host.deposits()[0].units, 250);
    // Any other failure of the wallet's: its words.
    host.takes = Pays::Fails("out of what bridge holds for you, it may ask only to bring your tokens into your own balance".to_string());
    assert_eq!(host.take(12), Err("out of what bridge holds for you, it may ask only to bring your tokens into your own balance".to_string()));
    assert!(host.open.is_empty());
}

// ---- where a send is paid from ----

#[test]
fn a_token_is_listed_with_where_the_wallet_says_it_can_be_paid_from() {
    let mut host = Host::start();
    // (The tag of the sub-account named `rent`: the name's code.)
    let rent = tokens_client_api::tag_of_name("rent").unwrap();
    let wallets = |what: &str, trustee: &str, kind: u8, tag: u64, name: &str, amount: &str| {
        tokens_client_api::Source {
            what: what.to_string(),
            from: tokens_client_api::Address {
                trustee: trustee.to_string(),
                beneficiary: "alice".to_string(),
                kind,
                tag,
                name: name.to_string(),
            },
            name: name.to_string(),
            amount: amount.to_string(),
            units: 0,
            whole_only: false,
        }
    };
    // Token 8: nothing in the balance, something in a sub-account: it is still something to send.
    host.balances = vec![
        (7, "120.00".to_string()),
        (8, "0.00".to_string()),
        (10, "0.00".to_string()),
    ];
    host.sources = vec![
        (
            7,
            wallets("sub-account", "alice", 16, rent, "rent", "40.00"),
        ),
        (7, wallets("holding", "shop", 20, 0, "", "2.50")),
        // What the bridge itself already holds for her to send: said as that.
        (7, wallets("holding", "bridge", 16, 0, "", "3.00")),
        (8, wallets("sub-account", "alice", 17, rent, "rent", "9.00")),
    ];
    let listed = host.sendable().unwrap();
    assert_eq!(
        listed.iter().map(|token| token.token).collect::<Vec<_>>(),
        [7, 8],
        "a token with nothing anywhere is left out"
    );
    let said: Vec<_> = listed[0]
        .sources
        .iter()
        .map(|s| {
            (
                s.what.as_str(),
                s.from.trustee.as_str(),
                s.from.kind,
                s.name.as_str(),
                s.amount.as_str(),
            )
        })
        .collect();
    assert_eq!(
        said,
        [
            ("balance", "", 0, "", "120.00"),
            ("sub-account", "alice", 16, "rent", "40.00"),
            ("holding", "shop", 20, "", "2.50"),
            ("bridge", "bridge", 16, "", "3.00")
        ]
    );
    assert_eq!(listed[0].sources[1].from.tag, rent);
    assert_eq!(
        listed[1]
            .sources
            .iter()
            .map(|s| s.amount.as_str())
            .collect::<Vec<_>>(),
        ["0.00", "9.00"]
    );
    host.nothing_signed();
}

#[test]
fn a_send_is_paid_from_the_place_named_and_what_the_bridge_already_holds_is_sent_without_the_wallet(
) {
    let mut host = Host::start();
    // (The tag of the sub-account named `rent`: the name's code.)
    let rent = tokens_client_api::tag_of_name("rent").unwrap();
    // FROM A SUB-ACCOUNT: the wallet is asked to move it from there (the played wallet checks `from`).
    host.send_from(
        "cfe",
        "10",
        &there(),
        "bob",
        7,
        PaidFrom {
            trustee: "alice".to_string(),
            kind: 16,
            tag: rent,
        },
    )
    .unwrap();
    assert_eq!(host.payments_asked.len(), 1);
    // FROM WHAT THE BRIDGE ALREADY HOLDS for her to send: nothing is moved and the wallet is not asked.
    host.send_from(
        "cfe",
        "2",
        &there(),
        "bob",
        7,
        PaidFrom {
            trustee: "bridge".to_string(),
            kind: 16,
            tag: 0,
        },
    )
    .unwrap();
    assert_eq!(
        host.payments_asked.len(),
        1,
        "the wallet is not asked for what is already there"
    );
    let last = host.applied.last().unwrap();
    assert!(
        last.iter().all(|act| act.service == logic::BRIDGE_ACCOUNT),
        "only the bridge's own actions: {:?}",
        last.iter()
            .map(|act| format!("{}.{}", act.service, act.method))
            .collect::<Vec<_>>()
    );
}

// ---- the proof handed over by the sending chain's page ----

#[test]
fn a_transfer_is_received_with_the_proof_it_was_given_and_nobody_outside_is_asked() {
    let mut host = Host::start_as("carol");
    host.wrapped.push((there(), 3, 12));
    // NO PROVIDER of the sending chain is entered on this device.
    host.provider = false;
    let body = lock(0xbb, 3, 1000, "bob", "alice");
    host.arriving(&there(), 0, &body);
    let proof = given(&there(), 0);
    // Fetched, it cannot be received here: the relay app has nobody to ask.
    assert!(host.receive(&there(), 0, &text(&body)).is_err());
    assert!(host.applied.is_empty() && host.open.is_empty());
    let fetched = host.proofs_asked.len();
    let received = host
        .receive_given(&there(), 0, &text(&body), &proof)
        .unwrap();
    // ONE TRANSACTION, the bridge's `receive`; the bytes went to relay's plugin as they were given.
    assert_eq!(host.called(), [[BRIDGE_RECEIVE]]);
    assert_eq!(host.proofs_given.len(), 1);
    assert_eq!(host.proofs_given[0].1, proof);
    assert_eq!(
        host.proofs_asked.len(),
        fetched,
        "nothing is fetched where the proof is given"
    );
    // For somebody else: it is theirs to take, and is said so.
    assert!(!received.taken, "{}", received.text);
    assert!(host.open.is_empty());
}

#[test]
fn what_is_not_a_proof_is_refused_before_anything_is_opened_and_relays_refusal_drops_the_transaction(
) {
    let mut host = Host::start_as("bob");
    host.wrapped.push((there(), 3, 12));
    let body = lock(0xbb, 3, 1000, "bob", "alice");
    host.arriving(&there(), 0, &body);
    // (Nothing at all is no proof. What is some bytes is relay's to judge.)
    assert_eq!(
        host.receive_given(&there(), 0, &text(&body), b""),
        Err("what was handed over is not a transfer's proof".to_string())
    );
    // More than relay takes: 32 KiB.
    assert_eq!(
        host.receive_given(&there(), 0, &text(&body), &vec![7u8; 32 * 1024 + 1]),
        Err("what was handed over is not a transfer's proof".to_string())
    );
    assert!(host.proofs_given.is_empty() && host.applied.is_empty() && host.open.is_empty());
    // Bytes relay's plugin refuses: its sentence, and the transaction is dropped.
    assert_eq!(
        host.receive_given(&there(), 0, &text(&body), b"junk"),
        Err("those bytes are not a message with its proof".to_string())
    );
    // A proof of ANOTHER transfer than the body: refused before anything is signed.
    let other = lock(0xbb, 3, 5, "bob", "alice");
    host.arriving(&there(), 1, &other);
    assert_eq!(
        host.receive_given(&there(), 0, &text(&body), &given(&there(), 1)),
        Err(
            "This link is not that transfer's: it may be the link of another transfer.".to_string()
        )
    );
    assert!(host.applied.is_empty() && host.open.is_empty());
    assert_eq!(host.dropped, 2);
}

#[test]
fn the_sending_side_exports_a_transfers_proof_from_where_the_other_chain_is() {
    let mut host = Host::start();
    // The receiving chain's window says how far its channel has followed this chain: asked of the bridge's own service.
    let follows: u32 =
        psio::from_pssz(&host.view("follows", psio::to_pssz(&(there(),))).unwrap()).unwrap();
    assert_eq!(follows, 3);
    assert_eq!(
        host.view("follows", psio::to_pssz(&(chain(0xdd),))),
        Err(NO_CHANNEL.to_string())
    );
    // Where relay's plugin cannot (not sent, not provable yet): its own sentence and kind, unchanged.
    host.relay_fails =
        Some("not-ready: that message's block 12 is not proven final yet".to_string());
    assert_eq!(
        host.view("export", psio::to_pssz(&(there(), 0u64, 3u32))),
        Err("not-ready: that message's block 12 is not proven final yet".to_string())
    );
    host.relay_fails = None;
    // BYTES, as relay's plugin gave them: nothing in between makes text of a proof.
    let exported: Vec<u8> = psio::from_pssz(
        &host
            .view("export", psio::to_pssz(&(there(), 0u64, 3u32)))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(exported, given(&here(), 0));
    assert_eq!(host.exports_asked.last(), Some(&(there(), 0, 3)));
}

// ---- take, and what is held ----

#[test]
fn take_moves_all_that_is_in_the_deposit_and_refuses_an_empty_one() {
    let mut host = Host::start_as("bob");
    host.wrapped.push((there(), 3, 12));
    assert_eq!(
        host.take(12),
        Err("nothing of #12 waits in your deposit".to_string())
    );
    assert_eq!(
        host.take(7),
        Err("nothing of cfe waits in your deposit".to_string())
    );
    assert!(host.applied.is_empty() && host.open.is_empty());
    host.deposits.insert(12, 250);
    host.deposits.insert(7, 40);
    // EVERYTHING in the account's deposit, as the chain says it: token 7
    // too, which is no wrapped token and was never sent from this device.
    let listed = host.deposits();
    assert_eq!(
        listed
            .iter()
            .map(|d| (d.token, d.token_name.as_str(), d.units))
            .collect::<Vec<_>>(),
        vec![(7, "cfe", 40), (12, "#12", 250)]
    );
    assert_eq!(
        listed[1],
        Deposit {
            token: 12,
            token_name: "#12".to_string(),
            amount: "2.50".to_string(),
            units: 250
        }
    );
    let taken = host.take(12).unwrap();
    // (He holds the token already: the wallet's transfer home, alone.)
    assert_eq!(
        host.applied,
        vec![logic::take_actions(account("bob"), 12, 250)[1..].to_vec()]
    );
    assert_eq!(host.called(), [[TOKENS_TRANSFER]]);
    assert_eq!(taken.text, "2.50 #12 is in your balance.");
    host.refusals = vec![Some("chain: the receiver rejects this token".to_string())];
    host.deposits.insert(12, 1);
    assert_eq!(
        host.take(12),
        Err("chain: the receiver rejects this token".to_string())
    );
}

#[test]
fn holdings_are_the_wrapped_tokens_here_and_what_is_locked_for_the_chains_sent_to() {
    let mut host = Host::start();
    host.wrapped.push((there(), 3, 12));
    host.wrapped.push((third(), 1, 8));
    host.sends("cfe", 7, "10", 1000, &there(), "bob", 7);
    host.sends("cfe", 7, "5", 500, &there(), "bob", 7);
    host.sends("12", 12, "1", 100, &there(), "bob", 7);
    host.vaults.insert((7, there()), 124_000);
    let holdings = host.holdings();
    // (In the order of their numbers here, as the service lists them.)
    assert_eq!(
        holdings
            .wrapped
            .nodes()
            .map(|w| (
                w.token,
                w.token_name.as_str(),
                w.home_chain.clone(),
                w.home_token
            ))
            .collect::<Vec<_>>(),
        [(8, "tea", third(), 1), (12, "#12", there(), 3)]
    );
    assert_eq!(
        holdings.locked,
        vec![Locked {
            token: 7,
            token_name: "cfe".to_string(),
            chain: there(),
            amount: "1240.00".to_string(),
            units: 124_000
        }]
    );
    // One vault, asked by name.
    let locked: Locked = psio::from_pssz(
        &host
            .view("locked", psio::to_pssz(&(7u32, third())))
            .unwrap(),
    )
    .unwrap();
    assert_eq!((locked.amount.as_str(), locked.units), ("0.00", 0));
}

// ---- the chain's two lists, by pages ----

const FORWARD_ONLY: &str = "this list is read from its start: `first` and `after`";
const NOT_A_CURSOR: &str = "not a cursor of this list";

impl Host {
    /// The tokens the wallet's `token` was asked about since the last
    /// look: one entry a call.
    fn wallet_asked(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.tokens_asked)
    }
    /// The queries made of the bridge's service since the last look.
    fn chain_asked(&mut self) -> Vec<String> {
        std::mem::take(&mut self.queries)
    }
}

fn tokens_of(page: &Connection<Deposit>) -> Vec<u32> {
    page.nodes().map(|deposit| deposit.token).collect()
}

#[test]
fn deposits_come_a_page_at_a_time_and_the_next_page_goes_on_with_no_gap_and_no_repeat() {
    let mut host = Host::start_as("bob");
    // Something of 250 tokens is held for him: more than two pages.
    for token in 1001..=1250u32 {
        host.deposits.insert(token, token as u64);
    }
    host.chain_asked();
    host.wallet_asked();
    // NO PAGE NAMED: the first page, of the most one page holds. Never
    // the whole list.
    let first = host.deposits_page(Page::default()).unwrap();
    assert_eq!(first.edges.len(), 100);
    assert!(first.page_info.has_next_page && !first.page_info.has_previous_page);
    // The chain was asked once, for one page; the wallet once a row.
    let asked = host.chain_asked();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(
        asked[0].contains(r#" deposits(user: "bob", first: 100) "#),
        "{}",
        asked[0]
    );
    assert_eq!(host.wallet_asked().len(), 100);
    // More than a page holds is not given, however many are asked for.
    assert_eq!(host.deposits_page(Page::first(100_000)).unwrap(), first);
    assert!(host.chain_asked()[0].contains(" first: 100) "));
    // THE NEXT PAGE is asked after the cursor the page before gave.
    let second = host
        .deposits_page(Page::after(100, &first.page_info.end_cursor))
        .unwrap();
    assert_eq!(second.edges.len(), 100);
    assert!(second.page_info.has_next_page && second.page_info.has_previous_page);
    let asked = host.chain_asked();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(
        asked[0].contains(r#" deposits(user: "bob", first: 100, after: 1100) "#),
        "{}",
        asked[0]
    );
    let third = host
        .deposits_page(Page::after(100, &second.page_info.end_cursor))
        .unwrap();
    assert_eq!(third.edges.len(), 50);
    assert!(
        !third.page_info.has_next_page,
        "the last page says there is no next"
    );
    // Every deposit once, in the order of the tokens.
    let all: Vec<u32> = [&first, &second, &third]
        .into_iter()
        .flat_map(tokens_of)
        .collect();
    assert_eq!(all, (1001..=1250).collect::<Vec<_>>());
    // (A row's own cursor goes on after that row.)
    let after_a_row = host
        .deposits_page(Page::after(2, &first.edges[0].cursor))
        .unwrap();
    assert_eq!(tokens_of(&after_a_row), [1002, 1003]);
    assert!(after_a_row.page_info.has_next_page);
    // A row is what it was: the wallet's name of the token (it knows
    // none of these) and the amount.
    assert_eq!(
        second.edges[0].node,
        Deposit {
            token: 1101,
            token_name: "#1101".to_string(),
            amount: "1101".to_string(),
            units: 1101
        }
    );
    host.nothing_signed();
}

#[test]
fn the_wrapped_tokens_come_a_page_at_a_time_and_what_is_locked_comes_with_the_first_page() {
    let mut host = Host::start();
    host.sends("cfe", 7, "10", 1000, &there(), "bob", 7);
    host.vaults.insert((7, there()), 1000);
    // 250 tokens of another network have arrived here: more than two pages.
    for n in 0..250u32 {
        host.wrapped.push((there(), 500 + n, 2000 + n));
    }
    host.chain_asked();
    host.wallet_asked();
    // NO PAGE NAMED: the first page, and with it what is locked.
    let first = host.holdings_page(Page::default()).unwrap();
    assert_eq!(first.wrapped.edges.len(), 100);
    assert!(first.wrapped.page_info.has_next_page);
    assert_eq!(first.locked.len(), 1);
    // The chain was asked for one page of the tokens (one row more than
    // the page: that row says there is a next), and for the one vault.
    let asked = host.chain_asked();
    assert_eq!(asked.len(), 2, "{asked:?}");
    assert!(
        asked[0].contains(" wrappedTokens(first: 101) "),
        "{}",
        asked[0]
    );
    // The wallet: once for each token of the page, once for the locked one.
    assert_eq!(host.wallet_asked().len(), 101);
    assert_eq!(
        host.holdings_page(Page::first(100_000)).unwrap(),
        first,
        "more than a page holds is not given"
    );
    host.chain_asked();
    host.wallet_asked();
    // THE NEXT PAGE: the wrapped tokens only. What is locked came with
    // the first, and nothing is asked about it again.
    let second = host
        .holdings_page(Page::after(100, &first.wrapped.page_info.end_cursor))
        .unwrap();
    assert_eq!(second.wrapped.edges.len(), 100);
    assert!(second.wrapped.page_info.has_next_page);
    assert!(second.locked.is_empty());
    let asked = host.chain_asked();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(
        asked[0].contains(" wrappedTokens(first: 101, after: 2099) "),
        "{}",
        asked[0]
    );
    assert_eq!(host.wallet_asked().len(), 100);
    let third = host
        .holdings_page(Page::after(100, &second.wrapped.page_info.end_cursor))
        .unwrap();
    assert_eq!(third.wrapped.edges.len(), 50);
    assert!(
        !third.wrapped.page_info.has_next_page,
        "the last page says there is no next"
    );
    // Every wrapped token once, in the order of their numbers here.
    let all: Vec<u32> = [&first, &second, &third]
        .into_iter()
        .flat_map(|page| page.wrapped.nodes().map(|wrapped| wrapped.token))
        .collect();
    assert_eq!(all, (2000..2250).collect::<Vec<_>>());
    assert_eq!(
        third.wrapped.edges[49].node,
        bridge_client_plugin::api::WrappedToken {
            token: 2249,
            token_name: "#2249".to_string(),
            home_chain: there(),
            home_token: 749
        }
    );
}

#[test]
fn the_wallet_is_asked_once_for_each_token_of_an_answer_however_many_rows_name_it() {
    let mut host = Host::start();
    // ONE TOKEN, TWO ROWS: cfe is held here for two networks.
    host.sends("cfe", 7, "10", 1000, &there(), "bob", 7);
    host.sends("cfe", 7, "5", 500, &third(), "bob", 7);
    host.vaults.insert((7, there()), 1000);
    host.vaults.insert((7, third()), 500);
    host.wallet_asked();
    let holdings = host.holdings();
    assert_eq!(
        holdings
            .locked
            .iter()
            .map(|locked| (
                locked.token,
                locked.token_name.as_str(),
                locked.chain.clone(),
                locked.amount.as_str()
            ))
            .collect::<Vec<_>>(),
        [(7, "cfe", there(), "10.00"), (7, "cfe", third(), "5.00")]
    );
    assert_eq!(host.wallet_asked(), [7], "two rows of one token: one call");
    // N TOKENS, N CALLS: three wrapped tokens, and the one held twice.
    host.wrapped.push((there(), 3, 12));
    host.wrapped.push((third(), 1, 8));
    host.wrapped.push((there(), 4, 31));
    let holdings = host.holdings();
    assert_eq!(
        (holdings.wrapped.edges.len(), holdings.locked.len()),
        (3, 2)
    );
    assert_eq!(host.wallet_asked(), [8, 12, 31, 7]);
    // A page of deposits: five tokens, five calls.
    let mut host = Host::start_as("bob");
    for token in [7, 8, 12, 40, 41] {
        host.deposits.insert(token, 100);
    }
    host.wallet_asked();
    assert_eq!(host.deposits().len(), 5);
    assert_eq!(host.wallet_asked(), [7, 8, 12, 40, 41]);
    // A page of deposits that names a token on two rows: six rows, and
    // still one call for each of the five tokens.
    host.twice = vec![12];
    assert_eq!(
        host.deposits()
            .iter()
            .map(|deposit| deposit.token)
            .collect::<Vec<_>>(),
        [7, 8, 12, 12, 40, 41]
    );
    assert_eq!(host.wallet_asked(), [7, 8, 12, 40, 41]);
}

#[test]
fn an_empty_list_is_one_empty_last_page_and_a_list_that_ends_with_its_page_has_no_next() {
    let mut host = Host::start_as("bob");
    host.chain_asked();
    host.wallet_asked();
    // NOTHING HELD, and no token of another network here.
    assert_eq!(
        host.deposits_page(Page::first(100)).unwrap(),
        Connection::default()
    );
    assert_eq!(
        host.holdings_page(Page::first(100)).unwrap(),
        Holdings::default()
    );
    // (Each asked the chain once, and the wallet about nothing.)
    assert_eq!(host.chain_asked().len(), 2);
    assert!(host.wallet_asked().is_empty());
    // EXACTLY A PAGE of each: the page is the last.
    for n in 1..=100u32 {
        host.deposits.insert(5000 + n, 1);
        host.wrapped.push((there(), n, 7000 + n));
    }
    let deposits = host.deposits_page(Page::first(100)).unwrap();
    assert_eq!(deposits.edges.len(), 100);
    assert!(!deposits.page_info.has_next_page);
    assert_eq!(deposits.page_info.end_cursor, "5100");
    let holdings = host.holdings_page(Page::first(100)).unwrap();
    assert_eq!(holdings.wrapped.edges.len(), 100);
    assert!(!holdings.wrapped.page_info.has_next_page);
    // One more of each, and it is not.
    host.deposits.insert(5101, 1);
    host.wrapped.push((there(), 101, 7101));
    let deposits = host.deposits_page(Page::first(100)).unwrap();
    assert_eq!(deposits.edges.len(), 100);
    assert!(deposits.page_info.has_next_page);
    let holdings = host.holdings_page(Page::first(100)).unwrap();
    assert_eq!(holdings.wrapped.edges.len(), 100);
    assert!(holdings.wrapped.page_info.has_next_page);
}

#[test]
fn a_page_the_service_cut_short_says_more_may_follow_and_the_next_goes_on_where_it_stopped() {
    let mut host = Host::start_as("bob");
    // Six tokens the bridge can hold. He has something of the fifth
    // only, and one page asks about four.
    for token in 21..=26u32 {
        host.deposits.insert(token, 0);
    }
    host.deposits.insert(25, 700);
    host.tokens.push(token(25, "ore", true, true));
    host.scan_most = 4;
    let first = host.deposits_page(Page::first(100)).unwrap();
    assert!(first.edges.is_empty(), "no row among the first four");
    assert!(first.page_info.has_next_page, "and more may follow");
    assert_eq!(
        first.page_info.end_cursor, "24",
        "after the last token asked about"
    );
    let second = host
        .deposits_page(Page::after(100, &first.page_info.end_cursor))
        .unwrap();
    assert_eq!(
        second
            .nodes()
            .map(|deposit| (
                deposit.token,
                deposit.token_name.as_str(),
                deposit.amount.as_str()
            ))
            .collect::<Vec<_>>(),
        [(25, "ore", "7.00")]
    );
    assert!(!second.page_info.has_next_page);
    assert_eq!(second.page_info.end_cursor, "25");
}

#[test]
fn the_chains_lists_are_read_forward_only_and_a_cursor_is_one_they_handed_out() {
    let mut host = Host::start_as("bob");
    host.deposits.insert(7, 40);
    host.wrapped.push((there(), 3, 12));
    host.chain_asked();
    host.wallet_asked();
    // From the back, or before a cursor: refused.
    assert_eq!(
        host.deposits_page(Page::last(10)).unwrap_err(),
        FORWARD_ONLY
    );
    assert_eq!(
        host.deposits_page(Page::before(10, "7")).unwrap_err(),
        FORWARD_ONLY
    );
    assert_eq!(
        host.holdings_page(Page::last(10)).unwrap_err(),
        FORWARD_ONLY
    );
    // A cursor is a token's number, as an answer gave it: anything else
    // is refused, and none of it reaches the query's text.
    let not_one = r#"7) { rows { token } } more: deposits(user: "alice""#;
    assert_eq!(
        host.deposits_page(Page::after(10, not_one)).unwrap_err(),
        NOT_A_CURSOR
    );
    assert_eq!(
        host.holdings_page(Page::after(10, "seven")).unwrap_err(),
        NOT_A_CURSOR
    );
    assert!(
        host.chain_asked().is_empty(),
        "nothing was asked of the chain"
    );
    assert!(host.wallet_asked().is_empty());
    // No rows asked for is one row: a page goes on.
    let one = host.deposits_page(Page::first(0)).unwrap();
    assert_eq!(tokens_of(&one), [7]);
}

/// The bridge's query service, as it is written: the plugin's tests play
/// it, and this is where the played one is held to the real one.
const SERVICE_SOURCE: &str = include_str!("../../query-service/src/lib.rs");

/// A bound the query service declares, by its constant's name.
fn service_bound(name: &str) -> usize {
    let declared = format!("pub const {name}: usize = ");
    let Some((_, rest)) = SERVICE_SOURCE.split_once(&declared) else {
        panic!("the query service declares no `{name}` as a `pub const … : usize`");
    };
    assert!(
        !rest.contains(&declared),
        "the query service declares `{name}` twice"
    );
    let figure = rest.split(';').next().unwrap().trim();
    figure
        .parse()
        .unwrap_or_else(|_| panic!("`{name}` is not a plain number there: {figure}"))
}

#[test]
fn the_played_service_and_the_plugin_keep_the_real_services_bounds() {
    // THE REAL SERVICE'S FIGURES, read from its source by their names.
    let page = service_bound("MAX_PAGE");
    let wrapped = service_bound("MAX_WRAPPED");
    let scan = service_bound("MAX_SCAN");
    // THE PLAYED SERVICE has the same three.
    assert_eq!(PLAYED_MAX_PAGE, page, "the most rows of a page of deposits");
    assert_eq!(
        PLAYED_MAX_WRAPPED, wrapped,
        "the most wrapped tokens of one answer"
    );
    assert_eq!(
        (PLAYED_MAX_SCAN, Host::start().scan_most),
        (scan, scan),
        "the most tokens one page of deposits asks about"
    );
    // (And one rule for the rows asked for, as the service's `rows_asked`.)
    assert!(
        SERVICE_SOURCE.contains("first.map_or(most, |n| (n as usize).clamp(1, most))"),
        "the service's rule for `first` is no longer the one played here"
    );
    // THE PLUGIN'S OWN, as it asks: the most it ever asks the service for
    // is what the service gives. A page of deposits is the service's
    // page; a page of the wrapped tokens is asked with one row more, and
    // the service gives that row (without it no page would say that
    // another follows).
    let mut host = Host::start_as("bob");
    host.chain_asked();
    host.deposits_page(Page::first(100_000)).unwrap();
    let asked = host.chain_asked();
    assert!(
        asked[0].contains(&format!(" first: {page}) ")),
        "{}",
        asked[0]
    );
    host.holdings_page(Page::first(100_000)).unwrap();
    let asked = host.chain_asked();
    assert!(
        asked[0].contains(&format!(" wrappedTokens(first: {wrapped}) ")),
        "{}",
        asked[0]
    );
    assert_eq!(
        wrapped,
        psibase_client_plugin::page::MAX_PAGE as usize + 1,
        "the plugin's page and the one row more"
    );
}

#[test]
fn a_call_that_names_no_page_is_refused_in_words_and_a_page_with_nothing_in_it_is_the_first() {
    // AS A HAND CALL, A SCRIPT OR A PAGE PACKS IT: the arguments are JSON,
    // read by the plugin's own schema with the reader every caller's
    // side uses.
    let schema: psio::pssz::schema_ir::Schema =
        psio::from_pssz(&bridge_client_plugin::__schema()).unwrap();
    let packed = |method: &str, json: &str| {
        let arguments = schema
            .get(&format!("bridge.{method}"))
            .expect("the schema has the method's arguments");
        psio::pssz_dynamic::json::json_to_pssz::<psio::IJson>(&schema, arguments, json.as_bytes())
            .map_err(|refusal| refusal.to_string())
    };
    let mut host = Host::start_as("bob");
    for token in 1..=120u32 {
        host.deposits.insert(token, 5);
        host.wrapped.push((there(), token, 3000 + token));
    }
    for method in ["deposits", "holdings"] {
        // NO `page` AT ALL (`deposits '{}'`): refused where the call is
        // packed, in words. Nothing reaches the plugin.
        let refused = packed(method, "{}").unwrap_err();
        assert!(
            refused.contains(r#"missing required member "page""#),
            "{method}: {refused}"
        );
        // Bytes that are no arguments at all, whoever packed them: the
        // plugin refuses in words.
        let refused = host.view(method, Vec::new()).unwrap_err();
        assert!(
            refused.starts_with(&format!("{method}: bad arguments: ")),
            "{refused}"
        );
    }
    // A PAGE WITH NOTHING IN IT (`'{"page":{}}'`): the first page, of the
    // most one page holds.
    let bytes = packed("deposits", r#"{"page":{}}"#).unwrap();
    let first: Connection<Deposit> =
        psio::from_pssz(&host.view("deposits", bytes).unwrap()).unwrap();
    assert_eq!(first.edges.len(), 100);
    assert!(first.page_info.has_next_page);
    assert_eq!(first, host.deposits_page(Page::first(100)).unwrap());
    let bytes = packed("holdings", r#"{"page":{}}"#).unwrap();
    let first: Holdings = psio::from_pssz(&host.view("holdings", bytes).unwrap()).unwrap();
    assert_eq!(first.wrapped.edges.len(), 100);
    assert!(first.wrapped.page_info.has_next_page);
    assert_eq!(first, host.holdings_page(Page::first(100)).unwrap());
}

// ---- a page of this chain and a window of the other ----

impl Host {
    /// `preview`: the body it gives.
    fn preview(&mut self, token: &str, amount: &str, receiver: &str) -> Result<String, String> {
        self.previewed(token, amount, receiver)
            .map(|preview| preview.body)
    }
    /// `preview`: all of its answer.
    fn previewed(
        &mut self,
        token: &str,
        amount: &str,
        receiver: &str,
    ) -> Result<bridge_client_plugin::api::Preview, String> {
        self.view(
            "preview",
            psio::to_pssz(&(token.to_string(), amount.to_string(), receiver.to_string())),
        )
        .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }
    fn asked(
        &mut self,
        from: &str,
        body: &str,
    ) -> Result<bridge_client_plugin::api::Asked, String> {
        self.view(
            "asked",
            psio::to_pssz(&(from.to_string(), body.to_string())),
        )
        .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }
    fn used_providers(&mut self) -> Vec<bridge_client_plugin::api::UsedProvider> {
        psio::from_pssz(&self.view("used_providers", psio::to_pssz(&())).unwrap()).unwrap()
    }
    fn use_provider(&mut self, provider: &str, chain: &str) -> Result<(), String> {
        self.view(
            "use_provider",
            psio::to_pssz(&(provider.to_string(), chain.to_string())),
        )
        .map(drop)
    }
    fn known_site(&mut self, site: &str) -> Result<bool, String> {
        self.view("known_site", psio::to_pssz(&(site.to_string(),)))
            .map(|bytes| psio::from_pssz(&bytes).unwrap())
    }
    fn know_site(&mut self, site: &str) -> Result<(), String> {
        self.view("know_site", psio::to_pssz(&(site.to_string(),)))
            .map(drop)
    }
}

#[test]
fn this_chain_is_the_chain_the_plugin_runs_on() {
    let mut host = Host::start();
    let said: String =
        psio::from_pssz(&host.view("this_chain", psio::to_pssz(&())).unwrap()).unwrap();
    assert_eq!(said, here());
    // A HOST THAT GIVES THE ID IN CAPITALS (the browser's does): the
    // plugin still writes it the one way, or the
    // other chain's window would not read the message it is put in.
    let user = host.user.clone();
    broker::login(plugin, &user, "bridge", &here().to_uppercase());
    host.serve(None);
    let said: String =
        psio::from_pssz(&host.view("this_chain", psio::to_pssz(&())).unwrap()).unwrap();
    assert_eq!(said, here());
}

/// A typed token is bounded by THE LONGEST LABEL A TOKEN CAN HAVE
/// (`tokens_core::name::MAX_LABEL`, 47: an account's 24 characters, a
/// sub-account's "+255", the dot, a name's 18): text up to it is the
/// wallet's to read, whole; longer text names no token and nobody is
/// asked.
#[test]
fn a_typed_token_is_read_whole_up_to_the_longest_label_and_longer_text_is_no_token() {
    use bridge_client_plugin::api::About;
    let longest = "abcdefghijklmnopqrstuvwx+255.abcdefghijklmnopqr";
    assert_eq!(longest.len(), tokens_core::name::MAX_LABEL);
    assert_eq!(tokens_core::name::MAX_LABEL, 47);
    let mut host = Host::start();
    host.tokens.push(token(20, longest, true, true));
    let about = |host: &mut Host, token: &str| -> About {
        psio::from_pssz(
            &host
                .view("about", psio::to_pssz(&(token.to_string(),)))
                .unwrap(),
        )
        .unwrap()
    };
    // The longest label: asked of the wallet as it is, and found.
    let found = about(&mut host, &format!(" {longest} "));
    assert_eq!((found.token, found.token_name.as_str()), (20, longest));
    assert_eq!(host.finds, [longest]);
    assert_eq!(host.preview(longest, "1", "bob").map(drop), Ok(()));
    // One character more: no token, and the wallet is not asked.
    host.finds.clear();
    for long in [format!("{longest}s"), "x".repeat(51)] {
        assert_eq!(about(&mut host, &long), About::default(), "{long}");
        assert_eq!(
            host.preview(&long, "1", "bob"),
            Err(format!("there is no token {long}")),
        );
        assert_eq!(
            host.send(&long, "1", &there(), "bob", 7).map(drop),
            Err(format!("there is no token {long}")),
        );
    }
    assert!(host.finds.is_empty(), "{:?}", host.finds);
    host.nothing_signed();
}

/// ONE READING OF A TYPED TOKEN on the bridge's host: one word is the
/// bridge's own token of that name where it has one, in `preview`, `send`
/// and `about` alike, also where an account of that name issued a token
/// of that name; and what is shown of it is the token's own label.
#[test]
fn a_word_typed_is_the_bridges_token_of_that_name_in_preview_send_and_about() {
    use bridge_client_plugin::api::About;
    let mut host = Host::start();
    // The bridge's token `bridge.open-gold` (of the other chain's token 3),
    // and the token `open-gold` of an account `open-gold`.
    host.tokens.push(token(14, "bridge.open-gold", true, true));
    host.tokens.push(token(15, "open-gold", true, true));
    host.wrapped.push((there(), 3, 14));
    for typed in ["open-gold", " Open-Gold ", "bridge.open-gold", "14"] {
        // PREVIEW: the bridge's token goes home as a Return.
        let preview = host.previewed(typed, "2.50", "bob").unwrap();
        assert_eq!(
            logic::body_of(&preview.body).unwrap(),
            ret(0xbb, 3, 250, "bob", "alice"),
            "{typed}"
        );
        // WHAT IS SHOWN TO CONFIRM is the token's own label and number,
        // whatever was typed.
        assert_eq!(
            (preview.token, preview.token_name.as_str()),
            (14, "bridge.open-gold"),
            "{typed}"
        );
        // ABOUT.
        let about: About = psio::from_pssz(
            &host
                .view("about", psio::to_pssz(&(typed.to_string(),)))
                .unwrap(),
        )
        .unwrap();
        assert_eq!(
            (about.token, about.token_name.as_str(), about.bridged),
            (14, "bridge.open-gold", true),
            "{typed}"
        );
    }
    // SEND: the wallet is asked to pay in the bridge's token.
    // The receipt names it by its own label.
    let receipt = host.send("open-gold", "2.50", &there(), "bob", 7).unwrap();
    assert_eq!(host.payments_asked.last().unwrap().0, 14);
    assert_eq!(receipt.token_name, "bridge.open-gold");
    let receipt = host.send(" Open-Gold ", "1", &there(), "bob", 7).unwrap();
    assert_eq!(host.payments_asked.last().unwrap().0, 14);
    assert_eq!(receipt.token_name, "bridge.open-gold");
    // THE OTHER TOKEN is named with its issuer, or by its number.
    for typed in ["open-gold.open-gold", "15", "#15"] {
        let preview = host.previewed(typed, "1", "bob").unwrap();
        assert_eq!(
            logic::body_of(&preview.body).unwrap(),
            lock(0xaa, 15, 100, "bob", "alice"),
            "{typed}"
        );
        assert_eq!(
            (preview.token, preview.token_name.as_str()),
            (15, "open-gold"),
            "{typed}"
        );
    }
    // A NUMBER WRITTEN WITH AN ACCOUNT THAT IS NOT ITS ISSUER: the
    // wallet's refusal, as it says it, and nothing is read as another
    // token.
    host.find_refused = Some((
        "mallory.#14".to_string(),
        "mallory.#14 is not a token: token 14 is bridge.open-gold.".to_string(),
    ));
    assert_eq!(
        host.preview("mallory.#14", "1", "bob"),
        Err("mallory.#14 is not a token: token 14 is bridge.open-gold.".into())
    );
    assert_eq!(
        host.send("mallory.#14", "1", &there(), "bob", 7).map(drop),
        Err("mallory.#14 is not a token: token 14 is bridge.open-gold.".into())
    );
    // A WORD UNDER WHICH THE BRIDGE HAS NO TOKEN is read as the wallet
    // reads it: the token of that name of the account of that name.
    let body = host.preview("cfe", "10", "bob").unwrap();
    assert_eq!(
        logic::body_of(&body).unwrap(),
        lock(0xaa, 7, 1000, "bob", "alice")
    );
}

#[test]
fn a_preview_is_the_body_send_would_give_and_signs_nothing() {
    let mut host = Host::start();
    // A token of this chain leaves as a Lock naming this chain as its
    // home, with the token's own precision and maximum, and the sender.
    let body = host.preview("cfe", "10", "bob").unwrap();
    assert_eq!(
        logic::body_of(&body).unwrap(),
        lock(0xaa, 7, 1000, "bob", "alice")
    );
    // A wrapped token goes home as a Return naming its home.
    host.wrapped.push((there(), 3, 12));
    let body = host.preview("12", "2.50", "bob").unwrap();
    assert_eq!(
        logic::body_of(&body).unwrap(),
        ret(0xbb, 3, 250, "bob", "alice")
    );
    // What `send` would refuse without asking the other chain.
    assert_eq!(
        host.preview("", "1", "bob"),
        Err("name the token to send".into())
    );
    assert_eq!(
        host.preview("cfe", "0", "bob"),
        Err("amount must be more than zero".into())
    );
    assert_eq!(
        host.preview("cfe", "1", "Not A Name"),
        Err("name the account that is to receive".into())
    );
    assert_eq!(
        host.preview("9", "1", "bob"),
        Err(bridge_core::Error::Recallable.message())
    );
    assert_eq!(
        host.preview("10", "1", "bob"),
        Err(bridge_core::Error::Cancellable.message())
    );
    assert_eq!(
        host.preview("nosuch", "1", "bob"),
        Err("there is no token nosuch".into())
    );
    // Nothing was signed, and the wallet was asked for no payment.
    host.nothing_signed();
    assert!(host.payments_asked.is_empty());
}

#[test]
fn what_another_chains_page_asks_is_judged_here_and_said_as_it_reads() {
    let mut host = Host::start_as("bob");
    // A Lock of chain B's token 3 for bob, from carol there: it would be received.
    let body = lock(0xbb, 3, 1000, "bob", "carol");
    let asked = host.asked(&there(), &text(&body)).unwrap();
    assert_eq!(
        (
            asked.ok,
            asked.why.as_str(),
            asked.amount.as_str(),
            asked.receiver.as_str(),
            asked.sender.as_str()
        ),
        (true, "", "10.00", "bob", "carol")
    );
    assert_eq!(
        asked.token_name, "unnamed token",
        "it has no form here yet, and the transfer names none"
    );
    // THE TRANSFER SAYS WHAT ITS HOME NETWORK CALLS THE TOKEN: that is its name in the question, before it has a form here.
    let named = Lock {
        token: TokenRef {
            home: [0xbb; 32],
            token: 4,
        },
        precision: 4,
        maxIssued: 1_000_000_000,
        amount: 100_000,
        receiver: account("bob").value,
        name: payload::name_number("psi"),
        issuer: 0,
        sender: Some(account("carol").value),
    };
    let asked_named = host
        .asked(
            &there(),
            &text(&payload::pack(&BridgePayload::Lock(named)).unwrap()),
        )
        .unwrap();
    assert_eq!(
        (asked_named.token_name.as_str(), asked_named.amount.as_str()),
        ("psi", "10.0000")
    );
    assert_eq!(
        (asked.from.chain.as_str(), asked.here.as_str()),
        (there().as_str(), here().as_str())
    );
    // What this chain would refuse: its own words, and not ok.
    host.would_refuse
        .insert(logic::hex(&body), reason::NO_ACCOUNT);
    let asked = host.asked(&there(), &text(&body)).unwrap();
    assert_eq!(
        (asked.ok, asked.why.as_str()),
        (false, "its receiver is not an account here")
    );
    host.would_refuse.clear();
    // From a chain with no endorsed channel: no, in the bridge's sentence.
    let asked = host.asked(&chain(0xdd), &text(&body)).unwrap();
    assert!(
        !asked.ok
            && asked
                .why
                .starts_with("This chain does not accept transfers from that chain"),
        "{}",
        asked.why
    );
    // Nothing asked; this chain itself; not a body.
    assert_eq!(host.asked(&there(), ""), Err("nothing was asked".into()));
    assert_eq!(
        host.asked(&here(), &text(&body)),
        Err("that is this chain: a transfer arrives from another chain".into())
    );
    assert!(host.asked(&there(), "!!").is_err());
    host.nothing_signed();
}

#[test]
fn a_provider_used_is_kept_for_its_chain_and_never_for_another() {
    let mut host = Host::start();
    assert!(host.used_providers().is_empty());
    host.use_provider(" ChainB.Example:8443 ", &there())
        .unwrap();
    let used = host.used_providers();
    assert_eq!(
        used.iter()
            .map(|u| (u.provider.as_str(), u.chain.as_str()))
            .collect::<Vec<_>>(),
        [("chainb.example:8443", there().as_str())]
    );
    // The relay app was told where that chain is reached.
    assert_eq!(
        host.provider_asked.last(),
        Some(&(
            "set_provider".to_string(),
            there(),
            "chainb.example:8443".to_string()
        ))
    );
    // Again for the same chain: nothing more. For ANOTHER chain: refused.
    let told = host.provider_asked.len();
    host.use_provider("chainb.example:8443", &there()).unwrap();
    assert_eq!(host.provider_asked.len(), told);
    assert_eq!(
        host.use_provider("chainb.example:8443", &third()),
        Err(
            "chainb.example:8443 was used for another chain before: it is not used for this one"
                .into()
        )
    );
    // What is not a host's name is refused.
    for bad in [
        "",
        "https://chainb.example",
        "chainb.example/path",
        "a b",
        ".x",
    ] {
        assert_eq!(
            host.use_provider(bad, &there()),
            Err(
                "a network's address is a host's name, as in closed.localhost or example.org:8443"
                    .into()
            ),
            "{bad}"
        );
    }
    assert_eq!(host.used_providers().len(), 1);
}

#[test]
fn a_site_answered_before_is_known_and_others_are_not() {
    let mut host = Host::start_as("bob");
    assert_eq!(host.known_site("https://bridge.chaina.example"), Ok(false));
    host.know_site("https://bridge.chaina.example").unwrap();
    assert_eq!(host.known_site("https://BRIDGE.chaina.example"), Ok(true));
    assert_eq!(
        host.known_site("https://bridge.chaina.example:8443"),
        Ok(false)
    );
    for bad in [
        "http://bridge.chaina.example",
        "bridge.chaina.example",
        "https://bridge.chaina.example/x",
    ] {
        assert_eq!(
            host.know_site(bad),
            Err("a site is https:// and a host's name".into()),
            "{bad}"
        );
    }
}

#[test]
fn the_take_names_the_network_as_the_arrival_does_and_cuts_a_long_name_never_its_words() {
    assert_eq!(logic::take_memo("open-net"), "received from open-net");
    assert_eq!(logic::take_memo(""), "received from another network");
    let long = "n".repeat(200);
    assert_eq!(logic::take_memo(&long).len(), 80);
    assert!(logic::take_memo(&long).starts_with("received from n"));
    assert!(logic::take_memo(&"é".repeat(60)).len() <= 80);
}

// ---- the front page: the networks, and connecting one ----

fn totals_json(
    sent: (u64, u128),
    received: (u64, u128),
    day: u32,
    sent_day: (u64, u128),
) -> String {
    format!(
        r#"{{"sent":"{}","sentUnits":"{}","received":"{}","receivedUnits":"{}","returned":"0","returnedUnits":"0","day":{day},"sentThatDay":"{}","sentUnitsThatDay":"{}","receivedThatDay":"0","receivedUnitsThatDay":"0"}}"#,
        sent.0, sent.1, received.0, received.1, sent_day.0, sent_day.1
    )
}

#[test]
fn the_networks_are_listed_as_their_cards_show_them_for_anybody() {
    use bridge_client_plugin::api::{link, Network};
    // NOBODY SIGNED IN: the same list as for anybody.
    let mut host = Host::start_as("");
    host.providers
        .insert(there(), "closed.example:8843".to_string());
    let id = |hex: &str| logic::chain_id(hex).unwrap().to_vec();
    // WHAT RELAY KNOWS: one connected (accepted here), with a later update; a second channel of the same network
    // that was not accepted (not a card of its own); and one only proposed.
    let relay = |chain: &str, channel: u8, name: &str, endorsed: bool| relay_client_api::Network {
        channel: vec![channel; 32],
        chain: id(chain),
        name: name.to_string(),
        name_time: if name.is_empty() { 0 } else { 1_797_000_000 },
        endorsed,
        changes: if endorsed { 2 } else { 0 },
        checkpoint_time: if endorsed { 1_797_000_600 } else { 0 },
        ..Default::default()
    };
    host.relay_networks = vec![
        relay(&there(), 0xa1, "", false),
        relay(&there(), 0xa2, "closed-net", true),
        relay(&third(), 0xa3, "", false),
    ];
    // WHAT THE BRIDGE COUNTED of the first: a token of this network sent there and one received from it.
    host.networks_json = format!(
        r#"[{{"chain":"{there}","channel":"{channel}","name":"closed-net","nameTime":"1797000000","endorsed":true,"anyOneProducer":false,"changes":2,"tokens":[
              {{"token":7,"wrapped":false,"homeName":"","homeIssuer":"","standing":"60000","totals":{sent}}},
              {{"token":12,"wrapped":true,"homeName":"gold","homeIssuer":"issuer","standing":"250","totals":{received}}}]}}]"#,
        there = there(),
        channel = "a2".repeat(32),
        sent = totals_json((3, 155_000), (1, 40_000), 1, (2, 1000)),
        received = totals_json((0, 0), (2, 300_000_000_000_000_000_000_000u128), 1, (0, 0)),
    );
    let signed = host.applied.len();
    let networks: Vec<Network> =
        psio::from_pssz(&host.view("networks", psio::to_pssz(&())).unwrap()).unwrap();
    assert_eq!(networks.len(), 2);
    let closed = &networks[0];
    assert_eq!(
        (
            closed.name.as_str(),
            closed.provider.as_str(),
            closed.status.as_str(),
            closed.changes,
            closed.last_update
        ),
        (
            "closed-net",
            "closed.example:8843",
            link::CONNECTED,
            2,
            1_797_000_600
        )
    );
    // (The bridge was asked about the accepted channel, not the other one.)
    assert!(host.queries.last().unwrap().contains(&"a2".repeat(32)));
    // All its tokens together.
    assert_eq!((closed.sent.as_str(), closed.received.as_str()), ("3", "3"));
    // A token of this network: held here for that one, written in the token's places (cfe has 2).
    let cfe = &closed.tokens[0];
    assert_eq!(
        (
            cfe.token_name.as_str(),
            cfe.received_here,
            cfe.standing.as_str()
        ),
        ("cfe", false, "600.00")
    );
    assert_eq!(
        (
            cfe.sent.as_str(),
            cfe.sent_amount.as_str(),
            cfe.received.as_str(),
            cfe.received_amount.as_str()
        ),
        ("3", "1550.00", "1", "400.00")
    );
    // (The day of the last transfer is long past: today nothing.)
    assert_eq!(
        (cfe.sent_today.as_str(), cfe.sent_amount_today.as_str()),
        ("0", "0.00")
    );
    // A token received here: what it is called there, its issuer there; and a total wider than 64 bits, exact.
    let gold = &closed.tokens[1];
    assert_eq!(
        (
            gold.token_name.as_str(),
            gold.received_here,
            gold.home_name.as_str(),
            gold.home_issuer.as_str(),
            gold.standing.as_str()
        ),
        ("#12", true, "gold", "issuer", "2.50")
    );
    assert_eq!(gold.received_amount, "3000000000000000000000.00");
    // Only proposed: no name yet, no address on this device, nothing crossed.
    let proposed = &networks[1];
    assert_eq!(
        (
            proposed.name.as_str(),
            proposed.provider.as_str(),
            proposed.status.as_str(),
            proposed.tokens.len(),
            proposed.last_update
        ),
        ("", "", link::PROPOSED, 0, 0)
    );
    // Reading signs nothing, and another app's page gets nothing.
    assert_eq!(host.applied.len(), signed);
    assert_eq!(
        host.call_on("shop", "shop/view", "networks", psio::to_pssz(&())),
        Err("this is for the Bridge app's own view".to_string())
    );
    assert_eq!(logic::link_status(true, true), link::ONE_PRODUCER);
    assert_eq!(
        (
            logic::decimal_wide(5, 4),
            logic::decimal_wide(1_234_567, 4),
            logic::decimal_wide(42, 0)
        ),
        (
            "0.0005".to_string(),
            "123.4567".to_string(),
            "42".to_string()
        )
    );
}

#[test]
fn a_relay_to_a_network_is_the_relay_apps_to_answer_and_to_make_and_the_bridge_signs_nothing() {
    use bridge_client_plugin::api::RelayTo;
    let mut host = Host::start_as("alice");
    let signed = host.applied.len();
    let ask = |host: &mut Host, address: &str| {
        host.view(
            "relay_to",
            psio::to_pssz(&(
                address.to_string(),
                String::new(),
                "/?to=bob%40closed.example".to_string(),
            )),
        )
    };
    // THERE IS ONE: the relay app's answer, and whether it can be used.
    host.relay_needs.insert(
        "closed.example:8843".to_string(),
        Some(relay_client_api::Network {
            chain: logic::chain_id(&there()).unwrap().to_vec(),
            name: "closed-net".to_string(),
            endorsed: true,
            ..Default::default()
        }),
    );
    let reached: RelayTo =
        psio::from_pssz(&ask(&mut host, " Closed.Example:8843 ").unwrap()).unwrap();
    assert_eq!(
        (
            reached.chain.as_str(),
            reached.name.as_str(),
            reached.usable
        ),
        (there().as_str(), "closed-net", true)
    );
    host.relay_needs.insert(
        "third.example".to_string(),
        Some(relay_client_api::Network {
            chain: vec![0xcc; 32],
            ..Default::default()
        }),
    );
    let waiting: RelayTo = psio::from_pssz(&ask(&mut host, "third.example").unwrap()).unwrap();
    assert!(!waiting.usable);
    // THERE IS NONE: the relay app's own `needs-user`, as it said it, with the way back it was given.
    assert_eq!(ask(&mut host, "new.example"), Err("needs-user: relay r1: There is no connection to new.example yet. Relay can make one: it will ask you.".to_string()));
    assert_eq!(
        host.relay_asked,
        vec![
            (
                "closed.example:8843".to_string(),
                "/?to=bob%40closed.example".to_string()
            ),
            (
                "third.example".to_string(),
                "/?to=bob%40closed.example".to_string()
            ),
            (
                "new.example".to_string(),
                "/?to=bob%40closed.example".to_string()
            )
        ]
    );
    // THE NETWORK THE ADDRESS'S OWN WINDOW SAID IT IS is kept first as where that network is reached, for the relay app to read.
    assert!(!host.providers.contains_key(&there()));
    host.view(
        "relay_to",
        psio::to_pssz(&("closed.example:8843".to_string(), there(), "/".to_string())),
    )
    .unwrap();
    assert_eq!(
        host.providers.get(&there()).map(String::as_str),
        Some("closed.example:8843")
    );
    host.relay_asked.pop();
    // A NETWORK'S PICTURE is the relay app's to fetch and check: asked by the channel relay lists for that network; a
    // network relay does not list is asked of nobody.
    host.relay_networks = vec![relay_client_api::Network {
        channel: vec![0xc7; 32],
        chain: logic::chain_id(&there()).unwrap().to_vec(),
        endorsed: true,
        profile: vec![1; 36],
        ..Default::default()
    }];
    let logo: bridge_client_plugin::api::Logo =
        psio::from_pssz(&host.view("logo", psio::to_pssz(&(there(),))).unwrap()).unwrap();
    assert_eq!(
        (logo.image.as_slice(), logo.content_type.as_str()),
        (&[0x89u8, 0x50, 0x4e, 0x47][..], "image/png")
    );
    assert_eq!(host.relay_logo_asked, vec![vec![0xc7; 32]]);
    let none: bridge_client_plugin::api::Logo = psio::from_pssz(
        &host
            .view("logo", psio::to_pssz(&("dd".repeat(32),)))
            .unwrap(),
    )
    .unwrap();
    assert!(none.image.is_empty() && host.relay_logo_asked.len() == 1);
    // What is no address never reaches the relay app; nothing was signed and no transaction opened.
    assert_eq!(
        ask(&mut host, "not an address"),
        Err(
            "a network's address is a host's name, as in closed.localhost or example.org:8443"
                .to_string()
        )
    );
    assert_eq!(host.applied.len(), signed);
    assert!(host.open.is_empty());
}
