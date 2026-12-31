//! The host auth-sig's client plugin is played against where it follows
//! the service's events: a node that answers what the plugin asks of the
//! service's query side, the subscription to the service's events, and
//! what the plugin answered its askers. No node and no broker. It records
//! every read it is asked to make.
//!
//! WHAT THE NODE ANSWERS IS THE SERVICE'S OWN BYTES: the answers of
//! `../../test/vectors/record-pql.json`, the file itself and no copy of
//! its cases. A test says which request is answered with which of them
//! ([`Host::says`]); a request the test said nothing of fails the test.
//!
//! AN EVENT IS WRITTEN HERE BY ITS LAYOUT ([`changed`]), for the accounts
//! of that file. Its one reader is the crate `auth-sig-record`, which its
//! own tests hold to the service's bytes (`ui-changed.json`).
//!
//! THE NODE'S LIST OF CHECKERS is what the test gives the host
//! ([`Host::checker_list`]; [`checker_list`] writes one by its layout).
//! Its one reader is held to its own file elsewhere (`tests/checkers.rs`).
//!
//! A LIVE QUERY is prepared here as a view has it prepared when it is
//! built ([`Prepared`]), opened by a view ([`Host::watch`]) or by whoever
//! the test says ([`Host::open`]), and its items are kept by its request
//! ([`Host::item`]).
//!
//! A TRANSACTION the plugin hands the host (`submit`) is kept as it left
//! the plugin ([`Host::submitted`]) and applied in the node's next block,
//! or refused as the test says ([`Host::refusals`]). The host sends it as
//! the signed-in account's own, to the plugin's own service: an action as
//! a plugin hands it over has a name and arguments, and nothing else. A
//! test may have the node keep its answer back ([`Host::hold_transactions`])
//! and give it when the test says ([`Host::answer_transaction`]).
//!
//! A PUBLIC KEY is written here by its layout ([`spki`]), on the base
//! points of the two curves, and its text is the PEM block a person hands
//! over ([`pem`]).
//!
//! ONE HOST A TEST. What the plugin holds is the plugin's own (a test has
//! a thread, and so a plugin, of its own); a second host in one test would
//! meet what the first left.
#![allow(dead_code)]

use auth_sig_client_plugin::__dispatcher as plugin;
use auth_sig_client_plugin::picture::{self, Part};
use auth_sig_record::{List, Listed, Listing};
use psibase_client_plugin::envelope::{Envelope, CANCEL, ERROR, HOST, NEXT, OK};
use psibase_client_plugin::host::{self, api::args, Update};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::{Stamp, Stamped};
use psibase_client_plugin::AccountNumber;
use serde_json::Value;
use std::cell::Cell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

pub const VECTOR: &str = include_str!("../../../test/vectors/record-pql.json");
pub const SERVICE: &str = "auth-sig";
pub const VIEW: &str = "auth-sig/view";

// ------------------------------------------------------------- the file

pub fn member<'a>(of: &'a Value, name: &str) -> &'a Value {
    of.get(name)
        .unwrap_or_else(|| panic!("no member `{name}` in {of}"))
}

pub fn text<'a>(of: &'a Value, name: &str) -> &'a str {
    member(of, name)
        .as_str()
        .unwrap_or_else(|| panic!("`{name}` is not text in {of}"))
}

pub fn unhex(text: &str) -> Vec<u8> {
    assert!(text.len() % 2 == 0 && text.is_ascii(), "not hex: {text}");
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("hex"))
        .collect()
}

pub fn number(name: &str) -> u64 {
    AccountNumber::from_text(name)
        .unwrap_or_else(|| panic!("`{name}` is no account"))
        .value
}

/// The part of the file that is a chain of its own: three accounts whose
/// recovery partner is `pat`.
pub fn recovery() -> Value {
    let file: Value = serde_json::from_str(VECTOR).expect("the vector file is JSON");
    member(&file, "recovery").clone()
}

/// The case of `recovery.recordWithRequests` for `account`: an account's
/// record asked with the ids of its sets of new keys.
pub fn own_case(account: &str) -> Value {
    member(member(&recovery(), "recordWithRequests"), "cases")
        .as_array()
        .expect("`cases`")
        .iter()
        .find(|case| case["account"] == account)
        .unwrap_or_else(|| panic!("no case for `{account}`"))
        .clone()
}

/// What the service answers the request for the own record of `account`,
/// as the file has it.
pub fn own_answer(account: &str) -> Vec<u8> {
    unhex(text(&own_case(account), "answer"))
}

