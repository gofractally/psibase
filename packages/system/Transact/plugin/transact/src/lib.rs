#![allow(non_snake_case)]

use psibase_plugin_workspace_hack as _;

#[allow(warnings)]
mod bindings;
use bindings::*;

mod errors;
use errors::ErrorType::*;
#[path = "../../shared/open_tx_table.rs"]
mod open_tx_table;
use open_tx_table::OpenTx;
#[path = "../../shared/packed_claim.rs"]
mod packed_claim;

use transact::plugin::hook_handlers::*;

use host::client::api as Client;
use host::http::api as Server;
use host::types::types::{self as HostTypes, Claim, PluginRef};

use exports::transact::plugin::types::Action;
use exports::transact::plugin::{
    api::Guest as Api, authorized::Guest as Authorized, hooks::Guest as Hooks,
    network::Guest as Network,
};

use crate::trust::*;

use psibase::services::transact::action_structs::setSnapTime;

psibase::define_trust! {
    descriptions {
        Low => "",
        Medium => "",
        High => "
            - alter which of your accounts is being used

        Warning: This will grant the caller the ability to control which of your accounts takes requested actions, including the capability to make unintended use of any of your accounts! Make sure you completely trust the caller's legitimacy.
        ",
    }
    functions {
        None => [add_evidence, add_signature, unhook_actions_sender, add_action_to_transaction, register_pre_publish_hook],
        Low => [],
        High => [hook_actions_sender],
        Max => [set_propose_latch, propose, set_snapshot_time],
    }
}

// The transaction construction cycle, including hooks, is as follows:
//
// 1. start-tx
//
// 2. add-action-to-transaction
// 3.   on-actions-sender           - the propose-latch account (if any) is used;
//                                    otherwise the hooked plugin can set the sender of the action;
//                                    otherwise the logged-in user is used by default.
// 4. add-signature                 - callers may append extra claims (e.g. invite credentials)
//
// 5. finish-tx
// 6.   on-user-claim               - the user auth plugin adds the user claim
// 7.   construct transaction       - includes any claims from add-signature
// 8.   hash-transaction
// 9.   on-user-auth-proof          - the user auth plugin adds the user proof
// 10.  sign extra claims           - proofs for add-signature claims via host:crypto
// 11.  publish transaction

struct TransactPlugin {}

// Direct and staged actions must use the same method codec as dispatch.
// Both source spellings and the tagged literal emitted by a typed caller
// are valid. Zero is the empty method and cannot identify an action.
fn action_method(text: &str) -> Result<psibase::MethodNumber, HostTypes::Error> {
    let method = psibase::MethodNumber::from_name(text);
    if method.value == 0 {
        return Err(InvalidActionName(text).into());
    }
    Ok(method)
}

// AccountNumber's lenient parser maps malformed text to zero. A sender
// or service must have a canonical spelling and a non-null base account.
fn action_account(name: &str) -> Result<psibase::AccountNumber, HostTypes::Error> {
    let account =
        psibase::AccountNumber::from_exact(name).map_err(|_| InvalidActionAccount(name))?;
    if account.base().value == 0 {
        return Err(InvalidActionAccount(name).into());
    }
    Ok(account)
}

// WHAT IS KEPT OF A CLAIM a caller handed in (`add-signature`,
// `add-evidence`): the claim packed with the id of the code that checks it
// (`checker`, 8 bytes) as it came, and its data as it came
// (`packed_claim::of`). A checker that is not 8 bytes is the caller's
// error, said in words, and no claim. Nothing here knows a checker by an
// account's name.
fn taken(claim: Claim) -> Result<psibase::Claim, HostTypes::Error> {
    Ok(packed_claim::of(claim).map_err(BadClaim)?)
}

