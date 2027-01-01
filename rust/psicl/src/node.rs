//! The node, as psicl reaches it: HTTP for queries, transactions, sign-in
//! and an app's files; the WebSocket of the event socket.

use crate::driver::renewal::Shared;
use anyhow::{anyhow, bail, Context, Result};
use psibase::{AccountNumber, Tapos, TimePointSec, Transaction, TransactionTrace};
use reqwest::Url;
use serde::Deserialize;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_tungstenite::WebSocketStream;

pub trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}
pub type Socket = WebSocketStream<Box<dyn Io>>;

/// Names under `localhost` are this machine, as browsers have it.
pub(crate) struct LocalhostResolver;

fn is_localhost(name: &str) -> bool {
    name == "localhost" || name.ends_with(".localhost")
}

impl reqwest::dns::Resolve for LocalhostResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        Box::pin(async move {
            let host = name.as_str().to_string();
            let addrs: Vec<SocketAddr> = if is_localhost(&host) {
                vec![SocketAddr::from(([127, 0, 0, 1], 0))]
            } else {
                tokio::net::lookup_host((host.as_str(), 0)).await?.collect()
            };
            Ok(Box::new(addrs.into_iter()) as reqwest::dns::Addrs)
        })
    }
}

/// THE ONE HOLDER OF A SESSION'S TOKEN. A node gives a token at a sign-in,
/// and the host may come to hold another for the same session (a quiet
/// renewal, another terminal's taken at a look: `driver/renewal.rs`).
/// WHATEVER SENDS THE TOKEN READS IT HERE AT THE MOMENT IT SENDS. A
/// [`Node`], and the arguments another connection is made from
/// ([`crate::apps::NodeArgs`]), hold THE SAME holder where one is cloned or
/// made from the other, so no copy of a token outlives a renewal: not in an
/// app's file fetched on a thread of its own, not in the event socket's
/// next hello, not on the home's side of a carry.
///
/// Two things take a holder of their own: a request that has to know
/// afterwards which token it went with (a plugin's read: what the node
/// refused is that token, whatever is held by then: [`Node::fixed`]), and a
/// sign-in, which is made as nobody ([`Node::as_nobody`]).
///
/// BESIDE THE TOKEN, UNDER THE SAME LOCK, is what the quiet renewal keeps
/// for every driver that holds this holder ([`Shared`]): the drivers of one
/// process at one network (the home's own, the home's side of a carry)
/// count as one for the sign-ins a renewal makes. The lock is held for a
/// look or a write, never across a request, a vault's answer or a wait.
#[derive(Clone, Default)]
pub struct Held(Arc<std::sync::Mutex<(Option<String>, Shared)>>);

impl Held {
    /// A holder of its own, with `token`.
    pub fn of(token: Option<String>) -> Held {
        Held(Arc::new(std::sync::Mutex::new((token, Shared::default()))))
    }

    /// The token as it is now.
    pub fn get(&self) -> Option<String> {
        self.0.lock().unwrap().0.clone()
    }

    /// From now on, for everything that holds this holder.
    pub fn set(&self, token: Option<String>) {
        self.0.lock().unwrap().0 = token;
    }

    pub fn is_some(&self) -> bool {
        self.0.lock().unwrap().0.is_some()
    }

    pub fn is_none(&self) -> bool {
        !self.is_some()
    }

    /// THE TOKEN AND THE RENEWAL'S STATE BESIDE IT, as one: `with` looks at
    /// both, and may write both, under the holder's lock. (It asks nothing
    /// of this holder itself, and waits for nothing.)
    pub(crate) fn renewal<T>(&self, with: impl FnOnce(&mut Option<String>, &mut Shared) -> T) -> T {
        let mut held = self.0.lock().unwrap();
        let (token, shared) = &mut *held;
        with(token, shared)
    }
}

#[derive(Clone)]
pub struct Node {
    pub api: Url,
    proxy: Option<Url>,
    authority: Option<Vec<u8>>,
    client: reqwest::Client,
    /// The session's token: one holder for every clone of this client
    /// ([`Held`]).
    pub token: Held,
    /// Nobody is signed in where this client asks
    /// ([`Node::asked_by_nobody`]).
    nobody: bool,
    /// Which services take compiled queries, and their schemas: one for
    /// the session, whichever app asks ([`crate::pql`]).
    pub doors: crate::pql::Doors,
}

/// A block as a push's reply names it: the Rust twin of
/// `SystemService::PushBlock` (packages/system/Transact/include/services/system/RTransact.hpp).
#[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, Deserialize)]
pub struct PushBlock {
    pub number: u32,
    /// 64 lower-case hex digits.
    pub id: String,
}

/// The reply to `push_transaction` once the transaction is accepted
/// (status 200): the Rust twin of `SystemService::PushReply`, members in
/// its order. The wire is packages/system/Transact/PUSH-LEVELS.md
/// (gofractally/psibase#2419).
///
/// `outcome` is `"ok"` when `level` was reached. Any other outcome
/// (`"trial_failed"`, `"failed"`, `"expired"`) means `level` was NOT
/// reached, and `error` says why in plain words.
#[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, Deserialize)]
pub struct PushReply {
    /// `"none"`, `"speculative"`, `"block"` or `"final"`.
    /// `speculative` is a PROVISIONAL accepted: it looks good to this node;
    /// forwarded; waiting to hear from the producers. The trial passed on
    /// this node and the transaction was sent to the producers; it is not
    /// in a block and this node may be the only holder; wait for `block`
    /// or `final` if it must survive this node stopping
    /// (packages/system/Transact/PUSH-LEVELS.md).
    pub level: String,
    pub outcome: String,
    /// The transaction id, 64 lower-case hex digits.
    pub id: String,
    /// `speculative` only: the head the trial ran against.
    #[serde(default)]
    pub head: Option<PushBlock>,
    /// `block`, `final`: the block the transaction is IN, which is
    /// published: a query sent now reads it.
    #[serde(default)]
    pub block: Option<PushBlock>,
    /// Of the trial (`speculative`) or of the application in the block.
    #[serde(default)]
    pub trace: Option<TransactionTrace>,
    /// Present iff `outcome` is not `"ok"`.
    #[serde(default)]
    pub error: Option<String>,
    /// A failed trial: the refusal, the same object a push answered with
    /// status 500 has as its body (refusal.rs; doc/consensus/host-api.md,
    /// section 16). Absent otherwise. The LAST member.
    #[serde(default)]
    pub refusal: Option<psibase::PushRefusal>,
}

impl PushReply {
    /// WHAT THE ACTIONS AT `own` ANSWERED (gofractally/psibase#3303): for a
    /// transaction this host pushed with `actions` actions, the answer of
    /// the action at each position in `own`, in `own`'s order, as its
    /// service packed it; empty for an action that returns nothing. EVERY
    /// ONE OF THEM OR `None`: never a part of the list, never one moved.
    ///
    /// WHICH EXECUTION: only a reply at the level `block` or `final` whose
    /// outcome is `ok`. Its trace is the block's own execution; a trial's
    /// (`speculative`) is not what was applied.
    ///
    /// WHERE: the transaction's actions are INNER traces of one root, and
    /// are never walked for answers. The root is Transact's own run of the
    /// transaction: among the trace's top-level action traces, the one
    /// whose action has NO sender and the service `transact` (its method
    /// is not looked at). None such, or more than one: `None`. So a trace
    /// that was replaced by a reduced one (one root in the push service's
    /// name, or in nobody's) gives `None`. The answers are that root's own
    /// return value: a packed list, one entry for each action of the
    /// transaction in order. THE ROOT RETURNS NOTHING AT ALL when no action
    /// returned anything: then every entry is empty, which is an answer
    /// for each of `own`, not `None`.
    ///
    /// A list that is not as long as the transaction that was pushed, or
    /// cannot be read, or a position in `own` that is outside it: `None`.
    pub fn answers(&self, actions: usize, own: &[u32]) -> Option<Vec<Vec<u8>>> {
        if self.outcome != "ok" || !matches!(self.level.as_str(), "block" | "final") {
            return None;
        }
        let mut roots = self.trace.as_ref()?.action_traces.iter().filter(|root| {
            root.action.sender == AccountNumber::default()
                && root.action.service == psibase::TRANSACTION_SERVICE
        });
        let (Some(root), None) = (roots.next(), roots.next()) else {
            return None;
        };
        let all: Vec<Vec<u8>> = match root.raw_retval.is_empty() {
            true => vec![Vec::new(); actions],
            false => psio::from_pssz(&root.raw_retval).ok()?,
        };
        if all.len() != actions {
            return None;
        }
        own.iter()
            .map(|at| all.get(*at as usize).cloned())
            .collect()
    }

    /// THE FORM OF THIS REPLY, in words for whoever develops, where no
    /// answers could be read from it ([`PushReply::answers`]): its level
    /// and its outcome, and each top-level action trace of its trace by
    /// who sent the action to which service, how many bytes it returned
    /// and how many traces are under it. Names and lengths only: nothing
    /// an action returned.
    pub fn form(&self) -> String {
        let traces = match &self.trace {
            None => "no trace".to_string(),
            Some(trace) if trace.action_traces.is_empty() => {
                "a trace with no action trace".to_string()
            }
            Some(trace) => format!(
                "top-level action traces: {}",
                trace
                    .action_traces
                    .iter()
                    .map(|root| format!(
                        "`{}` to `{}` returned {} bytes and has {} inner traces",
                        root.action.sender,
                        root.action.service,
                        root.raw_retval.len(),
                        root.inner_traces.len()
                    ))
                    .collect::<Vec<_>>()
                    .join("; ")
            ),
        };
        format!(
            "level `{}`, outcome `{}`, {traces}",
            self.level, self.outcome
        )
    }
}

/// The level this client pushes at: answered when a block containing the
/// transaction is published, with that block's number and id, or at once
/// with why not (a failed trial ends the wait under every level).
pub const PUSH_LEVEL: &str = "block";

/// How a push was answered.
pub enum PushAnswer {
    /// The node looked at the transaction: the reply says what became of it.
    Answered(PushReply),
    /// The node REFUSED it: who refused, which top-level action, the
    /// bytes and the words (refusal.rs). Status 500 (nothing was kept for
    /// it), or the `refusal` of a reply whose trial failed (status 200):
    /// one object, one reader. Nothing is applied.
    Refused(crate::refusal::Refusal),
    /// The node did NOT look at it, and says so in these words: it was
    /// pushed for a block (`after`) the node's head did not reach in the
    /// node's time, or is too far from, or the node holds nothing for
    /// this request. Nothing was run and nothing is applied.
    NotTried(String),
    /// The node did NOT look at it BECAUSE THE REQUEST HAD NO ACCOUNT'S
    /// SESSION that the node takes: it was pushed for a block (`after`)
    /// above the node's head, and a node holds a transaction for a later
    /// block only for an account's session. Nothing was run and nothing is
    /// applied. The node's own words. It is told from every other "not
    /// tried" BY THE STATUS (401) AND BY HOW THE SENTENCE BEGINS, and by
    /// nothing else of the sentence. This client names a block only with a
    /// token and somebody signed in, so to a push of its own this is the
    /// node's word that it does not take that token: the sign-in's matter,
    /// not the transaction's.
    NoSession(String),
}

/// The status of "not tried, for want of a session"
/// ([`PushAnswer::NoSession`]).
const NO_SESSION: u16 = 401;

/// Where a transaction is pushed: answered when it is in a published
/// block; and, with `after`, tried by the node only at that block or later.
pub fn push_path(after: Option<u32>) -> String {
    match after {
        Some(block) => format!("/push_transaction?wait_for={PUSH_LEVEL}&after={block}"),
        None => format!("/push_transaction?wait_for={PUSH_LEVEL}"),
    }
}

/// What the node itself says when it ends a held push with the outcome
/// unknown (status 503, JSON `{"outcome": "lost" | "wait_ended", "error":
/// words}`): the block the service answered from was never published, or
/// the node is stopping. The transaction may still be applied. The words
/// for it, or nothing if `body` is not that.
pub fn ended_by_the_node(body: &[u8]) -> Option<String> {
    #[derive(Deserialize)]
    struct Ended {
        outcome: String,
        #[serde(default)]
        error: Option<String>,
    }
    let ended: Ended = serde_json::from_slice(body).ok()?;
    let what = match ended.outcome.as_str() {
        "lost" => "the block the transaction was in was not published",
        "wait_ended" => "the node ended the wait",
        _ => return None,
    };
    Some(match ended.error.filter(|words| !words.trim().is_empty()) {
        Some(words) => format!("{what}: {words}"),
        None => what.to_string(),
    })
}

/// How every sentence of the node's begins when it did not try a pushed
/// transaction. It MIRRORS the service that answers a push,
/// `packages/system/Transact/src/RTransact.cpp`, which has no constant
/// for it: each sentence is the format string of one function there,
/// `notTriedTooFar` (409), `notTriedGivenUp` (409), `notTriedLate` (409),
/// `notTriedNoSession` (401), `notTriedTooLarge` (413), `notTriedTooMany`
/// (429) and `notTriedFull` (503), and every one begins with these words.
/// The test `the_nodes_not_tried_sentences_are_the_ones_read_here` reads
/// that source file: a sentence reworded there, one added under another
/// beginning, or a 409 given another meaning, fails that test.
const NOT_TRIED_BEGINS: &str = "Not tried";

/// What the node says when it did not try a transaction pushed with
/// `after`: any refusal whose text begins `NOT_TRIED_BEGINS`, whatever its
/// status, or a 409 in any words (RTransact answers 409 for nothing
/// else). The node's own words, or words for a 409 that has none.
pub fn not_tried(status: u16, text: &str) -> Option<String> {
    let text = text.trim();
    if text.starts_with(NOT_TRIED_BEGINS) {
        return Some(text.to_string());
    }
    (status == 409).then(|| match text.is_empty() {
        true => format!("{NOT_TRIED_BEGINS}: the node did not say why (409)"),
        false => format!("{NOT_TRIED_BEGINS}: {text}"),
    })
}

#[derive(Deserialize)]
struct LoginReply {
    access_token: String,
}

/// What a signing is told where the node has no head to give (its answer
/// to `GET /common/tapos/head` is 404): the chain has no block yet.
pub const NO_HEAD_YET: &str = "the network has no block yet: there is nothing to sign for";

/// The node's own words where the library's reading of
/// `/common/tapos/head` failed on a 404 (`... (HTTP 404: <words>)`, as
/// `psibase::get_signing_head` says it); none for any other failure.
fn not_found_words(error: &str) -> Option<&str> {
    const MARK: &str = "(HTTP 404: ";
    let words = &error[error.find(MARK)? + MARK.len()..];
    Some(words.strip_suffix(')').unwrap_or(words))
}

/// How the error of a sign-in begins when the node says the key is not the
/// account's (`Login failed`), and only then: what "the key was replaced"
/// is told from.
pub const KEY_REFUSED: &str = "sign-in refused";

/// The words of a query the node did not answer, as they are put after
/// "query refused (<status>): " (psicl's own sentence: [`QueryRefused`])
/// and after "the node refused the query (<status>): " (what a client
/// plugin is told: [`refused_query`]): the plain words of the failed answer
/// ([`crate::refusal::failed_words`]), at most 200 characters of them.
pub fn query_refused_words(status: u16, body: &[u8]) -> String {
    crate::refusal::failed_words(status, &String::from_utf8_lossy(body))
        .chars()
        .take(200)
        .collect()
}

/// HOW A CLIENT PLUGIN IS TOLD OF A QUERY THE NODE DID NOT ANSWER, asked
/// over http or as a subscription: a failure of the kind `refused`, "the
/// node refused the query (<status>): <words>", the status as a number
/// and the words as [`query_refused_words`] gives them. The one place that
/// words it for both. It is word for word what the browser's host says
/// (the Supervisor's `refusedQuery`), so a plugin reads the same kind and
/// the same words after it on either host.
pub fn refused_query(status: u16, words: &str) -> String {
    psibase_client_plugin::failure(
        psibase_client_plugin::kind::REFUSED,
        format!("the node refused the query ({status}): {words}"),
    )
}

/// What the browser's host says where the node no longer takes the
/// sign-in a plugin's query went with, after the kind `not-signed-in`.
pub const SIGN_IN_NOT_TAKEN: &str = "the network no longer takes this sign-in";

/// THE NODE'S SIGN THAT A SIGN-IN TOKEN WAS PASSED OVER
/// (gofractally/psibase#3440). A node passes over a token that is no
/// session any more and serves the request as one that came without it.
/// It says so on the answer that request gets, WHATEVER ITS STATUS, with
/// one challenge of the answer's `WWW-Authenticate`:
///
/// ```text
/// Bearer error="invalid_token"
/// ```
///
/// FOR A REQUEST THAT CARRIED A TOKEN, ONLY THIS IS THE SIGN-IN'S. The
/// node's own http service writes it and no other does: a chain service's
/// reply may not carry the header at all, and a challenge of this form is
/// taken off what a node-local service or a proxied origin sent
/// (packages/local/XHttp, `signPassedOver`). THE STATUS OF SUCH AN ANSWER
/// SAYS NOTHING OF THE SIGN-IN: a service answers 401 and 403 of its own,
/// and a node that serves everybody answers a token it passed over 200.
/// The sign is left off an answer a cache may keep, so an answer without
/// it does not say that the token was taken. (A request that carried no
/// token can get no sign: [`Node::not_taken`].)
///
/// THE VALUE IS A LIST, AND THE SIGN IS ONE MEMBER OF IT, read as the
/// browser's host reads it (the Supervisor's `passed-over.ts`): the node
/// joins the sign to a challenge the answer carries already (`Basic
/// realm="up", Bearer error="invalid_token"`). A member is the sign where
/// it is the scheme `Bearer`, in any case, blanks, and the one parameter
/// to the letter. The whole value compared with the sign would miss it
/// beside another challenge; its words looked for anywhere in the value
/// would take them out of another challenge's quoted string.
fn says_passed_over(challenges: &str) -> bool {
    members(challenges).into_iter().any(is_the_sign)
}

/// The answer's header that carries the sign, and the sign's scheme and
/// its one parameter ([`says_passed_over`]).
const PASSED_OVER_HEADER: &str = "www-authenticate";
const SIGN_SCHEME: &str = "bearer";
const SIGN_PARAMETER: &str = "error=\"invalid_token\"";

/// The members of a header's list: parted by the commas that stand
/// outside quoted strings. Inside a quoted string an escaped character is
/// stepped over; one that is not closed runs to the end of the list.
fn members(list: &str) -> Vec<&str> {
    let bytes = list.as_bytes();
    let (mut found, mut start, mut at) = (Vec::new(), 0, 0);
    while at < bytes.len() {
        match bytes[at] {
            b'"' => {
                at += 1;
                while at < bytes.len() && bytes[at] != b'"' {
                    if bytes[at] == b'\\' {
                        at += 1;
                    }
                    at += 1;
                }
                at += 1;
            }
            b',' => {
                found.push(&list[start..at]);
                at += 1;
                start = at;
            }
            _ => at += 1,
        }
    }
    found.push(&list[start..]);
    found
}

/// Whether one member of the list is the sign.
fn is_the_sign(member: &str) -> bool {
    let blank = |c: char| c == ' ' || c == '\t';
    match member.trim_matches(blank).split_once(blank) {
        Some((scheme, parameters)) => {
            scheme.eq_ignore_ascii_case(SIGN_SCHEME)
                && parameters.trim_start_matches(blank) == SIGN_PARAMETER
        }
        None => false,
    }
}

/// How a client plugin is told that the network no longer takes the
/// sign-in its request was made with: `not-signed-in`, in the browser
/// host's words.
pub fn sign_in_not_taken() -> String {
    psibase_client_plugin::failure(
        psibase_client_plugin::kind::NOT_SIGNED_IN,
        SIGN_IN_NOT_TAKEN,
    )
}

/// A QUERY THAT HAS NO ANSWER FOR WHO ASKED: the node answered with a
/// status that is no success; OR ITS ANSWER IS A SUCCESS THAT CAME WITH
/// THE NODE'S SIGN, where somebody is signed in: made for nobody, it is
/// no answer for a person ([`Node::asked_by_nobody`]). The service that
/// was asked, the status, the answer's plain words
/// ([`query_refused_words`]), and whether the answer says that the
/// sign-in is not taken ([`Node::not_taken`]). As an error it reads as
/// psicl's own sentence for its own reads, with the service's name:
/// "forum: query refused (500 Internal Server Error): no such thread: 7".
/// A REFUSAL KEEPS THAT SENTENCE, the sign-in's too; only a success that
/// came with the sign reads that the network no longer takes the
/// sign-in. What a client plugin is told of a query of its own service is
/// [`QueryRefused::told_plugin`]: taken from what is carried here, never
/// read back out of that sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryRefused {
    pub service: String,
    pub status: reqwest::StatusCode,
    pub words: String,
    /// The answer says that the sign-in is not taken
    /// ([`Node::not_taken`]).
    pub not_taken: bool,
}

impl QueryRefused {
    /// What the plugin that asked this of ITS OWN service is told, as the
    /// browser's host tells it: where the answer is the sign-in's
    /// ([`QueryRefused::of_the_sign_in`]), and only there, that the
    /// network no longer takes the sign-in (`not-signed-in`); otherwise
    /// the refusal with its status, a 401 and a 403 as any other
    /// ([`refused_query`]): the service's own word about that read.
    /// Nothing becomes of the sign-in by this: whether it is renewed
    /// first, and the query sent again, is the driver's
    /// (`driver/renewal.rs`).
    pub fn told_plugin(&self) -> String {
        match self.of_the_sign_in() {
            true => sign_in_not_taken(),
            false => refused_query(self.status.as_u16(), &self.words),
        }
    }

    /// Whether THE NODE DOES NOT TAKE THE SIGN-IN the query went with
    /// ([`Node::not_taken`]): by the node's sign, or by its 401 to a
    /// query that carried no token; never by the status of an answer to
    /// one that carried a token. What the plugin is told
    /// ([`QueryRefused::told_plugin`]) and whether the host renews the
    /// sign-in (`driver/renewal.rs`) both go by it.
    pub fn of_the_sign_in(&self) -> bool {
        self.not_taken
    }
}

