use crate::bindings::accounts::query::api::get_account;
use crate::bindings::host::accounts::api::get_current_user;
use crate::bindings::host::crypto::keyvault as HostCrypto;
use crate::bindings::host::http::api as Server;
use crate::bindings::host::types::types::{self as HostTypes, BodyTypes, Claim, PluginRef};
use crate::bindings::transact::admin::hook_handlers::*;
use crate::bindings::transact::plugin::types::Proof;
use crate::errors::ErrorType::*;
use crate::open_tx_table::OpenTx;
use crate::packed_claim;
use crate::replay;
use crate::types::Head;
use crate::user_auth::{self, Asks};

use psibase::{SignedTransaction, Transaction};
use serde::Serialize;

fn sign_with_claim(claim: &psibase::Claim, tx_hash: &[u8]) -> Result<Vec<u8>, HostTypes::Error> {
    HostCrypto::sign(tx_hash, &claim.rawData)
}

/// THE CLAIMS OF A TRANSACTION, in the order of their proofs (`get_proofs`,
/// then the evidence's): the signed-in user's, where its auth plugin gave
/// one; those added with `add-signature`; those of the evidence.
///
/// The user's comes from the auth plugin as the plugins' record, with the
/// hash of the code that checks it, and is packed here with that hash as
/// it came (`packed_claim::of`). Where its checker is no whole hash there
/// are no claims at all, and the reason: no transaction is made without
/// it. The others were packed when they were added and leave as they were
/// kept: nothing here makes a claim's checker, or reads one as an account.
pub fn transaction_claims(
    user: Option<Claim>,
    extra: &[psibase::Claim],
    evidence: &[(psibase::Claim, Vec<u8>)],
) -> Result<Vec<psibase::Claim>, String> {
    let mut claims = Vec::new();
    if let Some(claim) = user {
        claims.push(packed_claim::of(claim)?);
    }
    claims.extend(extra.iter().cloned());
    claims.extend(evidence.iter().map(|(claim, _)| claim.clone()));
    Ok(claims)
}

/// The asks of `user_auth`, as this plugin makes them: `accounts` for the
/// auth service, and that service's plugin's hooks.
struct Chain;

impl Asks for Chain {
    type Claim = Claim;
    type Proof = Proof;
    type Error = HostTypes::Error;

    fn auth_service(&mut self, user: &str) -> Result<String, HostTypes::Error> {
        Ok(get_account(&user.to_string())?.unwrap().auth_service)
    }

    fn claim(&mut self, auth_service: &str, user: &str) -> Result<Option<Claim>, HostTypes::Error> {
        let plugin_ref = PluginRef::new(auth_service, "plugin", "transact-hook-user-auth");
        on_user_auth_claim(plugin_ref, user)
    }

    fn proof(
        &mut self,
        auth_service: &str,
        user: &str,
        tx_hash: &[u8; 32],
        claim: Option<&Claim>,
    ) -> Result<Option<Proof>, HostTypes::Error> {
        let plugin_ref = PluginRef::new(auth_service, "plugin", "transact-hook-user-auth");
        on_user_auth_proof(plugin_ref, user, tx_hash, claim)
    }
}

/// Who signs for the signed-in user of one transaction (see `user_auth`).
pub type UserAuth = user_auth::UserAuth<Claim>;

/// The proofs of the user's claim and of the extra ones, over `signed_hash`:
/// what a key signs for the transaction and the block its header names
/// (`Head::proof_input`), which is what the auth plugins and the host's key
/// are handed. Not the transaction's id.
pub fn get_proofs(
    signed_hash: &[u8; 32],
    extra_claims: &[psibase::Claim],
    user_auth: Option<&UserAuth>,
) -> Result<Vec<Vec<u8>>, HostTypes::Error> {
    // User auth claims come from hook-user-auth. Extra signatures added via
    // add-signature (e.g. invite credentials) are appended after.
    let mut proofs = vec![];

    if let Some(auth) = user_auth {
        if let Some(proof) = auth.proof(&mut Chain, signed_hash)? {
            proofs.push(proof.signature);
        }
    }

    for claim in extra_claims {
        proofs.push(sign_with_claim(claim, signed_hash)?);
    }

    Ok(proofs)
}

