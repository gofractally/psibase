use crate::refusal::PushRefusal;
use crate::{
    check_inclusion_proof, get_block_num, inclusion_proof_block, key_claim, next_sequence,
    next_sequence_at_height,
    services::{auth_sig, packages, transact},
    transaction_id, AccountNumber, Action, ActionFormatter, AnyPrivateKey, CheckedKey, Checkers,
    Checksum256, Claim, ClaimHashes, InclusionProof, SchemaFetcher, ServiceSchema,
    SignedTransaction, SigningHead, SignsFor, StoredKeys, StoredKeysQuery, Tapos, Transaction,
    TransactionTrace,
};
use anyhow::Context;
use async_trait::async_trait;
use custom_error::custom_error;

use indicatif::ProgressBar;
use reqwest::Url;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::io::Write;
use std::str::FromStr;

custom_error! { Error
    Message{message:String}                         = "{message}",
    // The node answered, and its answer refuses WHAT WAS SENT ([`node_refused`])
    Refused{message:String}                         = "{message}",
    // A trace's error; of a push, only where it refuses what was sent
    ExecutionFailed{message:String}    = "{message}",
    UnknownTraceFormat = "Unknown trace format",
    NoDomain = "Virtual hosting requires a URL with a domain name",
    GraphQLError{message: String} = "{message}",
    GraphQLWrongResponse = "Missing field `data` in graphql response",
    MissingContentType = "HTTP response has no Content-Type",
    WrongContentType{ty:String} = "HTTP response has unexpected Content-Type: {ty}",
}

/// The words of a node's answer to a request that failed: `text` of the
/// refusal when the body is one (doc/consensus/host-api.md, section 16:
/// what a node answers a failed run of a service with), otherwise the body
/// as it is.
pub fn refusal_words(body: &str) -> String {
    match serde_json::from_str::<PushRefusal>(body) {
        Ok(refusal) => refusal.text,
        Err(_) => body.to_string(),
    }
}

pub async fn as_text(builder: reqwest::RequestBuilder) -> Result<String, anyhow::Error> {
    let response = builder.send().await?;
    if response.status() == reqwest::StatusCode::UNAUTHORIZED {
        return Err(unauthorized(response).await);
    }
    if response.status().is_client_error() {
        return Err(refused(response).await);
    }
    if response.status().is_server_error() {
        return Err(server_error(response).await);
    }
    Ok(response.text().await?)
}

/// Whether a status in the 4xx says something of WHAT WAS SENT. One does:
/// 400, the node read what was sent and refuses it (a login whose key the
/// account's auth service does not take is answered so). The others speak
/// of something else: who asks (401, a sign-in is wanted; 403), the
/// address or the method, also where a redirect ended (404, 405), the time
/// the request took to arrive (408), a push the node did not try (409),
/// the size (413), the content type (415), how many were sent (429).
fn speaks_of_what_was_sent(status: reqwest::StatusCode) -> bool {
    status == reqwest::StatusCode::BAD_REQUEST
}

/// Whether a node's words refuse the EXPIRATION of what was sent and
/// nothing else: a transaction's ([`outside_hash_window`], Transact's
/// words) or a login's (RTransact's). The node looks at the expiration
/// before it looks at any key, so such a refusal says nothing of a key.
fn refuses_the_expiration(words: &str) -> bool {
    outside_hash_window(words)
        || words.contains("Login expired")
        || words.contains("Login expires too far ahead")
}

/// The node's cause codes (`causes` of doc/consensus/host-api.json) that
/// say nothing of WHAT WAS SENT: 1, `timeout`, the run's time ran out (of
/// a served request: doc/consensus/host-api.md, section 18); 12, `node`,
/// this node failed ("it says nothing of the transaction, and another
/// node may apply it").
const CAUSES_NOT_OF_WHAT_WAS_SENT: [u32; 2] = [1, 12];

/// A node's answer that it does not do what was asked, as an error: its
/// refusal of WHAT WAS SENT ([`Error::Refused`]) where `of_what_was_sent`
/// and its words do not refuse the expiration alone
/// ([`refuses_the_expiration`]); otherwise its words and no more
/// ([`Error::Message`]).
fn answered(message: String, of_what_was_sent: bool) -> anyhow::Error {
    if of_what_was_sent && !refuses_the_expiration(&message) {
        anyhow::Error::new(Error::Refused { message })
    } else {
        anyhow::Error::new(Error::Message { message })
    }
}

/// What to say of a request the node answered 401: what it said, and, when
/// that is the refusal of a node that answers only someone it knows
/// (`{"error":"sign-in required"}`), how this tool says who it is.
async fn unauthorized(response: reqwest::Response) -> anyhow::Error {
    let (url, status) = (response.url().clone(), response.status());
    let body = response.text().await.unwrap_or_default();
    let message = unauthorized_words(url.as_str(), &body);
    answered(message, speaks_of_what_was_sent(status))
}

/// What to say of a request the node did not do (a 4xx): the address, the
/// status, and the node's own reason when it gave one. The reading of the
/// stored keys says the same of any status that is neither a success nor
/// 401 ([`stored_keys_reply`]).
async fn refused(response: reqwest::Response) -> anyhow::Error {
    let (url, status) = (response.url().clone(), response.status());
    let body = response.text().await.unwrap_or_default();
    let message = refused_words(url.as_str(), &status.to_string(), &body);
    answered(message, speaks_of_what_was_sent(status))
}

/// What to say of a request the node answered with a 5xx: its words. A
/// 500 is the node's refusal of what was sent: it is what a node answers
/// a failed run of a service with (doc/consensus/host-api.md, section 16,
/// which is proposed there and not yet settled). Unless the refusal names
/// a cause that is the node's alone ([`CAUSES_NOT_OF_WHAT_WAS_SENT`]: the
/// limit of time of a served request, section 18; a node that failed).
/// Any other 5xx is not a refusal: with a 503 the node ended the wait
/// itself, and nothing is known of what was sent.
async fn server_error(response: reqwest::Response) -> anyhow::Error {
    let failed_run = response.status() == reqwest::StatusCode::INTERNAL_SERVER_ERROR;
    let body = match response.text().await {
        Ok(body) => body,
        Err(lost) => return lost.into(),
    };
    let the_nodes_alone = serde_json::from_str::<PushRefusal>(&body)
        .ok()
        .and_then(|refusal| refusal.node_cause())
        .is_some_and(|code| CAUSES_NOT_OF_WHAT_WAS_SENT.contains(&code));
    answered(refusal_words(&body), failed_run && !the_nodes_alone)
}

/// Whether `failure` is a node's own refusal of WHAT WAS SENT to it: the
/// node ANSWERED, and its answer speaks of the transaction or the login
/// itself. That is:
/// - a 400: the node read what was sent and refuses it;
/// - a 500: what a node answers a failed run of a service with
///   (doc/consensus/host-api.md, section 16, as proposed there);
/// - a push's reply that says the transaction failed, in the trial or in
///   a block.
///
/// Not a refusal of what was sent:
/// - an answer that could not be had (no connection, a connection lost),
///   or one that is not what was asked for (not JSON, another content
///   type, a proof that does not hold);
/// - any other 4xx ([`speaks_of_what_was_sent`]): a sign-in is wanted
///   (401), the address is wrong or a redirect ended there (404, 405),
///   the request timed out (408), is too large (413), too many were sent
///   (429);
/// - any other 5xx: with a 503 the node ended the wait itself;
/// - a failure that is the node's alone, by its cause code
///   ([`CAUSES_NOT_OF_WHAT_WAS_SENT`]): a run stopped at its limit of
///   time, a node that failed;
/// - a refusal of the expiration, however it is said
///   ([`refuses_the_expiration`]; a reply whose outcome is `expired`).
///
/// Each answer is one or the other where it is read ([`answered`],
/// [`PushReply::refuses_what_was_sent`]); this looks at what was made.
pub fn node_refused(failure: &anyhow::Error) -> bool {
    failure.chain().any(|cause| {
        matches!(
            cause.downcast_ref::<Error>(),
            Some(Error::Refused { .. } | Error::ExecutionFailed { .. })
        )
    })
}

/// `failure` as its words and no more: an error [`node_refused`] does not
/// count.
fn not_a_refusal(failure: anyhow::Error) -> anyhow::Error {
    match failure.downcast::<Error>() {
        Ok(Error::Refused { message } | Error::ExecutionFailed { message }) => {
            anyhow::Error::new(Error::Message { message })
        }
        Ok(other) => anyhow::Error::new(other),
        Err(other) => other,
    }
}

/// The line that follows a send the node refused, where a key signed as a
/// key no account holds ([`crate::key_of_hint`]). None where `failure` is
/// not the node's refusal of what was sent ([`node_refused`]), and none
/// where every key's hash came from a record. The line follows such a
/// refusal and nothing else: a send that failed for another reason says
/// nothing of how the keys signed.
pub fn refused_key_line(keys: &[CheckedKey], failure: &anyhow::Error) -> Option<String> {
    crate::key_of_hint(keys).filter(|_| node_refused(failure))
}

/// `failure`, a send that failed and that nothing has named yet, named as
/// a person reads it: `what` (as "Failed to push transaction") above it
/// and, under `what`, the line of [`refused_key_line`] where there is one.
/// A failure that is named already ([`push_transaction`] names its own)
/// takes the line alone.
pub fn failed_send(what: &str, keys: &[CheckedKey], failure: anyhow::Error) -> anyhow::Error {
    match refused_key_line(keys, &failure) {
        Some(line) => failure.context(format!("{what}\n{line}")),
        None => failure.context(what.to_string()),
    }
}

fn refused_words(url: &str, status: &str, body: &str) -> String {
    let words = refusal_words(body);
    let words = words.trim();
    if words.is_empty() {
        format!("{url}: {status}")
    } else {
        format!("{url}: {status}: {words}")
    }
}

/// Whether `body` is the refusal of a node that answers only someone it
/// knows (`{"error":"sign-in required"}`).
fn wants_a_sign_in(body: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_owned))
        .is_some_and(|e| e == "sign-in required")
}

/// What a node said with a 401, and no more: the address, the status and
/// its reason.
fn unauthorized_said(url: &str, body: &str) -> String {
    if wants_a_sign_in(body) {
        format!("{url}: 401 Unauthorized: sign-in required")
    } else {
        format!("{url}: 401 Unauthorized: {}", refusal_words(body))
    }
}

/// The same and, where the node answers only someone it knows, how this
/// tool says who it is: by a sign-in by key. Not what the reading of the
/// stored keys says ([`ReadFor`]): a sign-in by key begins with that
/// reading, so there the advice sends a person in a circle.
fn unauthorized_words(url: &str, body: &str) -> String {
    let said = unauthorized_said(url, body);
    if wants_a_sign_in(body) {
        format!(
            "{said}\n\
             This node answers only someone it knows. Sign in with \
             `psibase login <ACCOUNT> --sign <KEY>` and give what it prints \
             as --token, or in PSIBASE_TOKEN."
        )
    } else {
        said
    }
}

#[cfg(test)]
mod unauthorized_tests {
    use super::{refused_words, unauthorized_words};

    #[test]
    fn a_refusal_carries_the_nodes_reason() {
        assert_eq!(
            refused_words(
                "https://t.example/login",
                "400 Bad Request",
                "No such account\n"
            ),
            "https://t.example/login: 400 Bad Request: No such account"
        );
        assert_eq!(
            refused_words("https://t.example/login", "404 Not Found", ""),
            "https://t.example/login: 404 Not Found"
        );
    }

    #[test]
    fn the_gate_refusal_says_how_to_sign_in() {
        let words = unauthorized_words("https://p.example/q", r#"{"error":"sign-in required"}"#);
        assert!(words.contains("psibase login"), "{words}");
        assert!(words.contains("--token"), "{words}");
    }

    #[test]
    fn another_refusal_is_given_as_it_is() {
        let words = unauthorized_words("https://x-admin.example/q", "Not authorized");
        assert_eq!(
            words,
            "https://x-admin.example/q: 401 Unauthorized: Not authorized"
        );
    }
}

pub async fn as_json<T: DeserializeOwned>(
    builder: reqwest::RequestBuilder,
) -> Result<T, anyhow::Error> {
    Ok(serde_json::de::from_str(&as_text(builder).await?)?)
}

async fn as_json_or_pssz<
    T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz> + DeserializeOwned,
>(
    builder: reqwest::RequestBuilder,
) -> Result<T, anyhow::Error> {
    let response = builder.send().await?;
    if response.status() == reqwest::StatusCode::UNAUTHORIZED {
        return Err(unauthorized(response).await);
    }
    if response.status().is_client_error() {
        return Err(refused(response).await);
    }
    if response.status().is_server_error() {
        return Err(server_error(response).await);
    }
    match response.headers().get("Content-Type") {
        Some(ty) => {
            if ty == "application/json" {
                Ok(serde_json::de::from_str(&response.text().await?)?)
            } else if ty == "application/octet-stream" {
                Ok(psio::from_pssz::<T>(response.bytes().await?.as_ref())?)
            } else {
                Err(Error::WrongContentType {
                    ty: ty.to_str()?.to_string(),
                })?
            }
        }
        None => Err(Error::MissingContentType)?,
    }
}

/// What only a process that signs needs of [`SigningHead`]: the sequence
/// it gives a sequenced transaction comes from this process's memory.
impl SigningHead {
    /// The header of a SEQUENCED transaction of `account` (the sender of
    /// its first action) signed now ([`Tapos::sequenced`]). The sequence
    /// is this head's time in seconds, or one above the last this process
    /// signed for the account, whichever is higher ([`next_sequence`]): a
    /// burst from one process does not collide. For a key that a person or
    /// a device confirms.
    pub fn sequenced_tapos(&self, account: AccountNumber) -> Tapos {
        Tapos::sequenced(next_sequence(account, self.headTime), self.refBlockIndex)
    }

    /// The header of a SEQUENCED transaction of `account` whose sequence
    /// is by the block height (gofractally/psibase#3775,
    /// [`Tapos::sequenced_at_height`]): the first number of this head's
    /// height (`headNum`, not the block it names), or one above the last
    /// this process signed for the account, whichever is higher
    /// ([`next_sequence_at_height`]).
    pub fn sequenced_tapos_at_height(&self, account: AccountNumber) -> Tapos {
        Tapos::sequenced_at_height(
            next_sequence_at_height(account, self.headNum),
            self.refBlockIndex,
        )
    }

    /// The header in the mode asked for.
    pub fn tapos(&self, mode: ReplayMode, account: AccountNumber) -> Tapos {
        match mode {
            ReplayMode::Hash => self.hash_tapos(),
            ReplayMode::Sequenced => self.sequenced_tapos(account),
        }
    }

    /// An unsigned transaction of `actions` with its header filled in the
    /// mode asked for. A sequenced transaction's sequence is its first
    /// action's sender's. Its budget is stated when it is signed
    /// ([`crate::sign_transaction`]).
    pub fn transaction(&self, mode: ReplayMode, actions: Vec<Action>) -> Transaction {
        let account = actions.first().map(|a| a.sender).unwrap_or_default();
        Transaction {
            tapos: self.tapos(mode, account),
            actions,
            claims: vec![],
        }
    }
}

/// Which of the two modes of replay protection a signer uses
/// ([`crate::ReplayProtection`] is the same choice as read from a header).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReplayMode {
    #[default]
    Hash,
    Sequenced,
}

impl ReplayMode {
    /// The mode a tool signs in: sequenced if it was asked for, or if any
    /// of the keys is one a person or a device confirms (the few seconds
    /// of the hash mode can pass at a PIN prompt); the hash mode
    /// otherwise.
    pub fn for_keys(sequenced_asked: bool, keys: &[AnyPrivateKey]) -> Self {
        if sequenced_asked || keys.iter().any(|k| k.confirmed_by_device()) {
            Self::Sequenced
        } else {
            Self::Hash
        }
    }
}

/// The head a reply of `/common/tapos/head` gives, or why it gives none.
/// There is no other source: a node that does not give the packed record
/// there is an error, not a reason to use this computer's clock or to
/// sign for no block.
fn head_of_reply(
    status: u16,
    content_type: Option<&str>,
    body: &[u8],
) -> Result<SigningHead, anyhow::Error> {
    const NO_HEAD: &str = "the node's /common/tapos/head does not give the head a signer needs";
    if status != 200 {
        anyhow::bail!(
            "{NO_HEAD} (HTTP {status}: {})",
            refusal_words(String::from_utf8_lossy(body).trim())
        );
    }
    if content_type != Some("application/octet-stream") {
        anyhow::bail!(
            "{NO_HEAD} (its reply is {}, not application/octet-stream)",
            content_type.unwrap_or("of no stated type")
        );
    }
    SigningHead::of_packed(body).map_err(|why| anyhow::anyhow!("{NO_HEAD} ({why})"))
}

/// Reads what a signer needs from the node the transaction is then sent
/// to: the block to name with its whole id, the head's time and the pair
/// the budget is counted in, from one answer (`/common/tapos/head`), so
/// they are of one state.
pub async fn get_signing_head(
    base_url: &Url,
    client: reqwest::Client,
) -> Result<SigningHead, anyhow::Error> {
    const FAILED: &str = "Failed to read the head to sign for";
    let response = client
        .get(base_url.join("common/tapos/head")?)
        .send()
        .await
        .context(FAILED)?;
    let status = response.status().as_u16();
    let content_type = response
        .headers()
        .get("Content-Type")
        .and_then(|ty| ty.to_str().ok())
        .map(str::to_owned);
    let body = response.bytes().await.context(FAILED)?;
    head_of_reply(status, content_type.as_deref(), &body).context(FAILED)
}

/// The list a reply of `/common/checkers` gives, or why it gives none
/// (doc/consensus/claims-build.md, 3.4). There is no other source of the
/// hash a claim names for a key that no auth service stored: a node that
/// does not give the list there is an error, not a reason to name the
/// checker's account.
pub fn checkers_of_reply(
    status: u16,
    content_type: Option<&str>,
    body: &[u8],
) -> Result<Checkers, anyhow::Error> {
    const NO_LIST: &str =
        "the node's /common/checkers does not give the checkers of this chain's keys";
    if status != 200 {
        anyhow::bail!(
            "{NO_LIST} (HTTP {status}: {})",
            refusal_words(String::from_utf8_lossy(body).trim())
        );
    }
    if content_type != Some("application/octet-stream") {
        anyhow::bail!(
            "{NO_LIST} (its reply is {}, not application/octet-stream)",
            content_type.unwrap_or("of no stated type")
        );
    }
    Checkers::of_bytes(body).map_err(|why| anyhow::anyhow!("{NO_LIST} ({why})"))
}

/// Reads which code checks each type of key on this chain now
/// (`GET /common/checkers`), from the node a transaction is then sent to.
/// Read each time a transaction is formed with a key that no auth service
/// stored; never kept.
pub async fn get_checkers(
    base_url: &Url,
    client: reqwest::Client,
) -> Result<Checkers, anyhow::Error> {
    const FAILED: &str = "Failed to read the checkers of this chain's keys";
    let response = client
        .get(base_url.join("common/checkers")?)
        .send()
        .await
        .context(FAILED)?;
    let status = response.status().as_u16();
    let content_type = response
        .headers()
        .get("Content-Type")
        .and_then(|ty| ty.to_str().ok())
        .map(str::to_owned);
    let body = response.bytes().await.context(FAILED)?;
    checkers_of_reply(status, content_type.as_deref(), &body).context(FAILED)
}

/// What a reply says of ONE request of the reading of the stored keys
/// ([`get_stored_keys`]: the GET of the schema, a POST of the question).
#[derive(Debug)]
enum KeysReply {
    /// The node answered the request: the body of its answer.
    Answered(Vec<u8>),
    /// 401: the node answers only someone it knows, and whoever asked is
    /// nobody to it. The request is asked once more, as a guest. With it,
    /// what the node said and no more ([`unauthorized_said`]): the
    /// failure, where it was a guest who asked.
    AskAsGuest(anyhow::Error),
}

/// [`KeysReply`] of a reply's status and body, or the failure of the
/// reading, in the node's words (the address, the status, its reason).
/// Only a 401 asks for a guest. Any other status that is no success says
/// something else than "who are you" (who may ask, the address, a service
/// that failed), and a guest's token would not change it.
fn stored_keys_reply(
    url: &str,
    status: reqwest::StatusCode,
    body: &[u8],
) -> Result<KeysReply, anyhow::Error> {
    if status.is_success() {
        return Ok(KeysReply::Answered(body.to_vec()));
    }
    let words = String::from_utf8_lossy(body);
    let of_what_was_sent = speaks_of_what_was_sent(status);
    if status == reqwest::StatusCode::UNAUTHORIZED {
        let said = answered(unauthorized_said(url, &words), of_what_was_sent);
        return Ok(KeysReply::AskAsGuest(said));
    }
    let words = refused_words(url, &status.to_string(), &words);
    Err(answered(words, of_what_was_sent))
}

/// [`stored_keys_reply`] of a response, as it arrives.
async fn keys_reply(response: reqwest::Response) -> Result<KeysReply, anyhow::Error> {
    let (url, status) = (response.url().clone(), response.status());
    let body = if status.is_success() {
        response.bytes().await?.to_vec()
    } else {
        response.text().await.unwrap_or_default().into_bytes()
    };
    stored_keys_reply(url.as_str(), status, &body)
}