/// What the service answers an account of which it holds no record: the
/// file's answer of that case. It names no account, so it is the answer
/// for any.
pub fn no_record() -> Vec<u8> {
    own_answer("nobody")
}

/// The case of `list` in the file whose name is `name`.
pub fn list_case(list: List, name: &str) -> Value {
    member(&recovery(), "lists")
        .as_array()
        .expect("`lists`")
        .iter()
        .find(|of| of["field"] == list.field())
        .and_then(|of| {
            member(of, "cases")
                .as_array()
                .expect("`cases`")
                .iter()
                .find(|case| case["name"] == name)
        })
        .unwrap_or_else(|| panic!("no case `{name}` of {}", list.field()))
        .clone()
}

/// The answers of the pages of a case, in their order.
pub fn pages_of(case: &Value) -> Vec<Vec<u8>> {
    member(case, "pages")
        .as_array()
        .expect("`pages`")
        .iter()
        .map(|page| unhex(text(page, "answer")))
        .collect()
}

/// The numbers of the accounts a case lists, in its order.
pub fn accounts_of(case: &Value) -> Vec<u64> {
    member(case, "accounts")
        .as_array()
        .expect("`accounts`")
        .iter()
        .map(|account| number(account.as_str().expect("a name")))
        .collect()
}

/// The service's refusal of `list` to who is not the partner, as the file
/// has it: the list's field failed, in words that begin `permission
/// denied`.
pub fn refusal_of(list: List) -> Vec<u8> {
    let lists = recovery();
    let of = member(&lists, "lists")
        .as_array()
        .expect("`lists`")
        .iter()
        .find(|of| of["field"] == list.field())
        .expect("the list");
    unhex(text(
        &member(of, "refused").as_array().expect("`refused`")[0],
        "answer",
    ))
}

// ------------------------------------------------- what the plugin asks

/// The request for the own record of `account`, as the one maker makes it.
pub fn own_request(account: &str) -> Vec<u8> {
    auth_sig_record::with_ids_request(number(account))
}

/// The requests the one maker makes for the pages of `list` for `partner`
/// when they are answered `answers` in turn, with the plugin's size of a
/// page; and the list those pages are, as the one reader reads them.
pub fn pages_asked(list: List, partner: &str, answers: &[Vec<u8>]) -> (Vec<Vec<u8>>, Vec<Listed>) {
    let mut page = auth_sig_record::first_page(list, number(partner), auth_sig_record::PAGE);
    let mut asked = Vec::new();
    for answer in answers {
        asked.push(page.request().to_vec());
        match page.answered(answer).expect("a page of the file") {
            Listing::More(next) => page = next,
            Listing::Whole(listed) => return (asked, listed),
        }
    }
    panic!("the pages do not end the list");
}

/// The first request of `list` for `partner`.
pub fn list_request(list: List, partner: &str) -> Vec<u8> {
    auth_sig_record::first_page(list, number(partner), auth_sig_record::PAGE)
        .request()
        .to_vec()
}

// ---------------------------------------------------------- the events

/// The bits of a type the node writes for a UI event, and `Changed` among
/// the service's events: bit 0.
pub const UI: u64 = 1 << 56;
pub const CHANGED: u64 = 1;