fn get_action_sender(service: &str, method: &str) -> Result<String, HostTypes::Error> {
    if OpenTx::publication_started() {
        return Err(PrePublishHook("cannot add actions during publication callbacks").into());
    }
    OpenTx::check_connection(bindings::host::accounts::api::get_current_user())
        .map_err(ConnectionChanged)?;
    if let Some(sender) = OpenTx::latch_sender() {
        return Ok(sender);
    }
    if let Some(plugin) = OpenTx::sender_hook() {
        let sender = on_actions_sender(
            PluginRef::new(plugin.as_str(), "plugin", "transact-hook-actions-sender"),
            service,
            method,
        )?;
        OpenTx::validate_connection(bindings::host::accounts::api::get_current_user())
            .map_err(ConnectionChanged)?;
        if let Some(s) = sender {
            return Ok(s);
        }
    }
    if let Some(sender) = OpenTx::connection_user() {
        return Ok(sender);
    }

    Err(NotLoggedIn("get_action_sender").into())
}

fn schedule_action(
    service: String,
    method_name: String,
    packed_args: Vec<u8>,
) -> Result<(), HostTypes::Error> {
    let method = action_method(&method_name)?;
    let sender = get_action_sender(service.as_str(), method_name.as_str())?;

    let action = psibase::Action {
        sender: action_account(&sender)?,
        service: action_account(&service)?,
        method,
        rawData: packed_args.into(),
    };

    if OpenTx::latch_is_active() {
        OpenTx::add_latched(action);
    } else {
        OpenTx::add_action(action);
    }

    Ok(())
}

fn pack_staged_propose(
    actions: Vec<psibase::Action>,
    auto_exec: bool,
) -> (String, String, Vec<u8>) {
    (
        psibase::services::staged_tx::SERVICE.to_string(),
        <psibase::services::staged_tx::action_structs::propose as psio::interface::Method>::NAME
            .to_string(),
        psio::to_pssz(&psibase::services::staged_tx::action_structs::propose {
            actions,
            auto_exec,
        }),
    )
}

fn flush_propose_latch() -> Result<(), HostTypes::Error> {
    if !OpenTx::latch_is_active() {
        return Ok(());
    }
    OpenTx::check_connection(bindings::host::accounts::api::get_current_user())
        .map_err(ConnectionChanged)?;
    OpenTx::flush_latch(OpenTx::connection_user().as_deref())
        .map_err(|_| NotLoggedIn("flush_propose_latch").into())
}

impl Hooks for TransactPlugin {
    fn register_pre_publish_hook() -> Result<(), HostTypes::Error> {
        // Host supplies the caller principal; callers cannot register a peer or
        // remove another plugin's publication guard.
        OpenTx::register_pre_publish_hook(&Client::get_sender())
            .map_err(|e| PrePublishHook(e).into())
    }
    fn hook_actions_sender() {
        assert_authorized_with_whitelist(FunctionName::hook_actions_sender, vec!["invite".into()])
            .unwrap();

        let sender_app = Client::get_sender();

        if let Some(hooked) = OpenTx::sender_hook() {
            if hooked != sender_app {
                panic!("Action sender hook already set");
            }
        }

        OpenTx::set_sender_hook(sender_app);
    }

    fn unhook_actions_sender() {
        if let Some(sender) = OpenTx::sender_hook() {
            if sender == Client::get_sender() {
                OpenTx::clear_sender_hook();
            }
        }
    }
}

impl Api for TransactPlugin {
    fn add_action_to_transaction(
        method_name: String,
        packed_args: Vec<u8>,
    ) -> Result<(), HostTypes::Error> {
        schedule_action(Client::get_sender(), method_name, packed_args)
    }

    // Both take the claim first (`taken`), BEFORE anything of the open
    // transaction is read or written: of a claim that is refused nothing
    // is kept.
    fn add_signature(claim: Claim) -> Result<(), HostTypes::Error> {
        let claim = taken(claim)?;
        OpenTx::add_claim(claim);
        Ok(())
    }

    fn add_evidence(claim: Claim, proof: Vec<u8>) -> Result<(), HostTypes::Error> {
        let claim = taken(claim)?;
        OpenTx::check_connection(bindings::host::accounts::api::get_current_user())
            .map_err(ConnectionChanged)?;
        OpenTx::add_evidence(claim, proof).map_err(|e| BadResponse(e).into())
    }