/// What the stored keys are read for. It decides what a person is told
/// where the node wants a sign-in for the reading and no guest reads it
/// either ([`KeysReading::answer`]): what the node refused, and what they
/// can do that is not what they are doing.
///
/// On no road is that the advice of a 401 elsewhere, to sign in with
/// `psibase login --sign` ([`unauthorized_words`]): a sign-in by key
/// begins with this reading and stops where this one stopped. What does
/// read it is a token the node gave an account and still takes; who has
/// none can only go to whoever runs the node, with the node's words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReadFor {
    /// A login the `psibase` tool then signs and posts
    /// ([`login_at_head`]). Whoever reads the words is signing in by key.
    Login,
    /// A transaction the tool then signs and pushes ([`push_at_head`]).
    Push,
    /// A program that signs and sends itself ([`get_checked_keys`],
    /// [`get_key_claims`], [`get_stored_keys`]). It may have no option to
    /// be given a token by, so none is named.
    Program,
}

impl ReadFor {
    /// What a person is told under what the node refused.
    fn where_no_guest_reads(self) -> String {
        const AT_THE_TOOL: &str = "\
            The sign-in the node asks for is a token it gave an account and still takes, \
            any account's: if you hold one, give it as --token or in PSIBASE_TOKEN. \
            If not, take what the node said, which follows, to whoever runs it.";
        match self {
            ReadFor::Login => format!(
                "The login stopped before it was signed: a sign-in by key begins with that \
                 reading, so another try stops here too.\n{AT_THE_TOOL}"
            ),
            ReadFor::Push => format!(
                "The push stopped before it was signed. `psibase login --sign` begins with \
                 the same reading and stops here too.\n{AT_THE_TOOL}"
            ),
            ReadFor::Program => "\
                `psibase login --sign` begins with the same reading and stops here too.\n\
                The sign-in the node asks for is a token it gave an account and still takes, \
                any account's: if this program can be given one to send, give it that. \
                If not, take what the node said, which follows, to whoever runs the node."
                .to_string(),
        }
    }
}

/// How long a guest's proof is good for after it is made, in seconds. The
/// node takes one that expires at most 120 seconds ahead of its own clock
/// (`maxGuestLoginWindow` of RTransact).
const GUEST_LOGIN_SECONDS: i64 = 60;

/// The message a guest signs to be given a token, as the node forms it
/// for the host it was asked at and the expiry the guest states
/// (`guestLoginMessage` of RTransact): three lines, the last not ended.
/// `root_host`: the network's own name, without a service's and without a
/// port. `exp`: seconds since the epoch.
fn guest_login_message(root_host: &str, exp: i64) -> String {
    format!("psibase guest login\n{root_host}\n{exp}")
}

/// `key`'s signature of `message`, as the node takes a guest's: ECDSA
/// over P-256 with SHA-256, the 64 bytes r || s, `s` in the lower half of
/// the order. The other form of the same signature is refused.
fn guest_signature(key: &p256::ecdsa::SigningKey, message: &[u8]) -> [u8; 64] {
    use p256::ecdsa::signature::Signer;
    let signature: p256::ecdsa::Signature = key.sign(message);
    let signature = signature.normalize_s().unwrap_or(signature);
    let mut proof = [0; 64];
    proof.copy_from_slice(&signature.to_bytes());
    proof
}

/// The body of a guest login (`POST /guest-login`, `GuestLoginRequest` of
/// RTransact): the key as the hex of its SubjectPublicKeyInfo, the expiry,
/// and the proof as the hex of [`guest_signature`] of
/// [`guest_login_message`]. No checker is named: the node takes the
/// default of the key's type.
fn guest_login_body(
    key: &p256::ecdsa::SigningKey,
    root_host: &str,
    exp: i64,
) -> Result<String, anyhow::Error> {
    use p256::pkcs8::EncodePublicKey;
    let public = key.verifying_key().to_public_key_der()?;
    let proof = guest_signature(key, guest_login_message(root_host, exp).as_bytes());
    Ok(format!(
        r#"{{"key":"{}","exp":{exp},"sig":"{}"}}"#,
        psio::to_hex_lower(public.as_bytes()),
        psio::to_hex_lower(proof)
    ))
}

/// Logs in as a guest at the node of `base_url` and gives the token: for
/// nobody in particular, on a node that answers only whom it can tell
/// apart. The node gives one to whoever proves a key. The key is made
/// here for this one login and dropped: it is nobody's, and no key a
/// person signs with has a part in it.
///
/// For the readings of the stored keys alone ([`KeysReading`], which has
/// the process hold the token for a minute: [`HeldGuests`]). Not public:
/// a guest's token is no sign-in, and no caller is handed one.
async fn guest_login(base_url: &Url, client: &reqwest::Client) -> Result<String, anyhow::Error> {
    #[derive(Deserialize)]
    struct Given {
        access_token: String,
    }
    // The name the node forms the message for: the host of the address a
    // tool is given for the node, which a login names too
    let Some(root_host) = base_url.domain() else {
        Err(Error::NoDomain)?
    };
    let key = p256::ecdsa::SigningKey::random(&mut rand_core::OsRng);
    let exp = chrono::Utc::now().timestamp() + GUEST_LOGIN_SECONDS;
    let response = client
        .post(transact::SERVICE.url(base_url)?.join("/guest-login")?)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json")
        .body(guest_login_body(&key, root_host, exp)?)
        .send()
        .await?;
    // Read as a request of the reading is: what the node said of a login
    // it did not take, and no advice to sign in under a 401
    let given: Given = match keys_reply(response).await? {
        KeysReply::Answered(body) => serde_json::from_slice(&body)?,
        KeysReply::AskAsGuest(said) => return Err(said),
    };
    Ok(given.access_token)
}

/// How long this process holds a guest's token after the guest login
/// that gave it: as long as the proof that got it was good for.
const GUEST_HELD_FOR: std::time::Duration =
    std::time::Duration::from_secs(GUEST_LOGIN_SECONDS as u64);

/// A guest's token as this process holds it.
struct HeldGuest {
    token: String,
    /// When the guest login that gave it was made.
    since: std::time::Instant,
}

/// The guests' tokens this process holds, each for the node that gave it,
/// so that the readings of the stored keys that follow one another in a
/// process ask as one guest (gofractally/psibase#3391).
///
/// WHY ONE IS HELD. A reading that makes its own guest login costs a node
/// that wants a sign-in a 401 and a guest login each time, and several
/// roads make many readings in one process with no sign-in of an account:
/// - the `psibase` tool with `--sign` and no token: a reading for each
///   transaction it pushes, and a command may push many (an install, an
///   upload, a list of action groups; a push that is signed again);
/// - the load tools (`psibase-load`, `psibase-bank`, `burst-transfer`): a
///   reading a second, or one for each batch;
/// - the mining proxy and the relay carrier: a reading for each thing
///   they push.
///
/// WHAT HOLDING IS:
/// - in this process's memory and nowhere else: never written anywhere,
///   and gone with the process;
/// - for [`GUEST_HELD_FOR`] after its guest login and no longer: a
///   reading that begins later asks as whoever the client is, and a token
///   that old is dropped at the next look, whichever node's. (The node
///   itself would take the token for thirty days: the minute is this
///   library's);
/// - for the node that gave it, which is a scheme, a host and a port:
///   never sent to another;
/// - dropped at once when the node answers it 401;
/// - sent with the requests of a reading of the stored keys and with
///   nothing else ([`KeysReading`]): not the reading of the head, not a
///   login, not a push. No caller is handed it.
struct HeldGuests(std::collections::BTreeMap<String, HeldGuest>);

impl HeldGuests {
    const fn none() -> Self {
        Self(std::collections::BTreeMap::new())
    }

    /// The name a node's token is held under: its scheme, host and port.
    /// None for an address that has no such thing: nothing is held for
    /// it.
    fn name(node: &Url) -> Option<String> {
        let origin = node.origin();
        origin.is_tuple().then(|| origin.ascii_serialization())
    }

    /// The token held for `node`, where the guest login that gave it was
    /// made less than [`GUEST_HELD_FOR`] before `now`. Whatever is older
    /// is dropped, whichever node's.
    fn held(&mut self, node: &Url, now: std::time::Instant) -> Option<String> {
        self.0
            .retain(|_, guest| now.saturating_duration_since(guest.since) < GUEST_HELD_FOR);
        let guest = self.0.get(&Self::name(node)?)?;
        Some(guest.token.clone())
    }

    /// Holds `token` for `node`, in the place of any other: a guest login
    /// made at `since` gave it.
    fn hold(&mut self, node: &Url, token: String, since: std::time::Instant) {
        if let Some(name) = Self::name(node) {
            self.0.insert(name, HeldGuest { token, since });
        }
    }

    /// Drops `token`, where it is what is held for `node`: the node
    /// answered it 401. Another that has taken its place stays.
    fn forget(&mut self, node: &Url, token: &str) {
        let Some(name) = Self::name(node) else { return };
        if self.0.get(&name).is_some_and(|guest| guest.token == token) {
            self.0.remove(&name);
        }
    }
}

/// What this process holds ([`HeldGuests`]).
static GUESTS: std::sync::Mutex<HeldGuests> = std::sync::Mutex::new(HeldGuests::none());

/// [`GUESTS`], to look at or to change. Not kept over a wait.
fn guests() -> std::sync::MutexGuard<'static, HeldGuests> {
    GUESTS.lock().unwrap_or_else(|broken| broken.into_inner())
}

/// One reading of the stored keys, and as whom it asks: as the guest the
/// process holds a token of for the node when the reading begins
/// ([`HeldGuests`]), or else as whoever the client is to the node
/// (nobody, or the one whose token the client sends); and, once the node
/// answers a request 401, as the guest of the reading's own guest login.
struct KeysReading<'a> {
    base_url: &'a Url,
    client: &'a reqwest::Client,
    /// What the keys are read for: what a person is told where no guest
    /// reads them either.
    read_for: ReadFor,
    /// The guest's token the reading asks with now, if it asks as a
    /// guest. Sent with its requests and nothing else.
    guest: Option<String>,
    /// Whether the reading has made its guest login. It makes one at
    /// most.
    logged_in: bool,
}

impl<'a> KeysReading<'a> {
    /// A reading that begins now.
    fn begin(base_url: &'a Url, client: &'a reqwest::Client, read_for: ReadFor) -> Self {
        Self {
            base_url,
            client,
            read_for,
            guest: guests().held(base_url, std::time::Instant::now()),
            logged_in: false,
        }
    }

    /// The body of the node's answer to the request `request` builds.
    ///
    /// Where the node answers it 401 and this reading has made no guest
    /// login yet, ONE is made ([`guest_login`]) and the same request is
    /// asked again with the guest's token, as every later request of the
    /// reading is; and the process holds the token for the readings that
    /// begin within its minute ([`HeldGuests`]). A node that makes its
    /// visitors sign in answers a guest this reading
    /// (gofractally/psibase#3391). A token the node answers 401 is asked
    /// with no more, by this reading or a later one.
    ///
    /// The failure of the reading: the guest of its own guest login
    /// answered 401 too (no second guest login is made, and nothing is
    /// asked a third time), a guest login the node refuses, and any other
    /// refusal or failure at either asking ([`stored_keys_reply`]). The
    /// first two say what the node refused and, under it, what the person
    /// the keys are read for can do ([`ReadFor`]); the node's own words
    /// follow as it said them.
    async fn answer<B>(&mut self, request: B) -> Result<Vec<u8>, anyhow::Error>
    where
        B: Fn() -> reqwest::RequestBuilder,
    {
        const A_GUEST_TOO: &str =
            "The node wants a sign-in for that reading, and answered a guest the same.";
        const NO_GUEST: &str =
            "The node wants a sign-in for that reading, and gave no guest login to read as.";
        let said = match self.reply(request()).await? {
            KeysReply::Answered(body) => return Ok(body),
            KeysReply::AskAsGuest(said) => said,
        };
        self.drop_guest();
        if self.logged_in {
            return Err(said.context(self.told(A_GUEST_TOO)));
        }
        self.logged_in = true;
        // The minute counts from before the guest login is sent: the
        // token is held no longer than its proof was good for
        let since = std::time::Instant::now();
        let token = guest_login(self.base_url, self.client)
            .await
            .with_context(|| self.told(NO_GUEST))?;
        guests().hold(self.base_url, token.clone(), since);
        self.guest = Some(token);
        match self.reply(request()).await? {
            KeysReply::Answered(body) => Ok(body),
            KeysReply::AskAsGuest(said) => {
                self.drop_guest();
                Err(said.context(self.told(A_GUEST_TOO)))
            }
        }
    }

    /// The node answered the guest this reading asks as 401: that token
    /// is asked with no more, and the process holds it no more.
    fn drop_guest(&mut self) {
        if let Some(refused) = self.guest.take() {
            guests().forget(self.base_url, &refused);
        }
    }

    /// `refused`, what the node refused, and under it what the person the
    /// keys are read for can do.
    fn told(&self, refused: &str) -> String {
        format!("{refused}\n{}", self.read_for.where_no_guest_reads())
    }

    /// `request`, sent as this reading asks now, and what its reply says.
    async fn reply(&self, request: reqwest::RequestBuilder) -> Result<KeysReply, anyhow::Error> {
        let request = match &self.guest {
            Some(token) => request.bearer_auth(token),
            None => request,
        };
        keys_reply(request.send().await?).await
    }
}

/// Reads the keys `auth-sig` holds for each of `accounts`, each key with
/// the hash of its checker, from the service's query service by pql
/// ([`StoredKeysQuery`]). An account `auth-sig` has no record of gives
/// nothing. No account: nothing is asked.
///
/// Asked as whoever `client` is to the node. A node that makes its
/// visitors sign in answers nobody 401 there, and a key holder who is
/// about to sign in is nobody: the reading is then asked as a guest
/// ([`KeysReading`]: one guest login for the whole reading, at most, and
/// none for a reading that begins within a minute of one this process
/// made at the node, which asks as that guest from the start:
/// [`HeldGuests`]). The record is read either way, and decides the same.
/// A reading the node refuses a guest too, or fails in any other way, is
/// the error: no hash is taken from anywhere else for a key whose record
/// could not be read.
pub async fn get_stored_keys(
    base_url: &Url,
    client: &reqwest::Client,
    accounts: &[AccountNumber],
) -> Result<Vec<StoredKeys>, anyhow::Error> {
    stored_keys_for(ReadFor::Program, base_url, client, accounts).await
}

/// [`get_stored_keys`], read for `read_for`.
async fn stored_keys_for(
    read_for: ReadFor,
    base_url: &Url,
    client: &reqwest::Client,
    accounts: &[AccountNumber],
) -> Result<Vec<StoredKeys>, anyhow::Error> {
    const FAILED: &str = "Failed to read the keys `auth-sig` holds for the accounts that sign";
    if accounts.is_empty() {
        return Ok(vec![]);
    }
    let service = auth_sig::SERVICE.url(base_url)?;
    let (schema, pql) = (service.join("pql-schema")?, service.join("pql")?);
    let mut reading = KeysReading::begin(base_url, client, read_for);
    let published = reading
        .answer(|| client.get(schema.clone()))
        .await
        .context(FAILED)?;
    let query = StoredKeysQuery::of_schema(&published).context(FAILED)?;
    let mut stored = Vec::new();
    for account in accounts {
        let question = query.request(*account).context(FAILED)?;
        let answer = reading
            .answer(|| {
                client
                    .post(pql.clone())
                    .header("Content-Type", "application/octet-stream")
                    .body(question.clone())
            })
            .await
            .context(FAILED)?;
        stored.extend(query.read(*account, &answer).context(FAILED)?);
    }
    Ok(stored)
}

/// The readings a signer makes of the node it then sends to. A node is
/// read through [`Node`]; the order and the number of the readings are
/// held by tests through another.
#[async_trait]
trait Readings: Sync {
    /// The keys `auth-sig` holds for each of `accounts`.
    async fn stored_keys(
        &self,
        accounts: &[AccountNumber],
    ) -> Result<Vec<StoredKeys>, anyhow::Error>;
    /// The node's list of the chain's key checkers.
    async fn checkers(&self) -> Result<Checkers, anyhow::Error>;
    /// The head to sign for.
    async fn head(&self) -> Result<SigningHead, anyhow::Error>;
}

struct Node<'a> {
    base_url: &'a Url,
    client: &'a reqwest::Client,
    /// What its stored keys are read for.
    read_for: ReadFor,
}

#[async_trait]
impl Readings for Node<'_> {
    async fn stored_keys(
        &self,
        accounts: &[AccountNumber],
    ) -> Result<Vec<StoredKeys>, anyhow::Error> {
        stored_keys_for(self.read_for, self.base_url, self.client, accounts).await
    }
    async fn checkers(&self) -> Result<Checkers, anyhow::Error> {
        get_checkers(self.base_url, self.client.clone()).await
    }
    async fn head(&self) -> Result<SigningHead, anyhow::Error> {
        get_signing_head(self.base_url, self.client.clone()).await
    }
}

/// Reads, from the node a transaction is then sent to, the hash each of
/// `keys` names in its claim, and gives the keys as they sign
/// ([`crate::sign_transaction`]). `signs_for` says whose records are read
/// ([`SignsFor`]): a key `auth-sig` holds for one of them takes the hash
/// stored with it; any other takes the hash of the code its type's checker
/// account holds now (`/common/checkers`, asked only if such a key is
/// there). Called each time a transaction is formed. No key: nothing is
/// read.
///
/// A node that does not answer either reading is an error: nothing falls
/// back to a checker account's number.
pub async fn get_checked_keys(
    base_url: &Url,
    client: &reqwest::Client,
    keys: &[AnyPrivateKey],
    signs_for: &SignsFor,
) -> Result<Vec<CheckedKey>, anyhow::Error> {
    let node = Node {
        base_url,
        client,
        read_for: ReadFor::Program,
    };
    checked_keys(&node, keys, signs_for).await
}

async fn checked_keys<R: Readings>(
    node: &R,
    keys: &[AnyPrivateKey],
    signs_for: &SignsFor,
) -> Result<Vec<CheckedKey>, anyhow::Error> {
    let public: Vec<Vec<u8>> = keys.iter().map(|key| key.public_key()).collect();
    Ok(claim_hashes(node, &public, signs_for).await?.keys(keys)?)
}

/// The same for a program that holds its keys some other way (a
/// [`crate::Signer`]): the claim of each of `keys`, public keys, in their
/// order. No key: nothing is read.
pub async fn get_key_claims(
    base_url: &Url,
    client: &reqwest::Client,
    keys: &[Vec<u8>],
    signs_for: &SignsFor,
) -> Result<Vec<Claim>, anyhow::Error> {
    let node = Node {
        base_url,
        client,
        read_for: ReadFor::Program,
    };
    let hashes = claim_hashes(&node, keys, signs_for).await?;
    keys.iter()
        .map(|key| Ok(key_claim(&hashes.checker_of(key)?, key)))
        .collect()
}

/// What the node says of the hashes the claims of `keys` (public keys) name:
/// the one reading both functions above are made of. The records of
/// `signs_for.accounts()` are asked, in that order; the list of checkers
/// only where some key is in no record that decides for it. A list that
/// is needed and cannot be read stops the signing ([`list_not_read`]).
async fn claim_hashes<R: Readings>(
    node: &R,
    keys: &[Vec<u8>],
    signs_for: &SignsFor,
) -> Result<ClaimHashes, anyhow::Error> {
    if keys.is_empty() {
        return Ok(ClaimHashes::default());
    }
    let stored = node.stored_keys(&signs_for.accounts()).await?;
    let records = ClaimHashes::of(signs_for, stored.clone(), Checkers::default());
    let mut in_no_record = Vec::new();
    for key in keys {
        if records.stored_checker(key)?.is_none() {
            in_no_record.push(format!("`...{}`", crate::key_ending(key)));
        }
    }
    if in_no_record.is_empty() {
        return Ok(records);
    }
    let checkers = node
        .checkers()
        .await
        .with_context(|| list_not_read(&in_no_record, signs_for))?;
    Ok(ClaimHashes::of(signs_for, stored, checkers))
}

/// What a person is told where the list of checkers is needed and cannot
/// be read: the keys it is needed for (`endings`, each a key that
/// `auth-sig` holds for none of the accounts it was asked about) and
/// those accounts. The list is needed for EACH such key, so it is
/// unneeded only when each has its holder named; and that is said only
/// where the tool has the option to name one
/// ([`SignsFor::has_key_of`]).
fn list_not_read(endings: &[String], signs_for: &SignsFor) -> String {
    let asked = signs_for.asked_words();
    let (needed, advice) = match endings {
        [one] => (
            format!("the key ending in {one}, which auth-sig holds for none of {asked}"),
            "If auth-sig holds it for another account, naming that account with --key-of \
             ACCOUNT makes the list unneeded",
        ),
        several => (
            format!(
                "the keys ending in {}, each of which auth-sig holds for none of {asked}",
                several.join(", ")
            ),
            "The list is unneeded once, for each of them, the account auth-sig holds it for \
             is named with --key-of ACCOUNT",
        ),
    };
    let mut line =
        format!("The node's list of key checkers could not be read. It is needed for {needed}");
    if signs_for.has_key_of {
        line += ". ";
        line += advice;
    }
    line
}