/// What a subscriber is sent for an event, written by its layout: the size
/// of the fixed part (18), the emitting service, the type, where the data
/// starts (18), the data.
pub fn body(service: &str, r#type: u64, data: &[u8]) -> Vec<u8> {
    let mut out = vec![18, 0];
    out.extend(number(service).to_le_bytes());
    out.extend(r#type.to_le_bytes());
    out.extend([18, 0]);
    out.extend(data);
    out
}

/// The data of `Changed { account }`: the record of one member, its size
/// (8, in ONE byte: a record that is never longer than 255 bytes has its
/// size in one) and the account's number.
pub fn named(account: &str) -> Vec<u8> {
    let mut out = vec![8];
    out.extend(number(account).to_le_bytes());
    out
}

/// auth-sig says that what is stored of `account` changed.
pub fn changed(account: &str) -> Vec<u8> {
    body(SERVICE, UI | CHANGED, &named(account))
}

// --------------------------------------------------- the node's checkers

/// A node's list of checkers, written by its layout: for each entry the
/// account's number, least significant byte first, and the 32 bytes of the
/// hash of the code it holds (here as hex), 40 bytes an entry and nothing
/// else.
pub fn checker_list(entries: &[(&str, &str)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (account, code_hash) in entries {
        out.extend(number(account).to_le_bytes());
        let hash = unhex(code_hash);
        assert_eq!(hash.len(), 32, "a hash is 32 bytes: {code_hash}");
        out.extend(hash);
    }
    out
}

// ------------------------------------------------------------- the keys

/// `AlgorithmIdentifier { id-ecPublicKey, prime256v1 }` in DER: what
/// every P-256 key's SubjectPublicKeyInfo has after its own two bytes.
/// Written out here, as the two below, and taken from nothing that is
/// tested.
pub const P256: [u8; 21] = [
    0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86, 0x48,
    0xce, 0x3d, 0x03, 0x01, 0x07,
];
/// `AlgorithmIdentifier { id-ecPublicKey, secp256k1 }` (1.3.132.0.10).
pub const K1: [u8; 18] = [
    0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b, 0x81, 0x04,
    0x00, 0x0a,
];
/// `AlgorithmIdentifier { id-ecPublicKey, secp384r1 }` (1.3.132.0.34): a
/// key of a kind no account is made on from here.
pub const P384: [u8; 18] = [
    0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b, 0x81, 0x04,
    0x00, 0x22,
];

/// The base point of P-256, X and Y in hex (SEC 2, 2.4.2). Y is odd.
pub const P256_G: (&str, &str) = (
    "6b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296",
    "4fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5",
);
/// The base point of secp256k1, X and Y in hex (SEC 2, 2.4.1). Y is even.
pub const K1_G: (&str, &str) = (
    "79be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798",
    "483ada7726a3c4655da4fbfc0e1108a8fd17b448a68554199c47d08ffb10d4b8",
);

/// A point written whole (SEC 1, 2.3.3): 04, X, Y. 65 bytes.
pub fn whole(point: (&str, &str)) -> Vec<u8> {
    let mut out = vec![0x04];
    out.extend(unhex(point.0));
    out.extend(unhex(point.1));
    out
}

/// The same point written short: 02 where Y is even, 03 where it is odd,
/// then X. 33 bytes.
pub fn short(point: (&str, &str)) -> Vec<u8> {
    let odd = unhex(point.1).last().expect("a Y") & 1;
    let mut out = vec![0x02 | odd];
    out.extend(unhex(point.0));
    out
}

/// The OTHER point of the curve with that X (the point's negative: its Y
/// has the other parity), written short. Another key.
pub fn short_of_the_other(point: (&str, &str)) -> Vec<u8> {
    let mut out = short(point);
    out[0] ^= 1;
    out
}

/// A SubjectPublicKeyInfo written by its layout: SEQUENCE { `algorithm`,
/// BIT STRING { no unused bits, `point` } }, each length in one byte.
pub fn spki(algorithm: &[u8], point: &[u8]) -> Vec<u8> {
    let mut body = algorithm.to_vec();
    body.extend([0x03, u8::try_from(point.len() + 1).expect("one byte"), 0x00]);
    body.extend(point);
    let mut der = vec![0x30, u8::try_from(body.len()).expect("one byte")];
    der.extend(body);
    der
}

/// A key's text as a person hands it over (what `psicl key public`
/// prints): the PEM block of its bytes, base64 in lines of 64 characters.
/// Written by the record crate's writer of that text, which its own test
/// holds to the text the chain's libraries write.
pub fn pem(der: &[u8]) -> String {
    auth_sig_record::Key {
        checker: [0; 32],
        key: der.to_vec(),
        seq: 0,
    }
    .pem()
}

// ------------------------------------------------------------ the host

/// The id the host answers for the `nth` transaction it was handed (from
/// 1), as the plugin answers it to a view: the hex of its 32 bytes, each of
/// them `nth`. Each another.
pub fn transaction_id(nth: usize) -> String {
    format!("{nth:02x}").repeat(32)
}

/// What the node says to a request of the service's query side.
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

#[derive(Default)]
pub struct Host {
    /// The node's block: what an answer is as of.
    pub block: u32,
    /// What the node says to each request, by the request's bytes.
    says: BTreeMap<Vec<u8>, Says>,
    /// The blocks the next reads are answered as of, in turn, in place of
    /// the node's block: a node that is behind, a list whose pages are
    /// read at different blocks.
    pub stamps: VecDeque<u32>,
    /// The reads the plugin had the host make (`read`, `read_at`), in
    /// order. Every one is a compiled query: anything else fails the test.
    pub reads: Vec<Read>,
    /// The plain queries (`query`), in order.
    pub queries: Vec<Vec<u8>>,
    /// How often the plugin asked for the node's list of checkers.
    pub checkers: usize,
    /// What the node answers then: the bytes of its list (empty: the chain
    /// has no checker of keys).
    pub checker_list: Vec<u8>,
    /// How often the plugin asked the host for a pause.
    pub pauses: usize,
    /// Every transaction the plugin had the host submit (`submit`), in
    /// order: its actions, as they left the plugin. A transaction handed
    /// over any other way (under a standing permission, with evidence, as
    /// a part of a shared one) is in `other`, by its method.
    pub submitted: Vec<Vec<host::Action>>,
    /// How many transactions the plugin had the host submit, those a test
    /// has taken out of `submitted` and those the node refused too.
    handed: usize,
    /// What the node says to the next transactions, in turn: a refusal, as
    /// the host says one (`kind: sentence`). None left: a transaction is
    /// applied in the node's next block, and answered with that block and
    /// with [`transaction_id`] of how many were handed over until then.
    pub refusals: VecDeque<String>,
    /// The node does not say which block a transaction was applied in.
    pub says_no_block: bool,
    /// A transaction is not answered when it is handed over: it is on its
    /// way until the test has the node answer it (`answer_transaction`).
    pub hold_transactions: bool,
    /// The transactions that are on their way, the oldest first: the
    /// plugin's request, and how many were handed over until then.
    on_their_way: VecDeque<(u64, usize)>,
    /// Every other request to the host, by method.
    pub other: Vec<String>,
    /// Every subscription the plugin made: its request and its query.
    pub subscriptions: Vec<(u64, Vec<u8>)>,
    /// A subscription is not answered when it is made: the test says how
    /// it goes (`answer_subscription`, `next_block`, `end_subscription`).
    /// Otherwise the node answers it at once and its next block follows:
    /// the plugin is sent the service's events from then on.
    pub hold_subscriptions: bool,
    /// The replies that came, by the request they answer.
    replies: BTreeMap<u64, Envelope>,
    /// The items of the streams that are open, by request.
    items: BTreeMap<u64, Vec<Live>>,
    next: u64,
}

impl Host {
    /// A host whose node is at block 40 and says `says`; `user` is then
    /// signed in to the plugin by the host.
    pub fn start_as(user: &str, says: &[(Vec<u8>, Says)]) -> Host {
        let mut host = Host::held(user, says);
        host.hold_subscriptions = false;
        // (The subscription the sign-in made is answered now.)
        host.answer_subscription();
        host.next_block(vec![]);
        host
    }

    /// The same, the subscription the sign-in makes not answered: the test
    /// says how it goes.
    pub fn held(user: &str, says: &[(Vec<u8>, Says)]) -> Host {
        broker::reset();
        let mut host = Host {
            block: 40,
            next: 10,
            hold_subscriptions: true,
            ..Host::default()
        };
        for (request, said) in says {
            host.says(request, said.clone());
        }
        broker::login(plugin, user, SERVICE, "c0ffee");
        host.serve();
        host
    }

    /// The host signs `user` in to the plugin once more.
    pub fn sign_in(&mut self, user: &str) {
        broker::login(plugin, user, SERVICE, "c0ffee");
        self.serve();
    }

    /// From now on the node says `said` to `request`.
    pub fn says(&mut self, request: &[u8], said: Says) {
        self.says.insert(request.to_vec(), said);
    }

    /// From now on the service answers `request` with `answer`.
    pub fn answers(&mut self, request: &[u8], answer: Vec<u8>) {
        self.says(request, Says::Answer(answer));
    }

    fn said(&self, request: &[u8]) -> Says {
        self.says
            .get(request)
            .cloned()
            .unwrap_or_else(|| panic!("the test says nothing of the request {request:02x?}"))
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
        let said = self.said(&request.body);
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
                let read = match envelope.method.as_str() {
                    "read" => {
                        let a: args::read = psio::from_pssz(&envelope.body).unwrap();
                        Some(self.read(a.request, None))
                    }
                    "read_at" => {
                        let a: args::read_at = psio::from_pssz(&envelope.body).unwrap();
                        Some(self.read(a.request, Some(a.at_least)))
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
                        assert_eq!(a.request.content_type, host::PQL, "a compiled query");
                        let said = self.said(&a.request.body);
                        self.queries.push(a.request.body);
                        match said {
                            Says::Answer(body) => psio::to_pssz(&body),
                            Says::Fails(failure) => {
                                broker::reply(
                                    plugin,
                                    envelope.request,
                                    ERROR,
                                    psio::to_pssz(&failure),
                                );
                                continue;
                            }
                        }
                    }
                    (None, "key_checkers") => {
                        self.checkers += 1;
                        psio::to_pssz(&self.checker_list)
                    }
                    (None, "sleep") => {
                        self.pauses += 1;
                        continue;
                    }
                    (None, "submit") => {
                        let a: args::submit = psio::from_pssz(&envelope.body).unwrap();
                        self.submitted.push(a.actions);
                        self.handed += 1;
                        if self.hold_transactions {
                            self.on_their_way.push_back((envelope.request, self.handed));
                        } else {
                            self.node_answers(envelope.request, self.handed);
                        }
                        continue;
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

    /// What the node says to the transaction the plugin handed over with
    /// `request`, the `nth` it handed over: the next refusal the test gave,
    /// or that it was applied in the node's next block.
    fn node_answers(&mut self, request: u64, nth: usize) {
        if let Some(refusal) = self.refusals.pop_front() {
            broker::reply(plugin, request, ERROR, psio::to_pssz(&refusal));
            return;
        }
        self.block += 1;
        let applied = host::Applied {
            id: Some([nth as u8; 32]),
            block: match self.says_no_block {
                true => None,
                false => Host::stamp(self.block),
            },
            answers: None,
        };
        broker::reply(plugin, request, OK, psio::to_pssz(&applied));
    }

    /// The node answers the oldest transaction that is on its way
    /// (`hold_transactions`), as it answers one at once.
    pub fn answer_transaction(&mut self) {
        let (request, nth) = self
            .on_their_way
            .pop_front()
            .expect("a transaction that is on its way");
        self.node_answers(request, nth);
        self.serve();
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
        let Says::Answer(answer) = self.said(&query) else {
            panic!("the test has the subscription's query fail");
        };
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

    /// The events of the block the node is at (the block a transaction was
    /// applied in: the host answered the transaction first), as a
    /// subscriber is sent them.
    pub fn events_of_this_block(&mut self, events: Vec<Vec<u8>>) {
        self.update(Update {
            block: self.block,
            answer: None,
            events,
            time: None,
        });
    }

    /// The newest subscription ends, as the host says an end of `kind`.
    pub fn end_subscription(&mut self, kind: &str) {
        self.fail_subscription(&psibase_client_plugin::failure(kind, "as the host says it"));
    }

    /// The newest subscription ends with `failure`, the host's own words
    /// (`kind: sentence`).
    pub fn fail_subscription(&mut self, failure: &str) {
        let request = self.subscriptions.last().expect("a subscription").0;
        broker::reply(plugin, request, ERROR, psio::to_pssz(&failure.to_string()));
        self.serve();
    }

    /// Has the picture make `parts` as the chain has them, as whoever
    /// answers from it does. None: it waits for something (the answer of
    /// a subscription that is held); else whether what is held changed.
    pub fn ensure(&mut self, parts: &[Part]) -> Option<bool> {
        let done: Rc<Cell<Option<bool>>> = Rc::default();
        let (out, parts) = (done.clone(), parts.to_vec());
        psibase_client_plugin::spawn(async move {
            out.set(Some(picture::ensure(&parts).await));
            Ok(())
        });
        broker::tick();
        self.serve();
        done.get()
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

    /// A request of auth-sig's own view.
    pub fn view(&mut self, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.call_on(SERVICE, VIEW, method, body)
    }

    /// Opens a live query, as `from` on a chain of requests that
    /// `origin`'s view started. Its number: see `items`, `ended`,
    /// `withdraw`.
    pub fn open(&mut self, origin: &str, from: &str, query: Vec<u8>) -> u64 {
        self.send(origin, from, "live", psio::to_pssz(&(query,)))
    }

    /// auth-sig's own view opens a live query, with these values of its
    /// parameters (JSON).
    pub fn watch(&mut self, query: &Prepared, values: &str) -> u64 {
        self.open(SERVICE, VIEW, query.request(values))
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

// ------------------------------------------------------- a prepared query

/// A query prepared against the schema the plugin answers by, as a view
/// has it when it is built; here, with the compiler at hand.
pub struct Prepared {
    schema: psio::graphql::GqlSchema,
    query: psio::graphql::Query,
}

impl Prepared {
    pub fn new(text: &str) -> Prepared {
        let schema =
            psio::graphql::GqlSchema::from_bytes(auth_sig_client_plugin::api::live::SCHEMA)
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

    /// The data an answer says: each field of the root by its name; a
    /// field that failed is null.
    pub fn data(&self, answer: &[u8]) -> Value {
        self.read(answer)["data"].clone()
    }

    /// Why the first field that failed did, if any did.
    pub fn failure(&self, answer: &[u8]) -> Option<String> {
        self.read(answer)["errors"][0]["message"]
            .as_str()
            .map(str::to_string)
    }
}