    fn set_propose_latch(account: Option<String>) -> Result<(), HostTypes::Error> {
        // Whitelisting host so that the host login prompts can stage transactions even when host is not the active app
        assert_authorized_with_whitelist(
            FunctionName::set_propose_latch,
            vec![Client::get_active_app(), String::from("host")],
        )?;

        let Some(acct) = account else {
            return flush_propose_latch();
        };

        if let Some(existing) = OpenTx::latch_sender() {
            if existing == acct {
                return Ok(());
            }
            flush_propose_latch()?;
        }
        OpenTx::open_latch(acct);
        Ok(())
    }

    fn propose(actions: Vec<Action>, auto_exec: bool) -> Result<(), HostTypes::Error> {
        assert_authorized_with_whitelist(FunctionName::propose, vec!["packages".into()])?;

        let actions = actions
            .into_iter()
            .map(|a| {
                Ok(psibase::Action {
                    sender: action_account(&a.sender)?,
                    service: action_account(&a.service)?,
                    method: action_method(&a.method)?,
                    rawData: a.raw_data.into(),
                })
            })
            .collect::<Result<Vec<_>, HostTypes::Error>>()?;
        let (service, method, packed) = pack_staged_propose(actions, auto_exec);
        schedule_action(service, method, packed)
    }
}

impl Network for TransactPlugin {
    fn set_snapshot_time(seconds: u32) -> Result<(), HostTypes::Error> {
        assert_authorized_with_whitelist(FunctionName::set_snapshot_time, vec!["config".into()])?;

        let packed_args = psio::to_pssz(&setSnapTime { seconds });
        schedule_action(
            psibase::services::transact::SERVICE.to_string(),
            <setSnapTime as psio::interface::Method>::NAME.to_string(),
            packed_args,
        )
    }
}

impl Authorized for TransactPlugin {
    fn graphql(query: String) -> Result<String, HostTypes::Error> {
        Server::post_graphql_get_json(&query)
    }
}

#[cfg(test)]
mod tests {
    use super::{action_account, action_method, taken, Claim};

    /// THE FAULT: `add-signature` or `add-evidence` keeping a claim whose
    /// checker is 7 or 9 bytes (made to fit), or keeping a claim with
    /// another id or other data than it was handed: both keep what `taken`
    /// answers, and it is their first step.
    ///
    /// (A packed claim is 12 as a u32, the 8 bytes, 12 as a u32, and the
    /// data: `claim` in the vectors' generator.)
    #[test]
    fn what_is_kept_of_a_claim_is_its_id_and_data_as_handed_in_or_nothing() {
        let id = [0xc5, 1, 2, 3, 4, 5, 6, 7, 8];
        let refused = |length: usize| {
            Err(format!(
                "Claim refused: the claim's checker is not the 8 bytes of its code's id (its length is {length})"
            ))
        };
        assert_eq!(
            [7, 8, 9].map(|length| taken(Claim {
                checker: id[..length].to_vec(),
                raw_data: vec![9, 8, 7],
            })
            .map(|claim| psio::to_pssz(&claim))
            .map_err(|error| error.message)),
            [
                refused(7),
                Ok([&[12, 0, 0, 0][..], &id[..8], &[12, 0, 0, 0], &[9, 8, 7]].concat()),
                refused(9)
            ]
        );
    }

    #[test]
    fn actions_require_canonical_non_null_accounts() {
        for name in ["alice", "alice+255", "tokens", "r-exchange"] {
            assert_eq!(action_account(name).unwrap(), name.parse().unwrap());
        }
        for name in ["", "?", "+1", "bad!+1", "alice+256", "alice+0", "ALICE"] {
            assert!(action_account(name).is_err(), "{name}");
        }
    }

    #[test]
    fn direct_and_staged_methods_share_the_dispatch_codec() {
        for name in ["setCode", "read_v2", "someVeryLongMethodNameThatHashes"] {
            let id = action_method(name).unwrap();
            assert_eq!(id, psibase::MethodNumber::from_name(name));
            assert_eq!(action_method(&id.to_string()).unwrap(), id);
        }
        for invalid in [
            "",
            "bad-name",
            "#7fffffffffffffff",
            "#nradiemmicaayrpu",
            &"a".repeat(257),
        ] {
            assert!(action_method(invalid).is_err());
        }
    }
}

bindings::export!(TransactPlugin with_types_in bindings);