/// AN APP'S FILE ITS SITE DID NOT GIVE WHO ASKED: it answered with a
/// status that is no success; OR ITS ANSWER IS A SUCCESS THAT CAME WITH
/// THE NODE'S SIGN, where somebody is signed in
/// ([`Node::asked_by_nobody`]). Which file (the service and the path),
/// the status, and whether the answer says that the sign-in is not taken
/// ([`Node::not_taken`]). As an error it reads as it always did:
/// "shop/cli/cli.wasm: 404 Not Found". A REFUSAL KEEPS ITS SITE'S STATUS
/// AS ITS SENTENCE, the sign-in's too; only a success that came with the
/// sign reads that the network no longer takes the sign-in. Whether the
/// sign-in is why is told from what is carried here, never read back out
/// of that sentence.
#[derive(Debug)]
pub struct FileRefused {
    file: String,
    status: reqwest::StatusCode,
    /// The answer says that the sign-in is not taken
    /// ([`Node::not_taken`]).
    not_taken: bool,
}

impl FileRefused {
    /// Whether THE NODE DOES NOT TAKE THE SIGN-IN the request went with,
    /// as a query's answer says it ([`QueryRefused::of_the_sign_in`]). The
    /// host then goes the road of a refused read where it can
    /// (`driver/renewal.rs`).
    pub fn of_the_sign_in(&self) -> bool {
        self.not_taken
    }

    pub fn not_there(&self) -> bool {
        !self.not_taken && self.status == reqwest::StatusCode::NOT_FOUND
    }

    #[cfg(test)]
    pub(crate) fn of_a_test(status: u16, not_taken: bool) -> FileRefused {
        FileRefused {
            file: "notes/client/sealed/amounts.wasm".to_string(),
            status: reqwest::StatusCode::from_u16(status).unwrap(),
            not_taken,
        }
    }
}

impl std::fmt::Display for FileRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.status.is_success() {
            true => write!(f, "{}: {SIGN_IN_NOT_TAKEN}", self.file),
            false => write!(f, "{}: {}", self.file, self.status),
        }
    }
}

impl std::error::Error for FileRefused {}

/// WHETHER THE FETCH OF AN APP'S FILE GOT NO ANSWER ABOUT THE FILE: what
/// the broker's loader marks "not now" ([`psibase_broker::not_now`]). Four
/// cases and no other: the answer says that the sign-in is not taken
/// ([`FileRefused::of_the_sign_in`]); the site refused of its own, 401 or
/// 403 (what could not be asked is not "there is none"); the site
/// answered 5xx; the request itself failed (the node was not reached, or
/// the connection was lost before or while its answer came: every error
/// of the node's client). Told by the types the error holds, never read
/// out of a sentence. Everything else IS an answer about the file: 404
/// and any other status, and a file that was given and is no module.
pub fn no_answer_about_the_file(error: &anyhow::Error) -> bool {
    match error.downcast_ref::<FileRefused>() {
        Some(refused) => {
            refused.of_the_sign_in()
                || matches!(refused.status.as_u16(), 401 | 403)
                || refused.status.is_server_error()
        }
        None => the_request_itself_failed(error),
    }
}

/// WHETHER A REQUEST OF THE NODE'S CLIENT FAILED AS A REQUEST: it came to
/// no answer of the node that this client read whole. The node was not
/// reached, or the connection was lost before its answer came. AND THREE
/// WHERE THE ANSWER'S HEAD HAD COME: the answer was a redirect, which this
/// client does not follow (the request ends at it, [`no_redirect`]); the
/// connection was lost while the body came; the body is said to be packed
/// (gzip) and does not unpack. WHERE THE BODY CANNOT BE READ THE HEAD'S
/// WORD DOES NOT WIN: a query's status, sign and block are read before
/// its body ([`Node::send_query`]) and are dropped with it: the request
/// failed and is told as one. TOLD BY THE ERROR'S TYPE, the http client's
/// own, never read out of a sentence. An answer of the node that was read
/// whole is not one, whatever its status ([`QueryRefused`],
/// [`FileRefused`]).
pub fn the_request_itself_failed(error: &anyhow::Error) -> bool {
    error.downcast_ref::<reqwest::Error>().is_some()
}

impl std::fmt::Display for QueryRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.status.is_success() {
            true => write!(f, "{}: {SIGN_IN_NOT_TAKEN}", self.service),
            false => write!(
                f,
                "{}: query refused ({}): {}",
                self.service, self.status, self.words
            ),
        }
    }
}

impl std::error::Error for QueryRefused {}

/// WHETHER A TEXT SENT TO `/graphql` FOUND NO TEXT DOOR THERE
/// ([`Node::text_door`]): the answer is 404, AND IT IS THE ANSWERER'S OWN
/// WORD. A 404 that says the sign-in is not taken was made for nobody: it
/// goes the sign-in's road like any other answer that says so, and is no
/// word on the door. Told by what the refusal carries, never read out of
/// its sentence.
fn no_text_door(unanswered: &anyhow::Error) -> bool {
    unanswered
        .downcast_ref::<QueryRefused>()
        .is_some_and(|refused| refused.status.as_u16() == 404 && !refused.of_the_sign_in())
}

/// What a refusal of `/login` says (gofractally/psibase#2441).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// `Login failed`: the signature is not of the account's key.
    NotTheKey,
    /// `Login already used`: these very bytes were exchanged for a token
    /// before. Nothing about the key.
    AlreadyUsed,
    /// Anything else: the reply's own text is what there is to say.
    Other,
}

pub fn refusal(reply: &str) -> Refusal {
    if reply.contains("Login already used") {
        Refusal::AlreadyUsed
    } else if reply.contains("Login failed") {
        Refusal::NotTheKey
    } else {
        Refusal::Other
    }
}

/// The login of `user` at `host`, made at `now`, before it is signed
/// (`doc/consensus/claims.md`, section 3). It is never put in a block and
/// names none: its index is 0, and it carries "do not broadcast", without
/// which a node refuses it. Its expiry is a whole second and a login is
/// accepted once, so the fraction of the second it is made in (in
/// nanoseconds, which fit the 32 bits) is the `nonce` of its one action:
/// two logins of one account made in one second are not the same bytes.
/// Its budget is stated when it is signed ([`psibase::to_sign`]).
pub fn login_transaction(
    user: AccountNumber,
    host: &str,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<Transaction> {
    let expiration = TimePointSec::from_chrono_floor(now + chrono::Duration::seconds(10))
        .ok_or_else(|| anyhow!("the clock is out of range"))?;
    Ok(Transaction {
        tapos: Tapos {
            expiration,
            flags: Tapos::DO_NOT_BROADCAST_FLAG,
            refBlockIndex: 0,
            claimBudget: 0,
        },
        actions: vec![psibase::login_action(
            user,
            psibase::services::transact::SERVICE,
            host,
            now.timestamp_subsec_nanos(),
        )],
        claims: vec![],
    })
}

/// What a request for a file of an app's site says it takes. A site kept
/// in Files stores a file compressed (Brotli) where that saves space and
/// sends it only so (`Content-Encoding: br`, gofractally/psibase#2430): a
/// request that does not take Brotli is refused. `sites` sends Brotli or
/// gzip as the file was uploaded.
const SITE_ENCODINGS: &str = "br, gzip";
/// The most a site's file may be once decompressed: more is refused.
const SITE_FILE_MOST: usize = 256 << 20;

/// The file a reply carries: its body, decompressed if it was sent as
/// Brotli. (The tag a site gives a file names what is STORED; what psicl
/// runs, keeps by its hash and compares with the web terminal's is the
/// file itself, as a browser's `fetch` hands it over.)
async fn site_file(service: &str, path: &str, reply: reqwest::Response) -> Result<Vec<u8>> {
    let brotli = reply
        .headers()
        .get("content-encoding")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.trim().eq_ignore_ascii_case("br"));
    let body = reply.bytes().await?.to_vec();
    if !brotli {
        return Ok(body);
    }
    psibase::files_format::compress::decompress(&body, SITE_FILE_MOST).ok_or_else(|| anyhow::anyhow!("{service}{path}: sent as Brotli, and what arrived is not a Brotli stream of a file of at most {SITE_FILE_MOST} bytes"))
}

/// A REQUEST OF THE NODE CLIENT FOLLOWS NO REDIRECT
/// (gofractally/psibase#3457). Its requests carry the session's token, and
/// who answers one first is the asked account's own server, which may
/// answer a `Location`: a request sent on to where that says would reach a
/// host the person never named, and what was answered there would be taken
/// for the node's answer, an app's file among them. So the request ENDS at
/// the redirect, with an error whose own words name the host that answered
/// it, as a request to an outside host says it ([`crate::outside`]). It is
/// the policy of the ONE client every request of a [`Node`] is made with
/// ([`Node::new`]): no request can leave it out.
fn no_redirect() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        let host = attempt
            .previous()
            .last()
            .and_then(|asked| asked.host_str())
            .unwrap_or_default()
            .to_string();
        attempt.error(format!("{host} redirected: a redirect is not followed"))
    })
}

impl Node {
    /// The certificate authority trusted besides the system's, if one was given (a development network's).
    pub fn authority(&self) -> Option<&[u8]> {
        self.authority.as_deref()
    }

    /// `ca`: what `--ca` names, read as the `psibase` command line reads it
    /// ([`psibase::authority_pem`]: one rule, in one place, for both tools).
    pub fn new(api: &str, proxy: Option<&str>, ca: Option<&str>, local: bool) -> Result<Node> {
        let api = Url::parse(api).with_context(|| format!("not a node address: {api}"))?;
        if api.domain().is_none() {
            bail!("the node's address must be a domain name (apps are its subdomains): {api}");
        }
        let proxy = proxy
            .map(Url::parse)
            .transpose()
            .context("not a proxy address")?;
        let authority = ca
            .map(|ca| psibase::authority_pem(std::path::Path::new(ca)))
            .transpose()?;
        let mut builder = psibase::apply_proxy(reqwest::Client::builder(), &proxy)?
            .redirect(no_redirect())
            .gzip(true)
            // A connection the node has closed while it lay idle fails the
            // next request on it, and a transaction is not something to
            // send twice on a guess: every request gets its own connection.
            .pool_max_idle_per_host(0)
            .dns_resolver(Arc::new(LocalhostResolver));
        if let Some(pem) = &authority {
            for certificate in reqwest::Certificate::from_pem_bundle(pem)? {
                builder = builder.add_root_certificate(certificate);
            }
        }
        if local {
            // An operator's allowance: a node that answers only the signed-in
            // lets a local connection through when it says so.
            let mut headers = reqwest::header::HeaderMap::new();
            headers.insert(
                "x-psibase-local",
                reqwest::header::HeaderValue::from_static("1"),
            );
            builder = builder.default_headers(headers);
        }
        Ok(Node {
            api,
            proxy,
            authority,
            client: builder.build()?,
            token: Held::default(),
            nobody: false,
            doors: Default::default(),
        })
    }

    /// This client with the token it holds NOW, in a holder of its own:
    /// for one request that has to know afterwards which token it went
    /// with. What the session comes to hold meanwhile is not this
    /// request's.
    pub fn fixed(&self) -> Node {
        Node {
            token: Held::of(self.token.get()),
            ..self.clone()
        }
    }

    /// This client as nobody, with an empty holder of its own: a sign-in is
    /// made without the token the session holds, and takes none away.
    pub fn as_nobody(&self) -> Node {
        Node {
            token: Held::default(),
            ..self.clone()
        }
    }

    /// This client WHERE NOBODY IS SIGNED IN (`nobody`), or where somebody
    /// is. It decides one thing: what becomes of a SUCCESS that came with
    /// the node's sign ([`Node::not_taken`]). The sign says that the
    /// answer was made for nobody. To a person that is no answer; where
    /// nobody is signed in the asker is nobody, and it is theirs. A
    /// refusal is read alike for both. (Not [`Node::as_nobody`], which
    /// sends no token: a guest sends a guest's.)
    pub fn asked_by_nobody(mut self, nobody: bool) -> Node {
        self.nobody = nobody;
        self
    }

    pub fn root_host(&self) -> &str {
        self.api.domain().unwrap_or_default()
    }

    /// The network's root as a browser must name it to reach this node:
    /// the host, and the port where the node's address gives one (a
    /// development chain on a port of its own). What a link to one of the
    /// network's pages is built on; through a proxy socket the address
    /// names no port, and neither does this.
    pub fn root_authority(&self) -> String {
        match self.api.port() {
            Some(port) => format!("{}:{port}", self.root_host()),
            None => self.root_host().to_string(),
        }
    }

    /// `path` on a service's own host.
    pub fn url(&self, service: &str, path: &str) -> Result<Url> {
        let mut url = self.api.clone();
        url.set_host(Some(&format!("{service}.{}", self.root_host())))?;
        Ok(url.join(path)?)
    }

    fn authorized(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        self.with_the_token(request).0
    }

    /// `request` with the token held now, and WHETHER IT CARRIES ONE, from
    /// one look at the holder: what a 401 says depends on it
    /// ([`Node::not_taken`]).
    fn with_the_token(&self, request: reqwest::RequestBuilder) -> (reqwest::RequestBuilder, bool) {
        match self.token.get() {
            Some(token) => (request.bearer_auth(token), true),
            None => (request, false),
        }
    }

    /// The network's chain id, in hex.
    pub async fn chain_id(&self) -> Result<String> {
        let reply = self
            .client
            .get(self.url("transact", "/common/chainid")?)
            .send()
            .await?
            .error_for_status()?;
        Ok(reply.json::<String>().await?.to_ascii_lowercase())
    }

    /// What a signer reads from the node just before it signs
    /// (`doc/consensus/claims.md`, section 8): the block to name with its
    /// whole id, the head's time, and the pair the budget is counted in,
    /// all of one answer and so of one state. ONE request, made as every
    /// other request of this client is; the reply is read by the library
    /// ([`psibase::get_signing_head`]), which takes the packed record and
    /// nothing else: a node that does not give it is an error, never a
    /// reason to sign for no block.
    ///
    /// A chain that has no block yet has no head, and the node answers 404
    /// there: that is an outcome of its own ([`NO_HEAD_YET`]), said as
    /// that with the node's words, not as a reply that could not be read.
    pub async fn signing_head(&self) -> Result<psibase::SigningHead> {
        psibase::get_signing_head(&self.url("transact", "/")?, self.client.clone())
            .await
            .map_err(|error| match not_found_words(&format!("{error:#}")) {
                Some(said) => anyhow!("{NO_HEAD_YET} (the node: {said})"),
                None => error,
            })
    }

    /// A GraphQL query of a service, as the signed-in user. The answer's text.
    pub async fn query(&self, service: &str, content_type: &str, body: Vec<u8>) -> Result<Vec<u8>> {
        Ok(self.read(service, content_type, body).await?.body)
    }

    /// A query's answer with the block it was read at: the node's reply
    /// headers `Psibase-Block` and `Psibase-Block-Id` (a node that does
    /// not send them: none).
    ///
    /// GraphQL text is compiled HERE for a service that publishes a pql
    /// schema, sent to its `/pql`, and the answer written as the JSON a
    /// GraphQL answer is ([`crate::pql`]); a service that publishes none is
    /// posted the text at `/graphql`. The plugin sees no difference.
    pub async fn read(
        &self,
        service: &str,
        content_type: &str,
        body: Vec<u8>,
    ) -> Result<psibase_client_plugin::stamp::Stamped> {
        if content_type == psibase_client_plugin::host::GRAPHQL {
            if let Ok(text) = std::str::from_utf8(&body) {
                return self.read_text(service, text).await;
            }
        }
        self.send_query(service, content_type, body).await
    }

    /// GraphQL text posted to `service`'s `/graphql` AS IT IS, as the
    /// signed-in user, with the block it was read at. Never compiled, and
    /// nothing is asked or kept of how the service takes a query
    /// ([`Node::door`], which every app of a session shares): the request
    /// is the same whoever it is made for and whatever was read before.
    /// For the host's own read of what accounts are called.
    pub async fn read_text_as_is(
        &self,
        service: &str,
        text: &str,
    ) -> Result<psibase_client_plugin::stamp::Stamped> {
        self.send_query(
            service,
            psibase_client_plugin::host::GRAPHQL,
            text.as_bytes().to_vec(),
        )
        .await
    }

    /// How `service` takes a query, asked of it once: its `/pql-schema` is
    /// a schema, or it has none (not found, or a file that is no schema)
    /// and takes text. Whether it was asked just now. A request that did
    /// not reach the service decides nothing. Nor does a refusal: with
    /// the node's sign it is the sign-in's, and the error a read's is
    /// ([`QueryRefused`]); a 401 or 403 with none is text this time.
    pub async fn door(&self, service: &str) -> Result<(crate::pql::Door, bool)> {
        if let Some(door) = self.doors.known(service) {
            return Ok((door, false));
        }
        Ok((self.ask_door(service).await?, true))
    }

    async fn ask_door(&self, service: &str) -> Result<crate::pql::Door> {
        let reply = self
            .authorized(self.client.get(self.url(service, "/pql-schema")?))
            .send()
            .await?;
        let status = reply.status();
        // A REFUSAL THAT CARRIES THE NODE'S SIGN is the node's word about
        // the token the request went with, not about the door: the
        // sign-in's, as a read's is ([`QueryRefused::of_the_sign_in`]).
        // AT THE DOOR THE SIGN ALONE DECIDES ([`Node::passed_over`]): an
        // answer with no sign is "text this time" below, and the request
        // that follows it is classified as every read's is
        // ([`Node::not_taken`]). A success that came with the sign is
        // read as every other: a schema is the same for everybody.
        if !status.is_success() && self.passed_over(&reply) {
            let body = reply.bytes().await?;
            return Err(QueryRefused {
                service: service.to_string(),
                status,
                words: query_refused_words(status.as_u16(), &body),
                not_taken: true,
            }
            .into());
        }
        // A node that refuses this caller the path (a guest, who may ask
        // some services' `/graphql` and nothing else of them) has not
        // said: text this time, and asked again the next.
        if matches!(status.as_u16(), 401 | 403) {
            return Ok(crate::pql::Door::Text);
        }
        let found = status.is_success();
        let bytes = reply.bytes().await?;
        let door = match crate::pql::published(&bytes).filter(|_| found) {
            Some(schema) => crate::pql::Door::Pql(schema),
            None => crate::pql::Door::Text,
        };
        self.doors.set(service, door.clone());
        Ok(door)
    }

    async fn read_text(
        &self,
        service: &str,
        text: &str,
    ) -> Result<psibase_client_plugin::stamp::Stamped> {
        use crate::pql::{self, Answer, Door, Text};
        use psibase_client_plugin::stamp::Stamped;
        let (mut door, mut fresh) = self.door(service).await?;
        loop {
            let Door::Pql(schema) = &door else {
                return self
                    .send_query(
                        service,
                        psibase_client_plugin::host::GRAPHQL,
                        text.as_bytes().to_vec(),
                    )
                    .await;
            };
            // The schema the service publishes now, once per query: when a
            // text does not compile against one held from before, or the
            // service says it has other definitions. `None`: it is the one held.
            let held = schema.hash;
            let compiled = match pql::compile(schema, text) {
                Ok(Text::Answered(body)) => return Ok(Stamped { body, block: None }),
                Ok(Text::Compiled(compiled)) => compiled,
                Err(why) if fresh || self.doors.lacks(service, held) => {
                    return self.text_door(service, text, held, &why).await
                }
                Err(why) => {
                    door = self.ask_door(service).await?;
                    fresh = true;
                    if matches!(&door, Door::Pql(now) if now.hash == held) {
                        return self.text_door(service, text, held, &why).await;
                    }
                    continue;
                }
            };
            let reply = self
                .send_query(
                    service,
                    psibase_client_plugin::host::PQL,
                    compiled.body.clone(),
                )
                .await?;
            match compiled
                .answer(&reply.body)
                .map_err(|why| anyhow!("{service}: {why}"))?
            {
                Answer::Json(body) => {
                    return Ok(Stamped {
                        body,
                        block: reply.block,
                    })
                }
                Answer::OtherSchema if fresh => {
                    return Ok(Stamped {
                        body: pql::refused(pql::OTHER_DEFINITIONS),
                        block: reply.block,
                    })
                }
                Answer::OtherSchema => {
                    door = self.ask_door(service).await?;
                    fresh = true;
                    if matches!(&door, Door::Pql(now) if now.hash == held) {
                        return Ok(Stamped {
                            body: pql::refused(pql::OTHER_DEFINITIONS),
                            block: reply.block,
                        });
                    }
                }
            }
        }
    }

    /// A text the schema `service` publishes now (`held`) does not have.
    /// A published schema is no promise that it holds every field: a
    /// service on its way from text to pql answers both doors, and its
    /// own `/graphql` may have what its pql schema lacks (Tokens, before
    /// it was pql only: `history`). So the text goes to `/graphql`: the
    /// service's own door where it has one, otherwise the node's, which
    /// compiles it and says why it does not. Only where there is no text
    /// door at all ([`no_text_door`]) is the refusal this host's, in the
    /// compiler's words.
    async fn text_door(
        &self,
        service: &str,
        text: &str,
        held: u32,
        why: &str,
    ) -> Result<psibase_client_plugin::stamp::Stamped> {
        self.doors.set_lacking(service, held);
        match self
            .send_query(
                service,
                psibase_client_plugin::host::GRAPHQL,
                text.as_bytes().to_vec(),
            )
            .await
        {
            Err(unanswered) if no_text_door(&unanswered) => {
                Ok(psibase_client_plugin::stamp::Stamped {
                    body: crate::pql::not_compiled(why),
                    block: None,
                })
            }
            answered => answered,
        }
    }