#[derive(Serialize)]
struct SimpleAction {
    sender: String,
    service: String,
    method: String,
}

impl From<psibase::Action> for SimpleAction {
    fn from(action: psibase::Action) -> Self {
        SimpleAction {
            sender: action.sender.to_string(),
            service: action.service.to_string(),
            method: action.method.to_string(),
        }
    }
}

/// What is written to the log of a transaction that is published: its
/// actions by name, and HOW MANY claims it carries. A claim names code by
/// its id, which is not an account: it is not written here as a name.
#[derive(Serialize)]
struct SimpleTx {
    actions: Vec<SimpleAction>,
    claims: usize,
}

impl From<Transaction> for SimpleTx {
    fn from(tx: Transaction) -> Self {
        SimpleTx {
            actions: tx.actions.into_iter().map(Into::into).collect(),
            claims: tx.claims.len(),
        }
    }
}

pub fn take_open_actions() -> Result<Vec<psibase::Action>, HostTypes::Error> {
    if OpenTx::latch_is_active() {
        OpenTx::check_connection(get_current_user()).map_err(ConnectionChanged)?;
        if OpenTx::flush_latch(OpenTx::connection_user().as_deref()).is_err() {
            return Err(NotLoggedIn("flush_propose_latch").into());
        }
    }
    OpenTx::clear_sender_hook();
    Ok(OpenTx::take_actions())
}

/// The transaction of `actions`, with its header.
///
/// ITS MODE OF REPLAY PROTECTION (gofractally/psibase#2512) is decided
/// here and nowhere else (`replay::sequenced_account`): SEQUENCED when its first
/// action is sent by the account this browser is signed in as, HASH when a
/// plugin set another sender. No caller asks for a mode. Either way the
/// header is counted from the HEAD BLOCK'S time, read with the block it
/// names and the pair of its budget in one answer (`Head::read`, asked
/// here and nowhere else); this computer's clock is not read.
///
/// Returns the sequence it was signed with, if it is sequenced, and the
/// account the sequence is of; and the head it was made for, which its
/// proofs are for too (`Head::proof_input`).
pub fn make_transaction(
    actions: Vec<psibase::Action>,
) -> Result<
    (
        Transaction,
        Vec<psibase::Claim>,
        Vec<Vec<u8>>,
        Option<(String, u32)>,
        Option<UserAuth>,
        Head,
    ),
    HostTypes::Error,
> {
    let extra_claims = OpenTx::take_claims();
    let evidence = OpenTx::take_evidence();

    let signed_in = OpenTx::connection_user();
    let user_auth = signed_in
        .as_deref()
        .map(|user| UserAuth::of(&mut Chain, user).expect("Failed to retrieve user auth claim"));
    // (Before the head is asked for and a sequence is taken: where the
    // claim is refused nothing is signed and no sequence is remembered.)
    let claims = transaction_claims(
        user_auth.as_ref().and_then(|auth| auth.claim().cloned()),
        &extra_claims,
        &evidence,
    )
    .map_err(|why| TransactionError(format!("{why}: nothing was signed.")))?;
    let head = Head::read()?;
    let first_sender = actions[0].sender.to_string();
    // (The sequence's account by the name it signed in with, not the text
    // of the sender's number: for a hashed account those differ.)
    let account = replay::sequenced_account(&first_sender, signed_in.as_deref());
    // (The budget counts every claim gathered above. Where the chain's
    // limit does not cover them this is the end: no transaction, and no
    // sequence remembered.)
    let (tapos, sequence) = head.header(claims.len(), account)?;
    let sequence = account
        .zip(sequence)
        .map(|(account, sequence)| (account.to_string(), sequence));

    let t = Transaction {
        tapos,
        actions,
        claims,
    };

    let simple_tx: SimpleTx = t.clone().into();
    println!(
        "Publishing transaction ({}): \n{}",
        match &sequence {
            Some((account, sequence)) => format!("sequence {sequence} of {account}"),
            None => "not sequenced".to_string(),
        },
        serde_json::to_string_pretty(&simple_tx).unwrap()
    );

    Ok((
        t,
        extra_claims,
        evidence.into_iter().map(|(_, proof)| proof).collect(),
        sequence,
        user_auth,
        head,
    ))
}

