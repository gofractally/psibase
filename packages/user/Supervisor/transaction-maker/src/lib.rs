//! `transaction-maker.wasm`: the `psibase` library's maker of transactions
//! for a host that is not Rust (a browser's supervisor). The rules are the
//! library's, the same code `psicl` links: the header for a head, the
//! budget its claims state, the id, the 32 bytes a key signs, the record
//! that is pushed, the next sequence of an account, and the reader of the
//! node's answer to a push. Nothing here holds a key or sees a signature
//! made: the host hands the 32 bytes to the vault and brings the proof back.
//!
//! What a transaction is made of crosses as PACKED RECORDS, the chain's own
//! where the chain has one: an action is [`psibase::Action`] (three numbers
//! and its bytes), a claim is [`psibase::Claim`]. No number is written as
//! text and no bytes as hex.
//!
//! ```text
//! to_sign   ToSign { head, actions, claims, sequenced }  ->  MadeOrNot
//!     head        the body of the node's answer to GET /common/tapos/head, as it came
//!     actions     the chain's actions
//!     claims      the chain's claims: complete, in the order their proofs are given
//!     sequenced   { kept }: a sequenced transaction of the first sender, `kept` the last
//!                 sequence this host signed for that account (none: none);
//!                 none: a hash-mode transaction
//!     Made { packed, id, signed_hash, sequence }, or the words why nothing was made
//!     packed      the packed transaction;  id: its SHA-256
//!     signed_hash what a key signs: handed to a signer as it is
//!     sequence    the sequence the header holds (none in hash mode): what the host remembers
//! signed    ToPush { packed, proofs }  ->  SignedOrNot
//!     the packed signed transaction as it is pushed: one proof for each claim, in order
//! ```
//!
//! What is asked is read STRICTLY: bytes that are not exactly one such
//! record in its one packed form make nothing.
//!
//! The node's answer to a push is JSON, so its reader is asked by name with
//! JSON ([`call`]) and answers `{"ok": ...}` or `{"error": "<why, in
//! words>"}`; bytes in that answer are lower-case hex.
//!
//! ```text
//! answered  { status, body }    ->  { applied, words, step, refusal, sequenceLast }
//!     the node's answer to a push that waits for its block (`wait_for=block`)
//!     applied       it is in a block
//!     words         otherwise: why not, for a person
//!     step          which action failed, where the node said (`action 2 (tokens::credit)`)
//!     refusal       the node's refusal, where the answer is one:
//!                   { cause, trxId, actionIndex, service, method, bytes, text }
//!     sequenceLast  set where the refusal is of the transaction's sequence: the account's
//!                   last sequence as the node's words name it (0: they name none)
//! ```

use psibase::refusal::{Cause, Refusal};
use psibase::{Action, Checksum256, Claim, SignFor, SigningHead, Tapos, Transaction};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[cfg(target_arch = "wasm32")]
mod wasm;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A sequenced transaction of the first sender. `kept`: the last sequence
/// this host signed for that account; None: it signed none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct Sequenced {
    pub kept: Option<u32>,
}

/// What [`to_sign`] is asked.
#[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack)]
pub struct ToSign {
    /// The body of the node's answer to GET /common/tapos/head, as it came.
    pub head: Vec<u8>,
    pub actions: Vec<Action>,
    /// Complete, in the order their proofs are given.
    pub claims: Vec<Claim>,
    /// None: a hash-mode transaction.
    pub sequenced: Option<Sequenced>,
}

/// A transaction as it is signed.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct Made {
    /// The packed transaction: what is sent, and what the id is of.
    pub packed: Vec<u8>,
    pub id: Checksum256,
    /// What a key signs: handed to a signer as it is.
    pub signed_hash: Checksum256,
    /// The sequence the header holds; None in hash mode.
    pub sequence: Option<u32>,
}

/// [`to_sign`]'s answer as it crosses: the transaction, or why none was
/// made, in words.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub enum MadeOrNot {
    Made(Made),
    Refused(String),
}

/// What [`signed`] is asked: a packed transaction and one proof for each of
/// its claims, in the claims' order.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct ToPush {
    pub packed: Vec<u8>,
    pub proofs: Vec<Vec<u8>>,
}

/// [`signed`]'s answer as it crosses: the record that is pushed, or why
/// there is none, in words.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub enum SignedOrNot {
    Signed(Vec<u8>),
    Refused(String),
}

/// Exactly one packed `T`: bytes that read as one and pack again to
/// themselves. A second way of writing a record is refused, so that what is
/// signed was never read two ways.
fn exactly<T>(bytes: &[u8]) -> Result<T, String>
where
    T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>,
{
    let cannot = "the transaction maker cannot read what it was asked";
    let value = psio::from_pssz::<T>(bytes).map_err(|why| format!("{cannot}: {why}"))?;
    if psio::to_pssz(&value) != bytes {
        return Err(format!("{cannot}: it is not in the one packed form"));
    }
    Ok(value)
}

/// The transaction of exactly these actions and claims, as it is signed for
/// the head: a sequenced transaction's sequence is the library's next one
/// after `kept` ([`Tapos::sequence_after_kept`]); the budget, the id and
/// what the key signs are [`psibase::to_sign`]'s.
pub fn to_sign(asked: ToSign) -> Result<Made, String> {
    let head = SigningHead::of_packed(&asked.head)
        .map_err(|why| format!("the node's answer is no head to sign for: {why}"))?;
    let sequence = asked
        .sequenced
        .map(|sequenced| Tapos::sequence_after_kept(head.headTime.ticks(), sequenced.kept));
    let tapos = match sequence {
        Some(sequence) => Tapos::sequenced(sequence, head.refBlockIndex),
        None => head.hash_tapos(),
    };
    let transaction = Transaction {
        tapos,
        actions: asked.actions,
        claims: asked.claims,
    };
    let made =
        psibase::to_sign(transaction, &SignFor::block(&head)).map_err(|why| why.to_string())?;
    Ok(Made {
        packed: made.packed,
        id: made.id,
        signed_hash: made.signed_hash,
        sequence,
    })
}