/// The value of a tool's option that gives the life of its hash-mode
/// transactions in seconds after the head block's time: 1 to
/// [`Tapos::HASH_SIGN_AHEAD_SECONDS`]. More is refused, with the limit
/// and the reason: the chain accepts an expiration at most
/// [`Tapos::HASH_WINDOW_SECONDS`] after the time of the block that takes
/// the transaction, which is later than the head the tool read.
pub fn parse_hash_lifetime(text: &str) -> Result<i64, String> {
    let limit = Tapos::HASH_SIGN_AHEAD_SECONDS;
    let seconds: i64 = text
        .parse()
        .map_err(|_| format!("{text} is not a number of seconds"))?;
    if (1..=limit).contains(&seconds) {
        Ok(seconds)
    } else {
        Err(format!(
            "a transaction may expire 1 to {limit} seconds after the head block's time, not {seconds}: the chain accepts an expiration at most {} seconds after its block's time (gofractally/psibase#2512), and the transactions are signed again as the head moves",
            Tapos::HASH_WINDOW_SECONDS
        ))
    }
}

/// Whether a refusal says that a hash-mode transaction's expiration is
/// outside the window of the block that looked at it: already passed
/// (`transaction has expired`) or too far ahead (`transaction was
/// submitted too early: ...`). Transact's words. A signer that meets one
/// reads the head again and signs again, once.
pub fn outside_hash_window(error: &str) -> bool {
    error.contains("transaction has expired")
        || error.contains("transaction was submitted too early")
}

#[derive(Debug, Copy, Clone)]
pub enum TraceFormat {
    Error,
    Stack,
    Full,
    Json,
    /// The whole reply of the push (`PushReply`) as JSON: the level, the
    /// outcome, the block the transaction is in, and the trace.
    Reply,
}

impl TraceFormat {
    pub async fn error_for_trace<'a, F: SchemaFetcher>(
        &self,
        trace: TransactionTrace,
        progress: Option<&ProgressBar>,
        afmt: &ActionFormatter<'a, F>,
    ) -> Result<(), anyhow::Error> {
        match self {
            TraceFormat::Full => {
                let _ = afmt.prepare_transaction_trace(&trace).await;
                progress.suspend(|| -> Result<(), anyhow::Error> {
                    println!("{}", afmt.display_transaction_trace(&trace));
                    Ok(std::io::stdout().flush()?)
                })?
            }
            TraceFormat::Json => {
                let _ = afmt.prepare_transaction_trace(&trace).await;
                progress.suspend(|| -> Result<(), anyhow::Error> {
                    trace.write_json_pretty(afmt, std::io::stdout().lock())?;
                    println!("");
                    Ok(std::io::stdout().flush()?)
                })?
            }
            _ => {}
        }
        if let Some(e) = &trace.error {
            let e = e.to_string_lossy();
            if !e.is_empty() {
                let message = match self {
                    TraceFormat::Error => e.to_string(),
                    TraceFormat::Stack => {
                        let _ = afmt.prepare_transaction_error_stack(&trace).await;
                        trace.fmt_stack(afmt)
                    }
                    TraceFormat::Full => e.to_string(),
                    TraceFormat::Json => e.to_string(),
                    TraceFormat::Reply => e.to_string(),
                };
                Err(Error::ExecutionFailed { message })?;
            }
        }
        Ok(())
    }
}

impl FromStr for TraceFormat {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self, anyhow::Error> {
        match s {
            "error" => Ok(TraceFormat::Error),
            "stack" => Ok(TraceFormat::Stack),
            "full" => Ok(TraceFormat::Full),
            "json" => Ok(TraceFormat::Json),
            "reply" => Ok(TraceFormat::Reply),
            _ => Err(Error::UnknownTraceFormat)?,
        }
    }
}

pub struct HttpSchemaFetcher<'a> {
    pub client: &'a reqwest::Client,
    pub base_url: &'a reqwest::Url,
}

#[async_trait(?Send)]
impl<'a> SchemaFetcher for HttpSchemaFetcher<'a> {
    async fn fetch_schema(&self, service: AccountNumber) -> Result<ServiceSchema, anyhow::Error> {
        as_json(
            self.client.get(
                packages::SERVICE
                    .url(self.base_url)?
                    .join(&crate::schema_path(service))?,
            ),
        )
        .await
    }
}

trait OptionProgressBar {
    fn suspend<F: FnOnce() -> R, R>(&self, f: F) -> R;
}

impl OptionProgressBar for Option<&ProgressBar> {
    fn suspend<F: FnOnce() -> R, R>(&self, f: F) -> R {
        if let Some(progress) = self {
            progress.suspend(f)
        } else {
            f()
        }
    }
}

/// Runs `attempt` (read the head, sign, push), and once more if the node
/// refused the expiration as outside its window
/// ([`outside_hash_window`]): the head moved on between the reading and
/// the push, or the node that took the push is not at the head that was
/// read. Says so on stderr. A second refusal is the error.
pub async fn with_one_resign<T, A, Fut>(mut attempt: A) -> Result<T, anyhow::Error>
where
    A: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<T, anyhow::Error>>,
{
    match attempt().await {
        Err(e) if outside_hash_window(&format!("{e:#}")) => {
            eprintln!(
                "The node refused the transaction's expiration ({e:#}). Reading the head block again and signing again, once."
            );
            attempt().await
        }
        result => result,
    }
}

/// Reads the node's head and the hashes the claims of `keys` name
/// ([`get_checked_keys`]; `signs_for` says whose records are read), has
/// `make` build and sign a transaction for them, and pushes it to the same
/// node, waiting until it is final ([`push_transaction`]) or, with
/// `optimistic`, in a block. Signs again once if the node says the
/// expiration is outside its window ([`with_one_resign`]); the hashes are
/// read again with the head. A transaction refused because the code a
/// claim names is gone or is no longer the key's checker is refused:
/// nothing signs again for that.
///
/// A push the node refused for what was sent says, in one more line,
/// which key signed as a key no account holds, if any did
/// ([`failed_send`], [`node_refused`]). A push that failed for another
/// reason (no answer, an answer that cannot be read, a transaction that
/// expired) does not.
///
/// What an online tool uses: nothing is signed before the moment it is
/// sent, so a hash-mode transaction's few seconds are not spent waiting.
pub async fn push_at_head<'a, F, M>(
    base_url: &Url,
    client: &reqwest::Client,
    keys: &[AnyPrivateKey],
    signs_for: &SignsFor,
    make: M,
    optimistic: bool,
    fmt: TraceFormat,
    console: bool,
    progress: Option<&ProgressBar>,
    afmt: &ActionFormatter<'a, F>,
) -> Result<(), anyhow::Error>
where
    F: SchemaFetcher + 'a,
    M: Fn(&SigningHead, &[CheckedKey]) -> Result<SignedTransaction, anyhow::Error>,
{
    let wait_for = if optimistic {
        PUSH_LEVEL_BLOCK
    } else {
        PUSH_LEVEL_FINAL
    };
    sign_and_send(
        &Node {
            base_url,
            client,
            read_for: ReadFor::Push,
        },
        keys,
        signs_for,
        make,
        |packed| {
            push_transaction_impl(
                base_url,
                client.clone(),
                packed,
                fmt,
                console,
                progress,
                wait_for,
                afmt,
            )
        },
    )
    .await
}

/// [`push_at_head`], with the node's readings and the push given: the hashes,
/// then the head (its few seconds are not spent on the other reading),
/// then `make`, then `send`. All of it again, once, on a refusal of the
/// expiration.
async fn sign_and_send<R, M, S, Fut>(
    node: &R,
    keys: &[AnyPrivateKey],
    signs_for: &SignsFor,
    make: M,
    send: S,
) -> Result<(), anyhow::Error>
where
    R: Readings,
    M: Fn(&SigningHead, &[CheckedKey]) -> Result<SignedTransaction, anyhow::Error>,
    S: Fn(Vec<u8>) -> Fut,
    Fut: std::future::Future<Output = Result<(), anyhow::Error>>,
{
    // The keys the last attempt signed with, once it has reached its push:
    // a failure before the push is not a failed push.
    let pushed_with = std::sync::Mutex::new(None::<Vec<CheckedKey>>);
    let (make, send, pushed_with) = (&make, &send, &pushed_with);
    let result = with_one_resign(move || async move {
        *pushed_with.lock().unwrap() = None;
        let keys = checked_keys(node, keys, signs_for).await?;
        let head = node.head().await?;
        let packed = psio::to_pssz(&make(&head, &keys)?);
        *pushed_with.lock().unwrap() = Some(keys);
        send(packed).await
    })
    .await;
    result.map_err(|failure| match pushed_with.lock().unwrap().take() {
        Some(keys) => failed_send("Failed to push transaction", &keys, failure),
        None => failure,
    })
}

/// Reads, from the node a login is then sent to, the hashes the claims of
/// `keys` name ([`get_checked_keys`]; `signs_for` says whose records are
/// read) and the pair of that node's signing head, which is the pair its
/// door holds a login to, signs `login` for them
/// ([`crate::sign_login`]: a login names no block) and has `send` post it
/// to the same node. What `send` answers is the answer.
///
/// A login the node refused for what was sent says, in one more line,
/// which key signed as a key no account holds, if any did
/// ([`refused_key_line`]). A login that failed for another reason does
/// not.
pub async fn login_at_head<T, S, Fut>(
    base_url: &Url,
    client: &reqwest::Client,
    keys: &[AnyPrivateKey],
    signs_for: &SignsFor,
    login: Transaction,
    send: S,
) -> Result<T, anyhow::Error>
where
    S: FnOnce(Vec<u8>) -> Fut,
    Fut: std::future::Future<Output = Result<T, anyhow::Error>>,
{
    let node = Node {
        base_url,
        client,
        read_for: ReadFor::Login,
    };
    sign_login_and_send(&node, keys, signs_for, login, send).await
}

/// [`login_at_head`], with the node's readings given: the hashes, then the
/// head, then `send`.
async fn sign_login_and_send<R, T, S, Fut>(
    node: &R,
    keys: &[AnyPrivateKey],
    signs_for: &SignsFor,
    login: Transaction,
    send: S,
) -> Result<T, anyhow::Error>
where
    R: Readings,
    S: FnOnce(Vec<u8>) -> Fut,
    Fut: std::future::Future<Output = Result<T, anyhow::Error>>,
{
    let keys = checked_keys(node, keys, signs_for).await?;
    let pair = node.head().await?.pair();
    let packed = psio::to_pssz(&crate::sign_login(login, pair, &keys)?);
    send(packed)
        .await
        .map_err(|failure| match refused_key_line(&keys, &failure) {
            Some(line) => failure.context(format!("Failed to log in\n{line}")),
            None => failure,
        })
}

/// A block named in a [`PushReply`].
#[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, Serialize, Deserialize)]
pub struct PushBlock {
    pub number: u32,
    /// 64 lower-case hex digits.
    pub id: String,
}

/// The reply to `push_transaction` once the transaction is accepted
/// (status 200): the Rust twin of `SystemService::PushReply`, members in
/// its order (packages/system/Transact/PUSH-LEVELS.md,
/// gofractally/psibase#2419).
///
/// `outcome` is `"ok"` when `level` was reached. Any other outcome
/// (`"trial_failed"`, `"failed"`, `"expired"`) means it was not, and
/// `error` says why.
#[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, Serialize, Deserialize)]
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
    /// `block`, `final`: the block the transaction is in.
    #[serde(default)]
    pub block: Option<PushBlock>,
    /// Of the trial (`speculative`) or of the application in the block.
    #[serde(default)]
    pub trace: Option<TransactionTrace>,
    /// Present iff `outcome` is not `"ok"`.
    #[serde(default)]
    pub error: Option<String>,
    /// A failed trial (`"trial_failed"`): who refused it and with what
    /// (doc/consensus/host-api.md, section 16).
    #[serde(default)]
    pub refusal: Option<PushRefusal>,
    /// `block`, `final`, outcome `"ok"`: the proof that the transaction is
    /// in `block` ([`InclusionProof`]; gofractally/psibase#3278). Absent
    /// where the node could not make it, and in the reply of a node of
    /// before the proof; the reply is the same without. In JSON its bytes
    /// are hex, read in either case and written as psio writes bytes.
    #[serde(default)]
    pub proof: Option<InclusionProof>,
}

impl PushReply {
    /// Whether this reply, of a transaction that was not applied, is the
    /// node's refusal of WHAT WAS SENT ([`node_refused`]). It is not
    /// where the transaction expired (the outcome `expired`, or words
    /// that refuse the expiration: [`refuses_the_expiration`]), and not
    /// where the failure is the node's alone, by the cause code of the
    /// refusal or of the trace ([`CAUSES_NOT_OF_WHAT_WAS_SENT`]).
    fn refuses_what_was_sent(&self) -> bool {
        let traced = self.trace.as_ref();
        let traced_words = traced
            .and_then(|trace| trace.error.as_ref())
            .map(|error| error.to_string_lossy().to_string());
        let says = |words: &Option<String>| words.as_deref().is_some_and(refuses_the_expiration);
        if self.outcome == "expired" || says(&self.error) || says(&traced_words) {
            return false;
        }
        // 0 in a trace is a service's abort: no code of the node's
        let cause = self
            .refusal
            .as_ref()
            .and_then(PushRefusal::node_cause)
            .or_else(|| traced.and_then(|trace| trace.cause).map(u32::from));
        !cause.is_some_and(|code| CAUSES_NOT_OF_WHAT_WAS_SENT.contains(&code))
    }
}

/// The id of the transaction a push sends, from the bytes that are sent
/// (a packed [`SignedTransaction`]): the SHA-256 of the transaction's
/// packed bytes inside them, as a block holds them. It is what a proof in
/// the reply is checked against ([`check_push_reply_proof`]).
pub fn sent_transaction_id(sent: &[u8]) -> Result<Checksum256, anyhow::Error> {
    let signed: SignedTransaction = psio::from_pssz(sent)
        .map_err(|e| anyhow::anyhow!("what was sent is not a packed signed transaction: {e}"))?;
    Ok(transaction_id(&signed))
}

/// Holds the proof a reply carries to the transaction that was sent and
/// to the block the same reply names: the proof must show the transaction
/// `id` ([`sent_transaction_id`] of what was sent, never the reply's own
/// `id` word) to be in that block ([`check_inclusion_proof`]). A proof
/// that does not is an error that names the block.
///
/// A reply without a proof is not an error: a node gives none for a block
/// past its limits, at a level before `block`, or for an outcome that is
/// not `"ok"`, and a node of before the proof gives none at all.
///
/// The proof shows the transaction to be in the block with that id. That
/// the block is the chain's stays the node's word (`level`).
pub fn check_push_reply_proof(id: &Checksum256, reply: &PushReply) -> Result<(), anyhow::Error> {
    let Some(proof) = &reply.proof else {
        return Ok(());
    };
    let refused = |message: String| Err(anyhow::Error::new(Error::Message { message }));
    let Some(block) = &reply.block else {
        return refused("the node's reply has a proof and names no block for it".to_string());
    };
    let number = block.number;
    let Ok(block_id) = psio::from_hex_array::<32>(&block.id).map(Checksum256::from) else {
        return refused(format!(
            "the node's reply names block {number} by an id that is not 64 hex digits, \
             so its proof shows the transaction in no block that is named"
        ));
    };
    if get_block_num(&block_id) != number {
        return refused(format!(
            "the node's reply names block {number} by the id of block {}, \
             so its proof shows the transaction in no block that is named",
            get_block_num(&block_id)
        ));
    }
    if check_inclusion_proof(id, proof, &block_id) {
        return Ok(());
    }
    let shown = match inclusion_proof_block(id, proof) {
        Some(other) => format!(
            "it is a proof of block {} ({})",
            get_block_num(&other),
            psio::to_hex_lower(other)
        ),
        None => "it shows the transaction in no block".to_string(),
    };
    refused(format!(
        "the node's proof does not show the transaction {} in block {number} ({}): {shown}",
        psio::to_hex_lower(id),
        psio::to_hex_lower(block_id),
    ))
}

/// Answered when a block containing the transaction is published: a query
/// or a push sent after the answer sees it.
pub const PUSH_LEVEL_BLOCK: &str = "block";
/// Answered when that block is irreversible.
pub const PUSH_LEVEL_FINAL: &str = "final";

async fn push_transaction_impl<'a, F: SchemaFetcher>(
    base_url: &Url,
    client: reqwest::Client,
    packed: Vec<u8>,
    fmt: TraceFormat,
    console: bool,
    progress: Option<&ProgressBar>,
    wait_for: &str,
    afmt: &ActionFormatter<'a, F>,
) -> Result<(), anyhow::Error> {
    let wait_for = format!("?wait_for={wait_for}");
    // The id of the transaction, from the bytes that are sent: what a
    // proof in the reply is held to, whatever id the reply names.
    let sent_id = sent_transaction_id(&packed);

    // A node that ends the wait itself (503, `lost` or `wait_ended`) is an
    // error here with the node's words: nothing is known of the
    // transaction.
    let reply: PushReply = as_json_or_pssz(
        client
            .post(
                transact::SERVICE
                    .url(base_url)?
                    .join("/push_transaction")?
                    .join(&wait_for)?,
            )
            .header("Content-Type", "application/octet-stream")
            .header("Accept", "application/octet-stream")
            .body(packed),
    )
    .await?;
    if matches!(fmt, TraceFormat::Reply) {
        progress.suspend(|| -> Result<(), anyhow::Error> {
            println!("{}", serde_json::to_string_pretty(&reply)?);
            Ok(std::io::stdout().flush()?)
        })?;
    }
    // A reply that carries a proof is believed only if the proof shows
    // what was sent to be in the block the reply names; a reply without
    // one is taken as before.
    if reply.proof.is_some() {
        check_push_reply_proof(&sent_id?, &reply)?;
    }
    let failed = reply.outcome != "ok";
    let why = || {
        let words = reply.error.clone().unwrap_or_default();
        if words.is_empty() {
            format!("the transaction was not applied ({})", reply.outcome)
        } else {
            words
        }
    };
    // The node's answer that the transaction failed is its refusal of
    // what was sent ([`node_refused`]), unless the reply says otherwise
    // ([`PushReply::refuses_what_was_sent`]): a transaction that expired
    // was never applied and nothing was found wrong with it, and one the
    // node could not run to its end was not refused for what is in it.
    let refused = reply.refuses_what_was_sent();
    let not_applied = || {
        let message = why();
        if refused {
            Error::ExecutionFailed { message }
        } else {
            Error::Message { message }
        }
    };
    let Some(trace) = reply.trace.clone() else {
        // (`expired`, or a trace too large to be sent)
        return if failed { Err(not_applied())? } else { Ok(()) };
    };
    if console {
        progress.suspend(|| {
            print!("{}", trace.console());
            std::io::stdout().flush()
        })?;
    }
    let traced_error = trace
        .error
        .as_ref()
        .is_some_and(|e| !e.to_string_lossy().is_empty());
    // The error of the trace is the same answer, said by the trace
    let traced = fmt.error_for_trace(trace, progress, afmt).await;
    if refused {
        traced?;
    } else {
        traced.map_err(not_a_refusal)?;
    }
    if failed && !traced_error {
        Err(not_applied())?;
    }
    Ok(())
}

pub async fn push_transaction<'a, F: SchemaFetcher + 'a>(
    base_url: &Url,
    client: reqwest::Client,
    packed: Vec<u8>,
    fmt: TraceFormat,
    console: bool,
    progress: Option<&ProgressBar>,
    afmt: &ActionFormatter<'a, F>,
) -> Result<(), anyhow::Error> {
    push_transaction_impl(
        base_url,
        client.clone(),
        packed,
        fmt,
        console,
        progress,
        PUSH_LEVEL_FINAL,
        afmt,
    )
    .await
    .context("Failed to push transaction")?;
    Ok(())
}