    /// A query as it is, to the door of its content type: `/graphql` for
    /// GraphQL text and whatever else, and for a pql request or the pql
    /// schema the door the plugin library names (`host::door`: `/pql`,
    /// `/pql-schema`). The request and the answer are carried as they are.
    /// What a request posted to such a door says its body is, is
    /// [`crate::pql::posted_as`]: to `/pql`, `application/x-pql`.
    async fn send_query(
        &self,
        service: &str,
        content_type: &str,
        body: Vec<u8>,
    ) -> Result<psibase_client_plugin::stamp::Stamped> {
        let request = match psibase_client_plugin::host::door(content_type) {
            None => self
                .client
                .post(self.url(service, "/graphql")?)
                .header("Content-Type", content_type)
                .body(body),
            Some(door) if door.method == "GET" => {
                if !body.is_empty() {
                    bail!("{service}: a query for {content_type} has no body");
                }
                self.client.get(self.url(service, door.path)?)
            }
            Some(door) => self
                .client
                .post(self.url(service, door.path)?)
                .header(
                    "Content-Type",
                    crate::pql::posted_as(&door).unwrap_or("application/octet-stream"),
                )
                .body(body),
        };
        let (request, carried) = self.with_the_token(request);
        let reply = request.send().await?;
        let status = reply.status();
        let not_taken = self.not_taken(&reply, carried);
        let block = stamp_of(reply.headers());
        let body = reply.bytes().await?.to_vec();
        // A SUCCESS THAT CAME WITH THE SIGN IS NO ANSWER FOR A PERSON: a
        // node that serves everybody answered the query as nobody's, and
        // what it gave was not made for who asked. Where nobody is signed
        // in the asker is nobody, and it is theirs.
        if !status.is_success() || (not_taken && !self.nobody) {
            // (The plain words: of a run that failed the refusal's, refusal.rs.)
            return Err(QueryRefused {
                service: service.to_string(),
                status,
                words: query_refused_words(status.as_u16(), &body),
                not_taken,
            }
            .into());
        }
        Ok(psibase_client_plugin::stamp::Stamped { body, block })
    }

    /// WHETHER AN ANSWER SAYS THAT THE SIGN-IN IS NOT TAKEN, as the
    /// browser's host reads it (the Supervisor's `notTaken`), one rule in
    /// both. It carries the node's sign ([`Node::passed_over`]), on
    /// whatever status. OR THE REQUEST CARRIED NO TOKEN (`carried`) AND
    /// THE ANSWER IS 401: such a request can get no sign, and there the
    /// node's 401 says "sign in", as it always did. A 403 to a request
    /// with no token is the answerer's own word, as every status is to a
    /// request that carried one.
    fn not_taken(&self, reply: &reqwest::Response, carried: bool) -> bool {
        self.passed_over(reply) || (!carried && reply.status().as_u16() == 401)
    }

    /// WHETHER AN ANSWER SAYS THAT THE TOKEN ITS REQUEST WENT WITH WAS
    /// PASSED OVER: it carries the node's sign ([`says_passed_over`]), on
    /// whatever status, in any header of that name it has. AND IT IS AN
    /// ANSWER OF THIS NETWORK'S OWN ([`Node::is_of_the_network`]). This
    /// client follows no redirect ([`no_redirect`],
    /// gofractally/psibase#3457), so the answer read here is the one of
    /// the address asked. That an answer of a host outside the network is
    /// no word of the node's is held here all the same: it is the rule of
    /// the sign, not of the road.
    fn passed_over(&self, reply: &reqwest::Response) -> bool {
        self.is_of_the_network(reply.url())
            && reply
                .headers()
                .get_all(PASSED_OVER_HEADER)
                .iter()
                .any(|challenges| challenges.to_str().is_ok_and(says_passed_over))
    }

    /// Whether `url` is an address of this network AS THIS CLIENT REACHES
    /// IT ([`Node::url`]): the node's scheme and port, and the root's host
    /// or a service's under it.
    fn is_of_the_network(&self, url: &Url) -> bool {
        let root = self.root_host();
        let under_the_root = |host: &str| {
            host == root
                || host
                    .strip_suffix(root)
                    .is_some_and(|service| service.ends_with('.'))
        };
        url.scheme() == self.api.scheme()
            && url.port_or_known_default() == self.api.port_or_known_default()
            && url.host_str().is_some_and(under_the_root)
    }

    /// An app's file with the tag its site gives it, unless it is still
    /// what `etag` names (the node's 304): then `None`, and nothing was
    /// sent but headers. A status that is no success, or a success that
    /// came with the node's sign where somebody is signed in (as a
    /// query's answer: [`Node::send_query`]): [`FileRefused`].
    pub async fn fetch_if_changed(
        &self,
        service: &str,
        path: &str,
        etag: Option<&str>,
    ) -> Result<Option<(Vec<u8>, Option<String>)>> {
        let mut request = self
            .client
            .get(self.url(service, path)?)
            .header("Accept-Encoding", SITE_ENCODINGS);
        if let Some(etag) = etag {
            request = request.header("If-None-Match", etag);
        }
        let (request, carried) = self.with_the_token(request);
        let reply = request.send().await?;
        if reply.status().as_u16() == 304 {
            return Ok(None);
        }
        let not_taken = self.not_taken(&reply, carried);
        if !reply.status().is_success() || (not_taken && !self.nobody) {
            return Err(FileRefused {
                file: format!("{service}{path}"),
                status: reply.status(),
                not_taken,
            }
            .into());
        }
        let etag = reply
            .headers()
            .get("etag")
            .and_then(|value| value.to_str().ok())
            .map(str::to_string);
        Ok(Some((site_file(service, path, reply).await?, etag)))
    }

    /// Where the `packages` service gives a service's schema.
    fn schema_url(&self, service: psibase::AccountNumber) -> Result<Url> {
        self.url("packages", &psibase::schema_path(service))
    }

    /// A service's schema (its actions with their argument types), as the
    /// `packages` service gives it.
    pub async fn schema(&self, service: psibase::AccountNumber) -> Result<psibase::ServiceSchema> {
        let request = self.client.get(self.schema_url(service)?);
        let reply = self.authorized(request).send().await?;
        if !reply.status().is_success() {
            bail!("{service}: no schema ({})", reply.status());
        }
        Ok(serde_json::from_str(&reply.text().await?)?)
    }

    /// A guest's token: for nobody in particular, on a node that answers
    /// only whom it can tell apart (the identity gate). The node gives one
    /// to whoever proves a key: a key made here for the occasion and
    /// thrown away (it is nobody's; the user's keys, and the vault, have
    /// no part in it). With it a client that nobody is signed in to is
    /// told of blocks and can read what is public.
    pub async fn guest_login(&self) -> Result<String> {
        use ring::signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_FIXED_SIGNING};
        let random = ring::rand::SystemRandom::new();
        let document = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &random)
            .map_err(|_| anyhow!("making a key"))?;
        let pair =
            EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, document.as_ref(), &random)
                .map_err(|_| anyhow!("making a key"))?;
        // SubjectPublicKeyInfo of a P-256 key: the header, then the point.
        let mut key = hex_bytes("3059301306072a8648ce3d020106082a8648ce3d030107034200");
        key.extend_from_slice(pair.public_key().as_ref());
        let exp = chrono::Utc::now().timestamp() + 60;
        let message = format!("psibase guest login\n{}\n{exp}", self.root_host());
        // The node takes an s in the lower half of the order only.
        let half = hex_bytes("7fffffff800000007fffffffffffffffde737d56d38bcf4279dce5617e3192a8");
        let signature = loop {
            let signature = pair
                .sign(&random, message.as_bytes())
                .map_err(|_| anyhow!("signing"))?;
            if signature.as_ref()[32..] <= half[..] {
                break signature;
            }
        };
        let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let body = format!(
            r#"{{"key":"{}","exp":{exp},"sig":"{}"}}"#,
            hex(&key),
            hex(signature.as_ref())
        );
        let reply = self
            .client
            .post(self.url("transact", "/guest-login")?)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json")
            .body(body)
            .send()
            .await?;
        if !reply.status().is_success() {
            let status = reply.status();
            bail!(
                "no guest token ({status}): {}",
                crate::refusal::failed_words(
                    status.as_u16(),
                    &reply.text().await.unwrap_or_default()
                )
            );
        }
        Ok(reply.json::<LoginReply>().await?.access_token)
    }

    /// The keys `account`'s auth-sig record holds, with what the record
    /// says beside each ([`crate::checker::StoredKeys`]): what a signer
    /// reads just before it signs for the account, so that its key's claim
    /// names the checker the account stored with that key. Read NOW, with
    /// one request, and kept nowhere: the next signing asks again.
    ///
    /// Asked as whoever this client is to the node (its token, or nobody).
    /// A node that tells its callers apart answers nobody 401, and a
    /// sign-in is made by nobody: such a node is then asked ONCE more, with
    /// a guest's token ([`Node::guest_login`]; a guest may ask auth-sig
    /// this). Never a third time: whatever is refused after that is the
    /// record that could not be read.
    ///
    /// An account with no record is an answer (it holds no key). No answer,
    /// a refusal, or an answer that is not a record is an error
    /// ([`crate::checker::StoredKeys::unread`]): nothing is signed on it.
    pub async fn stored_keys(&self, account: AccountNumber) -> Result<crate::checker::StoredKeys> {
        use crate::checker::StoredKeys;
        let unread = |why: String| StoredKeys::unread(account, why);
        let query = StoredKeys::query(account)?;
        let token = self.token.get();
        let (mut status, mut body) = self
            .record_asked(&query, token.as_deref())
            .await
            .map_err(|error| unread(format!("{error:#}")))?;
        if status == reqwest::StatusCode::UNAUTHORIZED {
            match self.guest_login().await {
                Ok(guest) => {
                    (status, body) = self
                        .record_asked(&query, Some(&guest))
                        .await
                        .map_err(|error| unread(format!("{error:#}")))?;
                }
                Err(error) => crate::dev_log(&format!("no guest token: {error:#}")),
            }
        }
        if !status.is_success() {
            let (code, words) = (status.as_u16(), query_refused_words(status.as_u16(), &body));
            return Err(unread(format!("{code}: {words}")));
        }
        StoredKeys::read(account, &body)
    }

    /// THE ONE REQUEST FOR THE NETWORK'S KEY CHECKERS
    /// (`GET /common/checkers`), and the one place its reply is tested:
    /// ONE request, to where the head is asked for (transact's host), with
    /// `Accept: application/octet-stream`, AS NOBODY (a node answers the
    /// list to anybody: no token is sent, whoever this client is), made
    /// when it is asked for and kept nowhere: who asks again is asked for
    /// again.
    ///
    /// What it hands on is THE BODY AS THE NODE GAVE IT, UNREAD, where the
    /// reply is the list ([`crate::checkers::list_of_reply`]: status 200,
    /// said to be bytes), or which way there is none
    /// ([`crate::checkers::NoList`]). Two read it: a signing
    /// ([`Node::checkers`], which reads the body), and a client plugin
    /// that asks the host for the list (the host service `key_checkers`),
    /// which is handed the bytes as they are.
    pub async fn checkers_asked(&self) -> Result<Vec<u8>, crate::checkers::NoList> {
        use crate::checkers::{list_of_reply, NoList};
        let asked = async {
            let reply = self
                .client
                .get(self.url("transact", "/common/checkers")?)
                .header("Accept", "application/octet-stream")
                .send()
                .await?;
            let status = reply.status().as_u16();
            // (The content type AS IT CAME, whatever its bytes: one that
            // is not ASCII text is still a content type, read BYTE FOR
            // BYTE, each byte one character, as a browser's fetch reads a
            // header.)
            let content_type = reply.headers().get("Content-Type").map(|ty| {
                ty.as_bytes()
                    .iter()
                    .map(|&byte| char::from(byte))
                    .collect::<String>()
            });
            Ok::<_, anyhow::Error>((status, content_type, reply.bytes().await?))
        };
        match asked.await {
            Ok((status, content_type, body)) => {
                list_of_reply(status, content_type.as_deref(), &body).map(<[u8]>::to_vec)
            }
            Err(error) => Err(NoList::NotReached(format!("{error:#}"))),
        }
    }

    /// THE NETWORK'S KEY CHECKERS and the code each holds NOW
    /// ([`crate::checkers::Checkers`]), as this node answers them: what the
    /// claim of a key no record holds names its checker by. The one
    /// request ([`Node::checkers_asked`]), made just before every signing,
    /// and its body read ([`crate::checkers::of_reply`]); nothing is kept:
    /// the next signing asks again.
    ///
    /// No answer, or one that is not the table, is WHY THERE IS NONE, in
    /// words ([`crate::checkers::NO_CHECKERS`] begins them). That is no
    /// error of a signing by itself: it is said where a claim needs the
    /// table ([`crate::checker::ForClaim`]) and nowhere else.
    pub async fn checkers(&self) -> Result<crate::checkers::Checkers, String> {
        let reply = self.checkers_asked().await;
        crate::checkers::of_reply(reply.as_deref()).map_err(|why| format!("{why:#}"))
    }

    /// WHAT A SIGNER READS FOR ITS KEY'S CLAIM just before it signs for
    /// `account` ([`crate::checker::ForClaim`]): the keys the account's
    /// record holds ([`Node::stored_keys`]), then the network's key checkers
    /// ([`Node::checkers`]). Two requests, made NOW for this one signing.
    ///
    /// A record that could not be read is an error, and the checkers are
    /// not asked for after it: nothing is signed. Checkers that could not
    /// be read are no error here: why is kept with the record, and said
    /// only if the key that signs turns out to be one no record holds.
    pub async fn for_claim(&self, account: AccountNumber) -> Result<crate::checker::ForClaim> {
        let stored = self.stored_keys(account).await?;
        let checkers = self.checkers().await;
        Ok(crate::checker::ForClaim::new(stored, checkers))
    }

    /// THE CODE THE ACCOUNTS OF A TRANSACTION'S EVIDENCE HOLD NOW
    /// ([`crate::checker::EvidenceCode`]): ONE request to `setcode`, made
    /// NOW for this one signing, as the signed-in user, its text posted as
    /// it is ([`Node::read_text_as_is`]: nothing is compiled, and nothing
    /// asked or kept of how the service takes a query). An answer that
    /// could not be had is no error here: why is kept for each account, and
    /// said where its claim would be made.
    ///
    /// NO EVIDENCE, NO REQUEST: for no account nothing is asked.
    pub async fn evidence_code(&self, accounts: &[AccountNumber]) -> crate::checker::EvidenceCode {
        use crate::checker::EvidenceCode;
        if accounts.is_empty() {
            return EvidenceCode::default();
        }
        match self
            .read_text_as_is("setcode", &EvidenceCode::query(accounts))
            .await
        {
            Ok(answer) => EvidenceCode::read(accounts, &answer.body),
            Err(error) => EvidenceCode::unread(accounts, &format!("{error:#}")),
        }
    }

    /// One asking of auth-sig for a record, as `token`'s or as nobody: the
    /// prepared question ([`crate::checker::StoredKeys::query`]) posted to
    /// the service's `/pql` as the bytes it is, and the status and the body
    /// of its answer. Nothing is asked of how the service takes a question
    /// (no `/pql-schema`): the question was prepared when psicl was built.
    /// The request says what its body is in the one spelling a pql request
    /// has on the wire, the plugin library's name for one (`host::PQL`);
    /// the answer is bytes as before.
    async fn record_asked(
        &self,
        query: &[u8],
        token: Option<&str>,
    ) -> Result<(reqwest::StatusCode, Vec<u8>)> {
        let mut request = self
            .client
            .post(self.url("auth-sig", "/pql")?)
            .header("Content-Type", psibase_client_plugin::host::PQL)
            .body(query.to_vec());
        if let Some(token) = token {
            request = request.bearer_auth(token);
        }
        let reply = request.send().await?;
        let status = reply.status();
        Ok((status, reply.bytes().await?.to_vec()))
    }

    /// Signs in: the node checks a signed `loginSys` that is never
    /// broadcast, and answers with a bearer token.
    ///
    /// A login is good once: the node refuses one it has already exchanged
    /// for a token (`Login already used`). Such a refusal says nothing of
    /// the key: a new login is made and sent, once. Only `Login failed`
    /// says the key is not the account's ([`KEY_REFUSED`] begins that
    /// error and no other); any other refusal is the reply's own text.
    ///
    /// A login names no block, and its budget is counted in the chain's
    /// current pair: the head is asked for ONCE, before anything is
    /// signed, and only the pair is taken of it
    /// ([`crate::vaultd::SignFor::sign_in`]).
    ///
    /// What the key's claim takes its checker from is another matter
    /// ([`Node::for_claim`]: the account's stored keys, and the network's
    /// key checkers): it is asked for BEFORE EACH LOGIN IS SIGNED. A login
    /// sent again is a transaction of its own, formed at another instant,
    /// and nothing read for the first is kept for it: its claim names the
    /// checker the node gives then. `sign` is handed each login with what
    /// it is signed for and the reading made for it; where the head or the
    /// account's keys could not be read, nothing is handed to be signed.
    pub async fn login(
        &self,
        user: AccountNumber,
        mut sign: impl FnMut(
            Transaction,
            &crate::vaultd::SignFor,
            &crate::checker::ForClaim,
        ) -> Result<Vec<u8>>,
    ) -> Result<String> {
        let sign_for = crate::vaultd::SignFor::sign_in(self.signing_head().await?.pair());
        let mut again = true;
        loop {
            let read = self.for_claim(user).await?;
            let transaction = login_transaction(user, self.root_host(), chrono::Utc::now())?;
            let reply = self
                .client
                .post(self.url("transact", "/login")?)
                .header("Content-Type", "application/octet-stream")
                .header("Accept", "application/json")
                .body(sign(transaction, &sign_for, &read)?)
                .send()
                .await?;
            let status = reply.status();
            if status.is_success() {
                return Ok(reply.json::<LoginReply>().await?.access_token);
            }
            // (The plain words: a login the service refuses by aborting is
            // answered by the node with the refusal as JSON, refusal.rs.)
            let text = crate::refusal::failed_words(
                status.as_u16(),
                &reply.text().await.unwrap_or_default(),
            );
            match refusal(&text) {
                Refusal::AlreadyUsed if again => {
                    again = false;
                    // (The next login is made at another instant: another nonce, other bytes.)
                    tokio::time::sleep(std::time::Duration::from_millis(2)).await;
                }
                Refusal::NotTheKey => bail!("{KEY_REFUSED} ({status}): {text}"),
                Refusal::AlreadyUsed | Refusal::Other => {
                    bail!("the network did not sign in ({status}): {text}")
                }
            }
        }
    }

    /// Pushes a signed transaction and returns the node's reply once the
    /// transaction is in a published block, or cannot be (see `PushReply`).
    ///
    /// `after`: the block this client's state is of. The NODE then holds
    /// the transaction, untried, until its head is at that block or later
    /// (gofractally/psibase#2368), so a transaction that depends on what
    /// this client has already seen is not trial-run against an older
    /// head. A node that does not get there in time says so
    /// (`PushAnswer::NotTried`): nothing was looked at, nothing is applied.
    /// A node that holds none for this request, because it takes no
    /// account's session from it, says that (`PushAnswer::NoSession`).
    ///
    /// An error is "sent, and it is not known what became of it": the
    /// node ended the wait itself (`ended_by_the_node`), refused in some
    /// other way, or could not be heard.
    pub async fn push(&self, signed: Vec<u8>, after: Option<u32>) -> Result<PushAnswer> {
        let request = self
            .client
            // `wait_for=block`: answered at once with the failure of the
            // trial run, or when the transaction's block is published.
            // Whether the block stays is what the plugin's events and
            // blocks say.
            .post(self.url("transact", &push_path(after))?)
            .header("Content-Type", "application/octet-stream")
            .header("Accept", "application/octet-stream")
            .body(signed);
        let reply = self.authorized(request).send().await?;
        let status = reply.status();
        if !status.is_success() {
            let text = reply.text().await.unwrap_or_default();
            if let Some(words) = not_tried(status.as_u16(), &text) {
                return Ok(match status.as_u16() {
                    NO_SESSION => PushAnswer::NoSession(words),
                    _ => PushAnswer::NotTried(words),
                });
            }
            if let Some(words) = ended_by_the_node(text.as_bytes()) {
                bail!("{words} ({status})");
            }
            // A REFUSAL OF THE TRANSACTION is status 500: one JSON form,
            // or the node's words for a refusal inside the push request
            // itself (refusal.rs reads both). A 500 with no body, or with
            // JSON of another form, says nothing that can be relied on: it
            // is an error, with what was wrong.
            if status.as_u16() == 500 {
                return match crate::refusal::Refusal::read(&text) {
                    Ok(refusal) => Ok(PushAnswer::Refused(refusal)),
                    Err(why) => bail!("the node refused the transaction (500), and its answer could not be read: {why}"),
                };
            }
            bail!("the node refused the transaction ({status}): {text}");
        }
        let json = reply
            .headers()
            .get("Content-Type")
            .map_or(false, |ty| ty == "application/json");
        let body = reply.bytes().await?;
        let mut reply: PushReply = match json {
            true => serde_json::from_slice(&body)
                .map_err(|e| anyhow!("the node's reply to the push: {e}"))?,
            false => psio::from_pssz::<PushReply>(&body)
                .map_err(|e| anyhow!("the node's reply to the push: {e}"))?,
        };
        // A FAILED TRIAL carries the same object as a 500's body.
        if let Some(refusal) = reply.refusal.take() {
            return match crate::refusal::Refusal::of(refusal) {
                Ok(refusal) => Ok(PushAnswer::Refused(refusal)),
                Err(why) => bail!(
                    "the node refused the transaction, and its answer could not be read: {why}"
                ),
            };
        }
        Ok(PushAnswer::Answered(reply))
    }

    /// Whether this client has an account's session at the node (a
    /// token): only for one does a node hold a transaction (`after`).
    pub fn has_session(&self) -> bool {
        self.token.is_some()
    }

    /// Opens the event socket (service `x-events`, path `/subscribe`).
    pub async fn connect_events(&self) -> Result<Socket> {
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        let host = format!("x-events.{}", self.root_host());
        let unix = self.proxy.as_ref().filter(|p| p.scheme() == "unix");
        let tls = self.api.scheme() == "https" && unix.is_none();
        let port = self
            .api
            .port_or_known_default()
            .unwrap_or(if tls { 443 } else { 80 });
        let authority = match self.api.port() {
            Some(port) => format!("{host}:{port}"),
            None => host.clone(),
        };
        let request = format!("{}://{authority}/subscribe", if tls { "wss" } else { "ws" })
            .into_client_request()?;
        let stream: Box<dyn Io> = if let Some(proxy) = unix {
            Box::new(
                tokio::net::UnixStream::connect(proxy.path())
                    .await
                    .context("the node's socket")?,
            )
        } else {
            let address = if is_localhost(&host) {
                "127.0.0.1".to_string()
            } else {
                host.clone()
            };
            let tcp = tokio::net::TcpStream::connect((address.as_str(), port))
                .await
                .context("connecting to the node")?;
            if tls {
                Box::new(self.tls(&host, tcp).await?)
            } else {
                Box::new(tcp)
            }
        };
        let (socket, _) = tokio_tungstenite::client_async(request, stream)
            .await
            .context("the event socket")?;
        Ok(socket)
    }

    async fn tls(
        &self,
        host: &str,
        tcp: tokio::net::TcpStream,
    ) -> Result<tokio_rustls::client::TlsStream<tokio::net::TcpStream>> {
        use tokio_rustls::rustls::{self, pki_types};
        let mut roots = rustls::RootCertStore::empty();
        for certificate in rustls_native_certs::load_native_certs().certs {
            let _ = roots.add(certificate);
        }
        if let Some(pem) = &self.authority {
            use pki_types::pem::PemObject;
            for certificate in pki_types::CertificateDer::pem_slice_iter(pem) {
                roots.add(certificate?)?;
            }
        }
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let config = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()?
            .with_root_certificates(roots)
            .with_no_client_auth();
        let name = pki_types::ServerName::try_from(host.to_string())?;
        Ok(tokio_rustls::TlsConnector::from(Arc::new(config))
            .connect(name, tcp)
            .await?)
    }
}