/// The record that is pushed ([`psibase::signed_transaction`]).
pub fn signed(asked: ToPush) -> Vec<u8> {
    psibase::signed_transaction(asked.packed, asked.proofs)
}

/// [`to_sign`] as it crosses: one packed [`ToSign`] in, one packed
/// [`MadeOrNot`] out.
pub fn to_sign_packed(asked: &[u8]) -> Vec<u8> {
    psio::to_pssz(&match exactly::<ToSign>(asked).and_then(to_sign) {
        Ok(made) => MadeOrNot::Made(made),
        Err(words) => MadeOrNot::Refused(words),
    })
}

/// [`signed`] as it crosses: one packed [`ToPush`] in, one packed
/// [`SignedOrNot`] out.
pub fn signed_packed(asked: &[u8]) -> Vec<u8> {
    psio::to_pssz(&match exactly::<ToPush>(asked) {
        Ok(asked) => SignedOrNot::Signed(signed(asked)),
        Err(words) => SignedOrNot::Refused(words),
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnswerAsked {
    pub status: u16,
    pub body: String,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefusalSaid {
    pub cause: &'static str,
    pub trx_id: String,
    pub action_index: Option<u32>,
    pub service: Option<String>,
    pub method: Option<String>,
    pub bytes: String,
    pub text: String,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Judged {
    pub applied: bool,
    pub words: Option<String>,
    pub step: Option<String>,
    pub refusal: Option<RefusalSaid>,
    pub sequence_last: Option<u32>,
}

/// The reply to a push (PUSH-LEVELS.md beside the transact service): what
/// is read of it here.
#[derive(Deserialize)]
struct PushReply {
    level: String,
    outcome: String,
    #[serde(default)]
    trace: Option<psibase::TransactionTrace>,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    refusal: Option<Value>,
}

fn refused(refusal: Refusal) -> Judged {
    Judged {
        applied: false,
        words: Some(refusal.words()),
        step: refusal.step(),
        sequence_last: psibase::refused_sequence_last(&refusal.text),
        refusal: Some(RefusalSaid {
            cause: match refusal.cause {
                Cause::Service => "service",
                Cause::Node => "node",
            },
            trx_id: hex(&refusal.trx_id),
            action_index: refusal.action_index,
            service: refusal.service,
            method: refusal.method,
            bytes: hex(&refusal.bytes),
            text: refusal.text,
        }),
    }
}

fn not_applied(words: String) -> Judged {
    Judged {
        sequence_last: psibase::refused_sequence_last(&words),
        words: Some(words),
        ..Judged::default()
    }
}

/// What the node's answer to a push that waits for its block says of the
/// transaction. A refusal, as the body of a status 500 or as `refusal` of
/// a reply, is read by the library's one reader
/// ([`psibase::refusal::Refusal`]); which refusals are of the sequence, by
/// [`psibase::refused_sequence_last`].
// KEPT IN STEP with the Transact admin plugin's `finish`
// (packages/system/Transact/plugin/admin/src/lib.rs and `PushReply::failure`
// in its helpers.rs), which reads the same answers for a page that has only
// an old plugin: the same cases, the same words.
pub fn answered(asked: AnswerAsked) -> Result<Judged, String> {
    let unread =
        |why| format!("The node refused the transaction, and its answer could not be read: {why}");
    if asked.status == 500 {
        return Ok(refused(Refusal::read(&asked.body).map_err(unread)?));
    }
    if asked.status != 200 {
        return Err(format!(
            "The node answered the transaction with status {}: {}",
            asked.status,
            psibase::refusal::failed_words(asked.status, &asked.body)
        ));
    }
    let mut reply = serde_json::from_str::<PushReply>(&asked.body)
        .map_err(|e| format!("The reply to the transaction could not be read: {e}"))?;
    if let Some(answer) = reply.refusal.take() {
        return Ok(refused(Refusal::of_value(answer).map_err(unread)?));
    }
    if reply.outcome == "ok" {
        return Ok(match reply.level.as_str() {
            "block" | "final" => Judged {
                applied: true,
                ..Judged::default()
            },
            level => not_applied(format!(
                "The node answered at the level `{level}`: the transaction is not known to be in a block."
            )),
        });
    }
    Ok(not_applied(
        reply
            .error
            .or_else(|| reply.trace.as_ref().and_then(|trace| trace.error_text()))
            .unwrap_or_else(|| match reply.outcome.as_str() {
                "expired" => "The transaction expired before it was in a block.".to_string(),
                outcome => format!("The transaction was not applied ({outcome})."),
            }),
    ))
}

fn answer<A: DeserializeOwned, R: Serialize>(
    json: &str,
    function: impl FnOnce(A) -> Result<R, String>,
) -> Result<Value, String> {
    let asked = serde_json::from_str::<A>(json)
        .map_err(|e| format!("the transaction maker cannot read what it was asked: {e}"))?;
    serde_json::to_value(function(asked)?).map_err(|e| e.to_string())
}

/// The function `name` that is asked with JSON (`answered`) with the JSON
/// `asked`. What makes a transaction is not asked this way.
pub fn call(name: &str, asked: &str) -> String {
    let done = match name {
        "answered" => answer(asked, answered),
        other => Err(format!("the transaction maker has no function `{other}`")),
    };
    match done {
        Ok(value) => serde_json::json!({ "ok": value }),
        Err(words) => serde_json::json!({ "error": words }),
    }
    .to_string()
}