pub async fn push_transaction_optimistic<'a, F: SchemaFetcher + 'a>(
    base_url: &Url,
    client: reqwest::Client,
    packed: Vec<u8>,
    fmt: TraceFormat,
    console: bool,
    progress: Option<&ProgressBar>,
    afmt: &ActionFormatter<'a, F>,
) -> Result<(), anyhow::Error> {
    push_transaction_impl(
        base_url,
        client,
        packed,
        fmt,
        console,
        progress,
        PUSH_LEVEL_BLOCK,
        afmt,
    )
    .await
    .context("Failed to push transaction")?;
    Ok(())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct GQLError {
    message: String,
}

#[derive(Deserialize)]
struct QueryRoot<T> {
    data: Option<T>,
    errors: Option<Vec<GQLError>>,
}

pub trait ChainUrl {
    fn url(self, base_url: &reqwest::Url) -> Result<reqwest::Url, anyhow::Error>;
}

impl ChainUrl for AccountNumber {
    fn url(self, base_url: &reqwest::Url) -> Result<reqwest::Url, anyhow::Error> {
        crate::AccountName::from(self).url(base_url)
    }
}

impl ChainUrl for crate::AccountName {
    fn url(self, base_url: &reqwest::Url) -> Result<reqwest::Url, anyhow::Error> {
        let Some(url::Host::Domain(host)) = base_url.host() else {
            Err(Error::NoDomain)?
        };
        let name = self.to_string();
        if name.is_empty() || name.starts_with('#') {
            return Err(anyhow::anyhow!("an app URL needs the full account name"));
        }
        let mut url = base_url.clone();
        url.set_host(Some(&(format!("{name}.{host}"))))?;
        Ok(url)
    }
}

#[test]
fn app_urls_use_the_full_spelling() {
    let network = reqwest::Url::parse("https://example.org:8080/").unwrap();
    let app = "abcdefghijklmnopqrstuvwx"
        .parse::<crate::AccountName>()
        .unwrap();
    assert!(app.number().url(&network).is_err());
    assert_eq!(
        app.url(&network).unwrap().as_str(),
        "https://abcdefghijklmnopqrstuvwx.example.org:8080/"
    );
}

pub async fn gql_query<T: DeserializeOwned>(
    base_url: &reqwest::Url,
    client: &mut reqwest::Client,
    account: AccountNumber,
    body: String,
) -> Result<T, anyhow::Error> {
    let url = account.url(base_url)?.join("graphql")?;
    let result: QueryRoot<T> = as_json(
        client
            .post(url)
            .header("Content-Type", "application/graphql")
            .body(body),
    )
    .await?;
    if let Some(error) = result.errors {
        Err(Error::GraphQLError {
            message: error.into_iter().next().unwrap().message,
        })?
    }
    let Some(data) = result.data else {
        Err(Error::GraphQLWrongResponse)?
    };
    Ok(data)
}

#[cfg(test)]
mod tapos_tests {
    use super::*;
    use crate::TimePointSec;

    const PACKED: &str = "application/octet-stream";

    /// A head that names the final block 387, three blocks behind it.
    fn a_head() -> SigningHead {
        let mut id = [0x5a; 32];
        id[..4].copy_from_slice(&387u32.to_be_bytes());
        SigningHead {
            headNum: 390,
            headTime: "2027-01-15T08:00:00Z".parse().unwrap(),
            refBlockIndex: 3,
            refBlockNum: 387,
            refBlockId: id.into(),
            isFinal: true,
            claimGasLimit: crate::claim_gas::DEFAULT_LIMIT,
            claimGasSetup: crate::claim_gas::DEFAULT_SETUP,
        }
    }

    #[test]
    fn the_head_is_read_from_one_packed_answer() {
        let head = a_head();
        let packed = psio::to_pssz(&head);
        assert_eq!(head_of_reply(200, Some(PACKED), &packed).unwrap(), head);
        // A head that names itself: the index is the number's low 7 bits
        let own = SigningHead::of_block(387, &head.refBlockId, head.headTime, head.pair());
        assert_eq!(
            (own.headNum, own.refBlockNum, own.refBlockIndex, own.isFinal),
            (387, 387, 3, false)
        );
        assert_eq!(
            own.signed_hash(&[7; 32].into()),
            head.signed_hash(&[7; 32].into())
        );
    }

    #[test]
    fn a_node_that_does_not_give_the_packed_head_is_an_error() {
        let says = |result: Result<SigningHead, anyhow::Error>| {
            let message = result.unwrap_err().to_string();
            assert!(
                message.contains(
                    "the node's /common/tapos/head does not give the head a signer needs"
                ),
                "{message}"
            );
            message
        };
        let packed = psio::to_pssz(&a_head());
        // Before the first block: 404 with a plain text
        assert!(says(head_of_reply(
            404,
            Some("text/plain"),
            b"The chain has no block yet\n"
        ))
        .contains("HTTP 404: The chain has no block yet"));
        // A node whose services are older answers JSON: not read, not guessed from
        let old = br#"{"refBlockIndex":3,"refBlockSuffix":7,"blockNum":387,"time":"2027-01-15T08:00:00Z"}"#;
        assert!(says(head_of_reply(200, Some("application/json"), old))
            .contains("its reply is application/json"));
        assert!(says(head_of_reply(200, None, &packed)).contains("of no stated type"));
        // Not the record: cut short, or not it at all
        says(head_of_reply(
            200,
            Some(PACKED),
            &packed[..packed.len() - 1],
        ));
        says(head_of_reply(200, Some(PACKED), b"<html>502</html>"));
        says(head_of_reply(
            500,
            Some("text/plain"),
            b"service unavailable",
        ));
        // Bytes after the record are not a head
        let mut longer = packed.clone();
        longer.push(0);
        says(head_of_reply(200, Some(PACKED), &longer));
        // A record that does not name what it says: the index of another
        // block, a block above the head, an id of another number
        let good = a_head();
        assert!(good.names_its_block());
        let mut other_id = good.refBlockId;
        other_id[3] ^= 1;
        for bad in [
            SigningHead {
                refBlockIndex: 4,
                ..good
            },
            SigningHead {
                refBlockNum: 259,
                ..good
            },
            SigningHead {
                headNum: 386,
                ..good
            },
            SigningHead {
                refBlockId: other_id,
                ..good
            },
        ] {
            assert!(!bad.names_its_block(), "{bad:?}");
            assert!(says(head_of_reply(200, Some(PACKED), &psio::to_pssz(&bad)))
                .contains("does not name block"));
        }
        // A failed run of the service: the refusal's words, not the object
        let refused = r#"{"cause":"node","error":{"trxId":"","actionIndex":null,"service":null,"method":null,"bytes":"0a000000"},"text":"unknown service account: db"}"#;
        assert!(says(head_of_reply(
            500,
            Some("application/json"),
            refused.as_bytes()
        ))
        .ends_with("(HTTP 500: unknown service account: db)"));
        assert_eq!(refusal_words(refused), "unknown service account: db");
        assert_eq!(refusal_words("plain words"), "plain words");
    }

    #[test]
    fn hash_tapos_expires_eight_seconds_after_the_heads_time() {
        let head = a_head();
        let tapos = head.hash_tapos();
        assert_eq!(
            tapos.expiration,
            head.headTime + crate::Seconds::from_ticks(8)
        );
        assert_eq!(
            tapos.expiration.ticks() - head.headTime.ticks(),
            Tapos::HASH_SIGN_AHEAD_SECONDS
        );
        assert_eq!(tapos.flags, 0);
        // It names the block the head says to name, not the head
        assert_eq!(tapos.refBlockIndex, head.refBlockIndex);
        assert_eq!(
            crate::named_block(head.headNum, tapos.refBlockIndex),
            Some(head.refBlockNum)
        );
        // This computer's clock has no part in it: a head of long ago
        // gives an expiration of long ago.
        let old = SigningHead {
            headTime: TimePointSec::from_ticks(1_000),
            ..head
        };
        assert_eq!(old.hash_tapos().expiration, TimePointSec::from_ticks(1_008));
        assert_eq!(
            old.tapos(ReplayMode::Hash, AccountNumber::new(0)),
            old.hash_tapos()
        );
    }

    #[test]
    fn sequenced_tapos_of_a_burst_rises_by_one() {
        let head = a_head();
        let account = AccountNumber::from_str("seqrpc").unwrap();
        let other = AccountNumber::from_str("seqrpcb").unwrap();
        let s0 = head.headTime.ticks();
        let burst: Vec<Tapos> = (0..4).map(|_| head.sequenced_tapos(account)).collect();
        for (i, tapos) in burst.iter().enumerate() {
            assert_eq!(tapos.flags, Tapos::SEQUENCED_FLAG);
            assert_eq!(
                tapos.replay_protection(),
                crate::ReplayProtection::Sequenced {
                    sequence: s0 + i as i64
                }
            );
            assert_eq!(tapos.refBlockIndex, head.refBlockIndex);
        }
        // Another account is not moved by it
        assert_eq!(other_sequence(&head, other), s0);
        // A later head, behind what was signed: one above the last
        let later = SigningHead {
            headTime: head.headTime + crate::Seconds::from_ticks(2),
            ..head
        };
        assert_eq!(other_sequence(&later, account), s0 + 4);
        // A head past it: the head's time
        let much_later = SigningHead {
            headTime: head.headTime + crate::Seconds::from_ticks(60),
            ..head
        };
        assert_eq!(other_sequence(&much_later, account), s0 + 60);
        assert_eq!(
            much_later
                .tapos(ReplayMode::Sequenced, account)
                .expiration
                .ticks(),
            s0 + 61
        );
    }

    fn other_sequence(head: &SigningHead, account: AccountNumber) -> i64 {
        head.sequenced_tapos(account).expiration.ticks()
    }

    #[test]
    fn sequenced_tapos_at_height_counts_from_the_heads_own_number() {
        let head = a_head();
        let account = AccountNumber::from_str("seqrpcheight").unwrap();
        assert_ne!(head.headNum, head.refBlockNum);
        let burst: Vec<Tapos> = (0..3)
            .map(|_| head.sequenced_tapos_at_height(account))
            .collect();
        for (i, tapos) in burst.iter().enumerate() {
            assert_eq!(tapos.flags, Tapos::SEQUENCED_FLAG);
            assert_eq!(tapos.expiration.ticks(), 390 * 1024 + i as i64);
            assert_eq!(tapos.refBlockIndex, head.refBlockIndex);
        }
        let later = SigningHead {
            headNum: 391,
            ..head
        };
        assert_eq!(
            later.sequenced_tapos_at_height(account).expiration.ticks(),
            391 * 1024
        );
        assert_eq!(other_sequence(&head, account), head.headTime.ticks());
    }

    #[tokio::test]
    async fn a_refused_expiration_is_signed_again_once() {
        use std::cell::Cell;
        let run = |answers: &'static [Result<u32, &'static str>]| async move {
            let calls = Cell::new(0);
            let result = with_one_resign(|| {
                let answer = answers[calls.get()];
                calls.set(calls.get() + 1);
                async move {
                    answer.map_err(|e| anyhow::anyhow!(e).context("Failed to push transaction"))
                }
            })
            .await;
            (result.map_err(|e| format!("{e:#}")), calls.get())
        };
        // Accepted: one attempt
        assert_eq!(run(&[Ok(7)]).await, (Ok(7), 1));
        // Refused as expired, or as too far ahead: a second attempt, whose answer stands
        assert_eq!(
            run(&[Err("transaction has expired"), Ok(8)]).await,
            (Ok(8), 2)
        );
        assert_eq!(
            run(&[Err("transaction was submitted too early: it may expire at most 10 seconds after the block's time"), Ok(9)]).await,
            (Ok(9), 2)
        );
        // Refused twice: no third attempt
        let (result, calls) = run(&[
            Err("transaction has expired"),
            Err("transaction has expired"),
            Ok(1),
        ])
        .await;
        assert_eq!(
            (
                result.unwrap_err().contains("transaction has expired"),
                calls
            ),
            (true, 2)
        );
        // Any other refusal: not signed again
        let (result, calls) = run(&[Err("duplicate transaction"), Ok(1)]).await;
        assert_eq!(
            (result.unwrap_err().contains("duplicate transaction"), calls),
            (true, 1)
        );
    }

    #[test]
    fn a_life_longer_than_the_margin_is_refused_with_the_limit() {
        assert_eq!(parse_hash_lifetime("8"), Ok(8));
        assert_eq!(parse_hash_lifetime("1"), Ok(1));
        for refused in ["9", "10", "30", "60", "3600", "0", "-1"] {
            let message = parse_hash_lifetime(refused).unwrap_err();
            assert!(message.contains("1 to 8 seconds"), "{message}");
            assert!(message.contains(&format!("not {refused}")), "{message}");
            assert!(message.contains("at most 10 seconds"), "{message}");
        }
        assert!(parse_hash_lifetime("soon")
            .unwrap_err()
            .contains("not a number"));
        let head = a_head();
        assert_eq!(head.hash_tapos_expiring(8), head.hash_tapos());
        let short = head.hash_tapos_expiring(3);
        assert_eq!(
            short.expiration,
            head.headTime + crate::Seconds::from_ticks(3)
        );
        assert_eq!((short.flags, short.refBlockIndex), (0, head.refBlockIndex));
    }

    #[test]
    fn the_refusals_that_mean_sign_again() {
        // Transact's words (packages/system/Transact/src/Transact.cpp, checkTapos)
        assert!(outside_hash_window("transaction has expired"));
        assert!(outside_hash_window(
            "Failed to push transaction: transaction was submitted too early: it may expire at most 10 seconds after the block's time"
        ));
        // Not these: nothing a new signature would change, or not known
        // to be safe to sign again
        for other in [
            "duplicate transaction",
            "The transaction expired before it was in a block.",
            "transaction sequence 5 is not above the last of alice",
            crate::NAMES_NO_BLOCK,
            "Login expired",
            "",
        ] {
            assert!(!outside_hash_window(other), "{other}");
        }
    }

    /// A key as a signing tool sees one: `device` says whether a person
    /// or a device confirms each signature.
    #[derive(Debug)]
    struct KeyOfKind {
        device: bool,
    }
    impl crate::Signer for KeyOfKind {
        fn public_key(&self) -> Vec<u8> {
            vec![]
        }
        fn sign(&self, _data: &[u8]) -> Vec<u8> {
            vec![]
        }
        fn confirmed_by_device(&self) -> bool {
            self.device
        }
    }

    #[test]
    fn the_mode_a_tool_signs_in_follows_the_kind_of_key() {
        let key = |device| AnyPrivateKey {
            key: std::sync::Arc::new(KeyOfKind { device }),
        };
        let (file, token) = (key(false), key(true));
        // No key (an account anybody may sign for), or keys in files: hash
        assert_eq!(ReplayMode::for_keys(false, &[]), ReplayMode::Hash);
        assert_eq!(
            ReplayMode::for_keys(false, &[file.clone(), file.clone()]),
            ReplayMode::Hash
        );
        // A key a device confirms, alone or among others: sequenced
        assert_eq!(
            ReplayMode::for_keys(false, &[token.clone()]),
            ReplayMode::Sequenced
        );
        assert_eq!(
            ReplayMode::for_keys(false, &[file.clone(), token.clone()]),
            ReplayMode::Sequenced
        );
        // Asked for: sequenced whatever the keys
        assert_eq!(ReplayMode::for_keys(true, &[]), ReplayMode::Sequenced);
        assert_eq!(
            ReplayMode::for_keys(true, &[file.clone()]),
            ReplayMode::Sequenced
        );
        // The id a key's claim names does not change who confirms
        assert!(token.checked_by([7; 32].into()).key().confirmed_by_device());
        assert!(!file.checked_by([7; 32].into()).key().confirmed_by_device());
    }
}

/// How a tool puts its readings together before it signs: whose records it
/// asks, when it asks the list, and that it reads again when it signs
/// again; and what it tells a person where a send fails. The node is
/// played: its readings by [`Played`], and, where a send has to fail in
/// one way or another, its HTTP side by a listener on the loopback
/// address. The push is the tools' own ([`push_transaction_impl`]) and
/// the login is read as `psibase login` reads it ([`as_json`]). Nothing
/// leaves this machine.
#[cfg(test)]
mod claim_hash_tests {
    use super::*;
    use crate::{key_ending, sign_transaction, StoredKey, StoredKeys, VERIFY_K1};
    use std::str::FromStr;
    use std::sync::{Arc, Mutex};

    /// A hash of code: `first`, then 24 bytes `rest`.
    const fn hash_of(first: [u8; 8], rest: u8) -> Checksum256 {
        let mut hash = [rest; 32];
        let mut i = 0;
        while i < 8 {
            hash[i] = first[i];
            i += 1;
        }
        Checksum256(hash)
    }

    // `OLD` and `NEW` begin with the same eight bytes: whatever reads
    // less than all 32 bytes of a hash takes one for the other.
    const OLD: Checksum256 = hash_of([0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef], 0x11);
    const NEW: Checksum256 = hash_of([0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef], 0x22);
    const NOW: Checksum256 = hash_of([0x93, 0xa4, 0x4b, 0xbb, 0x96, 0xc7, 0x51, 0x21], 0x33);

    fn account(name: &str) -> AccountNumber {
        AccountNumber::from_exact(name).unwrap()
    }

    fn a_key() -> AnyPrivateKey {
        let key = crate::generate_k1_private_key();
        AnyPrivateKey::from_str(
            &crate::wif_encode(&key.secret, key.compressed, key.network).unwrap(),
        )
        .unwrap()
    }

    /// `account`'s record with `key` as its owner key and its active key,
    /// stored with `checker`.
    fn holds(account_name: &str, key: &AnyPrivateKey, checker: Checksum256) -> StoredKeys {
        let stored = StoredKey {
            key: key.public_key(),
            checker,
        };
        StoredKeys {
            account: account(account_name),
            owner: stored.clone(),
            active: stored,
            prior_owners: vec![],
        }
    }

    fn sent_by(sender: &str) -> Action {
        crate::login_action(account(sender), account("tokens"), "x", 0)
    }

    /// A node: the records it holds at each reading of them (the last one
    /// from then on), whether it answers the list of checkers, and what
    /// it was asked, in order.
    struct Played {
        records: Vec<Vec<StoredKeys>>,
        no_list: bool,
        asked: Mutex<Vec<String>>,
    }

    impl Played {
        fn holding(records: Vec<Vec<StoredKeys>>) -> Self {
            Self {
                records,
                no_list: false,
                asked: Mutex::new(vec![]),
            }
        }
        /// The same node, with no answer for the list of checkers.
        fn without_the_list(records: Vec<StoredKeys>) -> Self {
            Self {
                no_list: true,
                ..Self::holding(vec![records])
            }
        }
        fn asked(&self) -> Vec<String> {
            self.asked.lock().unwrap().clone()
        }
    }

    #[async_trait]
    impl Readings for Played {
        async fn stored_keys(
            &self,
            accounts: &[AccountNumber],
        ) -> Result<Vec<StoredKeys>, anyhow::Error> {
            let mut asked = self.asked.lock().unwrap();
            let reading = asked.iter().filter(|what| what.starts_with("keys")).count();
            let names: Vec<String> = accounts.iter().map(|a| a.to_string()).collect();
            asked.push(format!("keys of {}", names.join(" ")));
            let held = &self.records[reading.min(self.records.len() - 1)];
            Ok(held
                .iter()
                .filter(|record| accounts.contains(&record.account))
                .cloned()
                .collect())
        }
        async fn checkers(&self) -> Result<Checkers, anyhow::Error> {
            self.asked.lock().unwrap().push("the list".into());
            if self.no_list {
                anyhow::bail!("404 Not Found: no such page");
            }
            let entry = [&VERIFY_K1.value.to_le_bytes()[..], &NOW[..]].concat();
            Ok(Checkers::of_bytes(&entry).unwrap())
        }
        async fn head(&self) -> Result<SigningHead, anyhow::Error> {
            self.asked.lock().unwrap().push("the head".into());
            Ok(played_head())
        }
    }

    /// The pair in force on the played chain: not the one a chain boots
    /// with, so that a budget counted in another pair is seen.
    const PLAYED_PAIR: crate::claim_gas::Pair = crate::claim_gas::Pair {
        limit: 1 << 30,
        setup: 300_000,
    };

    /// The head the played node answers: the final block 387, three
    /// blocks behind it.
    fn played_head() -> SigningHead {
        let mut id = [0x5a; 32];
        id[..4].copy_from_slice(&387u32.to_be_bytes());
        SigningHead {
            headNum: 390,
            headTime: "2027-01-15T08:00:00Z".parse().unwrap(),
            refBlockIndex: 3,
            refBlockNum: 387,
            refBlockId: id.into(),
            isFinal: true,
            claimGasLimit: PLAYED_PAIR.limit,
            claimGasSetup: PLAYED_PAIR.setup,
        }
    }

    #[tokio::test]
    async fn the_records_of_the_named_and_the_senders_are_asked_and_the_list_only_if_needed() {
        let (alices, prods, nobodys) = (a_key(), a_key(), a_key());
        let records = vec![holds("alice", &alices, OLD), holds("prod", &prods, NEW)];
        let actions = [sent_by("root"), sent_by("alice"), sent_by("root")];
        let signs_for = SignsFor::of_actions(&actions, &[account("prod")]);

        // Every key is in a record: the records of the account named and
        // of each sender are asked, once, and the list is not.
        let node = Played::holding(vec![records.clone()]);
        let keys = checked_keys(&node, &[alices.clone(), prods.clone()], &signs_for)
            .await
            .unwrap();
        assert_eq!(node.asked(), ["keys of prod root alice"]);
        assert_eq!(
            keys.iter().map(|key| key.checker()).collect::<Vec<_>>(),
            [OLD, NEW]
        );
        assert!(keys.iter().all(|key| !key.from_the_list()));

        // One key is in none: the list is asked, after the records, and
        // only that key takes its hash.
        let node = Played::holding(vec![records.clone()]);
        let keys = checked_keys(&node, &[prods.clone(), nobodys.clone()], &signs_for)
            .await
            .unwrap();
        assert_eq!(node.asked(), ["keys of prod root alice", "the list"]);
        assert_eq!(
            keys.iter()
                .map(|key| (key.checker(), key.from_the_list()))
                .collect::<Vec<_>>(),
            [(NEW, false), (NOW, true)]
        );

        // The account that holds the key was not named and does not send:
        // its record is not asked, and the key is one no account holds.
        let node = Played::holding(vec![records.clone()]);
        let unnamed = SignsFor::of_actions(&actions[..1], &[]);
        let keys = checked_keys(&node, &[prods.clone()], &unnamed)
            .await
            .unwrap();
        assert_eq!(node.asked(), ["keys of root", "the list"]);
        assert_eq!((keys[0].checker(), keys[0].from_the_list()), (NOW, true));

        // No key signs: the node is asked nothing.
        let node = Played::holding(vec![records]);
        assert!(checked_keys(&node, &[], &signs_for)
            .await
            .unwrap()
            .is_empty());
        assert_eq!(node.asked(), [""; 0]);
    }

