//! `transaction-maker.wasm`: the `psibase` library's maker of transactions
//! for a host that is not Rust (a browser's supervisor). The rules are the
//! library's, the same code `psicl` links: the header for a head, the
//! budget its claims state, the id, the 32 bytes a key signs, the record
//! that is pushed, the next sequence of an account, and the reader of the
//! node's answer to a push. Nothing here holds a key or sees a signature
//! made: the host hands the 32 bytes to the vault and brings the proof back.
//!
//! One function, [`call`], by name with JSON arguments and a JSON answer:
//! `{"ok": ...}` or `{"error": "<why, in words>"}`. Bytes are lower-case
//! hex; a number of 64 bits (an account, a method) is decimal text.
//!
//! ```text
//! toSign    { head, actions, claims, sequenced }  ->  { packed, id, signedHash, sequence }
//!     head       the body of the node's answer to GET /common/tapos/head, as it came
//!     actions    [{ sender, service, method, rawData }]
//!     claims     [{ verifier, rawData }]   complete, in the order their proofs are given
//!     sequenced  { kept }: a sequenced transaction of the first sender, `kept` the last
//!                sequence this host signed for that account (null: none);
//!                null: a hash-mode transaction
//!     packed     the packed transaction;  id: its SHA-256
//!     signedHash what a key signs: handed to a signer as it is
//!     sequence   the sequence the header holds (null in hash mode): what the host remembers
//! signed    { packed, proofs }  ->  { signed }
//!     the packed signed transaction as it is pushed: one proof for each claim, in order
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
use psibase::{
    AccountNumber, Action, Claim, MethodNumber, SignFor, SigningHead, Tapos, Transaction,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[cfg(target_arch = "wasm32")]
mod wasm;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(digits: &str, what: &str) -> Result<Vec<u8>, String> {
    let not_hex = || format!("{what} is not hex");
    if digits.len() % 2 != 0 || !digits.is_ascii() {
        return Err(not_hex());
    }
    (0..digits.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&digits[at..at + 2], 16).map_err(|_| not_hex()))
        .collect()
}

fn number(text: &str, what: &str) -> Result<u64, String> {
    text.parse()
        .map_err(|_| format!("{what} is not a number of 64 bits in decimal"))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ActionAsked {
    pub sender: String,
    pub service: String,
    pub method: String,
    pub raw_data: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClaimAsked {
    pub verifier: String,
    pub raw_data: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sequenced {
    pub kept: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToSignAsked {
    pub head: String,
    pub actions: Vec<ActionAsked>,
    pub claims: Vec<ClaimAsked>,
    pub sequenced: Option<Sequenced>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Made {
    pub packed: String,
    pub id: String,
    pub signed_hash: String,
    pub sequence: Option<u32>,
}

/// The transaction of exactly these actions and claims, as it is signed for
/// the head: a sequenced transaction's sequence is the library's next one
/// after `kept` ([`Tapos::sequence_after_kept`]); the budget, the id and
/// what the key signs are [`psibase::to_sign`]'s.
pub fn to_sign(asked: ToSignAsked) -> Result<Made, String> {
    let head = SigningHead::of_packed(&unhex(&asked.head, "the head")?)
        .map_err(|why| format!("the node's answer is no head to sign for: {why}"))?;
    let actions = asked
        .actions
        .iter()
        .map(|action| {
            Ok(Action {
                sender: AccountNumber::new(number(&action.sender, "an action's sender")?),
                service: AccountNumber::new(number(&action.service, "an action's service")?),
                method: MethodNumber::new(number(&action.method, "an action's method")?),
                rawData: unhex(&action.raw_data, "an action's data")?.into(),
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let claims = asked
        .claims
        .iter()
        .map(|claim| {
            Ok(Claim {
                verifier: unhex(&claim.verifier, "a claim's verifier")?
                    .try_into()
                    .map_err(|_| "a claim's verifier is not 32 bytes".to_string())?,
                rawData: unhex(&claim.raw_data, "a claim's data")?.into(),
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let sequence = asked
        .sequenced
        .map(|sequenced| Tapos::sequence_after_kept(head.headTime.ticks(), sequenced.kept));
    let tapos = match sequence {
        Some(sequence) => Tapos::sequenced(sequence, head.refBlockIndex),
        None => head.hash_tapos(),
    };
    let transaction = Transaction {
        tapos,
        actions,
        claims,
    };
    let made =
        psibase::to_sign(transaction, &SignFor::block(&head)).map_err(|why| why.to_string())?;
    Ok(Made {
        packed: hex(&made.packed),
        id: hex(&made.id),
        signed_hash: hex(&made.signed_hash),
        sequence,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignedAsked {
    pub packed: String,
    pub proofs: Vec<String>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Signed {
    pub signed: String,
}

/// The record that is pushed ([`psibase::signed_transaction`]).
pub fn signed(asked: SignedAsked) -> Result<Signed, String> {
    let proofs = asked
        .proofs
        .iter()
        .map(|proof| unhex(proof, "a proof"))
        .collect::<Result<Vec<_>, String>>()?;
    let packed = unhex(&asked.packed, "the packed transaction")?;
    Ok(Signed {
        signed: hex(&psibase::signed_transaction(packed, proofs)),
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

/// The function `name` of the list above with the JSON `asked`.
pub fn call(name: &str, asked: &str) -> String {
    let done = match name {
        "toSign" => answer(asked, to_sign),
        "signed" => answer(asked, signed),
        "answered" => answer(asked, answered),
        other => Err(format!("the transaction maker has no function `{other}`")),
    };
    match done {
        Ok(value) => serde_json::json!({ "ok": value }),
        Err(words) => serde_json::json!({ "error": words }),
    }
    .to_string()
}
