use crate::{
    check_inclusion_proof, get_block_num, inclusion_proof_block, next_sequence,
    services::{packages, transact},
    transaction_id, AccountNumber, Action, ActionFormatter, BlockTime, Checksum256, InclusionProof,
    SchemaFetcher, ServiceSchema, SignedTransaction, Tapos, TimePointSec, Transaction,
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
        return Err(anyhow::Error::new(Error::Message {
            message: refusal_words(&response.text().await?),
        }));
    }
    Ok(response.text().await?)
}

/// What to say of a request the node answered 401: what it said, and, when
/// that is the refusal of a node that answers only someone it knows
/// (`{"error":"sign-in required"}`), how this tool says who it is.
async fn unauthorized(response: reqwest::Response) -> anyhow::Error {
    let url = response.url().clone();
    let body = response.text().await.unwrap_or_default();
    let message = unauthorized_words(url.as_str(), &body);
    anyhow::Error::new(Error::Message { message })
}

/// What to say of a request the node refused (a 4xx): the address, the
/// status, and the node's own reason when it gave one.
async fn refused(response: reqwest::Response) -> anyhow::Error {
    let url = response.url().clone();
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    let message = refused_words(url.as_str(), &status.to_string(), &body);
    anyhow::Error::new(Error::Message { message })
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

fn unauthorized_words(url: &str, body: &str) -> String {
    let sign_in = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_owned))
        .is_some_and(|e| e == "sign-in required");
    if sign_in {
        format!(
            "{url}: 401 Unauthorized: sign-in required\n\
             This node answers only someone it knows. Sign in with \
             `psibase login <ACCOUNT> --sign <KEY>` and give what it prints \
             as --token, or in PSIBASE_TOKEN."
        )
    } else {
        format!("{url}: 401 Unauthorized: {}", refusal_words(body))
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
        return Err(anyhow::Error::new(Error::Message {
            message: refusal_words(&response.text().await?),
        }));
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

/// The head block of a node, as a signer needs it: the block a
/// transaction names as its reference, and the block's time, which a
/// transaction's expiration (hash mode) or sequence (sequenced mode) is
/// counted from (gofractally/psibase#2512). Read with
/// [`get_tapos_for_head`], just before signing, from the node the
/// transaction is then sent to.
///
/// The time is the CHAIN'S, not this computer's clock: Transact accepts an
/// expiration at most [`Tapos::HASH_WINDOW_SECONDS`] after the time of the
/// block that takes the transaction, so a clock that is a few seconds off,
/// or a chain whose blocks are behind the clock, would otherwise be
/// refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeadTapos {
    pub block_num: u32,
    /// The block's time, in whole seconds (rounded down).
    pub time: TimePointSec,
    pub ref_block_suffix: u32,
    pub ref_block_index: u8,
}

impl HeadTapos {
    /// From a block's number, id and time.
    pub fn of_block(block_num: u32, id: &Checksum256, time: BlockTime) -> Self {
        let mut suffix = [0; 4];
        suffix.copy_from_slice(&id[28..]);
        HeadTapos {
            block_num,
            time: crate::seconds_of(time),
            ref_block_suffix: u32::from_le_bytes(suffix),
            ref_block_index: (block_num & 0x7f) as u8,
        }
    }

    /// The header of a HASH-MODE transaction signed now ([`Tapos::hash`]):
    /// it expires [`Tapos::HASH_SIGN_AHEAD_SECONDS`] after this head's
    /// time. The default for software that signs and sends at once.
    pub fn hash_tapos(&self) -> Tapos {
        Tapos::hash(self.time, self.ref_block_index, self.ref_block_suffix)
    }

    /// [`hash_tapos`](Self::hash_tapos) with a shorter life: `seconds`
    /// after this head's time, as [`parse_hash_lifetime`] accepts them.
    pub fn hash_tapos_expiring(&self, seconds: i64) -> Tapos {
        Tapos {
            expiration: self.time + crate::Seconds::from_ticks(seconds),
            ..self.hash_tapos()
        }
    }