    /// The hashes the claims of each transaction `send` was given.
    fn pushed_hashes(pushed: &Mutex<Vec<Vec<u8>>>) -> Vec<Vec<Checksum256>> {
        pushed
            .lock()
            .unwrap()
            .iter()
            .map(|packed| {
                let signed: SignedTransaction = psio::from_pssz(packed).unwrap();
                let transaction: Transaction = signed.transaction.decode().unwrap();
                transaction
                    .claims
                    .iter()
                    .map(|claim| claim.verifier)
                    .collect()
            })
            .collect()
    }

    #[tokio::test]
    async fn the_ids_are_read_again_when_a_transaction_is_signed_again() {
        let key = a_key();
        // The account's key is stored again, under other code, between the
        // first signing and the second.
        let node = Played::holding(vec![
            vec![holds("alice", &key, OLD)],
            vec![holds("alice", &key, NEW)],
        ]);
        let actions = vec![sent_by("alice")];
        let signs_for = SignsFor::of_actions(&actions, &[]);
        let pushed = Mutex::new(Vec::new());
        sign_and_send(
            &node,
            std::slice::from_ref(&key),
            &signs_for,
            |head, keys| {
                Ok(sign_transaction(
                    head.transaction(ReplayMode::Hash, actions.clone()),
                    head,
                    keys,
                )?)
            },
            |packed| {
                let mut pushed = pushed.lock().unwrap();
                pushed.push(packed);
                let first = pushed.len() == 1;
                async move {
                    if first {
                        anyhow::bail!("transaction has expired")
                    }
                    Ok(())
                }
            },
        )
        .await
        .unwrap();
        assert_eq!(
            node.asked(),
            ["keys of alice", "the head", "keys of alice", "the head"]
        );
        assert_eq!(pushed_hashes(&pushed), [[OLD], [NEW]]);
    }

    /// What signs for a transaction `root` sends, as `psibase` says it: it
    /// has the option `--key-of`, and `named` is what a person gave it.
    fn root_sends(named: &[&str]) -> SignsFor {
        let named: Vec<AccountNumber> = named.iter().map(|name| account(name)).collect();
        SignsFor::of_actions(&[sent_by("root")], &named).with_key_of()
    }