pub trait Publish {
    fn publish(self) -> Result<BodyTypes, HostTypes::Error>;
}

/// Where a transaction is pushed: answered when a block containing it is
/// published, so that what the page reads next has it
/// (gofractally/psibase#2419).
pub const PUSH_AT_BLOCK: &str = "/push_transaction?wait_for=block";

/// The reply to a push (PUSH-LEVELS.md beside the transact service). Only
/// what this plugin reads of it.
#[derive(serde::Deserialize)]
pub struct PushReply {
    pub level: String,
    pub outcome: String,
    #[serde(default)]
    pub trace: Option<psibase::TransactionTrace>,
    #[serde(default)]
    pub error: Option<String>,
    /// A failed trial: the refusal, the same object a push answered with
    /// status 500 has as its body, as it came: read by the library's one
    /// reader (`psibase::refusal::Refusal::of_value`). Absent otherwise.
    #[serde(default)]
    pub refusal: Option<serde_json::Value>,
}

impl PushReply {
    /// None if the transaction is applied in a block; otherwise why it is
    /// not known to be, in plain words.
    pub fn failure(&self) -> Option<String> {
        if self.outcome == "ok" {
            return match self.level.as_str() {
                "block" | "final" => None,
                level => Some(format!(
                    "The node answered at the level `{level}`: the transaction is not known to be in a block."
                )),
            };
        }
        Some(
            self.error
                .clone()
                .or_else(|| self.trace.as_ref().and_then(|trace| trace.error_text()))
                .unwrap_or_else(|| match self.outcome.as_str() {
                    "expired" => "The transaction expired before it was in a block.".to_string(),
                    outcome => format!("The transaction was not applied ({outcome})."),
                }),
        )
    }
}