fn hex_bytes(text: &str) -> Vec<u8> {
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap_or(0))
        .collect()
}

/// The block a reply says it is of (`Psibase-Block`, `Psibase-Block-Id`).
fn stamp_of(headers: &reqwest::header::HeaderMap) -> Option<psibase_client_plugin::stamp::Stamp> {
    let number = headers
        .get("Psibase-Block")?
        .to_str()
        .ok()?
        .trim()
        .parse()
        .ok()?;
    let id = headers
        .get("Psibase-Block-Id")
        .and_then(|id| id.to_str().ok())
        .unwrap_or_default()
        .trim()
        .to_string();
    Some(psibase_client_plugin::stamp::Stamp { number, id })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use reqwest::header::{HeaderMap, HeaderName, HeaderValue};

    /// A certificate of nobody's (self-signed, made for these tests).
    const AUTHORITY: &str = "-----BEGIN CERTIFICATE-----\n\
MIIBdTCCARqgAwIBAgIUT6aw3g/lobXYASdIHNisSJGwnEkwCgYIKoZIzj0EAwIw\n\
HzEdMBsGA1UEAwwUY2xwc2kgdGVzdCBhdXRob3JpdHkwIBcNMjYxMjE1MDIyNjE0\n\
WhgPMjEyNjExMjEwMjI2MTRaMB8xHTAbBgNVBAMMFGNscHNpIHRlc3QgYXV0aG9y\n\
aXR5MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEivfUy/tpaP9tTj8Y5B8ruNla\n\
tIT5yLZ15zzbt7aK0vzP3Dj6RZGTJ/93B1sGo/Xr9cPn2Al4hIgJsVQTqbZjL6My\n\
MDAwHQYDVR0OBBYEFDPFWf+Wwuy3MZXXTxCwm7RpeN9pMA8GA1UdEwEB/wQFMAMB\n\
Af8wCgYIKoZIzj0EAwIDSQAwRgIhAOjuxHAVm1LUusp7dYZvQ4oJv8cA2ahWq/u/\n\
AkoM0T41AiEA24DEL/U2OANaV5RFBE/YHX92H2nx63GnxJgiG1blK9k=\n\
-----END CERTIFICATE-----\n\
";

    /// A directory of this test's own, under the system's temporary one.
    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("psicl-ca-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    // The schema of a hashed service is asked for by its number's text,
    // `#...`: written into the address as it is, the `#` begins the
    // fragment, which is not sent, and the node is asked for no service.
    #[test]
    fn a_hashed_services_schema_is_asked_for_by_its_whole_number() {
        let node = Node::new("https://psibase.example", None, None, false).unwrap();
        for name in ["tkaghnhqw", "tkbznonku", "abcdefghijklmnopqrstuvwx+7"] {
            let service = psibase::AccountNumber::from_exact(name).unwrap();
            let url = node.schema_url(service).unwrap();
            assert_eq!(url.host_str(), Some("packages.psibase.example"));
            assert_eq!((url.path(), url.fragment()), ("/schema", None), "{name}");
            // What the service reads (psibase::HttpRequest::query).
            let request = psibase::HttpRequest {
                target: format!("{}?{}", url.path(), url.query().unwrap()).into(),
                ..Default::default()
            };
            assert_eq!(
                request.query().get("service"),
                Some(&service.to_string()),
                "{name}"
            );
        }
        let hashed = psibase::AccountNumber::from_exact("tkbznonku").unwrap();
        assert_eq!(hashed.to_string(), "#lahl5g6q6hxia");
        assert_eq!(
            node.schema_url(hashed).unwrap().as_str(),
            "https://packages.psibase.example/schema?service=%23lahl5g6q6hxia"
        );
    }

    #[test]
    fn a_node_is_reached_with_the_authority_named_by_its_directory_or_by_a_pem_file() {
        let dir = scratch("dir");
        std::fs::write(dir.join("ca.pem"), AUTHORITY).unwrap();
        for ca in [dir.clone(), dir.join("ca.pem")] {
            let node = Node::new("https://psibase.example", None, ca.to_str(), false)
                .unwrap_or_else(|e| panic!("{}: {e:#}", ca.display()));
            // What the node's other connections (the event socket) trust is the same file's.
            assert_eq!(node.authority(), Some(AUTHORITY.as_bytes()));
        }
        assert_eq!(
            Node::new("https://psibase.example", None, None, false)
                .unwrap()
                .authority(),
            None
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn no_node_is_made_with_an_authority_that_cannot_be_read_and_the_refusal_names_the_option() {
        let dir = scratch("empty");
        let refused = Node::new("https://psibase.example", None, dir.to_str(), false)
            .err()
            .expect("a node was made with a directory that has no ca.pem")
            .to_string();
        assert!(
            refused.starts_with("--ca: cannot read ")
                && refused.contains(dir.join("ca.pem").to_str().unwrap()),
            "{refused}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        pairs
            .iter()
            .map(|(name, value)| {
                (
                    HeaderName::from_static(name),
                    HeaderValue::from_static(value),
                )
            })
            .collect()
    }

    #[test]
    fn a_reply_is_stamped_with_the_block_it_was_read_at() {
        let both = headers(&[("psibase-block", "60"), ("psibase-block-id", "ab")]);
        assert_eq!(
            stamp_of(&both).map(|s| (s.number, s.id)),
            Some((60, "ab".to_string()))
        );
        assert_eq!(
            stamp_of(&headers(&[("psibase-block", "60")])).map(|s| s.number),
            Some(60)
        );
        assert!(stamp_of(&headers(&[])).is_none());
    }

    #[test]
    fn a_push_waits_for_its_block_and_names_the_block_it_is_to_be_tried_after_only_when_there_is_one(
    ) {
        assert_eq!(push_path(None), "/push_transaction?wait_for=block");
        assert_eq!(
            push_path(Some(58)),
            "/push_transaction?wait_for=block&after=58"
        );
    }

    /// The level asked for is one the service knows, by its own words
    /// (`levelName` in RTransact.cpp), and `applied` is not one.
    #[test]
    fn the_level_pushed_at_is_one_of_the_services() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../packages/system/Transact/src/RTransact.cpp"
        );
        let source = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let names = &source[source
            .find("levelName(PushLevel level)")
            .expect("levelName")..];
        let names = &names[..names.find("\n   }").expect("its end")];
        assert!(
            names.contains(&format!("return \"{PUSH_LEVEL}\";")),
            "{names}"
        );
        assert!(!names.contains("applied"));
    }

    #[test]
    fn a_reply_is_read_packed_and_as_json_and_members_that_do_not_apply_may_be_absent_or_null() {
        let block = PushBlock {
            number: 58,
            id: "ab".repeat(32),
        };
        let reply = PushReply {
            level: "block".into(),
            outcome: "ok".into(),
            id: "cd".repeat(32),
            head: None,
            block: Some(block.clone()),
            trace: Some(
                serde_json::from_value(serde_json::json!({ "actionTraces": [], "error": null }))
                    .unwrap(),
            ),
            error: None,
            refusal: None,
        };
        let packed: PushReply = psio::from_pssz(&psio::to_pssz(&reply)).unwrap();
        assert_eq!(
            (
                packed.level.as_str(),
                packed.outcome.as_str(),
                packed.block.clone()
            ),
            ("block", "ok", Some(block.clone()))
        );
        assert!(packed.trace.is_some() && packed.head.is_none() && packed.error.is_none());
        let json = format!(
            r#"{{"level":"block","outcome":"ok","id":"{}","head":null,"block":{{"number":58,"id":"{}"}},"trace":{{"actionTraces":[],"error":null}},"error":null}}"#,
            "cd".repeat(32),
            "ab".repeat(32)
        );
        let read: PushReply = serde_json::from_str(&json).unwrap();
        assert_eq!(read.block, Some(block));
        let absent: PushReply = serde_json::from_str(r#"{"level":"block","outcome":"expired","id":"00","error":"The transaction expired before it was in a block."}"#).unwrap();
        assert_eq!(
            (
                absent.outcome.as_str(),
                absent.block,
                absent.error.as_deref()
            ),
            (
                "expired",
                None,
                Some("The transaction expired before it was in a block.")
            )
        );
    }

    // ---- what a transaction's actions answered (`PushReply::answers`) ----
    //
    // EVERY REPLY HERE IS MADE BY HAND, from the library's own trace types:
    // no reply of a node is kept in this tree. Its form is what the node
    // and the Transact service were read to write (the root: psinode's
    // `exec_process_transaction`; its return value: `processTransaction`
    // of Transact, in both languages; the reduced trace: RTransact's
    // `reducedTrace`), not what a node was seen to send.

    /// The trace of one action: who sent it to whom, what it returned,
    /// and what it called.
    fn a_trace(
        sender: &str,
        service: &str,
        returned: Vec<u8>,
        inner: Vec<psibase::ActionTrace>,
    ) -> psibase::ActionTrace {
        psibase::ActionTrace {
            // (An account by its name; the empty name is nobody.)
            action: psibase::Action {
                sender: AccountNumber::from_exact(sender).unwrap(),
                service: AccountNumber::from_exact(service).unwrap(),
                ..Default::default()
            },
            raw_retval: returned,
            inner_traces: inner
                .into_iter()
                .map(|trace| psibase::InnerTrace {
                    inner: psibase::InnerTraceEnum::ActionTrace(trace),
                })
                .collect(),
            total_time: psio::time::Duration::from_ticks(0),
            error: None,
        }
    }

    /// The root of an applied transaction's trace: Transact's own run of
    /// it, sent by nobody. Under it, for each action, Transact's call of
    /// the sender's auth service and then the action itself, which
    /// returned the entry of `returned` (so the n-th inner trace is not
    /// the n-th action). The root's own return value is the packed list
    /// of them all, or NOTHING where every entry is empty: as Transact
    /// writes it.
    pub(crate) fn a_root(returned: &[&[u8]]) -> psibase::ActionTrace {
        let inner = returned
            .iter()
            .flat_map(|entry| {
                [
                    a_trace("transact", "auth-sig", Vec::new(), Vec::new()),
                    a_trace("alice", "tokens", entry.to_vec(), Vec::new()),
                ]
            })
            .collect();
        let all: Vec<Vec<u8>> = returned.iter().map(|entry| entry.to_vec()).collect();
        let packed = match all.iter().all(|entry| entry.is_empty()) {
            true => Vec::new(),
            false => psio::to_pssz(&all),
        };
        a_trace("", "transact", packed, inner)
    }

    /// The node's reply to a push, `outcome` at `level`, naming block 70,
    /// whose trace has `roots` as its top-level action traces.
    fn a_reply_with(level: &str, outcome: &str, roots: Vec<psibase::ActionTrace>) -> PushReply {
        PushReply {
            level: level.to_string(),
            outcome: outcome.to_string(),
            id: "ab".repeat(32),
            head: None,
            block: Some(PushBlock {
                number: 70,
                id: "7a".repeat(32),
            }),
            trace: Some(TransactionTrace {
                action_traces: roots,
                error: None,
                cause: None,
            }),
            error: None,
            refusal: None,
        }
    }

    /// Applied in a block, its trace the block's: one root.
    pub(crate) fn applied_with(root: psibase::ActionTrace) -> PushReply {
        a_reply_with("block", "ok", vec![root])
    }

    fn entries(of: &[&[u8]]) -> Option<Vec<Vec<u8>>> {
        Some(of.iter().map(|entry| entry.to_vec()).collect())
    }

    /// The answers handed on are those of the actions at the positions
    /// given, in the order given: with another's action between two of
    /// them, and with an action in front of them all (as what leads for
    /// fuel is), each is still the answer of ITS position.
    #[test]
    fn the_answers_are_those_of_the_actions_at_the_positions_given_and_no_other() {
        let reply = applied_with(a_root(&[b"zero", b"one", b"two"]));
        assert_eq!(
            [reply.answers(3, &[0, 2]), reply.answers(3, &[1, 2])],
            [entries(&[b"zero", b"two"]), entries(&[b"one", b"two"])]
        );
    }

    /// No action returned anything: the root has no return value at all,
    /// and that is an empty answer for each action asked for, not "no
    /// answers".
    #[test]
    fn a_root_that_returned_nothing_means_every_action_answered_nothing() {
        let reply = applied_with(a_root(&[b"", b""]));
        assert_eq!(reply.answers(2, &[0, 1]), entries(&[b"", b""]));
    }

    /// Only the second of three actions returned something: the first and
    /// the third are there, empty, each in its place.
    #[test]
    fn an_action_that_returned_nothing_has_an_empty_answer_in_its_place() {
        let reply = applied_with(a_root(&[b"", b"one", b""]));
        assert_eq!(reply.answers(3, &[0, 1, 2]), entries(&[b"", b"one", b""]));
    }

    /// A trace too large or too deep to keep is replaced by the push
    /// service with one root in its OWN name (sender and service
    /// `transact+1`), which returned nothing: that is not the run of the
    /// transaction, and no answers are read from it.
    #[test]
    fn a_trace_reduced_by_the_push_service_gives_no_answers() {
        let reply = applied_with(a_trace("transact+1", "transact+1", Vec::new(), Vec::new()));
        assert_eq!(reply.answers(2, &[0, 1]), None);
    }

    /// The same for the library's own cut trace (`TransactionTrace::cut`):
    /// one root in nobody's name.
    #[test]
    fn a_trace_cut_by_the_library_gives_no_answers() {
        let mut reply = applied_with(a_root(&[b"zero", b"one"]));
        reply.trace = reply.trace.map(|trace| trace.cut("is too large"));
        assert_eq!(reply.answers(2, &[0, 1]), None);
    }

    /// The root is in NOBODY's name: a top-level trace of an action that
    /// somebody sent to `transact` is not the run of the transaction,
    /// whatever it returned.
    #[test]
    fn an_action_somebody_sent_to_transact_is_not_the_run_of_the_transaction() {
        let mut root = a_root(&[b"zero", b"one"]);
        root.action.sender = AccountNumber::from_exact("alice").unwrap();
        assert_eq!(applied_with(root).answers(2, &[0, 1]), None);
    }

    /// Two top-level traces that both look like Transact's run: which of
    /// them is the transaction's cannot be said, and none is taken.
    #[test]
    fn two_roots_that_both_look_like_the_transactions_give_no_answers() {
        let reply = a_reply_with(
            "block",
            "ok",
            vec![a_root(&[b"zero", b"one"]), a_root(&[b"nil", b"uno"])],
        );
        assert_eq!(reply.answers(2, &[0, 1]), None);
    }

    /// A list that is not as long as the transaction that was pushed
    /// (shorter, or longer) is not this transaction's: none of it is
    /// handed on.
    #[test]
    fn a_list_that_is_not_as_long_as_the_transaction_gives_no_answers() {
        let two = applied_with(a_root(&[b"zero", b"one"]));
        let three = applied_with(a_root(&[b"zero", b"one", b"two"]));
        assert_eq!(
            [two.answers(3, &[0, 1]), three.answers(2, &[0, 1])],
            [None, None]
        );
    }

    /// A position outside the transaction: the whole of it is none, never
    /// the part that could be read.
    #[test]
    fn a_position_outside_the_transaction_gives_no_answers_at_all() {
        let reply = applied_with(a_root(&[b"zero"]));
        assert_eq!(reply.answers(1, &[0, 1]), None);
    }

    /// A return value of the root that is not a packed list.
    #[test]
    fn a_return_value_that_cannot_be_read_gives_no_answers() {
        let mut root = a_root(&[b"zero", b"one"]);
        root.raw_retval = vec![9, 0, 0, 0, 1];
        assert_eq!(applied_with(root).answers(2, &[0, 1]), None);
    }

    /// Only the block's own execution is read: a reply at the level
    /// `block` or `final`. A trial's trace (`speculative`) has the same
    /// form and is not what was applied.
    #[test]
    fn only_a_reply_at_block_or_final_gives_answers() {
        let has = |level: &str| {
            a_reply_with(level, "ok", vec![a_root(&[b"zero"])])
                .answers(1, &[0])
                .is_some()
        };
        assert_eq!(
            ["none", "speculative", "block", "final"].map(has),
            [false, false, true, true]
        );
    }

    /// A transaction that failed when a block applied it has the block's
    /// trace too, and its level is `block`: its outcome is not `ok`, and
    /// nothing was applied to answer for.
    #[test]
    fn a_reply_whose_outcome_is_not_ok_gives_no_answers() {
        let reply = a_reply_with("block", "failed", vec![a_root(&[b"zero"])]);
        assert_eq!(reply.answers(1, &[0]), None);
    }

    #[test]
    fn what_the_node_says_when_it_ends_the_wait_itself_is_read_and_nothing_else_is() {
        assert_eq!(
            ended_by_the_node(br#"{"outcome":"lost","error":"block 70 was not published"}"#)
                .as_deref(),
            Some("the block the transaction was in was not published: block 70 was not published")
        );
        assert_eq!(
            ended_by_the_node(br#"{"outcome":"wait_ended"}"#).as_deref(),
            Some("the node ended the wait")
        );
        assert_eq!(ended_by_the_node(br#"{"outcome":"ok"}"#), None);
        assert_eq!(ended_by_the_node(b"service unavailable"), None);
    }

    #[test]
    fn not_tried_is_the_nodes_own_word() {
        // 409 with the node's sentence: its words, once.
        let said = "Not tried: the transaction asked to be tried at or after block 70, and this node's head is at block 68 after 3 s";
        assert_eq!(not_tried(409, said).as_deref(), Some(said));
        // 401 for a push with `after` and no account's session.
        assert!(not_tried(401, "Not tried: the transaction asked to be tried at or after block 70, which is above this node's head").is_some());
        // A 409 in other words, or none, is still "not tried".
        assert_eq!(not_tried(409, "busy").as_deref(), Some("Not tried: busy"));
        assert!(not_tried(409, "").unwrap().starts_with("Not tried"));
        // Any other refusal is not: it is reported as it always was.
        assert_eq!(not_tried(401, "the token has expired"), None);
        assert_eq!(not_tried(500, "transaction has expired"), None);
        assert_eq!(
            not_tried(
                400,
                "The after parameter of push_transaction is a block number."
            ),
            None
        );
    }

    /// The sentences of the service itself, read from its source: the
    /// first string of each `std::string notTried…(…)` in RTransact.cpp
    /// (the whole literal, adjacent pieces joined, `{}` left as written).
    fn the_services_not_tried_sentences() -> Vec<(String, String)> {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../packages/system/Transact/src/RTransact.cpp"
        );
        let source = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let mut found = Vec::new();
        let mut rest = source.as_str();
        while let Some(at) = rest.find("std::string notTried") {
            rest = &rest[at + "std::string ".len()..];
            let name = rest[..rest.find('(').unwrap()].to_string();
            let body = &rest[..rest.find("\n   }").expect("the function's end")];
            // Adjacent string literals, joined as the compiler joins them.
            let mut sentence = String::new();
            let mut pieces = body[body.find("std::format(").expect("a format string")..].split('"');
            pieces.next();
            while let Some(piece) = pieces.next() {
                sentence.push_str(piece);
                match pieces.next() {
                    Some(between) if between.trim().is_empty() => continue,
                    _ => break,
                }
            }
            found.push((name, sentence));
        }
        found
    }

    #[test]
    fn the_nodes_not_tried_sentences_are_the_ones_read_here() {
        let sentences = the_services_not_tried_sentences();
        let mut names: Vec<&str> = sentences.iter().map(|(name, _)| name.as_str()).collect();
        names.sort();
        // All of them, by name: one more, or one fewer, is looked at by a person.
        assert_eq!(
            names,
            [
                "notTriedFull",
                "notTriedGivenUp",
                "notTriedLate",
                "notTriedNoSession",
                "notTriedTooFar",
                "notTriedTooLarge",
                "notTriedTooMany"
            ]
        );
        for (name, sentence) in &sentences {
            assert!(
                sentence.ends_with('.') && sentence.len() > 40,
                "{name}: not read whole: {sentence:?}"
            );
            // Under a status that by itself says nothing here (400): the words alone decide.
            assert_eq!(
                not_tried(400, sentence).as_deref(),
                Some(sentence.as_str()),
                "{name}"
            );
        }
        // And a 409 of that service is never anything else: each line that
        // answers `conflict` answers with one of these sentences.
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../packages/system/Transact/src/RTransact.cpp"
        );
        let source = std::fs::read_to_string(path).unwrap();
        let conflicts: Vec<&str> = source
            .lines()
            .filter(|line| line.contains("HttpStatus::conflict"))
            .collect();
        assert!(!conflicts.is_empty());
        for line in conflicts {
            assert!(
                line.contains("notTried"),
                "a 409 that is not \"not tried\": {line}"
            );
        }
    }

    /// A node that answers every push with `status` and `body`, and keeps
    /// the request line of each: how often it was pushed to, and where.
    async fn node_answering(
        status: &'static str,
        body: &'static str,
    ) -> (Node, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        let (node, seen, _) = node_serving(status, "", body).await;
        (node, seen)
    }

    /// The same, with `head` (header lines, each ended) in every reply; it
    /// keeps each whole request too.
    async fn node_serving(
        status: &'static str,
        head: &'static str,
        body: &'static str,
    ) -> (
        Node,
        std::sync::Arc<std::sync::Mutex<Vec<String>>>,
        std::sync::Arc<std::sync::Mutex<Vec<Vec<u8>>>>,
    ) {
        node_playing(move |_, _| (status, head.to_string(), body.as_bytes().to_vec())).await
    }

    /// How a signer asks a node for the head it signs against.
    pub(crate) const HEAD_LINE: &str = "GET /common/tapos/head HTTP/1.1";

    /// The head a test's node gives a signer: the newest final block,
    /// 387, three blocks behind its head, under the pair a chain boots
    /// with.
    pub(crate) fn a_signing_head() -> psibase::SigningHead {
        let mut id = [0x5a; 32];
        id[..4].copy_from_slice(&387u32.to_be_bytes());
        psibase::SigningHead {
            headNum: 390,
            headTime: TimePointSec::from_ticks(1_800_000_000),
            refBlockIndex: 3,
            refBlockNum: 387,
            refBlockId: id.into(),
            isFinal: true,
            claimGasLimit: psibase::claim_gas::DEFAULT_LIMIT,
            claimGasSetup: psibase::claim_gas::DEFAULT_SETUP,
        }
    }

    /// What a node answers [`HEAD_LINE`] with: `head`, packed, as bytes.
    pub(crate) fn head_answer(head: &psibase::SigningHead) -> (&'static str, String, Vec<u8>) {
        (
            "200 OK",
            "Content-Type: application/octet-stream\r\n".to_string(),
            psio::to_pssz(head),
        )
    }

    /// A node that gives a signer its head ([`a_signing_head`]), says of
    /// every account that it has no auth-sig record, gives the tests'
    /// network of key checkers, and answers every other request with
    /// `status` and `body`; it keeps the request line of each.
    async fn node_with_a_head_answering(
        status: &'static str,
        body: &'static str,
    ) -> (Node, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        use crate::checker::tests::{is_record_asked, record_answer, NO_RECORD};
        use crate::checkers::tests::{checkers_answer, the_standard_checkers, CHECKERS_LINE};
        let (node, seen, _) = node_playing(move |line, request| match line {
            HEAD_LINE => head_answer(&a_signing_head()),
            CHECKERS_LINE => checkers_answer(&the_standard_checkers()),
            _ if is_record_asked(line, request) => record_answer(NO_RECORD.to_vec()),
            _ => (status, String::new(), body.as_bytes().to_vec()),
        })
        .await;
        (node, seen)
    }

    /// A node that answers each request with what `play` says for it
    /// (given its request line and the whole of it): a status, header
    /// lines (each ended) and a body.
    pub(crate) async fn node_playing(
        play: impl Fn(&str, &[u8]) -> (&'static str, String, Vec<u8>) + Send + 'static,
    ) -> (
        Node,
        std::sync::Arc<std::sync::Mutex<Vec<String>>>,
        std::sync::Arc<std::sync::Mutex<Vec<Vec<u8>>>>,
    ) {
        node_playing_with_sockets(play, None).await
    }

    /// ONE CONNECTION OF A TEST'S NODE, whichever way its client came: to
    /// a port, or to a unix socket ([`node_at_a_unix_socket`]).
    pub(crate) trait Conn:
        tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send
    {
    }
    impl<T: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send> Conn for T {}

    /// The node's end of an event socket a client opened at a test's node.
    pub(crate) type FarEnd = tokio_tungstenite::WebSocketStream<Box<dyn Conn>>;

    /// As [`node_playing`], at a node that HAS AN EVENT SOCKET where
    /// `sockets` is given: a request to make the connection a WebSocket is
    /// not played. It is taken as a node takes it (the handshake) and the
    /// node's end of the socket is handed to the test, which says what the
    /// node does on it: reads, answers, closes, or drops it.
    pub(crate) async fn node_playing_with_sockets(
        play: impl Fn(&str, &[u8]) -> (&'static str, String, Vec<u8>) + Send + 'static,
        sockets: Option<tokio::sync::mpsc::UnboundedSender<FarEnd>>,
    ) -> (
        Node,
        std::sync::Arc<std::sync::Mutex<Vec<String>>>,
        std::sync::Arc<std::sync::Mutex<Vec<Vec<u8>>>>,
    ) {
        node_holding_back(play, sockets, None).await
    }

    /// The status a play gives for a request WHOSE ANSWER THE NODE HOLDS
    /// BACK ([`node_holding_back`]): nothing is written for it.
    pub(crate) const HELD_BACK: &str = "held back";

    /// A REQUEST A TEST'S NODE HOLDS BACK: the node got it whole and
    /// answers nothing. The connection stays open, and its client waits,
    /// until the test says what the node answers ([`HeldBack::answered`]),
    /// or drops this.
    pub(crate) struct HeldBack {
        /// The request, whole, as the node got it.
        pub(crate) request: Vec<u8>,
        socket: Box<dyn Conn>,
    }

    impl HeldBack {
        /// The node answers now: a status, header lines (each ended) and a
        /// body, as a play says them.
        pub(crate) async fn answered(mut self, answer: (&'static str, String, Vec<u8>)) {
            answer_on(&mut self.socket, answer).await
        }
    }

    /// A test's node writes its answer to a request and ends the
    /// connection.
    async fn answer_on(
        socket: &mut Box<dyn Conn>,
        (status, head, body): (&'static str, String, Vec<u8>),
    ) {
        use tokio::io::AsyncWriteExt;
        // (Text, unless the play says what its body is.)
        let ty = match head.to_ascii_lowercase().contains("content-type:") {
            true => "",
            false => "Content-Type: text/plain\r\n",
        };
        let reply = format!(
            "HTTP/1.1 {status}\r\n{ty}{head}Content-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let _ = socket.write_all(reply.as_bytes()).await;
        let _ = socket.write_all(&body).await;
        let _ = socket.shutdown().await;
    }

    /// As [`node_playing_with_sockets`], at a node that CAN HOLD AN ANSWER
    /// BACK where `held` is given: a request the play answers with the
    /// status [`HELD_BACK`] is counted as every request is and then handed
    /// to the test as it is ([`HeldBack`]), unanswered, and the node goes
    /// on to its next request. (A node serves its requests one after
    /// another otherwise: this is the one way an answer comes after a
    /// later request's.)
    pub(crate) async fn node_holding_back(
        play: impl Fn(&str, &[u8]) -> (&'static str, String, Vec<u8>) + Send + 'static,
        sockets: Option<tokio::sync::mpsc::UnboundedSender<FarEnd>>,
        held: Option<tokio::sync::mpsc::UnboundedSender<HeldBack>>,
    ) -> (
        Node,
        std::sync::Arc<std::sync::Mutex<Vec<String>>>,
        std::sync::Arc<std::sync::Mutex<Vec<Vec<u8>>>>,
    ) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let (seen, whole) = serves(Listens::Port(listener), play, sockets, held);
        (
            Node::new(
                &format!("http://psibase.localhost:{port}/"),
                None,
                None,
                false,
            )
            .unwrap(),
            seen,
            whole,
        )
    }

    /// As [`node_holding_back`], A NODE THAT LISTENS ON A UNIX SOCKET, at
    /// `path`, and binds no port. Its client reaches it as psicl reaches
    /// a node through such a socket (`--proxy unix:<path>`): every
    /// request, and the event socket. (A socket's path has a small bound:
    /// the test gives a short one, in a folder it removes.)
    pub(crate) fn node_at_a_unix_socket(
        path: &std::path::Path,
        play: impl Fn(&str, &[u8]) -> (&'static str, String, Vec<u8>) + Send + 'static,
        sockets: Option<tokio::sync::mpsc::UnboundedSender<FarEnd>>,
        held: Option<tokio::sync::mpsc::UnboundedSender<HeldBack>>,
    ) -> (
        Node,
        std::sync::Arc<std::sync::Mutex<Vec<String>>>,
        std::sync::Arc<std::sync::Mutex<Vec<Vec<u8>>>>,
    ) {
        let listener = tokio::net::UnixListener::bind(path).unwrap();
        let (seen, whole) = serves(Listens::Socket(listener), play, sockets, held);
        let proxy = format!("unix:{}", path.display());
        (
            Node::new("http://psibase.localhost/", Some(&proxy), None, false).unwrap(),
            seen,
            whole,
        )
    }

    /// Where a test's node listens.
    enum Listens {
        Port(tokio::net::TcpListener),
        Socket(tokio::net::UnixListener),
    }

    impl Listens {
        /// The next connection a client makes. None: no more come.
        async fn accept(&self) -> Option<Box<dyn Conn>> {
            match self {
                Listens::Port(listener) => {
                    let (socket, _) = listener.accept().await.ok()?;
                    Some(Box::new(socket))
                }
                Listens::Socket(listener) => {
                    let (socket, _) = listener.accept().await.ok()?;
                    Some(Box::new(socket))
                }
            }
        }
    }

    /// A TEST'S NODE SERVES what comes to `listener`, as
    /// [`node_holding_back`] says: every request line it got, and every
    /// request whole.
    fn serves(
        listener: Listens,
        play: impl Fn(&str, &[u8]) -> (&'static str, String, Vec<u8>) + Send + 'static,
        sockets: Option<tokio::sync::mpsc::UnboundedSender<FarEnd>>,
        held: Option<tokio::sync::mpsc::UnboundedSender<HeldBack>>,
    ) -> (
        std::sync::Arc<std::sync::Mutex<Vec<String>>>,
        std::sync::Arc<std::sync::Mutex<Vec<Vec<u8>>>>,
    ) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio_tungstenite::tungstenite::{handshake::derive_accept_key, protocol::Role};
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let lines = seen.clone();
        let whole = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let requests = whole.clone();
        tokio::spawn(async move {
            loop {
                let Some(mut socket) = listener.accept().await else {
                    return;
                };
                let mut request = Vec::new();
                let mut buffer = [0u8; 4096];
                // The head, then as many bytes as it says the body has.
                loop {
                    let n = socket.read(&mut buffer).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    request.extend_from_slice(&buffer[..n]);
                    let text = String::from_utf8_lossy(&request).to_string();
                    if let Some(end) = text.find("\r\n\r\n") {
                        let length: usize = text[..end]
                            .lines()
                            .find_map(|l| {
                                l.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|v| v.trim().parse().unwrap_or(0))
                            })
                            .unwrap_or(0);
                        if request.len() >= end + 4 + length {
                            break;
                        }
                    }
                }
                let text = String::from_utf8_lossy(&request).to_string();
                let line = text.lines().next().unwrap_or_default().to_string();
                // The event socket: the key the client sent is answered as
                // the protocol says, and the test has the node's end.
                let key = text.lines().find_map(|l| {
                    let (name, value) = l.split_once(':')?;
                    name.eq_ignore_ascii_case("sec-websocket-key")
                        .then(|| value.trim().to_string())
                });
                if let (Some(sockets), Some(key)) = (&sockets, key) {
                    let accept = derive_accept_key(key.as_bytes());
                    let reply = format!("HTTP/1.1 101 Switching Protocols\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Accept: {accept}\r\n\r\n");
                    if socket.write_all(reply.as_bytes()).await.is_ok() {
                        lines.lock().unwrap().push(line);
                        requests.lock().unwrap().push(request);
                        let far_end = tokio_tungstenite::WebSocketStream::from_raw_socket(
                            socket,
                            Role::Server,
                            None,
                        )
                        .await;
                        let _ = sockets.send(far_end);
                    }
                    continue;
                }
                let answer = play(&line, &request);
                lines.lock().unwrap().push(line);
                requests.lock().unwrap().push(request.clone());
                if answer.0 == HELD_BACK {
                    // (Where the test takes none, the connection ends
                    // unanswered.)
                    if let Some(held) = &held {
                        let _ = held.send(HeldBack { request, socket });
                    }
                    continue;
                }
                answer_on(&mut socket, answer).await;
            }
        });
        (seen, whole)
    }

    /// THE REQUEST THAT OPENS THE EVENT SOCKET NAMES NO PAGE: it carries
    /// no `Origin`. That is what keeps this client outside the rule
    /// between two apps' hosts. A node holds what a socket asks to that
    /// rule where the request that opened the socket named an origin, and
    /// asks nothing of a client that named none: no query of this
    /// client's is refused by it, and no socket of its closed for it
    /// (gofractally/psibase#3424). THE FAULT: an `Origin` written in
    /// `connect_events`.
    #[tokio::test]
    async fn the_request_that_opens_the_event_socket_names_no_origin() {
        let (sockets, mut far_ends) = tokio::sync::mpsc::unbounded_channel();
        let play = |_: &str, _: &[u8]| ("404 Not Found", String::new(), Vec::new());
        let (node, _, requests) = node_playing_with_sockets(play, Some(sockets)).await;
        let _socket = node.connect_events().await.unwrap();
        let _far_end = far_ends.recv().await;
        let request = String::from_utf8_lossy(&requests.lock().unwrap()[0]).to_string();
        let head: Vec<&str> = request
            .lines()
            .take_while(|line| !line.is_empty())
            .collect();
        // The header lines of a name, as they were sent.
        let named = |name: &str| -> Vec<&str> {
            let is = |line: &&str| {
                let found = line.split(':').next().unwrap_or_default();
                found.trim().eq_ignore_ascii_case(name)
            };
            head.iter().skip(1).copied().filter(is).collect()
        };
        assert_eq!(
            (
                head.first().copied(),
                named("sec-websocket-key").len(),
                named("origin")
            ),
            (Some("GET /subscribe HTTP/1.1"), 1, Vec::<&str>::new())
        );
    }

    /// A plugin's query goes to the door of its content type on the
    /// service's own host, as the signed-in user, and its answer comes back
    /// as it is with the block it was read at: GraphQL text to `/graphql`
    /// as before, a pql request to `/pql`, the pql schema from `/pql-schema`.
    ///
    /// A PQL REQUEST SAYS ON THE WIRE WHAT IT IS, `application/x-pql`, byte
    /// for byte and once, on both roads a plugin's own compiled query takes
    /// (`read`, `query`): a door that takes pql requests may refuse a body
    /// that says it is plain bytes. THE FAULT: the type the plugin
    /// library's door names for `/pql` sent as it is.
    #[tokio::test]
    async fn a_query_goes_to_the_door_of_its_content_type_with_the_session() {
        use psibase_client_plugin::host;
        let (mut node, seen, requests) = node_serving(
            "200 OK",
            "Psibase-Block: 60\r\nPsibase-Block-Id: ab\r\n",
            "the answer",
        )
        .await;
        node.token = Held::of(Some("the-session".into()));
        // (A service known to take text: how that is found out is the next tests'.)
        node.doors.set("forum", crate::pql::Door::Text);
        let pql = vec![0xffu8, 0x00, 0xc3, 0x28, 0x80];
        let text = node
            .read("forum", host::GRAPHQL, b"{ mine }".to_vec())
            .await
            .unwrap();
        let compiled = node.read("forum", host::PQL, pql.clone()).await.unwrap();
        let schema = node.read("forum", host::PQL_SCHEMA, vec![]).await.unwrap();
        assert_eq!(
            *seen.lock().unwrap(),
            [
                "POST /graphql HTTP/1.1",
                "POST /pql HTTP/1.1",
                "GET /pql-schema HTTP/1.1"
            ]
        );
        for answer in [text, compiled, schema] {
            assert_eq!(
                (
                    answer.body.as_slice(),
                    answer.block.map(|block| (block.number, block.id))
                ),
                (&b"the answer"[..], Some((60, "ab".to_string())))
            );
        }
        // (A copy: the node keeps what it is asked next under the same lock.)
        let whole = requests.lock().unwrap().clone();
        let heads: Vec<String> = whole
            .iter()
            .map(|request| String::from_utf8_lossy(request).to_ascii_lowercase())
            .collect();
        for head in &heads {
            assert!(
                head.contains("authorization: bearer the-session\r\n"),
                "{head}"
            );
            assert!(head.contains("\r\nhost: forum.psibase.localhost"), "{head}");
        }
        assert!(heads[0].contains("content-type: application/graphql\r\n"));
        assert!(!heads[2].contains("content-type:"));
        // The compiled query's bytes arrive as they are.
        assert!(whole[1].ends_with(&pql));
        // The schema is fetched with no body, and `query` is `read` without the stamp.
        assert!(node.read("forum", host::PQL_SCHEMA, vec![1]).await.is_err());
        assert_eq!(
            node.query("forum", host::PQL, pql).await.unwrap(),
            b"the answer"
        );
        let whole = requests.lock().unwrap().clone();
        assert_eq!(seen.lock().unwrap().len(), 4);
        // What each of the two compiled queries said its body is (`read`'s,
        // then `query`'s).
        assert_eq!(
            [content_types_of(&whole[1]), content_types_of(&whole[3])],
            [["application/x-pql"], ["application/x-pql"]]
        );
    }

    /// The body of a request the test node kept.
    pub(crate) fn body_of(request: &[u8]) -> Vec<u8> {
        let end = request
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .map_or(request.len(), |at| at + 4);
        request[end..].to_vec()
    }
    /// The `Content-Type` lines of a request the test node kept: the value
    /// of each BYTE FOR BYTE as it came (what follows the name and its
    /// `: `; the name in whatever case the http library writes it). A
    /// request that says once what its body is has one.
    fn content_types_of(request: &[u8]) -> Vec<String> {
        let end = request
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .unwrap_or(request.len());
        let head: String = request[..end]
            .iter()
            .map(|&byte| char::from(byte))
            .collect();
        head.split("\r\n")
            .filter_map(|line| line.split_once(": "))
            .filter(|(name, _)| name.eq_ignore_ascii_case("content-type"))
            .map(|(_, value)| value.to_string())
            .collect()
    }
    fn signed_in(request: &[u8]) -> Option<&'static str> {
        String::from_utf8_lossy(request)
            .to_ascii_lowercase()
            .contains("authorization: bearer alices-session\r\n")
            .then_some("alice")
    }
    const NOT_FOUND: (&str, &str) = ("404 Not Found", "The resource '/pql-schema' was not found");

    /// A plugin's GraphQL text, of a service that publishes a pql schema,
    /// is compiled here and answered through `/pql`: no text goes to the
    /// node, the schema is fetched once for all queries, the session goes
    /// with the query, and the answer is a GraphQL answer with its block.
    /// What this host compiled says on the wire what it is,
    /// `application/x-pql`, byte for byte and once. THE FAULT: the type the
    /// plugin library's door names for `/pql` sent as it is.
    #[tokio::test]
    async fn text_for_a_service_with_a_schema_is_compiled_here_and_sent_as_pql() {
        use crate::pql::tests::{answer_of_root, schema_of_root};
        use psibase_client_plugin::host;
        let (mut node, seen, whole) = node_playing(|line, request| match line {
            "GET /pql-schema HTTP/1.1" => ("200 OK", String::new(), schema_of_root()),
            "POST /pql HTTP/1.1" => (
                "200 OK",
                "Psibase-Block: 61\r\nPsibase-Block-Id: cd\r\n".to_string(),
                answer_of_root(signed_in(request), &body_of(request)),
            ),
            _ => ("404 Not Found", String::new(), b"no text door".to_vec()),
        })
        .await;
        let ask = |node: Node, text: &'static str| async move {
            let answer = node
                .read("forum", host::GRAPHQL, text.as_bytes().to_vec())
                .await
                .unwrap();
            (
                serde_json::from_slice::<serde_json::Value>(&answer.body).unwrap(),
                answer.block.map(|block| block.number),
            )
        };
        // Nobody signed in: the data, and the refusal as a field error beside it.
        let (answer, block) = ask(node.clone(), "{ thing(id: 7) { id big } mine }").await;
        assert_eq!(
            answer["data"]["thing"],
            serde_json::json!({ "id": 7, "big": u64::MAX })
        );
        assert_eq!(
            (
                answer["data"]["mine"].clone(),
                answer["errors"][0]["message"].as_str(),
                block
            ),
            (
                serde_json::Value::Null,
                Some("sign in to read this"),
                Some(61)
            )
        );
        // Signed in: the same text, as the session's account. (The schema is not asked for again.)
        node.token = Held::of(Some("alices-session".into()));
        let (answer, _) = ask(node.clone(), "{ mine }").await;
        assert_eq!(answer, serde_json::json!({ "data": { "mine": "alice" } }));
        // A text the schema does not have is sent to the text door; this node has none for the
        // service, so it is said here as a text door says it.
        let (answer, block) = ask(node.clone(), "{ nothing }").await;
        assert!(
            answer["errors"][0]["message"]
                .as_str()
                .unwrap()
                .contains("does not meet the service's schema"),
            "{answer}"
        );
        assert_eq!((answer.get("data"), block), (None, None));
        // A question about the schema: answered here.
        let (answer, _) = ask(node.clone(), "{ __schema { queryType { name } } }").await;
        assert!(answer.get("data").is_some(), "{answer}");
        // (The text that did not compile asked once whether the schema is still the one held.)
        assert_eq!(
            *seen.lock().unwrap(),
            [
                "GET /pql-schema HTTP/1.1",
                "POST /pql HTTP/1.1",
                "POST /pql HTTP/1.1",
                "GET /pql-schema HTTP/1.1",
                "POST /graphql HTTP/1.1"
            ]
        );
        // What each of the two compiled queries said its body is.
        let said: Vec<Vec<String>> = whole
            .lock()
            .unwrap()
            .iter()
            .filter(|request| request.starts_with(b"POST /pql "))
            .map(|request| content_types_of(request))
            .collect();
        assert_eq!(said, [["application/x-pql"], ["application/x-pql"]]);
    }

    /// A published schema is no promise that it holds every field: a
    /// service that answers both doors may have at its own `/graphql`
    /// what its pql schema lacks (the Tokens installed on 2026-12-10:
    /// `history`, for which the Wallet's Activity read "could not be
    /// loaded"). Such a text goes to the text door, and the schema is not
    /// asked for again for each one; a text the schema has still goes to `/pql`.
    #[tokio::test]
    async fn a_text_the_published_schema_does_not_have_is_sent_to_the_text_door() {
        use crate::pql::tests::{answer_of_root, schema_of_root};
        use psibase_client_plugin::host;
        let (node, seen, whole) = node_playing(|line, request| match line {
            "GET /pql-schema HTTP/1.1" => ("200 OK", String::new(), schema_of_root()),
            "POST /pql HTTP/1.1" => (
                "200 OK",
                String::new(),
                answer_of_root(signed_in(request), &body_of(request)),
            ),
            "POST /graphql HTTP/1.1" => (
                "200 OK",
                "Psibase-Block: 9\r\n".to_string(),
                br#"{"data":{"nothing":[]}}"#.to_vec(),
            ),
            _ => ("500 Internal Server Error", String::new(), vec![]),
        })
        .await;
        for _ in 0..2 {
            let answer = node
                .read("tokens", host::GRAPHQL, b"{ nothing }".to_vec())
                .await
                .unwrap();
            assert_eq!(
                (
                    answer.body.as_slice(),
                    answer.block.map(|block| block.number)
                ),
                (&br#"{"data":{"nothing":[]}}"#[..], Some(9))
            );
            let answer = node
                .read(
                    "tokens",
                    host::GRAPHQL,
                    br#"{ owner(account: "alice") }"#.to_vec(),
                )
                .await
                .unwrap();
            assert_eq!(answer.body, br#"{"data":{"owner":"alice"}}"#);
        }
        assert_eq!(
            *seen.lock().unwrap(),
            [
                "GET /pql-schema HTTP/1.1",
                "POST /graphql HTTP/1.1",
                "POST /pql HTTP/1.1",
                "POST /graphql HTTP/1.1",
                "POST /pql HTTP/1.1"
            ]
        );
        assert_eq!(body_of(&whole.lock().unwrap()[1]), b"{ nothing }");
    }

    /// A service that publishes no schema is asked for one once, and is
    /// sent text at `/graphql` as it always was; so is one whose site
    /// answers `/pql-schema` with a file that is no schema.
    #[tokio::test]
    async fn a_service_without_a_schema_is_sent_text_and_asked_for_a_schema_once() {
        use psibase_client_plugin::host;
        for no_schema in [NOT_FOUND, ("200 OK", "<!doctype html><html></html>")] {
            let (node, seen, whole) = node_playing(move |line, _| match line {
                "GET /pql-schema HTTP/1.1" => {
                    (no_schema.0, String::new(), no_schema.1.as_bytes().to_vec())
                }
                "POST /graphql HTTP/1.1" => (
                    "200 OK",
                    "Psibase-Block: 9\r\n".to_string(),
                    br#"{"data":{"old":1}}"#.to_vec(),
                ),
                _ => ("500 Internal Server Error", String::new(), vec![]),
            })
            .await;
            for _ in 0..3 {
                let answer = node
                    .read("tokens", host::GRAPHQL, b"{ old }".to_vec())
                    .await
                    .unwrap();
                assert_eq!(
                    (
                        answer.body.as_slice(),
                        answer.block.map(|block| block.number)
                    ),
                    (&br#"{"data":{"old":1}}"#[..], Some(9))
                );
            }
            assert_eq!(
                *seen.lock().unwrap(),
                [
                    "GET /pql-schema HTTP/1.1",
                    "POST /graphql HTTP/1.1",
                    "POST /graphql HTTP/1.1",
                    "POST /graphql HTTP/1.1"
                ]
            );
            let whole = whole.lock().unwrap().clone();
            assert_eq!(body_of(&whole[1]), b"{ old }");
            assert!(String::from_utf8_lossy(&whole[1])
                .to_ascii_lowercase()
                .contains("content-type: application/graphql\r\n"));
            // Another service is another question.
            assert!(node.doors.known("forum").is_none());
        }
        // A node that refuses the question has not answered it: text now, asked again later.
        let (node, seen, _) = node_playing(|line, _| match line {
            "GET /pql-schema HTTP/1.1" => (
                "401 Unauthorized",
                String::new(),
                br#"{"error":"sign-in required"}"#.to_vec(),
            ),
            _ => ("200 OK", String::new(), br#"{"data":{"old":1}}"#.to_vec()),
        })
        .await;
        for _ in 0..2 {
            assert_eq!(
                node.read("accounts", host::GRAPHQL, b"{ old }".to_vec())
                    .await
                    .unwrap()
                    .body,
                br#"{"data":{"old":1}}"#
            );
        }
        assert!(node.doors.known("accounts").is_none());
        assert_eq!(seen.lock().unwrap().len(), 4);
    }

    /// A service that was upgraded says a query was compiled for other
    /// field definitions: the schema is fetched again and the query
    /// compiled and sent again, once. One that says so of the schema it
    /// publishes is not asked a third time.
    #[tokio::test]
    async fn a_query_compiled_for_other_definitions_is_compiled_again_once() {
        use crate::pql::tests::{answer_of_upgraded, schema_of_root, schema_of_upgraded};
        use psibase_client_plugin::host;
        let (node, seen, _) = node_playing(|line, request| match line {
            "GET /pql-schema HTTP/1.1" => ("200 OK", String::new(), schema_of_upgraded()),
            _ => (
                "200 OK",
                String::new(),
                answer_of_upgraded(&body_of(request)),
            ),
        })
        .await;
        // Held from before the upgrade.
        node.doors.set(
            "forum",
            crate::pql::Door::Pql(crate::pql::published(&schema_of_root()).unwrap()),
        );
        let answer = node
            .read("forum", host::GRAPHQL, b"{ thing(id: 7) { id } }".to_vec())
            .await
            .unwrap();
        assert_eq!(answer.body, br#"{"data":{"thing":{"id":7}}}"#);
        // And a text that only the new schema has: the same one more fetch.
        node.doors.set(
            "forum",
            crate::pql::Door::Pql(crate::pql::published(&schema_of_root()).unwrap()),
        );
        let answer = node
            .read(
                "forum",
                host::GRAPHQL,
                b"{ thing(id: 7, more: 1) { id } }".to_vec(),
            )
            .await
            .unwrap();
        assert_eq!(answer.body, br#"{"data":{"thing":{"id":8}}}"#);
        assert_eq!(
            *seen.lock().unwrap(),
            [
                "POST /pql HTTP/1.1",
                "GET /pql-schema HTTP/1.1",
                "POST /pql HTTP/1.1",
                "GET /pql-schema HTTP/1.1",
                "POST /pql HTTP/1.1"
            ]
        );

        // A service that publishes one schema and answers by another.
        let (node, seen, _) = node_playing(|line, request| match line {
            "GET /pql-schema HTTP/1.1" => ("200 OK", String::new(), schema_of_root()),
            _ => (
                "200 OK",
                String::new(),
                answer_of_upgraded(&body_of(request)),
            ),
        })
        .await;
        let answer = node
            .read("forum", host::GRAPHQL, b"{ thing(id: 7) { id } }".to_vec())
            .await
            .unwrap();
        let answer: serde_json::Value = serde_json::from_slice(&answer.body).unwrap();
        assert!(
            answer["errors"][0]["message"]
                .as_str()
                .unwrap()
                .contains("other field definitions"),
            "{answer}"
        );
        assert_eq!(seen.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn a_push_the_node_did_not_try_is_said_in_its_words_and_sent_once() {
        let said = "Not tried: the transaction asked to be tried at or after block 70, and this node's head is at block 68 after 3 s";
        let (node, seen) = node_answering("409 Conflict", said).await;
        match node.push(vec![1, 2, 3], Some(70)).await.unwrap() {
            PushAnswer::NotTried(words) => assert_eq!(words, said),
            PushAnswer::Answered(_) | PushAnswer::Refused(_) | PushAnswer::NoSession(_) => {
                panic!("a 409 is not an answer about the transaction, nor about a session")
            }
        }
        assert_eq!(
            *seen.lock().unwrap(),
            ["POST /push_transaction?wait_for=block&after=70 HTTP/1.1"]
        );
    }

    #[tokio::test]
    async fn a_push_with_no_block_to_wait_for_names_none_and_a_refusal_stays_a_refusal() {
        // The node's answer for a refusal: status 500, who refused, which
        // action (none here: the expiry is outside any), the words.
        let said: &'static str = crate::refusal::answer(
            "service",
            "",
            "7472616e73616374696f6e206861732065787069726564",
            "transaction has expired",
        )
        .leak();
        let (node, seen) = node_answering("500 Internal Server Error", said).await;
        match node.push(vec![1, 2, 3], None).await.unwrap() {
            PushAnswer::Refused(refusal) => {
                assert_eq!(refusal.words(), "transaction has expired");
                assert_eq!(refusal.step(), None);
            }
            _ => panic!("a 500 with the node's answer is a refusal"),
        }
        assert_eq!(
            *seen.lock().unwrap(),
            ["POST /push_transaction?wait_for=block HTTP/1.1"]
        );
    }

    // A QUERY WHOSE RUN FAILED is answered by the node with status 500 and
    // the refusal as JSON (doc/consensus/host-api.md, section 16); an
    // older node sends the words as text; a service's own error keeps its
    // status and body. What is shown, and matched, is the plain words.
    const SERVE_ABORT: &str = r#"{"cause":"service","error":{"trxId":"","actionIndex":null,"service":null,"method":null,"bytes":"6e6f2073756368207468726561643a2037"},"text":"no such thread: 7"}"#;
    const SERVE_TIMED_OUT: &str = r#"{"cause":"node","error":{"trxId":"","actionIndex":null,"service":null,"method":null,"bytes":"01000000"},"text":"transaction timed out"}"#;
    const LOGIN_FAILED: &str = r#"{"cause":"service","error":{"trxId":"","actionIndex":null,"service":null,"method":null,"bytes":"4c6f67696e206661696c6564"},"text":"Login failed"}"#;

    #[tokio::test]
    async fn a_query_whose_run_failed_is_an_error_in_the_refusals_plain_words() {
        for (status, body, said) in [
            // (a) a service's abort, (b) the node's cause with its words
            (
                "500 Internal Server Error",
                SERVE_ABORT,
                "forum: query refused (500 Internal Server Error): no such thread: 7",
            ),
            (
                "500 Internal Server Error",
                SERVE_TIMED_OUT,
                "forum: query refused (500 Internal Server Error): transaction timed out",
            ),
            // (c) an older node: the words as text
            (
                "500 Internal Server Error",
                "no such thread: 7\n",
                "forum: query refused (500 Internal Server Error): no such thread: 7",
            ),
            // (d) a service's own error: its body as it is
            (
                "400 Bad Request",
                r#"{"errors":[{"message":"no field x"}]}"#,
                r#"forum: query refused (400 Bad Request): {"errors":[{"message":"no field x"}]}"#,
            ),
        ] {
            let (node, _) = node_answering(status, body).await;
            let error = node
                .send_query("forum", "application/octet-stream", vec![1])
                .await
                .unwrap_err();
            assert_eq!(error.to_string(), said);
        }
        // A subscription's answer is worded by the same function (driver.rs).
        assert_eq!(
            query_refused_words(500, SERVE_ABORT.as_bytes()),
            "no such thread: 7"
        );
        assert_eq!(
            query_refused_words(500, "x".repeat(700).as_bytes()).len(),
            200
        );
    }

    #[tokio::test]
    async fn a_login_the_service_aborted_is_told_by_the_refusals_words() {
        let user = AccountNumber::from_exact("alice").unwrap();
        // The key is not the account's: the object, and an older node's words.
        for body in [LOGIN_FAILED, "Login failed"] {
            let (node, _) = node_with_a_head_answering("500 Internal Server Error", body).await;
            let error = node.login(user, |_, _, _| Ok(vec![1])).await.unwrap_err();
            assert_eq!(
                error.to_string(),
                format!("{KEY_REFUSED} (500 Internal Server Error): Login failed")
            );
        }
        // A login already used is sent again, once; then the words are the error's.
        let used: &'static str = Box::leak(
            LOGIN_FAILED
                .replace("Login failed", "Login already used")
                .replace("4c6f67696e206661696c6564", "00")
                .into_boxed_str(),
        );
        let (node, seen) = node_with_a_head_answering("500 Internal Server Error", used).await;
        let error = node.login(user, |_, _, _| Ok(vec![1])).await.unwrap_err();
        assert_eq!(
            error.to_string(),
            "the network did not sign in (500 Internal Server Error): Login already used"
        );
        // (The head is asked for once, before the first. The account's keys
        // and the network's key checkers are asked for before each: the
        // second login is a transaction of its own.)
        const LOGIN_LINE: &str = "POST /login HTTP/1.1";
        assert_eq!(
            *seen.lock().unwrap(),
            [
                HEAD_LINE,
                crate::checker::tests::RECORD_LINE,
                crate::checkers::tests::CHECKERS_LINE,
                LOGIN_LINE,
                crate::checker::tests::RECORD_LINE,
                crate::checkers::tests::CHECKERS_LINE,
                LOGIN_LINE
            ]
        );
        // The service's own answer under its own status is passed as it is.
        let (node, _) = node_with_a_head_answering("401 Unauthorized", "sign-in required").await;
        assert_eq!(
            node.login(user, |_, _, _| Ok(vec![1]))
                .await
                .unwrap_err()
                .to_string(),
            "the network did not sign in (401 Unauthorized): sign-in required"
        );
    }

    /// A sign-in in the new form (`doc/consensus/claims.md`, sections 3
    /// and 8): the node is asked for the head once, before anything is
    /// signed; what is handed to be signed is signed for no block (index
    /// 0, the 32 zero bytes) under the pair that head gave; what the
    /// signer returns is what is posted.
    ///
    /// And, after the head and before anything is signed, the node is
    /// asked for the keys the account's record holds, once, and then for
    /// the network's key checkers, once: the signer is handed both as the
    /// node gave them, so that its key's claim names the checker the
    /// record holds beside that key (here: the hash of code no checker of
    /// the tests' network holds; and the node, one of before the change,
    /// gives no key checkers: a key the record holds is signed in with all
    /// the same).
    #[tokio::test]
    async fn a_login_asks_for_the_head_once_and_is_signed_for_no_block_under_the_heads_pair() {
        use crate::checker::tests::{
            bytes_of, is_record_asked, made_up, pem, r1, record_answer, record_holding, RECORD_LINE,
        };
        use crate::checkers::tests::CHECKERS_LINE;
        let user = AccountNumber::from_exact("alice").unwrap();
        let head = psibase::SigningHead {
            claimGasLimit: 9_000_000_000,
            claimGasSetup: 70_000,
            ..a_signing_head()
        };
        let key = r1(0x11);
        let record = record_holding(&pem(&key), "code B");
        let (node, seen, whole) = node_playing(move |line, request| match line {
            HEAD_LINE => head_answer(&head),
            "POST /login HTTP/1.1" => (
                "200 OK",
                "Content-Type: application/json\r\n".to_string(),
                br#"{"access_token":"t0ken","token_type":"bearer"}"#.to_vec(),
            ),
            _ if is_record_asked(line, request) => record_answer(record.clone()),
            _ => ("404 Not Found", String::new(), Vec::new()),
        })
        .await;
        let mut handed = Vec::new();
        node.login(user, |_, sign_for, read| {
            let names = read
                .claim_checker(&key)
                .map(|(checker, _)| bytes_of(&checker.claim(key.clone())))
                .map_err(|error| format!("{error:#}"));
            handed.push((*sign_for, names));
            Ok(b"what the signer made".to_vec())
        })
        .await
        .unwrap();
        assert_eq!(
            *seen.lock().unwrap(),
            [
                HEAD_LINE,
                RECORD_LINE,
                CHECKERS_LINE,
                "POST /login HTTP/1.1"
            ]
        );
        // What each login (here: the one) was handed to be signed for, and
        // the checker its key's claim names by the record it was handed.
        assert_eq!(
            handed,
            [(
                crate::vaultd::SignFor {
                    ref_block_index: 0,
                    block_id: [0; 32].into(),
                    pair: psibase::claim_gas::Pair {
                        limit: 9_000_000_000,
                        setup: 70_000
                    },
                },
                Ok(made_up("code B"))
            )]
        );
        assert_eq!(
            body_of(&whole.lock().unwrap()[3]),
            b"what the signer made".to_vec()
        );
    }

    /// A LOGIN SENT AGAIN IS A TRANSACTION OF ITS OWN, AND WHAT ITS KEY'S
    /// CLAIM TAKES ITS CHECKER FROM IS READ AGAIN FOR IT. The node says of
    /// the first login that it was already used; by the time the second is
    /// formed, what the node gives has changed, and the second login's
    /// claim names the checker the node gives THEN:
    ///
    /// - the record: the account's key, stored beside one checker when the
    ///   first login is formed, stands beside another when the second is;
    /// - the table: the account has no record, and the code its key type's
    ///   checker account holds is replaced between the two.
    #[tokio::test]
    async fn a_login_sent_again_names_the_checker_the_node_gives_when_it_is_formed() {
        use crate::checker::tests::{
            bytes_of, hash, is_record_asked, made_up, pem, r1, record_answer, record_holding,
            NO_RECORD,
        };
        use crate::checkers::tests::{
            checkers_answer, holds, the_standard_checkers, CHECKERS_LINE, P384_HOLDS, R1_HOLDS,
        };
        use std::sync::atomic::{AtomicUsize, Ordering};
        let alice = AccountNumber::from_exact("alice").unwrap();
        let key = r1(0x11);
        // (The node's answer for a login it has already exchanged for a token.)
        let used = LOGIN_FAILED
            .replace("Login failed", "Login already used")
            .replace("4c6f67696e206661696c6564", "00");
        let mut named = Vec::new();
        for (records, tables) in [
            (
                [
                    record_holding(&pem(&key), "code A"),
                    record_holding(&pem(&key), "code B"),
                ],
                [
                    the_standard_checkers().to_vec(),
                    the_standard_checkers().to_vec(),
                ],
            ),
            (
                [NO_RECORD.to_vec(), NO_RECORD.to_vec()],
                [
                    vec![holds(psibase::VERIFY_R1, R1_HOLDS)],
                    vec![holds(psibase::VERIFY_R1, P384_HOLDS)],
                ],
            ),
        ] {
            let used = used.clone();
            // (What the node holds: the first of each until it has refused
            // a login, the second from then on.)
            let logins = AtomicUsize::new(0);
            let (node, _, _) = node_playing(move |line, request| match line {
                HEAD_LINE => head_answer(&a_signing_head()),
                CHECKERS_LINE => checkers_answer(&tables[logins.load(Ordering::SeqCst).min(1)]),
                "POST /login HTTP/1.1" => match logins.fetch_add(1, Ordering::SeqCst) {
                    0 => (
                        "500 Internal Server Error",
                        String::new(),
                        used.as_bytes().to_vec(),
                    ),
                    _ => (
                        "200 OK",
                        "Content-Type: application/json\r\n".to_string(),
                        br#"{"access_token":"t0ken","token_type":"bearer"}"#.to_vec(),
                    ),
                },
                _ if is_record_asked(line, request) => {
                    record_answer(records[logins.load(Ordering::SeqCst).min(1)].clone())
                }
                _ => ("404 Not Found", String::new(), Vec::new()),
            })
            .await;
            let mut handed = Vec::new();
            let signed_in = node
                .login(alice, |_, _, read| {
                    let (checker, _) = read.claim_checker(&key)?;
                    handed.push(bytes_of(&checker.claim(key.clone())));
                    Ok(vec![1])
                })
                .await
                .map_err(|error| format!("{error:#}"));
            named.push((signed_in, handed));
        }
        assert_eq!(
            named,
            [
                (
                    Ok("t0ken".to_string()),
                    vec![made_up("code A"), made_up("code B")]
                ),
                (
                    Ok("t0ken".to_string()),
                    vec![hash(R1_HOLDS), hash(P384_HOLDS)]
                ),
            ]
        );
    }

    /// WHERE THE ACCOUNT'S KEYS CANNOT BE READ, NOBODY IS SIGNED IN AND
    /// NOTHING IS SIGNED: a record that was not read is not "no record",
    /// and no checker is named on a guess. The node is asked nothing after.
    #[tokio::test]
    async fn where_the_accounts_keys_cannot_be_read_nobody_is_signed_in_and_nothing_is_signed() {
        use crate::checker::tests::{is_record_asked, RECORD_LINE};
        let user = AccountNumber::from_exact("alice").unwrap();
        let (node, seen, _) = node_playing(|line, request| match line {
            HEAD_LINE => head_answer(&a_signing_head()),
            _ if is_record_asked(line, request) => (
                "500 Internal Server Error",
                String::new(),
                b"service unavailable".to_vec(),
            ),
            _ => (
                "200 OK",
                String::new(),
                br#"{"access_token":"t0ken"}"#.to_vec(),
            ),
        })
        .await;
        let mut signed = 0;
        let attempt = node
            .login(user, |_, _, _| {
                signed += 1;
                Ok(vec![1])
            })
            .await;
        let said = match &attempt {
            Ok(token) => format!("signed in, with the token {token}"),
            Err(error) => format!("{error:#}"),
        };
        assert_eq!(
            (said.as_str(), signed, seen.lock().unwrap().clone()),
            (
                "alice's keys could not be read from the network (500: service unavailable): nothing was signed",
                0,
                vec![HEAD_LINE.to_string(), RECORD_LINE.to_string()]
            )
        );
    }

    /// THE KEYS AN ACCOUNT'S RECORD HOLDS ARE ASKED OF AUTH-SIG, with one
    /// request, as whoever this client is to the node: every key of the
    /// record with what stands beside it (the owner key's, the active
    /// key's and the prior owner keys': the key that signs may be any of
    /// them). The request is the question prepared when psicl was built,
    /// with the account's number after it, posted to the service's `/pql`
    /// as the bytes it is: the service is not asked first how it takes a
    /// question (one request, and it is the question). The request says
    /// what its body is, once and in the one spelling a pql request has on
    /// the wire (`application/x-pql`): a door that takes pql requests may
    /// refuse a body of any other type. THE FAULT: the question sent as
    /// text, or to `/graphql`; another account asked about; the schema
    /// asked for before it; the body said to be bytes of no stated kind
    /// (`application/octet-stream`), or its type in another spelling.
    #[tokio::test]
    async fn the_stored_keys_are_asked_of_auth_sig_in_one_request_with_this_clients_token() {
        use crate::checker::tests::{
            pem, r1, record_answer, record_holding, the_question_for, RECORD_LINE,
        };
        let record = record_holding(&pem(&r1(0x11)), "code B");
        let (mut node, seen, whole) = node_playing(move |_, _| record_answer(record.clone())).await;
        node.token = Held::of(Some("alices-session".into()));
        node.stored_keys(AccountNumber::from_exact("alice").unwrap())
            .await
            .unwrap();
        let whole = whole.lock().unwrap().clone();
        let head = String::from_utf8_lossy(&whole[0]).to_ascii_lowercase();
        assert_eq!(
            (
                seen.lock().unwrap().clone(),
                head.contains("\r\nhost: auth-sig.psibase.localhost"),
                head.contains("authorization: bearer alices-session\r\n"),
                body_of(&whole[0]),
            ),
            (
                vec![RECORD_LINE.to_string()],
                true,
                true,
                the_question_for("alice"),
            )
        );
        // (The value as it came, not folded to one case: byte for byte.)
        assert_eq!(content_types_of(&whole[0]), ["application/x-pql"]);
    }

    /// THE TERMINAL'S ASKING AND READING OF AN ACCOUNT'S RECORD, HELD TO THE
    /// BYTES OF A RUNNING SERVICE: the `narrow` pair of each of the five
    /// cases of packages/system/AuthSig/test/vectors/record-pql.json, which
    /// the service's own test wrote. The terminal asks by a question
    /// prepared when it was built and reads by the types made with it:
    /// both are its own, not the library's reader (which prepares the
    /// question when it runs, and is held to the same pair by the library's
    /// own test). So, for each case:
    ///
    /// WHAT LEAVES THIS CLIENT for the account is the vector's request, byte
    /// for byte: the prepared question, and after it the account's number
    /// as a prepared request carries its one parameter.
    ///
    /// THE VECTOR'S ANSWER, PLAYED AS THE NODE'S, COMES OUT AS WHAT THE
    /// TERMINAL THEN SIGNS BY AND SAYS: for each key the record was written
    /// with, its claim names the hash written beside that key, all 32
    /// bytes, and the log says the place it stands at; for the account
    /// with no record a key is no record's, the log says so, and its claim
    /// names the code its type's default checker holds now.
    ///
    /// THE FAULT: another account asked about; what stands beside one key
    /// claimed for another (the last case holds another hash beside its
    /// owner key than beside its active key).
    #[tokio::test]
    async fn the_record_is_asked_and_read_as_the_running_service_was_asked_and_answered() {
        use crate::checker::tests::{
            bytes_of, hash, hex, r1, record_answer, the_account_of, the_vectors_cases, unhex,
        };
        use crate::checkers::tests::{table, the_standard_checkers, R1_HOLDS};
        // What the terminal makes of a key: the 32 bytes its claim names
        // (hex), and what its log says of where they were taken from.
        type Claimed = Result<(String, String), String>;
        let (mut posted, mut asked) = (Vec::new(), Vec::new());
        let (mut claimed, mut written): (Vec<Claimed>, Vec<Claimed>) = (Vec::new(), Vec::new());
        for case in &the_vectors_cases() {
            let (account, record) = (the_account_of(case), &case["record"]);
            let answer = unhex(case["narrow"]["answer"].as_str().unwrap());
            let (node, _, whole) = node_playing(move |_, _| record_answer(answer.clone())).await;
            let read = node
                .stored_keys(account)
                .await
                .map(|stored| {
                    crate::checker::ForClaim::new(stored, Ok(table(&the_standard_checkers())))
                })
                .map_err(|error| format!("{error:#}"));
            posted.push(hex(&body_of(&whole.lock().unwrap()[0])));
            asked.push(case["narrow"]["request"].as_str().unwrap().to_string());
            // The keys the record was written with, each with what was
            // written beside it and the place it stands at; where there is
            // no record, a key of nobody's.
            let beside = |place: &str, pair: &serde_json::Value| {
                (
                    unhex(pair["key"].as_str().unwrap()),
                    pair["checker"].as_str().unwrap().to_string(),
                    format!("the claim's checker for {account}: the one its record holds beside the {place} key"),
                )
            };
            let keys = match record.is_null() {
                true => vec![(
                    r1(0x11),
                    hex(&hash(R1_HOLDS)[..]),
                    format!("the claim's checker for {account}: no record holds this key"),
                )],
                false => {
                    let mut keys = vec![
                        beside("owner", &record["owner"]),
                        beside("active", &record["active"]),
                    ];
                    let priors = record["priorOwners"].as_array().unwrap();
                    keys.extend(priors.iter().map(|prior| beside("prior owner", prior)));
                    keys
                }
            };
            for (key, checker, words) in keys {
                claimed.push(match &read {
                    Ok(read) => read
                        .claim_checker(&key)
                        .map(|(checker, from)| {
                            (
                                hex(&bytes_of(&checker.claim(key.clone()))[..]),
                                from.to_string(),
                            )
                        })
                        .map_err(|error| format!("{error:#}")),
                    Err(why) => Err(why.clone()),
                });
                written.push(Ok((checker, words)));
            }
        }
        assert_eq!((posted.len(), posted), (5, asked));
        assert_eq!((claimed.len(), claimed), (11, written));
    }

    /// A NODE THAT TELLS ITS CALLERS APART answers nobody 401, and a
    /// sign-in is made by nobody: it is asked ONCE more, with a guest's
    /// token, and what it answers the guest is the record. A node that
    /// answers the guest 401 too is not asked a third time: the record
    /// could not be read.
    #[tokio::test]
    async fn a_node_that_answers_nobody_401_is_asked_once_more_as_a_guest_and_never_again() {
        use crate::checker::tests::{
            bytes_of, is_record_asked, made_up, pem, r1, record_answer, record_holding, RECORD_LINE,
        };
        const GUEST_LINE: &str = "POST /guest-login HTTP/1.1";
        fn guests_token() -> (&'static str, String, Vec<u8>) {
            (
                "200 OK",
                "Content-Type: application/json\r\n".to_string(),
                br#"{"access_token":"a-guests-token","token_type":"bearer"}"#.to_vec(),
            )
        }
        fn required() -> (&'static str, String, Vec<u8>) {
            (
                "401 Unauthorized",
                String::new(),
                b"sign-in required".to_vec(),
            )
        }
        let alice = AccountNumber::from_exact("alice").unwrap();
        let key = r1(0x11);
        let record = record_holding(&pem(&key), "code B");
        let (node, seen, whole) = node_playing(move |line, request| {
            let as_guest = String::from_utf8_lossy(request)
                .to_ascii_lowercase()
                .contains("authorization: bearer a-guests-token\r\n");
            match line {
                GUEST_LINE => guests_token(),
                _ if is_record_asked(line, request) && as_guest => record_answer(record.clone()),
                _ => required(),
            }
        })
        .await;
        // (The record alone is asked for here: no key checkers.)
        let none = Err("no key checkers were asked for".to_string());
        let names = node
            .stored_keys(alice)
            .await
            .and_then(|stored| crate::checker::ForClaim::new(stored, none).claim_checker(&key))
            .map(|(checker, _)| bytes_of(&checker.claim(key.clone())))
            .map_err(|error| format!("{error:#}"));
        assert_eq!(
            (names, seen.lock().unwrap().clone()),
            (
                Ok(made_up("code B")),
                vec![
                    RECORD_LINE.to_string(),
                    GUEST_LINE.to_string(),
                    RECORD_LINE.to_string()
                ]
            )
        );
        // The guest's asking is the same question, and says so in the same
        // words as nobody's (byte for byte, each once).
        let whole = whole.lock().unwrap().clone();
        assert_eq!(
            [content_types_of(&whole[0]), content_types_of(&whole[2])],
            [["application/x-pql"], ["application/x-pql"]]
        );
        // The guest is refused as nobody was.
        let (node, seen, _) = node_playing(|line, _| match line {
            GUEST_LINE => guests_token(),
            _ => required(),
        })
        .await;
        let refused = node
            .stored_keys(alice)
            .await
            .map(|_| "read")
            .map_err(|error| format!("{error:#}"));
        assert_eq!(
            (refused, seen.lock().unwrap().clone()),
            (
                Err("alice's keys could not be read from the network (401: sign-in required): nothing was signed".to_string()),
                vec![
                    RECORD_LINE.to_string(),
                    GUEST_LINE.to_string(),
                    RECORD_LINE.to_string()
                ]
            )
        );
    }

    /// THE NETWORK'S KEY CHECKERS ARE ASKED OF THE NODE with one request,
    /// where the head is asked for (transact's host), AS NOBODY: no token
    /// is sent, though this client has one. (A node answers the table to
    /// anybody; and a sign-in, which is made before there is a token, reads
    /// the same table a transaction does.) They are read as the node packs
    /// them.
    #[tokio::test]
    async fn the_checkers_are_asked_where_the_head_is_asked_in_one_request_and_as_nobody() {
        use crate::checkers::tests::{
            checkers_answer, table, the_standard_checkers, CHECKERS_LINE,
        };
        let (mut node, seen, whole) =
            node_playing(|_, _| checkers_answer(&the_standard_checkers())).await;
        node.token = Held::of(Some("alices-session".into()));
        let read = node.checkers().await;
        let whole = whole.lock().unwrap().clone();
        let head = String::from_utf8_lossy(&whole[0]).to_ascii_lowercase();
        assert_eq!(
            (
                read,
                seen.lock().unwrap().clone(),
                head.contains("\r\nhost: transact.psibase.localhost"),
                head.contains("authorization:"),
            ),
            (
                Ok(table(&the_standard_checkers())),
                vec![CHECKERS_LINE.to_string()],
                true,
                false,
            )
        );
    }

    /// THE CODE THE ACCOUNTS OF A TRANSACTION'S EVIDENCE HOLD IS ASKED OF
    /// SETCODE (gofractally/psibase#3275), with ONE request for all of
    /// them, at `setcode`'s own host, as the signed-in user: the hash and
    /// the kind of each account's code, and no flag; and what it answers is
    /// what is read. THE FAULT: the rows' flags asked for with them.
    #[tokio::test]
    async fn the_code_of_the_evidences_accounts_is_asked_of_setcode_in_one_request() {
        use crate::checker::tests::{code_answer, code_row, A_HASH, CODE_LINE};
        use crate::checker::EvidenceCode;
        let asked = EvidenceCode::accounts(
            ["shop", "shop+255"]
                .into_iter()
                .map(|name| psibase::AccountNumber::from_exact(name).unwrap()),
        )
        .unwrap();
        let answer = code_answer(&[code_row(A_HASH, 0), serde_json::Value::Null]);
        let says = answer.clone();
        let (mut node, seen, whole) = node_playing(move |_, _| {
            (
                "200 OK",
                "Content-Type: application/json\r\n".to_string(),
                says.clone(),
            )
        })
        .await;
        node.token = Held::of(Some("alices-session".into()));
        let read = node.evidence_code(&asked).await;
        let whole = whole.lock().unwrap().clone();
        let head = String::from_utf8_lossy(&whole[0]).to_ascii_lowercase();
        assert_eq!(
            (
                read,
                seen.lock().unwrap().clone(),
                head.contains("\r\nhost: setcode.psibase.localhost"),
                head.contains("content-type: application/graphql\r\n"),
                head.contains("authorization: bearer alices-session\r\n"),
                String::from_utf8_lossy(&body_of(&whole[0])).to_string(),
            ),
            (
                EvidenceCode::read(&asked, &answer),
                vec![CODE_LINE.to_string()],
                true,
                true,
                true,
                r#"query { a0: code(account: "shop") { codeHash vmType } a1: code(account: "shop+255") { codeHash vmType } }"#.to_string(),
            )
        );
    }

    /// NO EVIDENCE, NO REQUEST: for no account the node is asked nothing.
    /// THE FAULT: setcode asked at every signing (a transaction that
    /// carries no evidence would then wait on a service it has no use for,
    /// and make a request more than it made before).
    #[tokio::test]
    async fn for_no_account_of_evidence_the_node_is_asked_nothing() {
        let (node, seen, _) = node_serving("200 OK", "", r#"{"data":{}}"#).await;
        let read = node.evidence_code(&[]).await;
        assert_eq!(
            (read, seen.lock().unwrap().clone()),
            (
                crate::checker::EvidenceCode::default(),
                Vec::<String>::new()
            )
        );
    }

    /// A NODE THAT DOES NOT ANSWER FOR THE CODE is why for every account,
    /// in the node's words, and it is asked ONCE. THE FAULT: its refusal
    /// read as an answer (the accounts would be said to have no code, which
    /// nobody knows), or asked again.
    #[tokio::test]
    async fn where_setcode_does_not_answer_that_is_said_of_every_account_and_it_is_asked_once() {
        use crate::checker::tests::CODE_LINE;
        use crate::checker::EvidenceCode;
        let (node, seen, _) =
            node_serving("500 Internal Server Error", "", "service unavailable").await;
        let asked = EvidenceCode::accounts(
            ["shop", "mall"]
                .into_iter()
                .map(|name| psibase::AccountNumber::from_exact(name).unwrap()),
        )
        .unwrap();
        let read = node.evidence_code(&asked).await;
        assert_eq!(
            (read, seen.lock().unwrap().clone()),
            (
                EvidenceCode::unread(
                    &asked,
                    "setcode: query refused (500 Internal Server Error): service unavailable"
                ),
                vec![CODE_LINE.to_string()]
            )
        );
    }

    /// WHAT A SIGNER READS FOR ITS KEY'S CLAIM IS ASKED OF THE NODE ANEW
    /// FOR EVERY SIGNING: the account's keys, then the network's key
    /// checkers, one request each, and nothing of an earlier answer is
    /// kept. Here the code of the key type's checker account is replaced
    /// between two signings for an account that has no record: the second
    /// claim names the new code.
    #[tokio::test]
    async fn what_a_signer_reads_for_its_claim_is_asked_of_the_node_anew_for_every_signing() {
        use crate::checker::tests::{
            bytes_of, hash, is_record_asked, r1, record_answer, NO_RECORD, RECORD_LINE,
        };
        use crate::checkers::tests::{checkers_answer, holds, CHECKERS_LINE, P384_HOLDS, R1_HOLDS};
        let alice = AccountNumber::from_exact("alice").unwrap();
        let key = r1(0x11);
        let asked = std::sync::atomic::AtomicUsize::new(0);
        let (node, seen, _) = node_playing(move |line, request| match line {
            CHECKERS_LINE => {
                let at = asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                checkers_answer(&[holds(psibase::VERIFY_R1, [R1_HOLDS, P384_HOLDS][at.min(1)])])
            }
            _ if is_record_asked(line, request) => record_answer(NO_RECORD.to_vec()),
            _ => ("404 Not Found", String::new(), Vec::new()),
        })
        .await;
        let mut named = Vec::new();
        for _ in 0..2 {
            let read = node.for_claim(alice).await.unwrap();
            let (checker, _) = read.claim_checker(&key).unwrap();
            named.push(bytes_of(&checker.claim(key.clone())));
        }
        assert_eq!(
            (named, seen.lock().unwrap().clone()),
            (
                vec![hash(R1_HOLDS), hash(P384_HOLDS)],
                vec![
                    RECORD_LINE.to_string(),
                    CHECKERS_LINE.to_string(),
                    RECORD_LINE.to_string(),
                    CHECKERS_LINE.to_string()
                ]
            )
        );
    }

    /// A NODE THAT GIVES NO KEY CHECKERS (one of before the change knows no
    /// such path): that is no error of the reading. Why there are none is
    /// kept, in the node's words, with the account's keys, and is the
    /// refusal of the claim of a key no record holds.
    #[tokio::test]
    async fn why_a_node_gave_no_checkers_is_kept_and_refuses_the_claim_of_a_key_no_record_holds() {
        use crate::checker::tests::{is_record_asked, r1, record_answer, NO_RECORD, RECORD_LINE};
        use crate::checkers::tests::{no_such_path, CHECKERS_LINE, NO_SUCH_PATH};
        let alice = AccountNumber::from_exact("alice").unwrap();
        let (node, seen, _) = node_playing(move |line, request| match line {
            CHECKERS_LINE => no_such_path(),
            _ if is_record_asked(line, request) => record_answer(NO_RECORD.to_vec()),
            _ => ("404 Not Found", String::new(), Vec::new()),
        })
        .await;
        let read = node.for_claim(alice).await.unwrap();
        let refused = match read.claim_checker(&r1(0x11)) {
            Ok(_) => "a claim was made".to_string(),
            Err(error) => format!("{error:#}"),
        };
        assert_eq!(
            (refused, seen.lock().unwrap().clone()),
            (
                format!("{NO_SUCH_PATH}: nothing was signed"),
                vec![RECORD_LINE.to_string(), CHECKERS_LINE.to_string()]
            )
        );
    }

    /// A NODE THAT IS NOT REACHED gives no key checkers either, and that is
    /// said as that: it is not read as a network that has no key checker.
    #[tokio::test]
    async fn a_node_that_is_not_reached_is_said_to_give_no_checkers() {
        // (Nothing listens at that port.)
        let gone = Node::new("http://psibase.localhost:1/", None, None, false).unwrap();
        let said = match gone.checkers().await {
            Ok(_) => "it gave a table".to_string(),
            Err(why) => why,
        };
        assert!(
            said.starts_with("the node's /common/checkers does not give the network's key checkers (it was not reached: "),
            "{said}"
        );
    }

    /// A node that answers every request with `reply`, byte for byte (a
    /// whole HTTP reply): for what a text of header lines cannot hold.
    async fn node_answering_bytes(reply: Vec<u8>) -> Node {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    return;
                };
                // (A GET: its head is the whole of it.)
                let mut request = Vec::new();
                let mut buffer = [0u8; 4096];
                while !request.windows(4).any(|end| end == b"\r\n\r\n") {
                    let n = socket.read(&mut buffer).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    request.extend_from_slice(&buffer[..n]);
                }
                let _ = socket.write_all(&reply).await;
                let _ = socket.shutdown().await;
            }
        });
        Node::new(
            &format!("http://psibase.localhost:{port}/"),
            None,
            None,
            false,
        )
        .unwrap()
    }

    /// THE CONTENT TYPE IS READ AS IT CAME, whatever its bytes: BYTE FOR
    /// BYTE, each byte one character, as a browser's fetch reads a header
    /// (so the two hosts say the same of the same reply). A byte that is
    /// not ASCII in a parameter leaves a list a list (its media type is
    /// bytes all the same), and a content type that is not bytes is quoted
    /// with every byte as its character (0xff: U+00FF). THE FAULT: a header
    /// that is not ASCII text read as no header at all (`no content type`),
    /// so that this host says "no list" where another host hands the list
    /// on; or its bytes read as UTF-8, a byte that is none shown by the
    /// mark for one (another text than the browser's host quotes).
    #[tokio::test]
    async fn a_content_type_with_a_byte_that_is_not_ascii_is_read_as_it_came() {
        use crate::checkers::tests::the_standard_checkers;
        let list = psio::to_pssz(&the_standard_checkers().to_vec());
        let reply = |content_type: &[u8]| {
            let rest = format!(
                "\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                list.len()
            );
            [
                b"HTTP/1.1 200 OK\r\nContent-Type: ".as_slice(),
                content_type,
                rest.as_bytes(),
                list.as_slice(),
            ]
            .concat()
        };
        let bytes = node_answering_bytes(reply(b"application/octet-stream; x=\xff")).await;
        let page = node_answering_bytes(reply(b"text/html; x=\xff")).await;
        assert_eq!(
            [
                bytes.checkers_asked().await.map_err(|none| none.to_a_plugin()),
                page.checkers_asked().await.map_err(|none| none.to_a_plugin()),
            ],
            [
                Ok(list.clone()),
                Err("the node did not say which code checks a key: its answer is not bytes (text/html; x=\u{ff})".to_string()),
            ]
        );
    }

    /// A node that does not give the packed head (an older node answers
    /// JSON there) signs nobody in, and nothing is signed for it: there is
    /// no pair to count a budget in, and none is guessed.
    #[tokio::test]
    async fn a_node_that_gives_no_signing_head_signs_nobody_in_and_nothing_is_signed() {
        let user = AccountNumber::from_exact("alice").unwrap();
        let (node, seen, _) = node_playing(|line, _| match line {
            HEAD_LINE => (
                "200 OK",
                "Content-Type: application/json\r\n".to_string(),
                br#"{"refBlockIndex":3,"refBlockSuffix":7,"blockNum":387,"time":"2027-01-15T08:00:00Z"}"#.to_vec(),
            ),
            _ => ("200 OK", String::new(), br#"{"access_token":"t0ken"}"#.to_vec()),
        })
        .await;
        let mut signed = 0;
        let attempt = node
            .login(user, |_, _, _| {
                signed += 1;
                Ok(vec![1])
            })
            .await;
        // Refused in the library's words for such a reply; nothing was
        // signed; and the node was asked nothing after the head.
        let refused = match &attempt {
            Ok(token) => format!("signed in, with the token {token}"),
            Err(error) => format!("{error:#}"),
        };
        assert_eq!(
            (
                refused.contains(
                    "the node's /common/tapos/head does not give the head a signer needs (its reply is application/json"
                ),
                signed,
                seen.lock().unwrap().clone()
            ),
            (true, 0, vec![HEAD_LINE.to_string()]),
            "{refused}"
        );
    }

    /// The head is asked for with one request and read as the node packs
    /// it. A chain that has no block yet has none (the node's 404): said
    /// as that, with the node's words. Any other failure is the library's
    /// own account of the reply.
    #[tokio::test]
    async fn the_head_is_one_request_and_a_chain_with_no_block_yet_is_said_to_have_none() {
        let (node, seen) = node_with_a_head_answering("404 Not Found", "").await;
        let head = node.signing_head().await.unwrap();
        assert_eq!(
            (head, seen.lock().unwrap().clone()),
            (a_signing_head(), vec![HEAD_LINE.to_string()])
        );
        let (node, _) = node_answering("404 Not Found", "The chain has no block yet\n").await;
        assert_eq!(
            format!("{:#}", node.signing_head().await.unwrap_err()),
            "the network has no block yet: there is nothing to sign for (the node: The chain has no block yet)"
        );
        let (node, _) = node_answering("500 Internal Server Error", "service unavailable").await;
        assert_eq!(
            format!("{:#}", node.signing_head().await.unwrap_err()),
            "Failed to read the head to sign for: the node's /common/tapos/head does not give the head a signer needs (HTTP 500: service unavailable)"
        );
    }

    #[tokio::test]
    async fn a_500_that_is_not_json_is_a_refusal_in_the_nodes_words() {
        let (node, _) =
            node_answering("500 Internal Server Error", "transaction has expired").await;
        match node.push(vec![1, 2, 3], None).await.unwrap() {
            PushAnswer::Refused(refusal) => {
                assert_eq!(
                    (
                        refusal.words().as_str(),
                        refusal.step(),
                        refusal.trx_id.len()
                    ),
                    ("transaction has expired", None, 0)
                );
            }
            _ => panic!("a 500 with the node's words is a refusal"),
        }
    }

    #[tokio::test]
    async fn a_500_that_is_json_of_another_form_or_empty_is_an_error_saying_so() {
        for body in ["{}", ""] {
            let (node, _) = node_answering("500 Internal Server Error", body).await;
            let error = match node.push(vec![1, 2, 3], None).await {
                Err(error) => format!("{error:#}"),
                Ok(_) => panic!("what cannot be read is not a refusal that can be relied on"),
            };
            assert!(error.contains("its answer could not be read"), "{error}");
        }
    }

    #[tokio::test]
    async fn a_wait_the_node_ended_itself_is_an_error_in_its_words_and_is_not_pushed_again() {
        let (node, seen) = node_answering(
            "503 Service Unavailable",
            r#"{"outcome":"lost","error":"block 70 was not published"}"#,
        )
        .await;
        let error = match node.push(vec![1, 2, 3], None).await {
            Err(error) => format!("{error:#}"),
            Ok(_) => panic!("a 503 is an error"),
        };
        assert!(
            error.contains("was not published") && !error.contains("refused"),
            "{error}"
        );
        assert_eq!(seen.lock().unwrap().len(), 1);
    }

    /// Where a test's redirect leads: to a listener that is not the node
    /// the client was made for (another port), or to another path of the
    /// very host that was asked.
    enum Leads {
        Elsewhere,
        ToTheSameHost,
    }

    /// The requests a test's listener kept (each whole, as it got it), as
    /// what LEFT for `place`: the request's line, and whether a header
    /// called `Authorization` was among its header NAMES. No value is read.
    fn left_for(place: &'static str, requests: &[Vec<u8>]) -> Vec<(&'static str, String, bool)> {
        requests
            .iter()
            .map(|request| {
                let head = String::from_utf8_lossy(request).to_string();
                let mut lines = head.split("\r\n");
                let line = lines.next().unwrap_or_default().to_string();
                let carried = lines
                    .take_while(|line| !line.is_empty())
                    .filter_map(|line| line.split_once(':'))
                    .any(|(name, _)| name.eq_ignore_ascii_case("authorization"));
                (place, line, carried)
            })
            .collect()
    }

    /// A NODE THAT ANSWERS A REDIRECT, for a client that holds a session's
    /// token: whatever it is asked, it answers `status` with a `Location`
    /// that leads where `leads` says, to `/taken` at a listener that is not
    /// the node, or to `/moved` at the host that was asked. Whatever is
    /// asked where the redirect leads is answered 200 with a wasm module's
    /// first bytes, as a site answers an app's file.
    ///
    /// With the client: EVERY REQUEST THAT LEFT, when asked ([`left_for`]):
    /// those the node got, then those the other listener got.
    async fn node_redirecting(
        status: &'static str,
        leads: Leads,
    ) -> (Node, impl Fn() -> Vec<(&'static str, String, bool)>) {
        let (elsewhere, _, taken) =
            node_playing(|_, _| ("200 OK", String::new(), b"\0asm elsewhere".to_vec())).await;
        let location = match leads {
            Leads::Elsewhere => format!(
                "http://127.0.0.1:{}/taken",
                elsewhere.api.port().expect("a test's listener has a port")
            ),
            Leads::ToTheSameHost => "/moved".to_string(),
        };
        let (mut node, _, asked) = node_playing(move |line, _| match line.contains(" /moved ") {
            true => ("200 OK", String::new(), b"\0asm moved".to_vec()),
            false => (status, format!("Location: {location}\r\n"), Vec::new()),
        })
        .await;
        node.token = Held::of(Some("the-session".into()));
        let left = move || {
            let mut left = left_for("the node", &asked.lock().unwrap());
            left.extend(left_for("elsewhere", &taken.lock().unwrap()));
            left
        };
        (node, left)
    }

    /// A REDIRECT ANSWERED FOR AN APP'S FILE IS NOT FOLLOWED
    /// (gofractally/psibase#3457). The request carries the session's
    /// token, and who answers it first is the asked account's own server,
    /// which may answer a `Location`. The request ends there: its error's
    /// own words (what the whole of it, `{:#}`, ends with) name the host
    /// that answered the redirect, and NOTHING LEFT BUT THE ONE REQUEST
    /// THAT WAS ASKED, to the node: none for a listener that is not the
    /// node, and none for another path of the same host.
    ///
    /// THE FAULT: the client made with no word on redirects. Then a second
    /// request leaves for where the `Location` says, to the same host WITH
    /// the request's `Authorization` header, and what is answered THERE is
    /// handed on as the app's file.
    #[tokio::test]
    async fn a_redirect_answered_for_an_apps_file_is_refused_and_no_request_follows_it() {
        let mut met = Vec::new();
        for leads in [Leads::Elsewhere, Leads::ToTheSameHost] {
            let (node, left) = node_redirecting("302 Found", leads).await;
            let said = match node.fetch_if_changed("shop", "/cli/cli.wasm", None).await {
                Ok(file) => format!(
                    "handed on as the file: {:?}",
                    file.map(|(bytes, _)| String::from_utf8_lossy(&bytes).to_string())
                ),
                Err(error) => error.root_cause().to_string(),
            };
            met.push((said, left()));
        }
        let refused = "shop.psibase.localhost redirected: a redirect is not followed".to_string();
        let asked = vec![("the node", "GET /cli/cli.wasm HTTP/1.1".to_string(), true)];
        assert_eq!(met, [(refused.clone(), asked.clone()), (refused, asked)]);
    }

    /// THE SAME FOR A QUERY (a plugin's compiled query, posted to the
    /// service's `/pql` with the session's token), answered as the node
    /// itself redirects a host (307, which keeps the method and the body):
    /// refused in the same words, and nothing left but the one request to
    /// the node.
    ///
    /// THE FAULT: the client made with no word on redirects. Then the
    /// query is posted again where the `Location` says, and what is
    /// answered THERE is handed to the plugin as the service's answer.
    #[tokio::test]
    async fn a_redirect_answered_for_a_query_is_refused_and_no_request_follows_it() {
        use psibase_client_plugin::host;
        let mut met = Vec::new();
        for leads in [Leads::Elsewhere, Leads::ToTheSameHost] {
            let (node, left) = node_redirecting("307 Temporary Redirect", leads).await;
            let said = match node.read("shop", host::PQL, vec![0xff, 0x00]).await {
                Ok(answer) => format!(
                    "handed on as the answer: {:?}",
                    String::from_utf8_lossy(&answer.body)
                ),
                Err(error) => error.root_cause().to_string(),
            };
            met.push((said, left()));
        }
        let refused = "shop.psibase.localhost redirected: a redirect is not followed".to_string();
        let asked = vec![("the node", "POST /pql HTTP/1.1".to_string(), true)];
        assert_eq!(met, [(refused.clone(), asked.clone()), (refused, asked)]);
    }
}

#[cfg(test)]
mod login_tests {
    use super::*;

    #[test]
    fn a_refusal_of_the_login_says_which_it_is() {
        assert_eq!(refusal("Login failed"), Refusal::NotTheKey);
        assert_eq!(refusal(r#"{"message":"Login failed"}"#), Refusal::NotTheKey);
        assert_eq!(refusal("Login already used"), Refusal::AlreadyUsed);
        for other in [
            "",
            "Login expired",
            "service unavailable",
            "<html>502</html>",
        ] {
            assert_eq!(refusal(other), Refusal::Other, "{other:?}");
        }
    }

    #[test]
    fn two_logins_of_one_account_made_in_the_same_second_are_not_the_same_bytes() {
        use chrono::TimeZone;
        let user = AccountNumber::from_exact("alice").unwrap();
        let second = chrono::Utc.timestamp_opt(1_800_000_000, 0).unwrap();
        let at = |ms: i64| {
            login_transaction(
                user,
                "net.example",
                second + chrono::Duration::milliseconds(ms),
            )
            .unwrap()
        };
        let (first, later) = (at(3), at(4));
        assert_eq!(
            psio::to_pssz(&first.tapos.expiration),
            psio::to_pssz(&later.tapos.expiration),
            "the same second"
        );
        // The header is the same 13 bytes: what differs is the action's own
        // number, the nanoseconds of the second each was made in.
        let said = |login: &Transaction| {
            psio::from_pssz::<(String, u32)>(&login.actions[0].rawData).unwrap()
        };
        assert_eq!(
            (
                psio::to_pssz(&first.tapos) == psio::to_pssz(&later.tapos),
                said(&first),
                said(&later)
            ),
            (
                true,
                ("net.example".to_string(), 3_000_000),
                ("net.example".to_string(), 4_000_000)
            )
        );
        assert_ne!(psio::to_pssz(&first), psio::to_pssz(&later));
        // Made at the same instant it is the same login: what was signed is what is sent.
        assert_eq!(psio::to_pssz(&at(3)), psio::to_pssz(&first));
        // It is never broadcast and names no block; its budget is stated when it is signed.
        assert_eq!(first.tapos.flags, Tapos::DO_NOT_BROADCAST_FLAG);
        assert_eq!((first.tapos.refBlockIndex, first.tapos.claimBudget), (0, 0));
    }
}

/// The node's sign that a token was passed over
/// (gofractally/psibase#3440).
#[cfg(test)]
mod passed_over_tests {
    use super::*;

    /// The sign as the node writes it (packages/local/XHttp,
    /// `passedOverValue`).
    const SIGN: &str = "Bearer error=\"invalid_token\"";

    /// THE SIGN IS READ AS ONE MEMBER OF THE LIST OF CHALLENGES, the
    /// members parted by the commas that stand outside quoted strings, as
    /// the browser's host reads it (the lines of the Supervisor's
    /// `passed-over.test.ts`): each line is a value of the header an
    /// answer may carry, and whether it holds the sign. THE FAULT: the
    /// whole value compared with the sign, which misses it beside another
    /// challenge; the list cut at every comma, or an escaped quote taken
    /// for the end of its string, which takes the sign's words out of
    /// another challenge's quoted string; the scheme compared by its case.
    #[test]
    fn the_sign_is_one_member_of_the_challenges_and_nothing_inside_a_quoted_string() {
        let lines = [
            // The sign, alone and as one member of the list
            (SIGN.to_string(), true),
            (format!("Basic realm=\"up\", {SIGN}"), true),
            (format!("Bearer realm=\"psibase\", {SIGN}"), true),
            (format!("{SIGN}, Basic realm=\"up\""), true),
            ("bearer error=\"invalid_token\"".to_string(), true),
            ("BEARER   error=\"invalid_token\"".to_string(), true),
            (format!(" Basic realm=\"a, b\" ,\t{SIGN}\t "), true),
            (format!("Basic realm=\"a \\\" b\", {SIGN}"), true),
            // Not it
            (String::new(), false),
            ("Bearer realm=\"psibase\"".to_string(), false),
            ("Bearer error=\"insufficient_scope\"".to_string(), false),
            ("Basic error=\"invalid_token\"".to_string(), false),
            ("NotBearer error=\"invalid_token\"".to_string(), false),
            ("error=\"invalid_token\"".to_string(), false),
            ("Bearer error=\"invalid_token\" x".to_string(), false),
            ("Bearer error=invalid_token".to_string(), false),
            (
                "Basic realm=\"up, Bearer error=\"invalid_token\"".to_string(),
                false,
            ),
            (
                "Basic realm=\"a \\\", Bearer error=\"invalid_token\"".to_string(),
                false,
            ),
        ];
        let read = lines.clone().map(|(challenges, _)| {
            let says = says_passed_over(&challenges);
            (challenges, says)
        });
        assert_eq!(read, lines);
    }

    /// ONLY AN ADDRESS OF THE NETWORK AS THIS CLIENT REACHES IT is one
    /// whose answer is read for the sign: the node's scheme and port, and
    /// the root's host or a service's under it. THE FAULT: a host that
    /// only ends as the root does, another port under the same name, or
    /// another scheme, taken for the network's own.
    #[test]
    fn only_an_address_of_the_network_as_this_client_reaches_it_is_the_networks_own() {
        let node = Node::new("http://psibase.localhost:8080/", None, None, false).unwrap();
        let lines = [
            ("http://shop.psibase.localhost:8080/graphql", true),
            ("http://psibase.localhost:8080/common/checkers", true),
            ("http://outside.localhost:8080/elsewhere", false),
            ("http://notpsibase.localhost:8080/graphql", false),
            ("http://psibase.localhost.example:8080/graphql", false),
            ("http://shop.psibase.localhost:8081/graphql", false),
            ("https://shop.psibase.localhost:8080/graphql", false),
        ];
        let read = lines.map(|(address, _)| {
            let url = Url::parse(address).unwrap();
            (address, node.is_of_the_network(&url))
        });
        assert_eq!(read, lines);
    }

    /// The sign as a header line of an answer; and after a challenge a
    /// server in front wrote first, in a header of its own.
    const ONE: &str = "WWW-Authenticate: Bearer error=\"invalid_token\"\r\n";
    const TWO: &str =
        "WWW-Authenticate: Basic realm=\"up\"\r\nWWW-Authenticate: Bearer error=\"invalid_token\"\r\n";

    /// THE SIGN ON AN ANSWER OF A HOST OUTSIDE THE NETWORK IS NOT THE
    /// NODE'S, held where the sign is read ([`Node::passed_over`]). One
    /// listener answers whatever it is asked 401 with the sign's words
    /// (every name under `localhost` is this machine), and this node's
    /// own client asks it under two hosts: a service's, and one outside
    /// the network. No request of the product reaches the second: the
    /// client follows no redirect (gofractally/psibase#3457) and every
    /// address it asks is the network's ([`Node::url`]), so the test asks
    /// it itself. Each line: the host, whether its answer carries the
    /// sign's words, and whether this node reads them as its sign. The
    /// two answers carry the same words; only the one of the network's
    /// own host says that the token was passed over. THE FAULT: the sign
    /// read on an answer whatever its address: a server outside the
    /// network ends a person's session at this terminal and has her key
    /// sign a sign-in, by whatever road hands its answer on.
    #[tokio::test]
    async fn the_sign_on_an_answer_of_a_host_outside_the_network_is_not_the_nodes() {
        let serves = |_: &str, _: &[u8]| {
            (
                "401 Unauthorized",
                ONE.to_string(),
                b"sign in again".to_vec(),
            )
        };
        let (node, _, _) = tests::node_playing(serves).await;
        let port = node.api.port().expect("a test's listener has a port");
        let mut read = Vec::new();
        for host in ["shop.psibase.localhost", "outside.localhost"] {
            let reply = node
                .client
                .get(format!("http://{host}:{port}/graphql"))
                .send()
                .await
                .unwrap();
            let carries = reply
                .headers()
                .get(PASSED_OVER_HEADER)
                .and_then(|challenges| challenges.to_str().ok())
                .is_some_and(says_passed_over);
            read.push((host, carries, node.passed_over(&reply)));
        }
        assert_eq!(
            read,
            [
                ("shop.psibase.localhost", true, true),
                ("outside.localhost", true, false)
            ]
        );
    }

    /// WHAT AN ANSWER IS, for a query and for an app's file, BY ITS
    /// STATUS, THE NODE'S SIGN, WHETHER THE REQUEST CARRIED A TOKEN, AND
    /// WHETHER ANYBODY IS SIGNED IN. Each line: the query's outcome (its
    /// sentence, and whether it is the sign-in's) and the file's (its
    /// sentence, whether it is the sign-in's, and whether it is "no
    /// answer about the file").
    ///
    /// A TOKEN SENT, SOMEBODY SIGNED IN. Without the sign a 401 and a 403
    /// are refusals like any other and not the sign-in's; for a file they
    /// are no answer about the file, as a 500 is, and a 404 is one. With
    /// the sign every status is the sign-in's: a refusal keeps its own
    /// sentence, and the 200 of a node that serves everybody is no answer
    /// and reads that the network no longer takes the sign-in. The sign
    /// is found in whichever header of its name the answer has. NO TOKEN
    /// SENT: a 401 is the sign-in's, a 403 is not. NOBODY SIGNED IN: the
    /// 200 with the sign is the answer, and the file is given; a 401 with
    /// the sign is the sign-in's as for anybody.
    ///
    /// THE FAULT: a status read as the sign-in's where a token went; the
    /// sign read on a refusal alone, so that nobody's answer is handed to
    /// a person; only the first header of the name read; a 401 to a
    /// request with no token read as the answerer's word, or a 403 as the
    /// sign-in's; a guest kept from the answer made for nobody; a site's
    /// own refusal of a file read as "there is none"; a refusal told in
    /// the sign-in's sentence.
    #[tokio::test]
    async fn what_an_answer_is_by_its_status_the_sign_the_token_sent_and_who_is_signed_in() {
        let (sent, none) = (Some("the-session"), None);
        let mut found = Vec::new();
        for (name, token, nobody, status, head) in [
            ("401", sent, false, "401 Unauthorized", ""),
            ("403", sent, false, "403 Forbidden", ""),
            ("404", sent, false, "404 Not Found", ""),
            ("500", sent, false, "500 Internal Server Error", ""),
            ("200", sent, false, "200 OK", ""),
            ("401, the sign", sent, false, "401 Unauthorized", ONE),
            ("404, the sign", sent, false, "404 Not Found", ONE),
            ("200, the sign", sent, false, "200 OK", ONE),
            ("200, the sign second", sent, false, "200 OK", TWO),
            ("401, no token", none, false, "401 Unauthorized", ""),
            ("403, no token", none, false, "403 Forbidden", ""),
            ("401, the sign, nobody", sent, true, "401 Unauthorized", ONE),
            ("200, the sign, nobody", sent, true, "200 OK", ONE),
        ] {
            let serves = move |_: &str, _: &[u8]| (status, head.to_string(), b"not yours".to_vec());
            let (mut node, _, _) = tests::node_playing(serves).await;
            node.token = Held::of(token.map(str::to_string));
            let node = node.asked_by_nobody(nobody);
            let query = match node
                .send_query("shop", "application/octet-stream", vec![1])
                .await
            {
                Ok(_) => ("answered".to_string(), None),
                Err(error) => (
                    error.to_string(),
                    error
                        .downcast_ref::<QueryRefused>()
                        .map(QueryRefused::of_the_sign_in),
                ),
            };
            let file = match node.fetch_if_changed("shop", "/cli/cli.wasm", None).await {
                Ok(_) => ("given".to_string(), None),
                Err(error) => (
                    error.to_string(),
                    error.downcast_ref::<FileRefused>().map(|refused| {
                        (refused.of_the_sign_in(), no_answer_about_the_file(&error))
                    }),
                ),
            };
            found.push((name, query, file));
        }
        // A refusal, in its own sentence: whether it is the sign-in's,
        // and whether, for a file, it is no answer about the file.
        let refused = |name, status: &str, sign_ins: bool, not_now: bool| {
            (
                name,
                (
                    format!("shop: query refused ({status}): not yours"),
                    Some(sign_ins),
                ),
                (
                    format!("shop/cli/cli.wasm: {status}"),
                    Some((sign_ins, not_now)),
                ),
            )
        };
        // A success made for nobody, where somebody is signed in.
        let nobodys = |name| {
            (
                name,
                (
                    "shop: the network no longer takes this sign-in".to_string(),
                    Some(true),
                ),
                (
                    "shop/cli/cli.wasm: the network no longer takes this sign-in".to_string(),
                    Some((true, true)),
                ),
            )
        };
        let theirs = |name| {
            (
                name,
                ("answered".to_string(), None),
                ("given".to_string(), None),
            )
        };
        assert_eq!(
            found,
            [
                refused("401", "401 Unauthorized", false, true),
                refused("403", "403 Forbidden", false, true),
                refused("404", "404 Not Found", false, false),
                refused("500", "500 Internal Server Error", false, true),
                theirs("200"),
                refused("401, the sign", "401 Unauthorized", true, true),
                refused("404, the sign", "404 Not Found", true, true),
                nobodys("200, the sign"),
                nobodys("200, the sign second"),
                refused("401, no token", "401 Unauthorized", true, true),
                refused("403, no token", "403 Forbidden", false, true),
                refused("401, the sign, nobody", "401 Unauthorized", true, true),
                theirs("200, the sign, nobody")
            ]
        );
    }

    /// A 404 AT THE TEXT DOOR THAT SAYS THE SIGN-IN IS NOT TAKEN IS NO
    /// WORD ON THE DOOR. A service publishes a pql schema, and a text
    /// that schema does not have goes to its `/graphql`. Answered 404 of
    /// the answerer's own, there is no text door: the refusal is this
    /// host's, in the compiler's words, and the read is answered here.
    /// Answered 404 WITH THE NODE'S SIGN, the read is the sign-in's, as
    /// on any other status; and a 500 is the service's refusal. THE
    /// FAULT: the sign-in's road not taken because the status was 404, a
    /// person reading "does not meet the service's schema" under a
    /// sign-in that ended; every refusal at the text door read as "there
    /// is no text door".
    #[tokio::test]
    async fn a_404_at_the_text_door_with_the_sign_is_the_sign_ins_and_no_word_on_the_door() {
        use crate::pql::tests::schema_of_root;
        use psibase_client_plugin::host;
        let mut found = Vec::new();
        for (name, status, head) in [
            ("404", "404 Not Found", ""),
            ("404, the sign", "404 Not Found", ONE),
            ("500", "500 Internal Server Error", ""),
        ] {
            let serves = move |line: &str, _: &[u8]| match line {
                "GET /pql-schema HTTP/1.1" => ("200 OK", String::new(), schema_of_root()),
                _ => (status, head.to_string(), b"not here".to_vec()),
            };
            let (mut node, _, _) = tests::node_playing(serves).await;
            node.token = Held::of(Some("the-session".into()));
            let read = match node
                .read("forum", host::GRAPHQL, b"{ nothing }".to_vec())
                .await
            {
                Ok(_) => Ok("answered here"),
                Err(error) => Err(error
                    .downcast_ref::<QueryRefused>()
                    .map(|refused| (refused.status.as_u16(), refused.of_the_sign_in()))),
            };
            found.push((name, read));
        }
        assert_eq!(
            found,
            [
                ("404", Ok("answered here")),
                ("404, the sign", Err(Some((404, true)))),
                ("500", Err(Some((500, false))))
            ]
        );
    }
}