    /// What a played node answers a request with: a status, a content
    /// type and a body; or nothing, and the connection is closed.
    type Answer = Option<(u16, &'static str, String)>;

    const JSON: &str = "application/json";
    const TEXT: &str = "text/plain";

    /// A node's HTTP side: it reads each request whole and answers it with
    /// `answer`, or, given none, closes the connection without a word.
    /// Every request gets the same (a push that is signed again asks
    /// twice). Gives the address it listens on, on the loopback.
    async fn a_node_that_answers(answer: Answer) -> std::net::SocketAddr {
        let the_same = move |_: &Received| {
            let (status, content_type, body) = answer.clone()?;
            Some((status, content_type, body.into_bytes()))
        };
        a_node_played_by(the_same).await.0
    }

    /// A request a played node received: its first line, its head in lower
    /// case, and its body.
    #[derive(Debug, Clone)]
    struct Received {
        line: String,
        head: String,
        body: Vec<u8>,
    }

    /// What a played node answers one request with: a status, a content
    /// type and a body, which may be bytes; or nothing, and the connection
    /// is closed.
    type Reply = Option<(u16, &'static str, Vec<u8>)>;

    /// A node's HTTP side, played by `respond`: it reads each request
    /// whole, answers it with what `respond` gives for it (given nothing,
    /// it closes the connection without a word), and keeps it. Gives the
    /// address it listens on, on the loopback, and the requests it has
    /// received so far, in their order.
    async fn a_node_played_by<P>(respond: P) -> (std::net::SocketAddr, Arc<Mutex<Vec<Received>>>)
    where
        P: Fn(&Received) -> Reply + Send + 'static,
    {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let received = Arc::new(Mutex::new(Vec::new()));
        let kept = received.clone();
        tokio::spawn(async move {
            loop {
                let (mut stream, _) = listener.accept().await.unwrap();
                let (mut request, mut piece) = (Vec::new(), [0u8; 4096]);
                // The head, then as many bytes of body as the head states
                let body_at = loop {
                    let read = stream.read(&mut piece).await.unwrap_or(0);
                    request.extend_from_slice(&piece[..read]);
                    let head_end = request.windows(4).position(|four| four == b"\r\n\r\n");
                    let whole = head_end.is_some_and(|end| {
                        let head = String::from_utf8_lossy(&request[..end]).to_ascii_lowercase();
                        let stated = head
                            .lines()
                            .find_map(|line| line.strip_prefix("content-length:"))
                            .map_or(0, |length| length.trim().parse::<usize>().unwrap());
                        request.len() >= end + 4 + stated
                    });
                    if whole || read == 0 {
                        break head_end.map_or(request.len(), |end| end + 4);
                    }
                };
                let head = String::from_utf8_lossy(&request[..body_at]).to_string();
                let got = Received {
                    line: head.lines().next().unwrap_or_default().to_string(),
                    head: head.to_ascii_lowercase(),
                    body: request[body_at..].to_vec(),
                };
                let answer = respond(&got);
                kept.lock().unwrap().push(got);
                if let Some((status, content_type, body)) = answer {
                    let head = format!(
                        "HTTP/1.1 {status} Played\r\nContent-Type: {content_type}\r\n\
                         Content-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(head.as_bytes()).await;
                    let _ = stream.write_all(&body).await;
                    let _ = stream.shutdown().await;
                }
            }
        });
        (address, received)
    }

    /// The same node as a chain's: the address a tool is given for it
    /// (`http://node.test:PORT/`; a tool reaches a service under the
    /// service's own name, `transact.node.test`), and a client that finds
    /// that name on the loopback and asks nobody where it is.
    async fn a_chain_that_answers(answer: Answer) -> (Url, reqwest::Client) {
        let address = a_node_that_answers(answer).await;
        let client = reqwest::Client::builder()
            .no_proxy()
            .resolve("transact.node.test", address)
            .build()
            .unwrap();
        let url = format!("http://node.test:{}/", address.port());
        (Url::parse(&url).unwrap(), client)
    }

    /// The trace of a transaction that failed with `words`. `cause`: 0 a
    /// service's abort, otherwise the node's cause code.
    fn trace(words: &str, cause: u8) -> serde_json::Value {
        serde_json::json!({ "actionTraces": [], "error": words, "cause": cause })
    }

    /// The refusal object (doc/consensus/host-api.md, section 16) as a
    /// failed run of `serve` is answered with it: no id and no action.
    /// `bytes`: for a service's cause the words, in hex; for the node's,
    /// its cause code, a u32, low byte first.
    fn refusal(cause: &str, bytes: &str, text: &str) -> serde_json::Value {
        let error = serde_json::json!({
            "trxId": "", "actionIndex": null, "service": null, "method": null, "bytes": bytes,
        });
        serde_json::json!({ "cause": cause, "error": error, "text": text })
    }

    /// The refusal of a service that aborted with `words`.
    fn a_services(words: &str) -> serde_json::Value {
        refusal("service", &psio::to_hex_lower(words.as_bytes()), words)
    }

    /// A push's reply (status 200) that says the transaction was not
    /// applied, as the node writes it in JSON
    /// (packages/system/Transact/PUSH-LEVELS.md, "Outcomes"): a failed
    /// trial at the level `speculative`, with the refusal; the others at
    /// `block`, without one.
    fn reply(
        outcome: &str,
        trace: Option<serde_json::Value>,
        error: &str,
        refusal: Option<serde_json::Value>,
    ) -> Answer {
        let level = match outcome {
            "trial_failed" => "speculative",
            _ => "block",
        };
        let mut body = serde_json::json!({
            "level": level, "outcome": outcome, "id": "5a".repeat(32),
            "head": null, "block": null, "trace": trace, "error": error,
        });
        if let Some(refusal) = refusal {
            body["refusal"] = refusal;
        }
        Some((200, JSON, body.to_string()))
    }

    /// What a person reads when the push of the transaction `root` sends,
    /// signed with `key`, fails at a node that holds `records` and answers
    /// the push with `answer`. The push is the tools' own
    /// ([`push_transaction_impl`], given to [`sign_and_send`] as
    /// [`push_at_head`] gives it): the request it makes, its reading of
    /// the status and of the reply, and what it makes of each.
    async fn failed_push(
        records: Vec<StoredKeys>,
        key: AnyPrivateKey,
        signs_for: SignsFor,
        answer: Answer,
    ) -> String {
        let node = Played::holding(vec![records]);
        let actions = vec![sent_by("root")];
        let (url, client) = a_chain_that_answers(answer).await;
        let afmt = ActionFormatter::new(crate::NullSchemaFetcher);
        let failure = sign_and_send(
            &node,
            std::slice::from_ref(&key),
            &signs_for,
            |head, keys| {
                Ok(sign_transaction(
                    head.transaction(ReplayMode::Hash, actions.clone()),
                    head,
                    keys,
                )?)
            },
            |packed| {
                push_transaction_impl(
                    &url,
                    client.clone(),
                    packed,
                    TraceFormat::Error,
                    false,
                    None,
                    PUSH_LEVEL_FINAL,
                    &afmt,
                )
            },
        )
        .await
        .unwrap_err();
        format!("{failure:?}")
    }

    /// What Transact says of a sender whose auth service does not take
    /// the claims.
    const NOT_AUTHORIZED: &str = "Authorization for root failed";

    /// What a person reads when a node refuses the transaction `root`
    /// sends, signed with `key`: its reply says the transaction failed in
    /// the block it was applied in.
    async fn refused(records: Vec<StoredKeys>, key: AnyPrivateKey, signs_for: SignsFor) -> String {
        let failed = reply(
            "failed",
            Some(trace(NOT_AUTHORIZED, 0)),
            NOT_AUTHORIZED,
            None,
        );
        failed_push(records, key, signs_for, failed).await
    }

    #[tokio::test]
    async fn a_refused_push_names_the_key_that_signed_as_a_key_no_account_holds() {
        let prods = a_key();
        let records = vec![holds("prod", &prods, OLD)];

        // `root` sends and has no record; the producer's was not named.
        // The node's reason is there, and one line more: the key, the
        // account `auth-sig` was asked about, and the option. Asked
        // about: `root` has no record, and none is said to have been
        // read.
        let words = refused(records.clone(), prods.clone(), root_sends(&[])).await;
        assert!(words.contains("Authorization for root failed"), "{words}");
        assert!(!words.contains("records were read"), "{words}");
        let line = words
            .lines()
            .find(|line| line.contains("--key-of ACCOUNT"))
            .unwrap_or_else(|| panic!("no line names the option: {words}"));
        assert!(
            line.contains(&key_ending(&prods.public_key())),
            "{line}: the key is not named"
        );
        assert!(
            line.contains("none of the accounts it was asked about (`root`)"),
            "{line}: the account asked about is not named"
        );
        assert_eq!(
            words.matches("--key-of").count(),
            1,
            "{words}: more than one line"
        );

        // Named: the hash came from the producer's record, and a refusal
        // says nothing of the option.
        let words = refused(records.clone(), prods.clone(), root_sends(&["prod"])).await;
        assert!(words.contains("Authorization for root failed"), "{words}");
        assert!(words.contains("Failed to push transaction"), "{words}");
        assert!(!words.contains("--key-of"), "{words}");

        // An account was named that does not hold the key: the line says
        // so of that account, and does not ask for what was already given.
        let words = refused(records, prods.clone(), root_sends(&["alice"])).await;
        assert!(words.contains("Authorization for root failed"), "{words}");
        let line = words
            .lines()
            .find(|line| line.contains(&key_ending(&prods.public_key())))
            .unwrap_or_else(|| panic!("no line names the key: {words}"));
        assert!(
            line.contains("it was asked about (`alice`, named with --key-of; `root`)"),
            "{line}: the account named is not said not to hold the key"
        );
        assert!(!words.contains("--key-of ACCOUNT"), "{words}");
    }

    /// The same transaction, as a tool says it that has no option to name
    /// an account (the load tools; the programs that sign with one key).
    fn root_sends_without_the_option() -> SignsFor {
        SignsFor::of_accounts(&[account("root")], &[])
    }

    #[tokio::test]
    async fn a_refused_push_of_a_tool_without_the_option_names_no_option() {
        let prods = a_key();
        let records = vec![holds("prod", &prods, OLD)];
        let words = refused(records, prods.clone(), root_sends_without_the_option()).await;
        let line = words
            .lines()
            .find(|line| line.contains(&key_ending(&prods.public_key())))
            .unwrap_or_else(|| panic!("no line names the key: {words}"));
        assert!(
            line.contains("it was asked about (`root`)"),
            "{line}: the account asked about is not named"
        );
        assert!(!words.contains("--key-of"), "{words}");
        assert!(!words.contains("option"), "{words}");
    }

    #[tokio::test]
    async fn a_list_that_cannot_be_read_names_the_key_and_what_makes_it_unneeded() {
        let prods = a_key();
        let records = vec![holds("prod", &prods, OLD)];

        // `root` sends and has no record, so the list is asked for the
        // key, and this node does not answer it. Nothing is signed; the
        // node's reason is there, and the key, the account `auth-sig` was
        // asked about, and the option.
        let node = Played::without_the_list(records.clone());
        let stopped = checked_keys(&node, &[prods.clone()], &root_sends(&[]))
            .await
            .unwrap_err();
        assert_eq!(node.asked(), ["keys of root", "the list"]);
        let words = format!("{stopped:?}");
        assert!(words.contains("404 Not Found: no such page"), "{words}");
        let line = words
            .lines()
            .find(|line| line.contains("--key-of ACCOUNT"))
            .unwrap_or_else(|| panic!("no line names the option: {words}"));
        assert!(
            line.contains(&key_ending(&prods.public_key())),
            "{line}: the key is not named"
        );
        assert!(
            line.contains("none of the accounts it was asked about (`root`)"),
            "{line}: the account asked about is not named"
        );
        assert!(!words.contains("records were read"), "{words}");

        // What the line says is so: with the key's account named, the same
        // node is enough, and the list is not asked.
        let node = Played::without_the_list(records);
        let keys = checked_keys(&node, &[prods], &root_sends(&["prod"]))
            .await
            .unwrap();
        assert_eq!(node.asked(), ["keys of prod root"]);
        assert_eq!((keys[0].checker(), keys[0].from_the_list()), (OLD, false));
    }

    #[tokio::test]
    async fn an_account_named_in_vain_is_said_not_to_hold_the_key_the_list_is_needed_for() {
        let prods = a_key();
        let node = Played::without_the_list(vec![holds("prod", &prods, OLD)]);
        // `alice` is named and does not hold the key: the list is needed
        // as before, and the sentence does not come again as if nothing
        // had been named.
        let stopped = checked_keys(&node, &[prods.clone()], &root_sends(&["alice"]))
            .await
            .unwrap_err();
        assert_eq!(node.asked(), ["keys of alice root", "the list"]);
        let words = format!("{stopped:?}");
        let line = words
            .lines()
            .find(|line| line.contains(&key_ending(&prods.public_key())))
            .unwrap_or_else(|| panic!("no line names the key: {words}"));
        assert!(
            line.contains("asked about (`alice`, named with --key-of; `root`)"),
            "{line}: the account named is not said not to hold the key"
        );
    }

    #[tokio::test]
    async fn a_list_needed_for_two_keys_is_unneeded_only_when_each_has_its_holder_named() {
        let (prods, carols) = (a_key(), a_key());
        let (prods_end, carols_end) = (
            key_ending(&prods.public_key()),
            key_ending(&carols.public_key()),
        );
        let records = vec![holds("prod", &prods, OLD), holds("carol", &carols, NEW)];
        let keys = [prods, carols];
        let stopped = |named: &'static [&'static str]| {
            let (records, keys) = (records.clone(), keys.clone());
            async move {
                let node = Played::without_the_list(records);
                let stopped = checked_keys(&node, &keys, &root_sends(named)).await;
                format!("{:?}", stopped.unwrap_err())
            }
        };

        // Neither holder is named: the sentence names both keys and says
        // what each of them needs.
        let words = stopped(&[]).await;
        let line = words
            .lines()
            .find(|line| line.contains("--key-of ACCOUNT"))
            .unwrap_or_else(|| panic!("no line names the option: {words}"));
        assert!(
            line.contains(&prods_end) && line.contains(&carols_end),
            "{line}"
        );
        assert!(
            line.contains("for each of them"),
            "{line}: not said of each key"
        );

        // One holder is named: the list is still needed, for the other
        // key, and only that key is spoken of.
        let words = stopped(&["prod"]).await;
        let line = words
            .lines()
            .find(|line| line.contains("--key-of ACCOUNT"))
            .unwrap_or_else(|| panic!("no line names the option: {words}"));
        assert!(line.contains(&carols_end), "{line}");
        assert!(
            !line.contains(&prods_end),
            "{line}: a key that has its holder named"
        );

        // Both are named: the list is not asked.
        let node = Played::without_the_list(records.clone());
        let signed = checked_keys(&node, &keys, &root_sends(&["prod", "carol"]))
            .await
            .unwrap();
        assert_eq!(node.asked(), ["keys of prod carol root"]);
        assert_eq!(
            signed.iter().map(|key| key.checker()).collect::<Vec<_>>(),
            [OLD, NEW]
        );
    }

    #[tokio::test]
    async fn a_list_that_cannot_be_read_names_no_option_to_a_tool_without_one() {
        let prods = a_key();
        let node = Played::without_the_list(vec![holds("prod", &prods, OLD)]);
        let stopped = checked_keys(&node, &[prods.clone()], &root_sends_without_the_option())
            .await
            .unwrap_err();
        let words = format!("{stopped:?}");
        let line = words
            .lines()
            .find(|line| line.contains(&key_ending(&prods.public_key())))
            .unwrap_or_else(|| panic!("no line names the key: {words}"));
        assert!(
            line.contains("it was asked about (`root`)"),
            "{line}: the account asked about is not named"
        );
        assert!(!words.contains("--key-of"), "{words}");
    }

    #[tokio::test]
    async fn one_key_under_two_ids_stops_and_only_a_tool_with_the_option_names_it() {
        let key = a_key();
        let ending = key_ending(&key.public_key());
        let records = vec![holds("alice", &key, OLD), holds("bob", &key, NEW)];
        let senders = [account("alice"), account("bob")];
        let stopped = |signs_for: SignsFor| {
            let (records, key) = (records.clone(), key.clone());
            async move {
                let node = Played::holding(vec![records]);
                let stopped = checked_keys(&node, &[key], &signs_for).await;
                (format!("{:?}", stopped.unwrap_err()), node.asked())
            }
        };

        // A tool without the option: the key, the two accounts, and what
        // can be done with that tool.
        let (words, asked) = stopped(SignsFor::of_accounts(&senders, &[])).await;
        assert_eq!(asked, ["keys of alice bob"]);
        assert!(words.contains("`alice` and `bob`"), "{words}");
        assert!(words.contains(&ending), "{words}: the key is not named");
        assert!(words.contains("a transaction of its own"), "{words}");
        assert!(!words.contains("--key-of"), "{words}");

        // A tool with it: the same, and the option.
        let (words, _) = stopped(SignsFor::of_accounts(&senders, &[]).with_key_of()).await;
        assert!(words.contains(&ending), "{words}: the key is not named");
        assert!(words.contains("--key-of ACCOUNT"), "{words}");
    }

    /// The line that names a key that signed as a key no account holds.
    const KEY_LINE: &str = "signed as a key no account holds";

    /// What RTransact says of a transaction whose expiration passed
    /// before it was in a block.
    const EXPIRED: &str = "The transaction expired before it was in a block.";

    /// What a person reads when the push of the transaction `root` sends,
    /// signed with a key `auth-sig` holds for nobody it was asked about,
    /// fails at a node that answers the push with `answer`.
    async fn failed_push_at(answer: Answer) -> String {
        failed_push(vec![], a_key(), root_sends(&[]), answer).await
    }

    /// What was read of a case: its name, and what a person read.
    type Read = Vec<(&'static str, String)>;

    /// The cases, of those `read`, in which the line of the key is there.
    fn with_the_line(read: &Read) -> Vec<&'static str> {
        read.iter()
            .filter(|(_, words)| words.contains(KEY_LINE))
            .map(|(case, _)| *case)
            .collect()
    }

    #[tokio::test]
    async fn a_reply_names_the_key_where_the_transaction_failed_and_not_where_it_expired() {
        const DUPLICATE: &str = "duplicate transaction";
        const TOO_LATE: &str = "transaction has expired";
        const OUT_OF_TIME: &str = "transaction timed out";
        let failed =
            |words: &str, cause: u8| reply("failed", Some(trace(words, cause)), words, None);
        let tried = |words: &str, traced: bool, refusal: serde_json::Value| {
            let trace = traced.then(|| trace(words, 0));
            reply("trial_failed", trace, words, Some(refusal))
        };

        // THE NODE REFUSES WHAT WAS SENT: its words, and the line.
        let refused = [
            // Failed in the block it was applied in: the trace's words
            (
                "failed in a block",
                NOT_AUTHORIZED,
                failed(NOT_AUTHORIZED, 0),
            ),
            // A failed trial, with the refusal of the service that aborted
            (
                "failed in the trial",
                NOT_AUTHORIZED,
                tried(NOT_AUTHORIZED, true, a_services(NOT_AUTHORIZED)),
            ),
            // A failed trial that has no trace (a duplicate is answered
            // so): the reply's own words
            (
                "a trial without a trace",
                DUPLICATE,
                tried(DUPLICATE, false, a_services(DUPLICATE)),
            ),
        ];
        let mut read = Read::new();
        for (case, said, answer) in refused {
            let words = failed_push_at(answer).await;
            assert!(words.contains("Failed to push transaction"), "{words}");
            assert!(words.contains(said), "{case}: {words}");
            read.push((case, words));
        }
        assert_eq!(
            with_the_line(&read),
            [
                "failed in a block",
                "failed in the trial",
                "a trial without a trace"
            ],
            "{read:#?}"
        );

        // NOT REFUSED FOR WHAT WAS SENT: the node's words, and nothing of
        // how the key signed.
        let out_of_time = refusal("node", "01000000", OUT_OF_TIME);
        let not_refused = [
            // Expired: it was never applied, and nothing was found wrong
            // with it
            ("expired", EXPIRED, reply("expired", None, EXPIRED, None)),
            // Expired, in a reply that carries a trace with an error: the
            // trace's words
            (
                "expired, with a trace",
                NOT_AUTHORIZED,
                reply("expired", Some(trace(NOT_AUTHORIZED, 0)), EXPIRED, None),
            ),
            // A trial that failed for the expiration (a held push is
            // answered so; the tool signs again once, and is answered the
            // same): the expiration is refused before any key is looked at
            (
                "a trial that refuses the expiration",
                TOO_LATE,
                tried(TOO_LATE, true, a_services(TOO_LATE)),
            ),
            // The node could not run it to its end (its cause 1: the
            // run's time ran out), in a block and in a trial
            (
                "out of time in a block",
                OUT_OF_TIME,
                failed(OUT_OF_TIME, 1),
            ),
            (
                "out of time in the trial",
                OUT_OF_TIME,
                tried(OUT_OF_TIME, false, out_of_time),
            ),
        ];
        let mut read = Read::new();
        for (case, said, answer) in not_refused {
            let words = failed_push_at(answer).await;
            assert!(words.contains("Failed to push transaction"), "{words}");
            assert!(words.contains(said), "{case}: {words}");
            read.push((case, words));
        }
        assert_eq!(with_the_line(&read), [""; 0], "{read:#?}");
    }

    #[tokio::test]
    async fn a_status_names_the_key_only_where_the_node_refuses_what_was_sent() {
        const TOO_LATE: &str = "transaction has expired";
        const OUT_OF_TIME: &str = "transaction timed out";
        const NO_CODE: &str = "unknown service account: alice";
        let object = |refusal: serde_json::Value| (JSON, refusal.to_string());
        let text = |words: &str| (TEXT, words.to_string());

        // THE NODE REFUSES WHAT WAS SENT: its words, and the line.
        let refused = [
            // 500 with the refusal as its body (a failed run of the push
            // service: Transact's own refusal of the transaction)
            (
                "500, the refusal",
                object(a_services(NOT_AUTHORIZED)),
                NOT_AUTHORIZED,
            ),
            // 500 with the words as text (a node that does not build the
            // object)
            ("500, the words", text(NOT_AUTHORIZED), NOT_AUTHORIZED),
            // 500, and a cause of the node's that is of what was sent (10:
            // the service that was to run has no code)
            (
                "500, the node's cause 10",
                object(refusal("node", "0a000000", NO_CODE)),
                NO_CODE,
            ),
        ];
        let mut read = Read::new();
        for (case, (content_type, body), said) in refused {
            let words = failed_push_at(Some((500, content_type, body))).await;
            assert!(words.contains("Failed to push transaction"), "{words}");
            assert!(words.contains(said), "{case}: {words}");
            read.push((case, words));
        }
        assert_eq!(
            with_the_line(&read),
            [
                "500, the refusal",
                "500, the words",
                "500, the node's cause 10"
            ],
            "{read:#?}"
        );

        // NOT REFUSED FOR WHAT WAS SENT: the node's words, and nothing of
        // how the key signed.
        let sign_in = serde_json::json!({ "error": "sign-in required" });
        let ended = serde_json::json!({ "outcome": "wait_ended", "error": "the node is stopping" });
        let not_refused = [
            // 500, and the refusal names a cause that is the node's alone:
            // the run was stopped at its limit of time (1), the node
            // failed (12)
            (
                "500, out of time",
                500,
                object(refusal("node", "01000000", OUT_OF_TIME)),
                OUT_OF_TIME,
            ),
            (
                "500, the node failed",
                500,
                object(refusal("node", "0c000000", "the store failed")),
                "the store failed",
            ),
            // 500 that refuses the expiration, as the object and as words
            // (the tool signs again once, and is answered the same): what
            // an expired reply says, said another way
            (
                "500, the expiration, as the refusal",
                500,
                object(a_services(TOO_LATE)),
                TOO_LATE,
            ),
            (
                "500, the expiration, as words",
                500,
                text(TOO_LATE),
                TOO_LATE,
            ),
            // 401: the node wants a sign-in, and has not looked at what
            // was sent. The tool says how to sign in.
            ("401", 401, object(sign_in), "psibase login"),
            // The other statuses that speak of something else than what
            // was sent: who asks, the address or the method, the time the
            // request took, a push that was not tried, its size, its
            // content type, how many were sent
            ("403", 403, text("Not authorized"), "Not authorized"),
            ("404", 404, text("Not Found"), "404 Not Found"),
            ("405", 405, text("Not this method"), "Not this method"),
            ("408", 408, text("Too slow"), "Too slow"),
            ("409", 409, text("Not tried"), "Not tried"),
            ("413", 413, text("Too large"), "Too large"),
            ("415", 415, text("Not this type"), "Not this type"),
            ("429", 429, text("Too many"), "Too many"),
            // 503: the node ended the wait itself, nothing is known of
            // the transaction, and it was not refused
            ("503", 503, object(ended), "wait_ended"),
            // Status 200 and no reply to a push: a page, and something
            // that says it is JSON
            (
                "a page",
                200,
                ("text/html", "<html>a proxy's page</html>".to_string()),
                "unexpected Content-Type",
            ),
            (
                "JSON that is no reply",
                200,
                (JSON, "not a reply".to_string()),
                "expected",
            ),
        ];
        let mut read = Read::new();
        for (case, status, (content_type, body), said) in not_refused {
            let words = failed_push_at(Some((status, content_type, body))).await;
            assert!(words.contains("Failed to push transaction"), "{words}");
            assert!(words.contains(said), "{case}: {words}");
            read.push((case, words));
        }
        // No answer: the connection is closed on the request.
        let words = failed_push_at(None).await;
        assert!(words.contains("Failed to push transaction"), "{words}");
        read.push(("no answer", words));
        assert_eq!(with_the_line(&read), [""; 0], "{read:#?}");
        // And nothing of the option either
        for (case, words) in &read {
            assert!(!words.contains("--key-of"), "{case}: {words}");
        }
    }

    /// `alice`'s login, as a tool forms it before it reads the node.
    fn a_login() -> Transaction {
        Transaction {
            tapos: Tapos {
                expiration: crate::TimePointSec::from_ticks(1_800_000_010),
                flags: Tapos::DO_NOT_BROADCAST_FLAG,
                refBlockIndex: 0,
                claimBudget: 0,
            },
            actions: vec![sent_by("alice")],
            claims: vec![],
        }
    }

    /// What signs for `alice`'s login, as `psibase login` says it.
    fn alice_logs_in() -> SignsFor {
        SignsFor::of_actions(&a_login().actions, &[]).with_key_of()
    }

    /// What verify code does with a claim, the 32 bytes and a proof.
    fn verifies(key: &AnyPrivateKey, hash: &Checksum256, proof: &[u8]) -> bool {
        // The claim's data is a DER SubjectPublicKeyInfo; the point is its tail.
        let spki = &key.public_key();
        let Ok(public) = secp256k1::PublicKey::from_slice(&spki[spki.len() - 33..]) else {
            return false;
        };
        let Ok(signature) = secp256k1::ecdsa::Signature::from_compact(proof) else {
            return false;
        };
        let message = secp256k1::Message::from_slice(&hash[..]).unwrap();
        secp256k1::SECP256K1
            .verify_ecdsa(&message, &signature, &public)
            .is_ok()
    }

    #[tokio::test]
    async fn a_login_is_signed_as_a_login_with_the_ids_and_the_pair_read() {
        let alices = a_key();
        let node = Played::holding(vec![vec![holds("alice", &alices, OLD)]]);
        let posted = Mutex::new(Vec::new());
        let token = sign_login_and_send(
            &node,
            std::slice::from_ref(&alices),
            &alice_logs_in(),
            a_login(),
            |packed| {
                posted.lock().unwrap().push(packed);
                async { Ok::<_, anyhow::Error>("a token") }
            },
        )
        .await
        .unwrap();
        // The node's answer is handed back; the hashes were read before the
        // head; the login's claim names the hash stored with the key.
        assert_eq!(token, "a token");
        assert_eq!(node.asked(), ["keys of alice", "the head"]);
        assert_eq!(pushed_hashes(&posted), [[OLD]]);

        // What was posted is a login and no transaction: its header names
        // no block (index 0, whatever the head's is) ...
        let signed: SignedTransaction = psio::from_pssz(&posted.lock().unwrap()[0]).unwrap();
        let login: Transaction = signed.transaction.decode().unwrap();
        assert_ne!(played_head().refBlockIndex, 0);
        assert_eq!(login.tapos.refBlockIndex, 0);
        // ... its budget is what one check of the key's type needs UNDER
        // THE PAIR OF THE HEAD THAT WAS READ (`key_signature_budget`):
        // counted in that pair, and its pages at that pair's price. The
        // pair is not the one a chain boots with, and neither is the
        // budget: not the default pair's, and not the need with its pages
        // at the default price (`key_check_need`) counted in this pair ...
        let key = alices.public_key();
        let budget = crate::key_signature_budget(PLAYED_PAIR, [&key]).unwrap();
        assert_ne!(
            Ok(budget),
            crate::key_signature_budget(crate::claim_gas::DEFAULT_PAIR, [&key])
        );
        let by_the_default_page = [crate::key_check_need(&key).unwrap()];
        assert_ne!(
            Some(budget),
            crate::claim_gas::budget(PLAYED_PAIR, &by_the_default_page)
        );
        assert_eq!(login.tapos.claimBudget, budget);
        // ... and the key signed for the login's id with no block in the
        // block's place: not for the block the head names.
        let id = crate::sha256(signed.transaction.bytes());
        let proof: Vec<u8> = signed.proofs[0].clone().into();
        let with_no_block = crate::signed_hash(&crate::NO_BLOCK_ID, &id);
        assert!(verifies(&alices, &with_no_block, &proof));
        assert!(!verifies(&alices, &played_head().signed_hash(&id), &proof));
    }

    /// What a person reads when `alice`'s login, signed with `key`, fails
    /// at a node that holds `records` and answers the login with `answer`.
    async fn failed_login_at(
        records: Vec<StoredKeys>,
        key: AnyPrivateKey,
        answer: Answer,
    ) -> String {
        let node = Played::holding(vec![records]);
        let address = a_node_that_answers(answer).await;
        let url = Url::parse(&format!("http://{address}/login")).unwrap();
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let failure = sign_login_and_send(&node, &[key], &alice_logs_in(), a_login(), |signed| {
            // What `psibase login` sends and how it reads the answer
            as_json::<serde_json::Value>(
                client
                    .post(url)
                    .header("Content-Type", "application/octet-stream")
                    .header("Accept", "application/json")
                    .body(signed),
            )
        })
        .await
        .unwrap_err();
        format!("{failure:?}")
    }

    #[tokio::test]
    async fn a_login_names_the_key_only_where_the_node_refuses_what_was_sent() {
        let (alices, anothers) = (a_key(), a_key());
        let records = vec![holds("alice", &alices, OLD)];
        // What RTransact answers a login whose claims the account's auth
        // service does not take
        let login_failed = || Some((400, "text/html", "Login failed".to_string()));

        // Refused, signed with a key `alice`'s record does not hold: the
        // node's reason, and one line more with the key and the option.
        let words = failed_login_at(records.clone(), anothers.clone(), login_failed()).await;
        assert!(words.contains("Login failed"), "{words}");
        let line = words
            .lines()
            .find(|line| line.contains("--key-of ACCOUNT"))
            .unwrap_or_else(|| panic!("no line names the option: {words}"));
        assert!(
            line.contains(&key_ending(&anothers.public_key())),
            "{line}: the key is not named"
        );
        assert!(
            line.contains("it was asked about (`alice`)"),
            "{line}: the account asked about is not named"
        );

        // Refused, the hash from the account's record: the node's reason,
        // and nothing of the option.
        let words = failed_login_at(records.clone(), alices, login_failed()).await;
        assert!(words.contains("Login failed"), "{words}");
        assert!(!words.contains("--key-of"), "{words}");

        // What follows is signed with the key the record does not hold.
        const NO_CHECKER: &str = "the code a claim names checks no key";
        const OUT_OF_TIME: &str = "transaction timed out";
        let object = |refusal: serde_json::Value| (JSON, refusal.to_string());
        let page = |words: &str| ("text/html", words.to_string());
        let cases = [
            // 500 with the refusal as its body (the run that checks the
            // login's signatures failed): refused
            (
                "500, the refusal",
                500,
                object(a_services(NO_CHECKER)),
                NO_CHECKER,
            ),
            // 500, and the run was stopped at its limit of time
            (
                "500, out of time",
                500,
                object(refusal("node", "01000000", OUT_OF_TIME)),
                OUT_OF_TIME,
            ),
            // 503: the node is not there for it, and has refused nothing
            (
                "503",
                503,
                page("the node is stopping"),
                "the node is stopping",
            ),
            // 400 that refuses the login's expiration, which the node
            // looks at before any key
            ("400, expired", 400, page("Login expired"), "Login expired"),
            (
                "400, expires too far ahead",
                400,
                page("Login expires too far ahead"),
                "Login expires too far ahead",
            ),
            // 401, and 404 (the account does not exist)
            ("401", 401, page("Not authorized"), "Not authorized"),
            ("404", 404, page("Account not found"), "Account not found"),
            // An answer that is no token: not JSON
            (
                "a page",
                200,
                page("<html>a proxy's page</html>"),
                "expected",
            ),
        ];
        let mut read = Read::new();
        for (case, status, (content_type, body), said) in cases {
            let answer = Some((status, content_type, body));
            let words = failed_login_at(records.clone(), anothers.clone(), answer).await;
            assert!(words.contains(said), "{case}: {words}");
            read.push((case, words));
        }
        // No answer: the connection is closed on the login.
        let words = failed_login_at(records, anothers, None).await;
        read.push(("no answer", words));
        // Of them all, only the refusal of what was sent has the line
        assert_eq!(with_the_line(&read), ["500, the refusal"], "{read:#?}");
    }

    // ---------------------------------------------- the reading, as a guest
    //
    // A node that makes its visitors sign in answers nobody 401 at
    // `auth-sig`, and whoever is about to sign in with a key is nobody to
    // it (gofractally/psibase#3391). The reading is then asked once more
    // with a guest's token, which such a node answers, and the record
    // decides as it does anywhere. First the pieces, with no node; then
    // the whole of it at a played one.

    /// Half the order of P-256, big-endian: the largest `s` the code that
    /// checks a guest's proof takes.
    const HALF_ORDER: [u8; 32] = [
        0x7f, 0xff, 0xff, 0xff, 0x80, 0x00, 0x00, 0x00, 0x7f, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0xff, 0xde, 0x73, 0x7d, 0x56, 0xd3, 0x8b, 0xcf, 0x42, 0x79, 0xdc, 0xe5, 0x61, 0x7e, 0x31,
        0x92, 0xa8,
    ];

    /// What the node forms for the host `node.test` and that expiry
    /// (`guestLoginMessage` of RTransact): three lines, the last not ended.
    const A_GUESTS_MESSAGE: &[u8] = b"psibase guest login\nnode.test\n1800000070";

    fn a_guests_key() -> p256::ecdsa::SigningKey {
        p256::ecdsa::SigningKey::random(&mut rand_core::OsRng)
    }

    #[test]
    fn a_guest_signs_the_message_the_node_forms_for_its_host_and_the_expiry() {
        assert_eq!(
            guest_login_message("node.test", 1_800_000_070).as_bytes(),
            A_GUESTS_MESSAGE
        );
    }

    #[test]
    fn a_guests_signature_is_its_keys_with_s_in_the_lower_half_of_the_order() {
        use p256::ecdsa::signature::Verifier;
        // As a signature is made, its `s` is in the upper half for one key
        // in two: of 64 keys' signatures not one may be left there.
        for _ in 0..64 {
            let key = a_guests_key();
            let proof = guest_signature(&key, A_GUESTS_MESSAGE);
            let signature = p256::ecdsa::Signature::from_slice(&proof)
                .unwrap_or_else(|_| panic!("no r || s: {}", psio::to_hex_lower(proof)));
            assert!(
                key.verifying_key()
                    .verify(A_GUESTS_MESSAGE, &signature)
                    .is_ok(),
                "not the key's signature of the message"
            );
            assert!(
                proof[32..] <= HALF_ORDER[..],
                "an s in the upper half of the order: {}",
                psio::to_hex_lower(&proof[32..])
            );
        }
    }

    #[test]
    fn a_guest_login_posts_the_key_the_expiry_and_the_proof_and_no_more() {
        use p256::ecdsa::signature::Verifier;
        use p256::pkcs8::EncodePublicKey;
        let key = a_guests_key();
        let body = guest_login_body(&key, "node.test", 1_800_000_070).unwrap();
        let sent: serde_json::Value =
            serde_json::from_str(&body).unwrap_or_else(|e| panic!("no JSON ({e}): `{body}`"));
        // The key: its SubjectPublicKeyInfo in hex, the point whole (91
        // bytes), as the node's other clients send it
        let spki = key.verifying_key().to_public_key_der().unwrap();
        assert_eq!(spki.as_bytes().len(), 91);
        assert_eq!(sent["key"], psio::to_hex_lower(spki.as_bytes()));
        assert_eq!(sent["exp"], 1_800_000_070i64);
        // The proof: r || s in hex, the key's signature of the node's
        // message for that host and that expiry, `s` in the lower half
        let proof = psio::from_hex(sent["sig"].as_str().unwrap_or_default()).unwrap();
        assert_eq!(sent["sig"], psio::to_hex_lower(&proof));
        let signature = p256::ecdsa::Signature::from_slice(&proof).unwrap();
        assert!(key
            .verifying_key()
            .verify(A_GUESTS_MESSAGE, &signature)
            .is_ok());
        assert!(proof[32..] <= HALF_ORDER[..]);
        // Those three, in the order the node declares them, and nothing
        // else: no checker is named (the node takes the default of the
        // key's type)
        let (key, proof) = (&sent["key"], &sent["sig"]);
        assert_eq!(
            body,
            format!(r#"{{"key":{key},"exp":1800000070,"sig":{proof}}}"#)
        );
    }

    #[test]
    fn only_a_401_asks_the_reading_again_as_a_guest_and_any_other_refusal_fails_it() {
        use reqwest::StatusCode;
        let gates = br#"{"error":"sign-in required"}"#;
        // The same of both requests of the reading: the GET of the schema
        // and the POST of the question
        for url in [
            "http://auth-sig.node.test/pql-schema",
            "http://auth-sig.node.test/pql",
        ] {
            // A success is the answer, byte for byte
            match stored_keys_reply(url, StatusCode::OK, &[0, 1, 0xff]) {
                Ok(KeysReply::Answered(body)) => assert_eq!(body, [0, 1, 0xff]),
                other => panic!("{url}: an answer is taken for {other:?}"),
            }
            // 401: asked again as a guest, and what the node said is kept
            // for a guest who is answered the same
            match stored_keys_reply(url, StatusCode::UNAUTHORIZED, gates) {
                Ok(KeysReply::AskAsGuest(said)) => {
                    let said = said.to_string();
                    assert!(said.starts_with(&format!("{url}: 401 Unauthorized")));
                    assert!(said.contains("sign-in required"), "{said}");
                }
                other => panic!("{url}: a 401 does not ask for a guest: {other:?}"),
            }
            // Every other refusal is the failure of the reading, in the
            // node's words: a guest's token would not change it
            for (status, body, said) in [
                (400, "No such question", "400 Bad Request: No such question"),
                (403, "Not for you", "403 Forbidden: Not for you"),
                (404, "", "404 Not Found"),
                (500, "the service failed", "the service failed"),
                (503, "the node is stopping", "the node is stopping"),
            ] {
                let status = StatusCode::from_u16(status).unwrap();
                match stored_keys_reply(url, status, body.as_bytes()) {
                    Err(failed) => {
                        let words = failed.to_string();
                        assert!(words.starts_with(&format!("{url}: ")), "{words}");
                        assert!(words.contains(said), "{status}: {words}");
                    }
                    Ok(reply) => panic!("{url}: {status} is taken for {reply:?}"),
                }
            }
        }
    }

    /// `auth-sig`'s query service as far as a signer asks it (`account`,
    /// with the record's keys, each with the hash of its checker), played by
    /// psio's own engine: the schema it publishes and what it answers are
    /// one service's, as a node's are.
    mod played_auth_sig {
        use crate::{AccountNumber, StoredKey, StoredKeys};

        /// Bytes as a C++ query service answers them (psio's `hex`).
        #[derive(Clone, Debug, PartialEq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema)]
        #[psio(transparent)]
        pub struct Bytes(pub Vec<u8>);
        psio::graphql_scalar!(Bytes as "Bytes");

        /// The 32 bytes of a code's hash.
        #[derive(Clone, Debug, PartialEq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema)]
        #[psio(transparent)]
        pub struct Hash(pub [u8; 32]);
        psio::graphql_scalar!(Hash as "Checksum256");

        #[derive(Clone, psio::GraphqlObject)]
        pub struct AuthKey {
            pub key: Bytes,
            pub checker: Hash,
        }

        #[derive(Clone, psio::GraphqlObject)]
        pub struct AccountStatus {
            pub owner: AuthKey,
            pub active: AuthKey,
            pub prior_owners: Vec<AuthKey>,
        }

        pub struct Query(Vec<(AccountNumber, AccountStatus)>);

        #[psio::graphql_object]
        impl Query {
            fn account(&self, name: AccountNumber) -> Option<AccountStatus> {
                self.0
                    .iter()
                    .find(|(account, _)| *account == name)
                    .map(|(_, status)| status.clone())
            }
        }

        impl Query {
            /// The service of a chain on which `auth-sig` holds `records`.
            pub fn holding(records: &[StoredKeys]) -> Self {
                let key = |stored: &StoredKey| AuthKey {
                    key: Bytes(stored.key.clone()),
                    checker: Hash(stored.checker.into()),
                };
                let status = |record: &StoredKeys| AccountStatus {
                    owner: key(&record.owner),
                    active: key(&record.active),
                    prior_owners: record.prior_owners.iter().map(key).collect(),
                };
                Self(
                    records
                        .iter()
                        .map(|record| (record.account, status(record)))
                        .collect(),
                )
            }

            /// What it publishes at `GET /pql-schema`.
            pub fn schema() -> Vec<u8> {
                psio::graphql::service::published_schema::<Self>()
                    .unwrap()
                    .0
            }

            /// What it answers a `POST /pql`.
            pub fn answer(&self, body: &[u8]) -> Vec<u8> {
                psio::graphql::service::answer(self, body, &psio::graphql::Limits::default())
            }
        }
    }

    /// The first lines of the requests a signer makes of a node.
    const THE_SCHEMA: &str = "GET /pql-schema HTTP/1.1";
    const THE_QUESTION: &str = "POST /pql HTTP/1.1";
    const A_GUEST_LOGIN: &str = "POST /guest-login HTTP/1.1";
    const THE_HEAD: &str = "GET /common/tapos/head HTTP/1.1";
    const THE_LOGIN: &str = "POST /login HTTP/1.1";

    /// Today's sentence of a reading of the stored keys that failed.
    const KEYS_NOT_READ: &str =
        "Failed to read the keys `auth-sig` holds for the accounts that sign";

    /// What a request says under `name`, a header's name in lower case.
    fn header<'a>(request: &'a Received, name: &str) -> Option<&'a str> {
        request
            .head
            .lines()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix(": "))
    }

