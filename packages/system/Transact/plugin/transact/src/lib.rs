#![allow(non_snake_case)]
#[allow(warnings)]
mod bindings;
use bindings::*;

mod errors;
use errors::ErrorType::*;
#[path = "../../shared/open_tx_table.rs"]
mod open_tx_table;
use open_tx_table::OpenTx;
#[path = "../../shared/user_auth.rs"]
mod user_auth;

use transact::plugin::hook_handlers::*;

use host::client::api as Client;
use host::http::api as Server;
use host::types::types::{self as HostTypes, BodyTypes, Claim, PluginRef};

use exports::transact::plugin::types::Action as ExportAction;
use exports::transact::plugin::{
    api::Guest as Api, auth::Guest as Auth, authorized::Guest as Authorized, hooks::Guest as Hooks,
    network::Guest as Network,
};

use crate::trust::*;

use psibase::services::transact::action_structs::setSnapTime;
use psibase::{SignedTransaction, Tapos, TimePointSec, Transaction};
use serde::Deserialize;
use sha2::{Digest, Sha256};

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
        Max => [set_propose_latch, propose, set_snapshot_time, get_query_token],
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

// WHO "THE SIGNED-IN USER" IS HERE is the host's answer (`host:accounts`),
// asked when the transaction is opened and held to at every step
// (`OpenTx`). It is the person, with one exception that is the host's
// alone to make: in the dock's own send as an account the person entered
// in Home (an account they own), the supervisor answers THAT account to
// this plugin for the one call (Supervisor host/acting.ts `legacySaid`,
// after host/roles-wire.ts `whyNotSent`). Every action is then that
// account's, and the claim and proof are asked of that account's own auth
// service (`make_transaction`). Nothing an app's plugin says here can name
// a sender: `add-action-to-transaction` takes none.
// (These old-style plugins are to be replaced; no more is built on this.)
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

/// The asks of `user_auth`, as this plugin makes them: `accounts` for the
/// auth service, and that service's plugin's hooks.
struct Chain;

impl user_auth::Asks for Chain {
    type Claim = Claim;
    type Proof = transact::plugin::types::Proof;
    type Error = HostTypes::Error;

    fn auth_service(&mut self, user: &str) -> Result<String, HostTypes::Error> {
        Ok(accounts::query::api::get_account(&user.to_string())?
            .unwrap()
            .auth_service)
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
    ) -> Result<Option<transact::plugin::types::Proof>, HostTypes::Error> {
        let plugin_ref = PluginRef::new(auth_service, "plugin", "transact-hook-user-auth");
        on_user_auth_proof(plugin_ref, user, tx_hash, claim)
    }
}

impl From<Claim> for psibase::Claim {
    fn from(claim: Claim) -> Self {
        psibase::Claim {
            service: claim.verify_service.parse().unwrap(),
            rawData: claim.raw_data.clone(),
        }
    }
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

    fn add_signature(claim: Claim) -> Result<(), HostTypes::Error> {
        OpenTx::add_claim(psibase::Claim {
            service: claim.verify_service.parse().unwrap(),
            rawData: claim.raw_data,
        });
        Ok(())
    }

    fn add_evidence(claim: Claim, proof: Vec<u8>) -> Result<(), HostTypes::Error> {
        OpenTx::check_connection(bindings::host::accounts::api::get_current_user())
            .map_err(ConnectionChanged)?;
        let service = claim
            .verify_service
            .parse()
            .map_err(|_| BadResponse("invalid evidence verifier"))?;
        OpenTx::add_evidence(
            psibase::Claim {
                service,
                rawData: claim.raw_data.into(),
            },
            proof.into(),
        )
        .map_err(|e| BadResponse(e).into())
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

    fn propose(actions: Vec<ExportAction>, auto_exec: bool) -> Result<(), HostTypes::Error> {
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

#[derive(Deserialize)]
struct LoginReply {
    access_token: String,
    #[allow(dead_code)]
    token_type: String,
}

impl Auth for TransactPlugin {
    fn get_query_token(app: String, user: String) -> Result<String, HostTypes::Error> {
        assert_authorized_with_whitelist(FunctionName::get_query_token, vec!["host".into()])?;

        let root_host: String = serde_json::from_str(&Server::get_json("/common/rootdomain")?)
            .expect("Failed to deserialize rootdomain");
        let actions = vec![psibase::Action {
            sender: action_account(&user)?,
            service: action_account(&app)?,
            method: psibase::method!("loginSys"),
            rawData: psio::to_pssz(&(root_host,)).into(),
        }];

        let user_auth = user_auth::UserAuth::of(&mut Chain, &user)?;
        let claims: Vec<Claim> = user_auth.claim().cloned().into_iter().collect();

        let claims: Vec<psibase::Claim> = claims.into_iter().map(Into::into).collect();

        let now = chrono::Utc::now();
        let expiration =
            TimePointSec::from_chrono_floor(now + chrono::Duration::seconds(3)).unwrap();
        // A login is good once: the node refuses one it has already exchanged
        // for a token (gofractally/psibase#2390). Its expiry is a whole second,
        // so two logins of one account to one app made within the same second
        // were the same bytes, and the second was refused as a replay of the
        // first (seen where two frames of the supervisor each ask for a token:
        // a browser that keeps a frame's storage apart under each site). The
        // millisecond the login is made in goes into a field of the reference
        // block, which a login that is never broadcast has no other use for,
        // so each login is its own. (The clock, not a random number: while a
        // call waits for the vault's signature it is run again from the start
        // and must build the same bytes that were signed; the supervisor holds
        // the plugins' clock still for that.)
        let made_at = (now.timestamp_millis() as u64 & 0xffff_ffff) as u32;
        let tapos = Tapos {
            expiration,
            refBlockSuffix: made_at,
            flags: Tapos::DO_NOT_BROADCAST_FLAG,
            refBlockIndex: 0,
        };

        let tx = Transaction {
            tapos,
            actions,
            claims,
        };
        let proofs: Vec<Vec<u8>> = user_auth
            .proof(&mut Chain, &Sha256::digest(&psio::to_pssz(&tx)).into())?
            .into_iter()
            .map(|proof| proof.signature)
            .collect();
        let signed_tx = SignedTransaction {
            transaction: psio::pssz::Nested::new(&tx).unwrap(),
            proofs,
            subjectiveData: None,
        };
        if signed_tx.proofs.len() != tx.claims.len() {
            return Err(ClaimProofMismatch.into());
        }

        let response = Server::post(&HostTypes::PostRequest {
            endpoint: "/login".to_string(),
            body: HostTypes::BodyTypes::Bytes(psio::to_pssz(&signed_tx)),
        })?;

        let reply = match response {
            BodyTypes::Json(t) => {
                serde_json::from_str::<LoginReply>(&t).expect("Failed to deserialize response")
            }
            _ => {
                return Err(BadResponse("Invalid body type").into());
            }
        };
        Ok(reply.access_token)
    }
}

impl Authorized for TransactPlugin {
    fn graphql(query: String) -> Result<String, HostTypes::Error> {
        Server::post_graphql_get_json(&query)
    }
}

#[cfg(test)]
mod tests {
    use super::{action_account, action_method};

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