    /// The header of a SEQUENCED transaction of `account` (the sender of
    /// its first action) signed now ([`Tapos::sequenced`]). The sequence
    /// is this head's time in seconds, or one above the last this process
    /// signed for the account, whichever is higher ([`next_sequence`]): a
    /// burst from one process does not collide. For a key that a person or
    /// a device confirms.
    pub fn sequenced_tapos(&self, account: AccountNumber) -> Tapos {
        Tapos::sequenced(
            next_sequence(account, self.time),
            self.ref_block_index,
            self.ref_block_suffix,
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
    /// action's sender's.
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

/// What `/common/tapos/head` answers: the head block's reference, number
/// and time, all four of one block.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HeadReply {
    ref_block_index: u8,
    ref_block_suffix: u32,
    block_num: Option<u32>,
    time: Option<BlockTime>,
}

/// The head a reply of `/common/tapos/head` gives, or why it gives none.
/// There is no other source: a node that does not give the head's time
/// there is an error, not a reason to use this computer's clock.
fn head_of_reply(status: u16, body: &str) -> Result<HeadTapos, anyhow::Error> {
    const NO_TIME: &str = "the node's /common/tapos/head does not give the head's time";
    if status != 200 {
        anyhow::bail!("{NO_TIME} (HTTP {status}: {})", refusal_words(body.trim()));
    }
    let reply: HeadReply = serde_json::from_str(body)
        .map_err(|e| anyhow::anyhow!("{NO_TIME} ({e}): {}", body.trim()))?;
    let (Some(block_num), Some(time)) = (reply.block_num, reply.time) else {
        anyhow::bail!(
            "{NO_TIME} (no `time` or no `blockNum` in its reply): {}",
            body.trim()
        );
    };
    Ok(HeadTapos {
        block_num,
        time: crate::seconds_of(time),
        ref_block_suffix: reply.ref_block_suffix,
        ref_block_index: reply.ref_block_index,
    })
}

/// Reads the node's head block: its reference for a transaction and its
/// time, from one answer (`/common/tapos/head`), so they are of the same
/// block.
pub async fn get_tapos_for_head(
    base_url: &Url,
    client: reqwest::Client,
) -> Result<HeadTapos, anyhow::Error> {
    let response = client
        .get(base_url.join("common/tapos/head")?)
        .send()
        .await
        .context("Failed to get tapos for head block")?;
    let status = response.status().as_u16();
    let body = response
        .text()
        .await
        .context("Failed to get tapos for head block")?;
    head_of_reply(status, &body).context("Failed to get tapos for head block")
}

/// Hash-mode tapos from this node's head: what an online tool signs with
/// unless it is asked for the sequenced mode.
pub async fn get_hash_tapos(
    base_url: &Url,
    client: reqwest::Client,
) -> Result<Tapos, anyhow::Error> {
    Ok(get_tapos_for_head(base_url, client).await?.hash_tapos())
}

/// Sequenced tapos of `account` from this node's head, with this process's
/// memory of the last sequence it signed for the account.
pub async fn get_sequenced_tapos(
    base_url: &Url,
    client: reqwest::Client,
    account: AccountNumber,
) -> Result<Tapos, anyhow::Error> {
    Ok(get_tapos_for_head(base_url, client)
        .await?
        .sequenced_tapos(account))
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

/// Reads the node's head, has `make` build and sign a transaction for it,
/// and pushes it to the same node, waiting until it is final
/// ([`push_transaction`]) or, with `optimistic`, in a block. Signs again
/// once if the node says the expiration is outside its window
/// ([`with_one_resign`]).
///
/// What an online tool uses: nothing is signed before the moment it is
/// sent, so a hash-mode transaction's few seconds are not spent waiting.
pub async fn push_at_head<'a, F, M>(
    base_url: &Url,
    client: &reqwest::Client,
    make: M,
    optimistic: bool,
    fmt: TraceFormat,
    console: bool,
    progress: Option<&ProgressBar>,
    afmt: &ActionFormatter<'a, F>,
) -> Result<(), anyhow::Error>
where
    F: SchemaFetcher + 'a,
    M: Fn(&HeadTapos) -> Result<SignedTransaction, anyhow::Error>,
{
    let make = &make;
    with_one_resign(move || async move {
        let head = get_tapos_for_head(base_url, client.clone()).await?;
        let packed = psio::to_pssz(&make(&head)?);
        let wait_for = if optimistic {
            PUSH_LEVEL_BLOCK
        } else {
            PUSH_LEVEL_FINAL
        };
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
        .await
        .context("Failed to push transaction")
    })
    .await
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

/// The answer to a refused push (doc/consensus/host-api.md, section 16):
/// the body of a status 500, and `PushReply::refusal`. Every member is
/// text, as the reply's own are.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, Serialize, Deserialize)]
pub struct PushRefusal {
    /// `"service"` or `"node"`.
    pub cause: String,
    pub error: PushRefusalError,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PushRefusalError {
    /// The transaction id, 64 lower-case hex digits.
    pub trx_id: String,
    /// The top-level action that failed; none of the three when the
    /// failure is outside an action.
    #[serde(default)]
    pub action_index: Option<u32>,
    #[serde(default)]
    pub service: Option<String>,
    #[serde(default)]
    pub method: Option<String>,
    /// Lower-case hex: a service's bytes as they are, or the node's cause
    /// code as a u32, low byte first.
    pub bytes: String,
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
    let Ok(block_id) = psio::from_hex_array::<32>(&block.id) else {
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
    let Some(trace) = reply.trace.clone() else {
        // (`expired`, or a trace too large to be sent)
        return if failed {
            Err(Error::ExecutionFailed { message: why() })?
        } else {
            Ok(())
        };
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
    fmt.error_for_trace(trace, progress, afmt).await?;
    if failed && !traced_error {
        Err(Error::ExecutionFailed { message: why() })?;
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

    fn head_reply(text: &str) -> Result<HeadTapos, anyhow::Error> {
        head_of_reply(200, text)
    }

    const HEAD: &str = r#"{"refBlockIndex":3,"refBlockSuffix":1161044754,"blockNum":387,"time":"2027-01-15T08:00:00Z"}"#;

    #[test]
    fn the_head_is_read_from_one_answer() {
        let head = head_reply(HEAD).unwrap();
        let time: TimePointSec = "2027-01-15T08:00:00Z".parse().unwrap();
        assert_eq!(
            head,
            HeadTapos {
                block_num: 387,
                // a block's time is whole seconds
                time,
                ref_block_suffix: 1161044754,
                ref_block_index: 3,
            }
        );
        // The same block, from its number, id and time
        let mut id = [0u8; 32];
        id[28..].copy_from_slice(&1161044754u32.to_le_bytes());
        assert_eq!(
            HeadTapos::of_block(387, &id, "2027-01-15T08:00:00Z".parse().unwrap()),
            head
        );
    }

    #[test]
    fn a_node_that_does_not_give_the_heads_time_is_an_error() {
        let says = |result: Result<HeadTapos, anyhow::Error>| {
            let message = result.unwrap_err().to_string();
            assert!(
                message.contains("the node's /common/tapos/head does not give the head's time"),
                "{message}"
            );
            message
        };
        // Before the first block: 404 with a plain text
        assert!(says(head_of_reply(404, "The chain has no block yet\n"))
            .contains("HTTP 404: The chain has no block yet"));
        // A node whose services are older: the reference only
        says(head_reply(r#"{"refBlockIndex":3,"refBlockSuffix":7}"#));
        says(head_reply(
            r#"{"refBlockIndex":3,"refBlockSuffix":7,"blockNum":387}"#,
        ));
        says(head_reply(
            r#"{"refBlockIndex":3,"refBlockSuffix":7,"time":"2027-01-15T08:00:00Z"}"#,
        ));
        // Not the reply at all
        says(head_reply("<html>502</html>"));
        says(head_reply(&HEAD.replace("2027-01-15T08:00:00Z", "soon")));
        says(head_of_reply(500, "service unavailable"));
        // A failed run of the service: the refusal's words, not the object
        let refused = r#"{"cause":"node","error":{"trxId":"","actionIndex":null,"service":null,"method":null,"bytes":"0a000000"},"text":"unknown service account: db"}"#;
        assert!(
            says(head_of_reply(500, refused)).ends_with("(HTTP 500: unknown service account: db)")
        );
        assert_eq!(refusal_words(refused), "unknown service account: db");
        assert_eq!(refusal_words("plain words"), "plain words");
    }

    #[test]
    fn hash_tapos_expires_eight_seconds_after_the_heads_time() {
        let head = head_reply(HEAD).unwrap();
        let tapos = head.hash_tapos();
        assert_eq!(tapos.expiration, head.time + crate::Seconds::from_ticks(8));
        assert_eq!(
            tapos.expiration.ticks() - head.time.ticks(),
            Tapos::HASH_SIGN_AHEAD_SECONDS
        );
        assert_eq!(tapos.flags, 0);
        assert_eq!(
            (tapos.refBlockIndex, tapos.refBlockSuffix),
            (head.ref_block_index, head.ref_block_suffix)
        );
        // This computer's clock has no part in it: a head of long ago
        // gives an expiration of long ago.
        let old = HeadTapos {
            time: TimePointSec::from_ticks(1_000),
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
        let head = head_reply(HEAD).unwrap();
        let account = AccountNumber::from_str("seqrpc").unwrap();
        let other = AccountNumber::from_str("seqrpcb").unwrap();
        let s0 = head.time.ticks();
        let burst: Vec<Tapos> = (0..4).map(|_| head.sequenced_tapos(account)).collect();
        for (i, tapos) in burst.iter().enumerate() {
            assert_eq!(tapos.flags, Tapos::SEQUENCED_FLAG);
            assert_eq!(
                tapos.replay_protection(),
                crate::ReplayProtection::Sequenced {
                    sequence: s0 + i as i64
                }
            );
            assert_eq!(
                (tapos.refBlockIndex, tapos.refBlockSuffix),
                (head.ref_block_index, head.ref_block_suffix)
            );
            assert!(tapos.refBlockIndex < 0x80, "the short reference form");
        }
        // Another account is not moved by it
        assert_eq!(other_sequence(&head, other), s0);
        // A later head, behind what was signed: one above the last
        let later = HeadTapos {
            time: head.time + crate::Seconds::from_ticks(2),
            ..head
        };
        assert_eq!(other_sequence(&later, account), s0 + 4);
        // A head past it: the head's time
        let much_later = HeadTapos {
            time: head.time + crate::Seconds::from_ticks(60),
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

    fn other_sequence(head: &HeadTapos, account: AccountNumber) -> i64 {
        head.sequenced_tapos(account).expiration.ticks()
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
        let head = head_reply(HEAD).unwrap();
        assert_eq!(head.hash_tapos_expiring(8), head.hash_tapos());
        let short = head.hash_tapos_expiring(3);
        assert_eq!(short.expiration, head.time + crate::Seconds::from_ticks(3));
        assert_eq!(
            (short.flags, short.refBlockIndex, short.refBlockSuffix),
            (0, head.ref_block_index, head.ref_block_suffix)
        );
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
            "transaction references non-existing block",
            "Login expired",
            "",
        ] {
            assert!(!outside_hash_window(other), "{other}");
        }
    }
}
