#![allow(non_snake_case)]

use psibase_plugin_workspace_hack as _;

#[allow(warnings)]
mod bindings;
use bindings::*;

mod errors;
use errors::ErrorType::*;
mod helpers;
use helpers::*;
#[path = "../../shared/open_tx_table.rs"]
mod open_tx_table;
use open_tx_table::OpenTx;
#[path = "../../shared/packed_claim.rs"]
mod packed_claim;
mod replay;
#[path = "../../shared/signing_head.rs"]
mod signing_head;
mod types;
#[path = "../../shared/user_auth.rs"]
mod user_auth;
use types::SequenceMemory;

use host::db::store as Store;
use host::types::types::{self as HostTypes, BodyTypes};

use exports::transact::admin::admin::{self as AdminTypes, Guest as Admin};

use crate::trust::*;

use psibase::refusal::{self, Refusal};
use psibase::SignedTransaction;
use serde_json::from_str;
use sha2::{Digest, Sha256};

psibase::define_trust! {
    descriptions {
        Low => "",
        Medium => "",
        High => "",
    }
    functions {
        None => [],
        Low => [],
        High => [],
        Max => [start_tx, finish_tx],
    }
}

struct TransactAdmin {}

impl Admin for TransactAdmin {
    fn start_tx() {
        assert_authorized_with_whitelist(FunctionName::start_tx, vec!["supervisor".into()])
            .unwrap();

        Store::clear_buffers();
        OpenTx::initialize_connection(host::accounts::api::get_current_user());
    }

    fn finish_tx() -> Result<(), AdminTypes::TxError> {
        finish().map_err(AdminTypes::TxError::from)
    }
}

/// The `code` of the host's error when a push was answered with status
/// 500: its `message` is then the answer's body, as the node sent it
/// (Supervisor plugin/plugin-host.ts, `REFUSED_PUSH`).
const REFUSED_PUSH: u32 = 500;

/// Why `finish-tx` failed: something on the way (a host call, a hook, this
/// plugin's own check), or the node's refusal of the transaction, as the
/// library's one reader gives it (`psibase::refusal`).
enum Failure {
    Other(HostTypes::Error),
    Refused(Refusal),
}

impl From<HostTypes::Error> for Failure {
    fn from(error: HostTypes::Error) -> Self {
        Failure::Other(error)
    }
}

impl From<errors::ErrorType<'_>> for Failure {
    fn from(error: errors::ErrorType<'_>) -> Self {
        Failure::Other(error.into())
    }
}

/// THE ONE TYPED ERROR OF A PUSH, as the supervisor is given it. A refusal:
/// `message` is what a person is shown (the service's own words) and
/// `refusal` has who refused, which action, and the bytes, as bytes.
/// Anything else: the error as it was, and no refusal.
impl From<Failure> for AdminTypes::TxError {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::Other(error) => AdminTypes::TxError {
                code: error.code,
                producer: error.producer,
                message: error.message,
                refusal: None,
            },
            Failure::Refused(refused) => {
                let (service, plugin) = psibase::component_name!().split_once(':').unwrap();
                AdminTypes::TxError {
                    code: REFUSED_PUSH,
                    producer: HostTypes::PluginId {
                        service: service.to_string(),
                        plugin: plugin.to_string(),
                    },
                    message: refused.words(),
                    refusal: Some(AdminTypes::Refusal {
                        cause: match refused.cause {
                            refusal::Cause::Service => AdminTypes::Cause::Service,
                            refusal::Cause::Node => AdminTypes::Cause::Node,
                        },
                        trx_id: refused.trx_id,
                        action_index: refused.action_index,
                        service: refused.service,
                        method: refused.method,
                        text: refused.text,
                        bytes: refused.bytes,
                    }),
                }
            }
        }
    }
}

