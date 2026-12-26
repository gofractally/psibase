use crate::bindings::accounts::query::api::get_account;
use crate::bindings::host::accounts::api::get_current_user;
use crate::bindings::host::crypto::keyvault as HostCrypto;
use crate::bindings::host::http::api as Server;
use crate::bindings::host::types::types::{self as HostTypes, BodyTypes, Claim, PluginRef};
use crate::bindings::transact::admin::hook_handlers::*;
use crate::bindings::transact::plugin::types::Proof;
use crate::errors::ErrorType::*;
use crate::open_tx_table::OpenTx;
use crate::replay;
use crate::types::Head;
use crate::user_auth::{self, Asks};

use psibase::{SignedTransaction, Transaction};
use serde::Serialize;

fn sign_with_claim(claim: &psibase::Claim, tx_hash: &[u8]) -> Result<Vec<u8>, HostTypes::Error> {
    HostCrypto::sign(tx_hash, &claim.rawData)
}

impl From<Claim> for psibase::Claim {
    fn from(claim: Claim) -> Self {
        psibase::Claim {
            service: claim.verify_service.parse().unwrap(),
            rawData: claim.raw_data.clone(),
        }
    }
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

#[derive(Serialize)]
struct SimpleClaim {
    service: String,
}

impl From<psibase::Claim> for SimpleClaim {
    fn from(claim: psibase::Claim) -> Self {
        SimpleClaim {
            service: claim.service.to_string(),
        }
    }
}

#[derive(Serialize)]
struct SimpleTx {
    actions: Vec<SimpleAction>,
    claims: Vec<SimpleClaim>,
}

impl From<Transaction> for SimpleTx {
    fn from(tx: Transaction) -> Self {
        SimpleTx {
            actions: tx.actions.into_iter().map(Into::into).collect(),
            claims: tx.claims.into_iter().map(Into::into).collect(),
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
    let mut claims = Vec::new();

    let signed_in = OpenTx::connection_user();
    let user_auth = signed_in
        .as_deref()
        .map(|user| UserAuth::of(&mut Chain, user).expect("Failed to retrieve user auth claim"));
    if let Some(claim) = user_auth.as_ref().and_then(|auth| auth.claim().cloned()) {
        claims.push(psibase::Claim::from(claim));
    }

    claims.extend(extra_claims.iter().cloned());

    claims.extend(evidence.iter().map(|(claim, _)| claim.clone()));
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
    /// status 500 has as its body (refusal.rs). Absent otherwise.
    #[serde(default)]
    pub refusal: Option<crate::refusal::Answer>,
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
