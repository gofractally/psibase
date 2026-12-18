use sha2::{Digest, Sha256};

mod db;
mod event;
mod policy;

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finalize().into()
}

/// A service for staged transaction proposal and execution
///
/// A staged transaction allows an account (the proposer) to propose a set of
/// actions to be executed by another account (the executor). The set of actions
/// proposed is known as the staged transaction. The staged transaction is not
/// executed unless and until the executor's auth service authorizes the execution.
///
/// The rules for authorization may vary depending on the staged-tx policy enforced
/// by the executor's auth service.
///
/// This can be used, for example, to propose a transaction on behalf of an account
/// that is only authorized by the combined authorization of multiple other accounts
/// (a.k.a. a "multi-sig" or multi-signature transaction), among many other uses.
#[psibase::service(recursive = true, tables = "db::tables")]
pub mod service {
    pub use crate::db::tables::*;
    pub use crate::event::StagedTxEvent;
    use crate::policy::StagedTxPolicy;

    use psibase::services::transact::ServiceMethod;
    use psibase::services::{events::Wrapper as Events, transact::Wrapper as Transact};
    use psibase::*;
    use std::collections::HashSet;

    const ENABLE_PRINT: bool = false;

    fn debug_print(msg: &str) {
        if ENABLE_PRINT {
            psibase::write_console(msg);
        }
    }

    /// Runs before every other action except 'init', verifies that the service
    /// has been initialized.
    #[pre_action(exclude(init))]
    fn check_init() {
        let table: InitTable = InitTable::new();
        table
            .get_index_pk()
            .get(&())
            .expect("service not initialized");
    }

    /// Initialize the staged-tx service
    #[action]
    fn init() {
        let table = InitTable::new();

        if table.get_index_pk().get(&()).is_none() {
            table.put(&InitRow {}).unwrap();
            let _ = LastUsed::get_next_id(); // Create this singleton on init instead of first use.
        }

        let updated = MethodNumber::from("updated");
        Events::call().addIndex(EventDb::HistoryEvent, SERVICE, updated, 0); // Index events related to specific txid
        Events::call().addIndex(EventDb::HistoryEvent, SERVICE, updated, 1); // Index events related to specific proposer/accepter/rejecter
    }

    fn ensure_not_rejected(actions: &[Action]) {
        let mut seen = HashSet::new();
        for action in actions {
            let key = (
                action.sender.value,
                action.service.value,
                action.method.value,
            );
            if !seen.insert(key) {
                continue;
            }
            let Some(policy) = StagedTxPolicy::new(action.sender) else {
                continue;
            };
            if policy.does_reject(
                Vec::new(),
                ServiceMethod::new(action.service, action.method),
            ) {
                abort_message(&format!("sender {} rejects the action", action.sender));
            }
        }
    }

    /// Proposes a new staged transaction containing the specified actions.
    /// Returns the ID of the database record containing the staged transaction.
    ///
    /// * `actions`: The actions to be staged
    /// * `auto_exec`: Enables automatic execution as soon as the transaction has enough approvals
    #[action]
    fn propose(actions: Vec<Action>, auto_exec: bool) -> u32 {
        ensure_not_rejected(&actions);
        let new_tx = StagedTx::add(actions, auto_exec);

        emit_update(new_tx.txid.clone(), StagedTxEvent::PROPOSED);

        // A proposal is also an implicit accept
        accept(new_tx.id, new_tx.txid);

        new_tx.id
    }

    /// Indicates that the caller accepts the specified staged transaction
    ///
    /// Depending on the staging rules enforced by the auth service of the sender
    /// of the staged transaction, this could result in the execution of the transaction.
    ///
    /// * `id`: The ID of the database record containing the staged transaction
    /// * `txid`: The unique txid of the staged transaction
    #[action]
    fn accept(id: u32, txid: Checksum256) {
        let staged_tx = StagedTx::get(id, txid);

        staged_tx.accept();

        emit_update(staged_tx.txid.clone(), StagedTxEvent::ACCEPTED);

        if staged_tx.auto_exec {
            let authorized = staged_tx
                .invocations()
                .iter()
                .all(|(sender, service_method)| {
                    StagedTxPolicy::new(*sender).map_or(true, |policy| {
                        policy.does_auth(staged_tx.accepters(), *service_method)
                    })
                });

            debug_print(&format!("authorized: {}\n", authorized.to_string()));

            if authorized {
                execute_impl(staged_tx);
            }
        }
    }

