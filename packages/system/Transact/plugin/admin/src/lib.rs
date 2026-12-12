#![allow(non_snake_case)]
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
mod replay;
mod types;
use types::SequenceMemory;

use host::db::store as Store;
use host::types::types::{self as HostTypes, BodyTypes};
use virtual_server::plugin::transact as VirtualServer;

use exports::transact::admin::admin::Guest as Admin;

use crate::trust::*;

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

    fn finish_tx() -> Result<(), HostTypes::Error> {
        assert_authorized_with_whitelist(FunctionName::finish_tx, vec!["supervisor".into()])?;

        let mut actions = take_open_actions()?;

        if actions.is_empty() {
            Store::flush_transactional_data();
            return Ok(());
        }
        OpenTx::check_connection(host::accounts::api::get_current_user())
            .map_err(ConnectionChanged)?;

        // This will automatically add the actions into the tx to
        // refill the user's gas tank if it is below some threshold
        // and the user is configured for auto-filling.
        VirtualServer::auto_fill_gas_tank(&actions[0].sender.to_string())?;
        actions.extend(take_open_actions()?);
        OpenTx::validate_connection(host::accounts::api::get_current_user())
            .map_err(ConnectionChanged)?;

        let (tx, extra_claims, evidence, sequence) = make_transaction(actions)?;
        let id: [u8; 32] = Sha256::digest(&psio::to_pssz(&tx)).into();
        let mut proofs = get_proofs(&id, &extra_claims)?;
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
        let failure = match signed_tx.publish() {
            // (A refused trial is the node's status 500, which the host
            // hands over as an error with the node's words.)
            Err(e) => match &sequence {
                Some((account, _)) if replay::is_sequence_refusal(&e.message) => {
                    return Err(sequence_used(account, sent_before));
                }
                _ => return Err(e),
            },
            // A reply this code cannot read (a trace nested deeper than the
            // reader allows, a newer shape) is an error to report, not a
            // reason to trap the plugin.
            Ok(BodyTypes::Json(t)) => from_str::<PushReply>(&t)
                .map_err(|e| {
                    TransactionError(format!("The reply to the transaction could not be read: {e}"))
                })?
                .failure(),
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
            (Some(err), Some((account, _))) if replay::is_sequence_refusal(&err) => {
                Err(sequence_used(account, sent_before))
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