impl Publish for SignedTransaction {
    fn publish(self) -> Result<BodyTypes, HostTypes::Error> {
        Ok(Server::post(&HostTypes::PostRequest {
            endpoint: PUSH_AT_BLOCK.to_string(),
            body: HostTypes::BodyTypes::Bytes(psio::to_pssz(&self)),
        })?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signing_head::tests::{case, unhex, vectors};

    const TWO_CLAIMS: &str = "two actions, two claims";

    /// A claim as a plugin hands it in.
    fn handed(checker: &[u8], raw_data: &[u8]) -> Claim {
        Claim {
            checker: checker.to_vec(),
            raw_data: raw_data.to_vec(),
        }
    }

    /// A claim as it is kept for the open transaction: packed when it was
    /// added. `tag` is its data, to tell it from the others.
    fn kept(tag: u8) -> psibase::Claim {
        packed_claim::of(handed(&[0xc5; 32], &[tag])).unwrap()
    }

    /// The vectors' transaction with two claims.
    fn theirs() -> (Transaction, Vec<u8>) {
        let bytes = unhex(&case(&vectors(), "transactions", TWO_CLAIMS)["transaction"]);
        (psio::from_pssz::<Transaction>(&bytes).unwrap(), bytes)
    }

    /// THE FAULT: the claims in another order than their proofs (the
    /// evidence's before those of `add-signature`, the user's not first):
    /// every proof would be checked against another claim.
    #[test]
    fn the_claims_are_in_the_order_of_their_proofs() {
        let (extra, evidence) = ([kept(2), kept(3)], [(kept(4), vec![]), (kept(5), vec![])]);
        let tags_with = |user: Option<Claim>| {
            transaction_claims(user, &extra, &evidence).map(|claims| {
                claims
                    .iter()
                    .map(|claim| claim.rawData[0])
                    .collect::<Vec<_>>()
            })
        };
        assert_eq!(
            [tags_with(Some(handed(&[0xc5; 32], &[1]))), tags_with(None)],
            [Ok(vec![1, 2, 3, 4, 5]), Ok(vec![2, 3, 4, 5])]
        );
    }

    /// THE FAULT: an evidence's claim made again on its way into the
    /// transaction (its hash cut to the 8 bytes a claim named before, or
    /// read as a number and tidied as one), or left out: the claim would
    /// name other code than the hash it was handed in with.
    ///
    /// Held to `signed-transaction.json`, "two actions, two claims": the
    /// first claim as the user's auth plugin hands it in, the second as an
    /// evidence's was kept; the whole transaction must be the vector's
    /// bytes.
    #[test]
    fn an_evidences_claim_leaves_with_the_hash_it_was_kept_with() {
        let (theirs, bytes) = theirs();
        let [key, evidence] = &theirs.claims[..] else {
            panic!("the vector has two claims")
        };
        let claims = transaction_claims(
            Some(handed(&key.verifier[..], &key.rawData)),
            &[],
            &[(evidence.clone(), vec![1, 2, 3])],
        )
        .unwrap();
        let made = Transaction {
            claims,
            ..theirs.clone()
        };
        assert_eq!(psio::to_pssz(&made), bytes);
    }

    /// THE FAULT: the refusal of the user's claim passed over, and the
    /// transaction made with the other claims alone: nothing of the user's
    /// would sign it.
    #[test]
    fn a_users_claim_whose_checker_is_no_whole_hash_gives_no_claims_at_all() {
        assert_eq!(
            [8, 33].map(|length| transaction_claims(
                Some(handed(&vec![0xc5; length], &[1])),
                &[kept(2)],
                &[(kept(3), vec![])]
            )),
            [8, 33].map(|length| Err(packed_claim::not_a_hash(length)))
        );
    }

    /// THE FAULT: a failed trial's `refusal` read by a reader of this
    /// plugin's own, or not kept: who refused, which action and the bytes
    /// would be lost, or read otherwise than a status 500's body is.
    #[test]
    fn a_failed_trials_refusal_goes_to_the_librarys_reader_as_it_came() {
        use psibase::refusal::Refusal;
        let id = "ab".repeat(32);
        let object = format!(
            r#"{{"cause":"service","error":{{"trxId":"{id}","actionIndex":1,"service":"tokens","method":"transfer","bytes":"696e73756666696369656e742062616c616e6365"}},"text":"insufficient balance"}}"#
        );
        let reply: PushReply = serde_json::from_str(&format!(
            r#"{{"level":"none","outcome":"trial_failed","id":"{id}","error":"insufficient balance","refusal":{object}}}"#
        ))
        .unwrap();
        let read = Refusal::of_value(reply.refusal.unwrap()).unwrap();
        assert_eq!(read, Refusal::read(&object).unwrap());
        assert_eq!(
            (
                read.action_index,
                read.service.as_deref(),
                read.text.as_str()
            ),
            (Some(1), Some("tokens"), "insufficient balance")
        );
        // The trial passed: the member is absent, or null.
        for rest in ["", r#","refusal":null"#] {
            let reply: PushReply = serde_json::from_str(&format!(
                r#"{{"level":"block","outcome":"ok","id":"{id}"{rest}}}"#
            ))
            .unwrap();
            assert!(reply.refusal.is_none());
        }
    }

    /// THE FAULT: a claim's checker written to the log as an account's name
    /// (as it was before gofractally/psibase#3275, when the member was
    /// one): bytes of a hash printed as a name that nobody has.
    #[test]
    fn the_log_of_a_transaction_says_how_many_claims_it_has_and_names_none() {
        assert_eq!(
            serde_json::to_value(SimpleTx::from(theirs().0)).unwrap()["claims"],
            serde_json::json!(2)
        );
    }
}