    /// The name of the host a request was made at, without its port.
    fn host(request: &Received) -> &str {
        let host = header(request, "host").unwrap_or_default();
        host.split(':').next().unwrap_or_default()
    }

    /// Whether a request carries the token the played node gives a guest.
    fn as_a_guest(request: &Received) -> bool {
        header(request, "authorization") == Some("bearer a-guests-token")
    }

    /// Whether a request is one of the two of the reading of the stored
    /// keys.
    fn of_the_reading(request: &Received) -> bool {
        [THE_SCHEMA, THE_QUESTION].contains(&request.line.as_str())
    }

    /// What the gate answers whom it does not know (HttpServer's words).
    fn sign_in_required() -> Reply {
        Some((401, JSON, br#"{"error":"sign-in required"}"#.to_vec()))
    }

    /// What a played node was asked, in order: at which host, what, and as
    /// whom (nobody: the request says nothing of who asks).
    fn what_was_asked(received: &[Received]) -> Vec<String> {
        received
            .iter()
            .map(|request| {
                let what = request.line.trim_end_matches(" HTTP/1.1");
                let who = match header(request, "authorization") {
                    None => "nobody",
                    Some("bearer a-guests-token") => "a guest",
                    Some(another) => another,
                };
                format!("{}: {what}, as {who}", host(request))
            })
            .collect()
    }

    /// Whether the node takes a request as a guest login: what RTransact
    /// checks of one (`POST /guest-login`). An expiry from now to 120
    /// seconds ahead; a key of no more than 128 bytes and a proof of 64;
    /// the proof the key's signature (P-256, SHA-256, `s` in the lower
    /// half) of the message for the root host, which is the host the
    /// request came to without its first name.
    fn a_guest_login_the_node_takes(request: &Received) -> bool {
        use p256::ecdsa::signature::Verifier;
        use p256::pkcs8::DecodePublicKey;
        let taken = || -> Option<bool> {
            let sent: serde_json::Value = serde_json::from_slice(&request.body).ok()?;
            let key = psio::from_hex(sent["key"].as_str()?).ok()?;
            let proof = psio::from_hex(sent["sig"].as_str()?).ok()?;
            let exp = sent["exp"].as_i64()?;
            let now = chrono::Utc::now().timestamp();
            let (_, root_host) = host(request).split_once('.')?;
            let message = format!("psibase guest login\n{root_host}\n{exp}");
            let signature = p256::ecdsa::Signature::from_slice(&proof).ok()?;
            let low = proof[32..] <= HALF_ORDER[..];
            let sized = key.len() <= 128 && proof.len() == 64;
            let key = p256::ecdsa::VerifyingKey::from_public_key_der(&key).ok()?;
            let signed = key.verify(message.as_bytes(), &signature).is_ok();
            Some((now..=now + 120).contains(&exp) && sized && low && signed)
        };
        taken() == Some(true)
    }

    /// A node that lets visitors in, on a chain where `auth-sig` holds
    /// `records`: what it answers each request a signer makes, at the host
    /// of the service that answers it, whoever asks. It gives a guest who
    /// proves a key a token, and `alice` one for her login. Anything else
    /// is not found.
    fn a_node_holding(records: &[StoredKeys]) -> impl Fn(&Received) -> Reply + Send + 'static {
        let auth_sig = played_auth_sig::Query::holding(records);
        move |request| {
            let packed = |body: Vec<u8>| Some((200, "application/octet-stream", body));
            let json = |body: &str| Some((200, JSON, body.as_bytes().to_vec()));
            match (host(request), request.line.as_str()) {
                ("auth-sig.node.test", THE_SCHEMA) => packed(played_auth_sig::Query::schema()),
                ("auth-sig.node.test", THE_QUESTION) => packed(auth_sig.answer(&request.body)),
                ("transact.node.test", A_GUEST_LOGIN) if a_guest_login_the_node_takes(request) => {
                    json(
                        r#"{"access_token":"a-guests-token","token_type":"bearer",
                            "guest":"0123456789abcdef","exp":1802592000}"#,
                    )
                }
                ("transact.node.test", A_GUEST_LOGIN) => {
                    Some((400, "text/html", b"Malformed guest login".to_vec()))
                }
                ("node.test", THE_HEAD) => packed(psio::to_pssz(&played_head())),
                ("transact.node.test", THE_LOGIN) => {
                    json(r#"{"access_token":"alices-token","token_type":"bearer"}"#)
                }
                _ => Some((404, TEXT, b"Not Found".to_vec())),
            }
        }
    }

    /// A chain played by `respond`, as a tool is given it: its address
    /// (`http://node.test:PORT/`) and a client that finds the node, and
    /// the hosts of the services a signer asks, on the loopback and asks
    /// nobody where they are. And what the node has received so far.
    async fn a_chain_played_by<P>(respond: P) -> (Url, reqwest::Client, Arc<Mutex<Vec<Received>>>)
    where
        P: Fn(&Received) -> Reply + Send + 'static,
    {
        let (address, received) = a_node_played_by(respond).await;
        let client = reqwest::Client::builder()
            .no_proxy()
            .resolve("node.test", address)
            .resolve("auth-sig.node.test", address)
            .resolve("transact.node.test", address)
            .build()
            .unwrap();
        let url = Url::parse(&format!("http://node.test:{}/", address.port())).unwrap();
        // A port is given out again once its listener is gone: what the
        // process holds for the node that had this one is not this node's
        let mut guests = GUESTS.lock().unwrap();
        if let Some(token) = guests.held(&url, std::time::Instant::now()) {
            guests.forget(&url, &token);
        }
        (url, client, received)
    }

    /// `alice` signs in with `key` at the chain `respond` plays, as
    /// `psibase login` does ([`login_at_head`], and its post of the login
    /// with the same client): what came of it, and what the node received.
    async fn signs_in_at<P>(
        key: &AnyPrivateKey,
        respond: P,
    ) -> (Result<serde_json::Value, anyhow::Error>, Vec<Received>)
    where
        P: Fn(&Received) -> Reply + Send + 'static,
    {
        let (url, client, received) = a_chain_played_by(respond).await;
        let login = transact::SERVICE.url(&url).unwrap().join("/login").unwrap();
        let answer = login_at_head(
            &url,
            &client,
            std::slice::from_ref(key),
            &alice_logs_in(),
            a_login(),
            |signed| {
                as_json::<serde_json::Value>(
                    client
                        .post(login)
                        .header("Content-Type", "application/octet-stream")
                        .header("Accept", "application/json")
                        .body(signed),
                )
            },
        )
        .await;
        let received = received.lock().unwrap().clone();
        (answer, received)
    }

    #[tokio::test]
    async fn a_node_that_wants_a_sign_in_is_read_again_as_a_guest_and_the_record_decides() {
        let alices = a_key();
        let node = a_node_holding(&[holds("alice", &alices, OLD)]);
        let before = chrono::Utc::now().timestamp();
        // The gate: at `auth-sig` nobody is answered, and a guest is
        let (answer, received) = signs_in_at(&alices, move |request| {
            if of_the_reading(request) && !as_a_guest(request) {
                sign_in_required()
            } else {
                node(request)
            }
        })
        .await;
        let after = chrono::Utc::now().timestamp();
        let answer = answer.unwrap_or_else(|stopped| panic!("no login was posted: {stopped:?}"));
        assert_eq!(answer["access_token"], "alices-token");
        // One guest login, after the 401. Then the request that was
        // refused and the rest of the reading, as the guest. Nothing else
        // is asked as the guest: not the head, and not the login.
        assert_eq!(
            what_was_asked(&received),
            [
                "auth-sig.node.test: GET /pql-schema, as nobody",
                "transact.node.test: POST /guest-login, as nobody",
                "auth-sig.node.test: GET /pql-schema, as a guest",
                "auth-sig.node.test: POST /pql, as a guest",
                "node.test: GET /common/tapos/head, as nobody",
                "transact.node.test: POST /login, as nobody",
            ]
        );
        // The login's claim names the hash stored with the key: the record
        // was read, and the list of checkers was not asked for
        let login = received.last().unwrap().body.clone();
        assert_eq!(pushed_hashes(&Mutex::new(vec![login])), [[OLD]]);
        // The guest's proof is good for a minute from when it was made
        let guest: serde_json::Value = serde_json::from_slice(&received[1].body).unwrap();
        let exp = guest["exp"].as_i64().unwrap();
        assert!((before + 60..=after + 60).contains(&exp), "{exp}");
    }

    #[tokio::test]
    async fn a_node_that_lets_visitors_in_is_asked_for_no_guest_login() {
        let alices = a_key();
        let node = a_node_holding(&[holds("alice", &alices, OLD)]);
        let (answer, received) = signs_in_at(&alices, node).await;
        assert_eq!(answer.unwrap()["access_token"], "alices-token");
        assert_eq!(
            what_was_asked(&received),
            [
                "auth-sig.node.test: GET /pql-schema, as nobody",
                "auth-sig.node.test: POST /pql, as nobody",
                "node.test: GET /common/tapos/head, as nobody",
                "transact.node.test: POST /login, as nobody",
            ]
        );
        let login = received.last().unwrap().body.clone();
        assert_eq!(pushed_hashes(&Mutex::new(vec![login])), [[OLD]]);
    }

    /// What a person reads where `alice`'s signing in stopped, and what
    /// the node had been asked by then.
    fn stopped(
        outcome: (Result<serde_json::Value, anyhow::Error>, Vec<Received>),
    ) -> (String, Vec<String>) {
        let (answer, received) = outcome;
        let asked = what_was_asked(&received);
        match answer {
            Ok(answer) => panic!("signed in ({answer}) after {asked:#?}"),
            Err(stopped) => (format!("{stopped:?}"), asked),
        }
    }

    #[tokio::test]
    async fn a_guest_the_node_refuses_too_stops_the_signing_and_no_second_guest_login_is_made() {
        let alices = a_key();
        let records = [holds("alice", &alices, OLD)];
        let text = |status: u16, words: &str| Some((status, TEXT, words.as_bytes().to_vec()));

        // The guest is answered 401 as nobody was, or refused another way:
        // the node's words under today's sentence, and no third asking
        for (refusal, said) in [
            (sign_in_required(), "401 Unauthorized: sign-in required"),
            (
                text(403, "Not for a guest"),
                "403 Forbidden: Not for a guest",
            ),
            (text(500, "the service failed"), "the service failed"),
        ] {
            let node = a_node_holding(&records);
            let outcome = signs_in_at(&alices, move |request| {
                if !of_the_reading(request) {
                    node(request)
                } else if as_a_guest(request) {
                    refusal.clone()
                } else {
                    sign_in_required()
                }
            });
            let (words, asked) = stopped(outcome.await);
            assert!(words.contains(KEYS_NOT_READ), "{words}");
            assert!(words.contains(said), "{words}");
            assert_eq!(
                asked,
                [
                    "auth-sig.node.test: GET /pql-schema, as nobody",
                    "transact.node.test: POST /guest-login, as nobody",
                    "auth-sig.node.test: GET /pql-schema, as a guest",
                ]
            );
        }

        // The guest is answered the schema and refused the question: one
        // guest login is all a reading makes
        let node = a_node_holding(&records);
        let outcome = signs_in_at(&alices, move |request| {
            let open = request.line == THE_SCHEMA && as_a_guest(request);
            if of_the_reading(request) && !open {
                sign_in_required()
            } else {
                node(request)
            }
        });
        let (words, asked) = stopped(outcome.await);
        assert!(words.contains(KEYS_NOT_READ), "{words}");
        assert!(
            words.contains("401 Unauthorized: sign-in required"),
            "{words}"
        );
        assert_eq!(
            asked,
            [
                "auth-sig.node.test: GET /pql-schema, as nobody",
                "transact.node.test: POST /guest-login, as nobody",
                "auth-sig.node.test: GET /pql-schema, as a guest",
                "auth-sig.node.test: POST /pql, as a guest",
            ]
        );
    }

    #[tokio::test]
    async fn a_guest_login_the_node_refuses_stops_the_signing() {
        let alices = a_key();
        let node = a_node_holding(&[holds("alice", &alices, OLD)]);
        let outcome = signs_in_at(&alices, move |request| {
            if of_the_reading(request) {
                sign_in_required()
            } else if request.line == A_GUEST_LOGIN {
                Some((400, "text/html", b"Malformed guest login".to_vec()))
            } else {
                node(request)
            }
        });
        // The node's words under today's sentence. The reading is not
        // asked again, and nothing is signed.
        let (words, asked) = stopped(outcome.await);
        assert!(words.contains(KEYS_NOT_READ), "{words}");
        assert!(
            words.contains("400 Bad Request: Malformed guest login"),
            "{words}"
        );
        assert_eq!(
            asked,
            [
                "auth-sig.node.test: GET /pql-schema, as nobody",
                "transact.node.test: POST /guest-login, as nobody",
            ]
        );
    }

    #[tokio::test]
    async fn a_reading_refused_otherwise_than_by_401_stops_the_signing_with_no_guest_login() {
        let alices = a_key();
        let records = [holds("alice", &alices, OLD)];
        let schema_alone = ["auth-sig.node.test: GET /pql-schema, as nobody"];
        let schema_and_question = [
            "auth-sig.node.test: GET /pql-schema, as nobody",
            "auth-sig.node.test: POST /pql, as nobody",
        ];
        // What the request is answered with, and what a person then reads
        // where it is the schema and where it is the question: a refusal
        // that is no 401, in the node's words; an answer that is not what
        // was asked for
        let cases = [
            (500, "the service failed", ["the service failed"; 2]),
            (403, "Not for you", ["403 Forbidden: Not for you"; 2]),
            (404, "Not Found", ["404 Not Found"; 2]),
            (
                200,
                "<html>a proxy's page</html>",
                ["publishes no pql schema", "is not a pql answer"],
            ),
        ];
        for (at, line, asked_by_then) in [
            (0, THE_SCHEMA, &schema_alone[..]),
            (1, THE_QUESTION, &schema_and_question[..]),
        ] {
            for (status, body, said) in cases {
                let node = a_node_holding(&records);
                let outcome = signs_in_at(&alices, move |request| {
                    if request.line == line {
                        Some((status, TEXT, body.as_bytes().to_vec()))
                    } else {
                        node(request)
                    }
                });
                let (words, asked) = stopped(outcome.await);
                assert!(words.contains(KEYS_NOT_READ), "{line}, {status}: {words}");
                assert!(words.contains(said[at]), "{line}, {status}: {words}");
                assert_eq!(asked, asked_by_then, "{line}, {status}");
            }
        }
        // No answer at all: the connection is closed on the request
        let outcome = signs_in_at(&alices, |_| None);
        let (words, asked) = stopped(outcome.await);
        assert!(words.contains(KEYS_NOT_READ), "{words}");
        assert_eq!(asked, schema_alone);
    }

    #[tokio::test]
    async fn a_guests_token_is_held_for_the_next_reading_and_goes_with_the_readings_alone() {
        let (alices, prods) = (a_key(), a_key());
        let node = a_node_holding(&[holds("alice", &alices, OLD), holds("prod", &prods, NEW)]);
        // This node gives the schema to anybody and wants a sign-in for
        // the question
        let (url, client, received) = a_chain_played_by(move |request| {
            if request.line == THE_QUESTION && !as_a_guest(request) {
                sign_in_required()
            } else {
                node(request)
            }
        })
        .await;
        // `alice` sends, and the producer is named as a holder: two
        // accounts are asked about. The push is signed twice: the node
        // refuses the first expiration.
        let actions = vec![sent_by("alice")];
        let signs_for = SignsFor::of_actions(&actions, &[account("prod")]);
        let pushed = Mutex::new(Vec::new());
        let signed = sign_and_send(
            &Node {
                base_url: &url,
                client: &client,
                read_for: ReadFor::Push,
            },
            &[alices, prods],
            &signs_for,
            |head, keys| {
                Ok(sign_transaction(
                    head.transaction(ReplayMode::Hash, actions.clone()),
                    head,
                    keys,
                )?)
            },
            |packed| {
                let mut pushed = pushed.lock().unwrap();
                pushed.push(packed);
                let first = pushed.len() == 1;
                async move {
                    if first {
                        anyhow::bail!("transaction has expired")
                    }
                    Ok(())
                }
            },
        )
        .await;
        signed.unwrap_or_else(|stopped| panic!("nothing was pushed: {stopped:?}"));
        // One guest login for a reading, not one for an account; what was
        // answered to nobody is not asked again. The next reading of the
        // process, made within the minute, asks as that guest from its
        // first request: no 401, and no second guest login. The head is
        // asked as nobody each time: the token goes with the readings of
        // the stored keys and with nothing else.
        let received = received.lock().unwrap().clone();
        assert_eq!(
            what_was_asked(&received),
            [
                "auth-sig.node.test: GET /pql-schema, as nobody",
                "auth-sig.node.test: POST /pql, as nobody",
                "transact.node.test: POST /guest-login, as nobody",
                "auth-sig.node.test: POST /pql, as a guest",
                "auth-sig.node.test: POST /pql, as a guest",
                "node.test: GET /common/tapos/head, as nobody",
                "auth-sig.node.test: GET /pql-schema, as a guest",
                "auth-sig.node.test: POST /pql, as a guest",
                "auth-sig.node.test: POST /pql, as a guest",
                "node.test: GET /common/tapos/head, as nobody",
            ]
        );
        // Each claim names the hash stored with its key
        assert_eq!(pushed_hashes(&pushed), [[OLD, NEW], [OLD, NEW]]);
    }

    /// How a node that wants a sign-in for the reading leaves a signer
    /// without it: it answers a guest 401 as well, at once or after it
    /// gave the guest the schema; it refuses the guest login, here in
    /// RTransact's words for a proof made by a clock that is not the
    /// node's; it wants a sign-in for the guest login too.
    #[derive(Clone, Copy, Debug)]
    enum NoGuestReads {
        AGuestIsAnsweredTheSame,
        AGuestIsRefusedTheQuestion,
        TheGuestLoginIsRefused,
        TheGuestLoginWantsASignIn,
    }

    const EVERY_WAY: [NoGuestReads; 4] = [
        NoGuestReads::AGuestIsAnsweredTheSame,
        NoGuestReads::AGuestIsRefusedTheQuestion,
        NoGuestReads::TheGuestLoginIsRefused,
        NoGuestReads::TheGuestLoginWantsASignIn,
    ];

    /// Such a node, on a chain where `auth-sig` holds `records`.
    async fn a_chain_no_guest_reads(
        how: NoGuestReads,
        records: &[StoredKeys],
    ) -> (Url, reqwest::Client) {
        const ANOTHER_CLOCK: &[u8] = b"Guest login proof expired or too far in the future";
        let node = a_node_holding(records);
        let (url, client, _) = a_chain_played_by(move |request| {
            let a_guest_login = request.line == A_GUEST_LOGIN;
            match how {
                NoGuestReads::AGuestIsRefusedTheQuestion
                    if request.line == THE_SCHEMA && as_a_guest(request) =>
                {
                    node(request)
                }
                _ if of_the_reading(request) => sign_in_required(),
                NoGuestReads::TheGuestLoginIsRefused if a_guest_login => {
                    Some((400, "text/html", ANOTHER_CLOCK.to_vec()))
                }
                NoGuestReads::TheGuestLoginWantsASignIn if a_guest_login => sign_in_required(),
                _ => node(request),
            }
        })
        .await;
        (url, client)
    }

    /// What a person reads, cause under cause, where such a node stopped
    /// a signing: today's sentence; what the node refused, with
    /// `what_to_do` under it, the words of the road the signing came by;
    /// and the node's own words, with nothing added to them.
    fn told(how: NoGuestReads, node: &Url, what_to_do: &str) -> Vec<String> {
        const A_GUEST_TOO: &str =
            "The node wants a sign-in for that reading, and answered a guest the same.";
        const NO_GUEST: &str =
            "The node wants a sign-in for that reading, and gave no guest login to read as.";
        let port = node.port().unwrap();
        let (refused, said) = match how {
            NoGuestReads::AGuestIsAnsweredTheSame => (
                A_GUEST_TOO,
                format!(
                    "http://auth-sig.node.test:{port}/pql-schema: \
                     401 Unauthorized: sign-in required"
                ),
            ),
            NoGuestReads::AGuestIsRefusedTheQuestion => (
                A_GUEST_TOO,
                format!("http://auth-sig.node.test:{port}/pql: 401 Unauthorized: sign-in required"),
            ),
            NoGuestReads::TheGuestLoginIsRefused => (
                NO_GUEST,
                format!(
                    "http://transact.node.test:{port}/guest-login: 400 Bad Request: \
                     Guest login proof expired or too far in the future"
                ),
            ),
            NoGuestReads::TheGuestLoginWantsASignIn => (
                NO_GUEST,
                format!(
                    "http://transact.node.test:{port}/guest-login: \
                     401 Unauthorized: sign-in required"
                ),
            ),
        };
        vec![
            KEYS_NOT_READ.to_string(),
            format!("{refused}\n{what_to_do}"),
            said,
        ]
    }

    /// A failure as a person reads it, cause under cause.
    fn causes(failure: &anyhow::Error) -> Vec<String> {
        failure.chain().map(|cause| cause.to_string()).collect()
    }

    /// What someone who signs in by key is told there: not to sign in.
    const A_LOGIN_IS_TOLD: &str = "\
        The login stopped before it was signed: a sign-in by key begins with that reading, \
        so another try stops here too.\n\
        The sign-in the node asks for is a token it gave an account and still takes, \
        any account's: if you hold one, give it as --token or in PSIBASE_TOKEN. \
        If not, take what the node said, which follows, to whoever runs it.";

    /// What someone who pushes with a key is told there: that the sign-in
    /// by key they might turn to makes the same reading.
    const A_PUSH_IS_TOLD: &str = "\
        The push stopped before it was signed. `psibase login --sign` begins with the same \
        reading and stops here too.\n\
        The sign-in the node asks for is a token it gave an account and still takes, \
        any account's: if you hold one, give it as --token or in PSIBASE_TOKEN. \
        If not, take what the node said, which follows, to whoever runs it.";

    /// What a program that signs and sends itself is told there: nothing
    /// of an option, which it may not have.
    const A_PROGRAM_IS_TOLD: &str = "\
        `psibase login --sign` begins with the same reading and stops here too.\n\
        The sign-in the node asks for is a token it gave an account and still takes, \
        any account's: if this program can be given one to send, give it that. \
        If not, take what the node said, which follows, to whoever runs the node.";

    #[tokio::test]
    async fn a_sign_in_by_key_no_guest_reads_for_is_not_told_to_sign_in_by_key() {
        let alices = a_key();
        for how in EVERY_WAY {
            let records = [holds("alice", &alices, OLD)];
            let (url, client) = a_chain_no_guest_reads(how, &records).await;
            // `psibase login <ACCOUNT> --sign <KEY>`
            let stopped = login_at_head(
                &url,
                &client,
                std::slice::from_ref(&alices),
                &alice_logs_in(),
                a_login(),
                |_| async { Ok::<(), anyhow::Error>(()) },
            )
            .await
            .expect_err("a login was signed");
            assert_eq!(
                causes(&stopped),
                told(how, &url, A_LOGIN_IS_TOLD),
                "{how:?}"
            );
        }
    }

    #[tokio::test]
    async fn a_push_no_guest_reads_for_is_told_that_a_sign_in_by_key_stops_there_too() {
        let alices = a_key();
        for how in EVERY_WAY {
            let records = [holds("alice", &alices, OLD)];
            let (url, client) = a_chain_no_guest_reads(how, &records).await;
            // `psibase <a command that pushes> --sign <KEY>`
            let actions = vec![sent_by("alice")];
            let afmt = ActionFormatter::new(crate::NullSchemaFetcher);
            let stopped = push_at_head(
                &url,
                &client,
                std::slice::from_ref(&alices),
                &SignsFor::of_actions(&actions, &[]).with_key_of(),
                |head, keys| {
                    Ok(sign_transaction(
                        head.transaction(ReplayMode::Hash, actions.clone()),
                        head,
                        keys,
                    )?)
                },
                false,
                TraceFormat::Error,
                false,
                None,
                &afmt,
            )
            .await
            .expect_err("a transaction was pushed");
            assert_eq!(causes(&stopped), told(how, &url, A_PUSH_IS_TOLD), "{how:?}");
        }
    }

    #[tokio::test]
    async fn a_program_whose_keys_no_guest_reads_for_is_told_of_a_token_and_of_no_option() {
        let alices = a_key();
        let signs_for = SignsFor::of_actions(&[sent_by("alice")], &[]);
        for how in EVERY_WAY {
            let records = [holds("alice", &alices, OLD)];
            let (url, client) = a_chain_no_guest_reads(how, &records).await;
            let keys = std::slice::from_ref(&alices);
            let stopped = get_checked_keys(&url, &client, keys, &signs_for)
                .await
                .err()
                .expect("the keys were given hashes");
            assert_eq!(
                causes(&stopped),
                told(how, &url, A_PROGRAM_IS_TOLD),
                "{how:?}"
            );
        }
    }

    #[tokio::test]
    async fn a_program_whose_claims_no_guest_reads_for_is_told_the_same() {
        let alices = a_key();
        let signs_for = SignsFor::of_actions(&[sent_by("alice")], &[]);
        for how in EVERY_WAY {
            let records = [holds("alice", &alices, OLD)];
            let (url, client) = a_chain_no_guest_reads(how, &records).await;
            let stopped = get_key_claims(&url, &client, &[alices.public_key()], &signs_for)
                .await
                .err()
                .expect("the keys were given claims");
            assert_eq!(
                causes(&stopped),
                told(how, &url, A_PROGRAM_IS_TOLD),
                "{how:?}"
            );
        }
    }

    /// A node that wants a sign-in for the reading and answers a guest it,
    /// on a chain where `auth-sig` holds `records`.
    fn a_node_that_answers_a_guest(
        records: &[StoredKeys],
    ) -> impl Fn(&Received) -> Reply + Send + 'static {
        let node = a_node_holding(records);
        move |request| {
            if of_the_reading(request) && !as_a_guest(request) {
                sign_in_required()
            } else {
                node(request)
            }
        }
    }