    /// Indicates that the caller rejects the staged transaction
    ///
    /// * `id`: The ID of the database record containing the staged transaction
    /// * `txid`: The unique txid of the staged transaction
    #[action]
    fn reject(id: u32, txid: Checksum256) {
        let staged_tx = StagedTx::get(id, txid);

        staged_tx.reject();

        emit_update(staged_tx.txid.clone(), StagedTxEvent::REJECTED);

        let rejected = staged_tx
            .invocations()
            .iter()
            .any(|(sender, service_method)| {
                StagedTxPolicy::new(*sender).map_or(false, |policy| {
                    policy.does_reject(staged_tx.rejecters(), *service_method)
                })
            });

        if rejected {
            staged_tx.delete();
            emit_update(staged_tx.txid, StagedTxEvent::DELETED);
        }
    }

    /// Removes (deletes) a staged transaction
    ///
    /// A staged transaction can only be removed by its proposer.
    ///
    /// * `id`: The ID of the database record containing the staged transaction
    /// * `txid`: The unique txid of the staged transaction
    #[action]
    fn remove(id: u32, txid: Checksum256) {
        let staged_tx = StagedTx::get(id, txid);

        assert_eq!(
            staged_tx.proposer,
            get_sender(),
            "only the proposer can explicitly remove a staged transaction",
        );

        staged_tx.delete();
        emit_update(staged_tx.txid, StagedTxEvent::DELETED);
    }

    fn execute_impl(staged_tx: StagedTx) {
        debug_print("Executing staged tx\n");

        let accepters = staged_tx.accepters();
        staged_tx.delete();

        staged_tx
            .action_list
            .actions
            .into_iter()
            .for_each(|action| {
                debug_print(&format!(
                    "Executing action: {}@{}:{}\n",
                    &action.sender.to_string(),
                    &action.service.to_string(),
                    &action.method.to_string()
                ));

                if !StagedTxPolicy::new(action.sender)
                    .unwrap_or_else(|| {
                        abort_message(&format!("account {} does not exist", action.sender))
                    })
                    .does_auth(
                        accepters.clone(),
                        ServiceMethod::new(action.service, action.method),
                    )
                {
                    abort_message(&format!("Authorization for {} failed", action.sender));
                }
                // Run by the transaction service, which asks a SECOND
                // question, at the action's level (an accepter stands
                // behind it as a manager does: an owner-level action of an
                // account that set an owner is not run on that), and knows
                // under whose authority the action runs. It does not
                // replace the check above: for an accepter that is the
                // sender and set no owner it asks no auth service, and the
                // check above is where the sender's own service is asked
                // (auth-sig refuses a control action there).
                Transact::call().runAsAuthorized(action, accepters.clone());
            });

        emit_update(staged_tx.txid.clone(), StagedTxEvent::EXECUTED);
        emit_update(staged_tx.txid, StagedTxEvent::DELETED);
    }

    /// Executes a transaction
    ///
    /// This is only needed when automatic execution is disabled
    ///
    /// * `id`: The ID of the database record containing the staged transaction
    /// * `txid`: The unique txid of the staged transaction
    #[action]
    fn execute(id: u32, txid: Checksum256) {
        let staged_tx = StagedTx::get(id, txid);
        execute_impl(staged_tx);
    }

    /// Gets a staged transaction by id.
    ///
    /// * `id`: The ID of the database record containing the staged transaction
    #[action]
    fn get_staged_tx(id: u32) -> StagedTx {
        StagedTxTable::new()
            .get_index_pk()
            .get(&id)
            .expect("Unknown staged tx")
    }

    fn emit_update(txid: Checksum256, event_type: u8) {
        Wrapper::emit().history().updated(
            txid,
            get_sender(),
            Transact::call().currentBlock().time,
            StagedTxEvent::from(event_type).to_string(),
        );
    }

    #[event(history)]
    pub fn updated(
        txid: Checksum256,    // The txid of the staged transaction
        actor: AccountNumber, // The sender of the action causing the event
        datetime: BlockTime,  // The time of the event emission
        event_type: String,   // The type of event
    ) {
    }
}

#[cfg(test)]
mod tests;