/// `finish-tx`.
fn finish() -> Result<(), Failure> {
    {
        assert_authorized_with_whitelist(FunctionName::finish_tx, vec!["supervisor".into()])?;

        let actions = take_open_actions()?;

        if actions.is_empty() {
            Store::flush_transactional_data();
            return Ok(());
        }
        OpenTx::check_connection(host::accounts::api::get_current_user())
            .map_err(ConnectionChanged)?;

        // (No plugin is asked here to add a refill: the base has no
        // billing, and a network that bills keeps the payer's fuel up in
        // its own client plugin.)
        OpenTx::validate_connection(host::accounts::api::get_current_user())
            .map_err(ConnectionChanged)?;

        let (tx, extra_claims, evidence, sequence, user_auth, head) = make_transaction(actions)?;
        // THE ID is the hash of the packed transaction: what the sequence
        // memory and a refusal know it by. WHAT IS SIGNED is another hash,
        // of that id and the whole id of the block the header names
        // (gofractally/psibase#3275): the proofs are over that one.
        let packed = psio::to_pssz(&tx);
        let id: [u8; 32] = Sha256::digest(&packed).into();
        let mut proofs = get_proofs(
            &head.proof_input(&packed)?,
            &extra_claims,
            user_auth.as_ref(),
        )?;
        proofs.extend(evidence);

        let signed_tx = SignedTransaction {
            transaction: psio::pssz::Nested::new(&tx).unwrap(),
            proofs,
            subjectiveData: None,
        };
        if signed_tx.proofs.len() != tx.claims.len() {
            return Err(ClaimProofMismatch.into());
        }

        // TODO (idea): on_hook_pre_publish(signed_tx) -> bool
        // Could allow a user to inspect a final transaction rather than publish
        //   (Helpful for debugging, post-install scripts, offline msig, etc.)

        OpenTx::validate_connection(host::accounts::api::get_current_user())
            .map_err(ConnectionChanged)?;
        let scopes: Vec<transact::plugin::types::ActionScope> = tx
            .actions
            .iter()
            .map(|action| transact::plugin::types::ActionScope {
                sender: action.sender.to_string(),
                service: action.service.to_string(),
            })
            .collect();
        // Optional guards are registered by authenticated plugin principals in
        // this context only. No installed app dependency is
        // introduced for unrelated transactions. Guards run after proofs and
        // receive only the actual signed sender/service scopes.
        for service in OpenTx::begin_pre_publish() {
            transact::admin::hook_handlers::on_pre_publish(
                host::types::types::PluginRef::new(&service, "plugin", "transact-hook-pre-publish"),
                &scopes,
            )?;
            OpenTx::validate_connection(host::accounts::api::get_current_user())
                .map_err(ConnectionChanged)?;
        }
        OpenTx::validate_connection(host::accounts::api::get_current_user())
            .map_err(ConnectionChanged)?;
        // A SEQUENCED TRANSACTION LEAVES THIS BROWSER ONCE. Its id is
        // noted before it is sent; the same bytes are never sent again
        // (what is signed again has another sequence, so another id).
        let sent_before = sequence
            .as_ref()
            .map(|(account, sequence)| SequenceMemory::sending(account, *sequence, &id))
            .unwrap_or(false);
        // The reply to a push is a PushReply (PUSH-LEVELS.md beside the
        // transact service): `outcome` is "ok" when the level asked for,
        // `block`, was reached; anything else says why it was not.
        // What is done with a refusal, however it came.
        let refused = |refused: Refusal| match &sequence {
            Some((account, _)) if psibase::is_sequence_refusal(&refused.text) => {
                sequence_used(account, sent_before).into()
            }
            _ => Failure::Refused(refused),
        };
        let unread = |why: String| {
            TransactionError(format!(
                "The node refused the transaction, and its answer could not be read: {why}"
            ))
        };
        let failure = match signed_tx.publish() {
            // REFUSED WITH NOTHING KEPT is the node's status 500, which
            // the host hands over as an error with the code `REFUSED_PUSH`
            // and the node's answer as its message: who refused, which
            // action, the bytes, the words; or, of a refusal inside the
            // push request itself, the words alone (`psibase::refusal`).
            Err(e) if e.code == REFUSED_PUSH => {
                return Err(refused(Refusal::read(&e.message).map_err(unread)?));
            }
            // (The request itself failed: nothing is known of the transaction.)
            Err(e) => return Err(e.into()),
            // A reply this code cannot read (a trace nested deeper than the
            // reader allows, a newer shape) is an error to report, not a
            // reason to trap the plugin.
            Ok(BodyTypes::Json(t)) => {
                let mut reply = from_str::<PushReply>(&t).map_err(|e| {
                    TransactionError(format!(
                        "The reply to the transaction could not be read: {e}"
                    ))
                })?;
                // A FAILED TRIAL is status 200 and a reply holding the
                // same object as `refusal`: read by the same reader.
                if let Some(answer) = reply.refusal.take() {
                    return Err(refused(Refusal::of_value(answer).map_err(unread)?));
                }
                reply.failure()
            }
            Ok(_) => {
                return Err(TransactionError("Invalid response body".to_string()).into());
            }
        };

        // TODO (idea): on_hook_post_publish(trace)
        // Could be for logging, or for other post-transaction client-side processing

        match (failure, &sequence) {
            (None, _) => {
                println!("Transaction applied in a block");
                Store::flush_transactional_data();
                Ok(())
            }
            (Some(err), Some((account, _))) if psibase::is_sequence_refusal(&err) => {
                Err(sequence_used(account, sent_before).into())
            }
            (Some(err), _) => Err(TransactionError(err).into()),
        }
    }
}

/// THE NODE REFUSED A SEQUENCED TRANSACTION FOR ITS SEQUENCE: the account's
/// last sequence is not below it (gofractally/psibase#2512). The node's
/// words do not always tell "this one was applied" from "another of the
/// account was", so nothing is signed again HERE. What is known here:
///
/// - WAS IT APPLIED? This browser sent these bytes once, just now, and the
///   answer to that one push is a refusal: a trial that failed (nothing was
///   kept of it), or, for one the node kept waiting, the end of that wait,
///   on the node that waited for it and so has the record if it was
///   applied. It was not applied. The transaction that used the sequence
///   was signed somewhere else (another device or tab of the account).
///   Only if the same id had been sent from here before (`sent_before`:
///   this plugin's own record; by construction it does not happen) could
///   the refusal be of a transaction that IS in the chain: then the person
///   is told to look, and nothing more is done.
/// - THE NEXT SEQUENCE. The account's last sequence is read from the chain
///   (`Accounts::getAccount(account).txSequence`) and the memory raised to
///   it, so the next transaction signed here for the account is above it.
///
/// The error says "signed elsewhere a moment ago: try again". The
/// supervisor, which made the call, makes it again ONCE on those words
/// (supervisor.ts `signedElsewhere`): a new transaction of the same
/// actions, with the next sequence, signed again. If that one is refused
/// the same way, the person reads the sentence.
fn sequence_used(account: &str, sent_before: bool) -> HostTypes::Error {
    if let Ok(Some(chain_last)) = accounts::query::api::get_tx_sequence(account) {
        SequenceMemory::raise(account, chain_last);
    }
    if sent_before {
        MaybeApplied(account).into()
    } else {
        SignedElsewhere(account).into()
    }
}

bindings::export!(TransactAdmin with_types_in bindings);