    /// The hashes the claims of `key` name after one reading of the stored
    /// keys at the node at `url`, as a program that signs itself reads
    /// them ([`get_key_claims`]).
    async fn read_hashes(
        url: &Url,
        client: &reqwest::Client,
        key: &AnyPrivateKey,
    ) -> Result<Vec<Checksum256>, anyhow::Error> {
        let signs_for = SignsFor::of_actions(&[sent_by("alice")], &[]);
        let claims = get_key_claims(url, client, &[key.public_key()], &signs_for).await?;
        Ok(claims.iter().map(|claim| claim.verifier).collect())
    }

    /// What a played node has been asked since `seen` requests, which is
    /// moved on to now.
    fn asked_since(seen: &mut usize, received: &Mutex<Vec<Received>>) -> Vec<String> {
        let received = received.lock().unwrap();
        let asked = what_was_asked(&received[*seen..]);
        *seen = received.len();
        asked
    }

    /// The key a guest login proves.
    fn guests_key(guest_login: &Received) -> String {
        let sent: serde_json::Value = serde_json::from_slice(&guest_login.body).unwrap();
        sent["key"].as_str().unwrap().to_string()
    }

    #[test]
    fn a_guests_token_is_held_for_the_minute_its_proof_was_good_for_and_no_longer() {
        use std::time::{Duration, Instant};
        let node = Url::parse("http://node.test:8080/").unwrap();
        let made = Instant::now();
        let after = |seconds: f64| made + Duration::from_secs_f64(seconds);
        let mut guests = HeldGuests::none();
        // Nothing is held before a guest login
        assert_eq!(guests.held(&node, made), None);
        guests.hold(&node, "a-token".into(), made);
        for seconds in [0.0, 1.0, 59.0, 59.999] {
            let held = guests.held(&node, after(seconds));
            assert_eq!(held.as_deref(), Some("a-token"), "after {seconds} s");
        }
        // From the sixtieth second it is given to no reading
        for seconds in [60.0, 60.001, 3600.0] {
            let mut guests = HeldGuests::none();
            guests.hold(&node, "a-token".into(), made);
            assert_eq!(
                guests.held(&node, after(seconds)),
                None,
                "after {seconds} s"
            );
        }
        // What is that old is dropped, not passed over, and at a look for
        // any node: the token a look for another node found too old is
        // not there for a look that says it is earlier
        let another = Url::parse("http://another.test:8080/").unwrap();
        guests.hold(&another, "anothers-token".into(), after(30.0));
        let held = guests.held(&another, after(60.0));
        assert_eq!(held.as_deref(), Some("anothers-token"));
        assert_eq!(guests.held(&node, after(1.0)), None);
    }

    #[test]
    fn a_guests_token_is_held_for_the_node_that_gave_it_and_is_forgotten_by_its_name() {
        use std::time::{Duration, Instant};
        let made = Instant::now();
        let node = Url::parse("http://node.test:8080/").unwrap();
        let mut guests = HeldGuests::none();
        guests.hold(&node, "a-token".into(), made);
        // The same node, whatever of it is asked: one token
        let its_service = Url::parse("http://node.test:8080/common/tapos/head").unwrap();
        assert_eq!(guests.held(&its_service, made).as_deref(), Some("a-token"));
        // Another port, another name or another scheme is another node
        for other in [
            "http://node.test:8081/",
            "http://other.test:8080/",
            "https://node.test:8080/",
        ] {
            let other = Url::parse(other).unwrap();
            assert_eq!(guests.held(&other, made), None, "{other}");
            guests.hold(&other, format!("the token of {other}"), made);
        }
        assert_eq!(guests.held(&node, made).as_deref(), Some("a-token"));
        // A later guest login at a node takes the place of the earlier
        let later = made + Duration::from_secs(10);
        guests.hold(&node, "a-later-token".into(), later);
        let held = guests.held(&node, later);
        assert_eq!(held.as_deref(), Some("a-later-token"));
        // Forgetting names the token: one that took its place stays
        guests.forget(&node, "a-token");
        let held = guests.held(&node, later);
        assert_eq!(held.as_deref(), Some("a-later-token"));
        guests.forget(&node, "a-later-token");
        assert_eq!(guests.held(&node, later), None);
        // and the other nodes' are theirs still
        let other = Url::parse("http://node.test:8081/").unwrap();
        let held = guests.held(&other, later);
        assert_eq!(held.as_deref(), Some("the token of http://node.test:8081/"));
        // The minute of the one that took the place counts from its own
        // guest login
        guests.hold(&node, "a-token".into(), made);
        guests.hold(&node, "a-later-token".into(), later);
        let held = guests.held(&node, made + Duration::from_secs(69));
        assert_eq!(held.as_deref(), Some("a-later-token"));
        assert_eq!(guests.held(&node, made + Duration::from_secs(70)), None);
    }

    #[tokio::test]
    async fn a_reading_begins_as_a_held_guest_only_within_the_minute_of_the_guest_login() {
        use std::time::{Duration, Instant};
        let alices = a_key();
        let records = [holds("alice", &alices, OLD)];
        let ago = |seconds| {
            Instant::now()
                .checked_sub(Duration::from_secs(seconds))
                .unwrap()
        };

        // Half a minute after a guest login of this process at the node,
        // a reading asks as that guest: no 401, and no guest login
        let (url, client, received) =
            a_chain_played_by(a_node_that_answers_a_guest(&records)).await;
        let held = |since| {
            let mut guests = GUESTS.lock().unwrap();
            guests.hold(&url, "a-guests-token".into(), since);
        };
        held(ago(30));
        assert_eq!(read_hashes(&url, &client, &alices).await.unwrap(), [OLD]);
        assert_eq!(
            asked_since(&mut 0, &received),
            [
                "auth-sig.node.test: GET /pql-schema, as a guest",
                "auth-sig.node.test: POST /pql, as a guest",
            ]
        );

        // A minute after it, the token is not sent: the reading begins as
        // whoever the client is, and makes its own guest login on the 401
        let (url, client, received) =
            a_chain_played_by(a_node_that_answers_a_guest(&records)).await;
        let held = |since| {
            let mut guests = GUESTS.lock().unwrap();
            guests.hold(&url, "a-guests-token".into(), since);
        };
        held(ago(60));
        assert_eq!(read_hashes(&url, &client, &alices).await.unwrap(), [OLD]);
        assert_eq!(
            asked_since(&mut 0, &received),
            [
                "auth-sig.node.test: GET /pql-schema, as nobody",
                "transact.node.test: POST /guest-login, as nobody",
                "auth-sig.node.test: GET /pql-schema, as a guest",
                "auth-sig.node.test: POST /pql, as a guest",
            ]
        );
    }

    #[tokio::test]
    async fn a_held_token_the_node_takes_no_more_gives_way_to_one_new_guest_login() {
        let alices = a_key();
        let node = a_node_holding(&[holds("alice", &alices, OLD)]);
        // This node answers the reading to the guest it gave a token last,
        // and gives each guest login a token of its own
        let taken = Arc::new(Mutex::new(None::<String>));
        let its_guest = taken.clone();
        let (url, client, received) = a_chain_played_by(move |request| {
            let mut its_guest = its_guest.lock().unwrap();
            if request.line == A_GUEST_LOGIN && a_guest_login_the_node_takes(request) {
                let token = match *its_guest {
                    None => "a-guests-token",
                    Some(_) => "a-second-guests-token",
                };
                *its_guest = Some(format!("bearer {token}"));
                let given = format!(r#"{{"access_token":"{token}","token_type":"bearer"}}"#);
                return Some((200, JSON, given.into_bytes()));
            }
            let who = header(request, "authorization");
            if of_the_reading(request) && (who.is_none() || who != its_guest.as_deref()) {
                return sign_in_required();
            }
            node(request)
        })
        .await;
        let mut seen = 0;

        assert_eq!(read_hashes(&url, &client, &alices).await.unwrap(), [OLD]);
        assert_eq!(
            asked_since(&mut seen, &received),
            [
                "auth-sig.node.test: GET /pql-schema, as nobody",
                "transact.node.test: POST /guest-login, as nobody",
                "auth-sig.node.test: GET /pql-schema, as a guest",
                "auth-sig.node.test: POST /pql, as a guest",
            ]
        );

        // The node takes that token no more (as one started again with
        // another key for its tokens does not), and no other yet
        *taken.lock().unwrap() = Some("bearer a-second-guests-token".into());
        // The next reading begins as the guest it holds, is answered 401,
        // and makes ONE guest login for a new one
        assert_eq!(read_hashes(&url, &client, &alices).await.unwrap(), [OLD]);
        assert_eq!(
            asked_since(&mut seen, &received),
            [
                "auth-sig.node.test: GET /pql-schema, as a guest",
                "transact.node.test: POST /guest-login, as nobody",
                "auth-sig.node.test: GET /pql-schema, as bearer a-second-guests-token",
                "auth-sig.node.test: POST /pql, as bearer a-second-guests-token",
            ]
        );
        // It is the new one that is held from then on
        assert_eq!(read_hashes(&url, &client, &alices).await.unwrap(), [OLD]);
        assert_eq!(
            asked_since(&mut seen, &received),
            [
                "auth-sig.node.test: GET /pql-schema, as bearer a-second-guests-token",
                "auth-sig.node.test: POST /pql, as bearer a-second-guests-token",
            ]
        );
        // A guest's key is made for one guest login: the two differ
        let received = received.lock().unwrap();
        assert_ne!(guests_key(&received[1]), guests_key(&received[5]));
    }

    #[tokio::test]
    async fn a_guests_token_goes_to_the_node_that_gave_it_and_to_no_other() {
        let alices = a_key();
        let records = [holds("alice", &alices, OLD)];
        let a_first_reading = [
            "auth-sig.node.test: GET /pql-schema, as nobody",
            "transact.node.test: POST /guest-login, as nobody",
            "auth-sig.node.test: GET /pql-schema, as a guest",
            "auth-sig.node.test: POST /pql, as a guest",
        ];
        let a_later_reading = [
            "auth-sig.node.test: GET /pql-schema, as a guest",
            "auth-sig.node.test: POST /pql, as a guest",
        ];
        // Two nodes under one name, at two ports. What one gave a guest
        // is not shown to the other: each is first asked as nobody, and
        // gives its own guest login.
        let (one, client_of_one, one_received) =
            a_chain_played_by(a_node_that_answers_a_guest(&records)).await;
        let (other, client_of_other, other_received) =
            a_chain_played_by(a_node_that_answers_a_guest(&records)).await;
        let (mut seen_by_one, mut seen_by_other) = (0, 0);
        assert_eq!(
            read_hashes(&one, &client_of_one, &alices).await.unwrap(),
            [OLD]
        );
        assert_eq!(
            read_hashes(&other, &client_of_other, &alices)
                .await
                .unwrap(),
            [OLD]
        );
        assert_eq!(
            asked_since(&mut seen_by_one, &one_received),
            a_first_reading
        );
        assert_eq!(
            asked_since(&mut seen_by_other, &other_received),
            a_first_reading
        );
        // Each is then held for its own node, the first not put out by
        // the second
        assert_eq!(
            read_hashes(&one, &client_of_one, &alices).await.unwrap(),
            [OLD]
        );
        assert_eq!(
            read_hashes(&other, &client_of_other, &alices)
                .await
                .unwrap(),
            [OLD]
        );
        assert_eq!(
            asked_since(&mut seen_by_one, &one_received),
            a_later_reading
        );
        assert_eq!(
            asked_since(&mut seen_by_other, &other_received),
            a_later_reading
        );
        let (one_received, other_received) =
            (one_received.lock().unwrap(), other_received.lock().unwrap());
        assert_ne!(guests_key(&one_received[1]), guests_key(&other_received[1]));
    }

    #[tokio::test]
    async fn a_guests_token_the_node_refused_is_held_no_more() {
        let alices = a_key();
        let node = a_node_holding(&[holds("alice", &alices, OLD)]);
        // This node gives a guest the schema and wants a sign-in of it for
        // the question
        let (url, client, received) = a_chain_played_by(move |request| {
            let open = request.line == THE_SCHEMA && as_a_guest(request);
            if of_the_reading(request) && !open {
                sign_in_required()
            } else {
                node(request)
            }
        })
        .await;
        let a_reading_that_stops = [
            "auth-sig.node.test: GET /pql-schema, as nobody",
            "transact.node.test: POST /guest-login, as nobody",
            "auth-sig.node.test: GET /pql-schema, as a guest",
            "auth-sig.node.test: POST /pql, as a guest",
        ];
        let mut seen = 0;
        // The reading stops at the question. The reading after it does not
        // begin as the guest that was refused: it asks as whoever the
        // client is, and makes its own guest login.
        for reading in ["the first", "the next"] {
            let stopped = read_hashes(&url, &client, &alices).await.unwrap_err();
            assert!(format!("{stopped:?}").contains(KEYS_NOT_READ), "{reading}");
            assert_eq!(
                asked_since(&mut seen, &received),
                a_reading_that_stops,
                "{reading}"
            );
        }
    }
}
