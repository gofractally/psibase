#[allow(warnings)]
mod bindings;
use std::str::FromStr;

use bindings::*;
mod errors;
mod logic;
use auth_delegate::plugin::owner_plugin;
use errors::ErrorType::*;
use exports::auth_delegate::plugin::api::{Error, Guest as Api};
use exports::auth_delegate::plugin::queries::Guest as Queries;
use exports::transact_hook_user_auth::{Guest as HookUserAuth, Proof};
use host::http::api::post_graphql_get_json;
use host::types::types::{Claim, PluginRef};
use transact::plugin::api::add_action_to_transaction;

use crate::trust::*;

use psibase::*;
use serde::Deserialize;

psibase::define_trust! {
    descriptions {
        Low => "",
        Medium => "
            - Create new accounts owned by you
        ",
        High => "
            - Set the owner of your account

        Warning: This will grant the caller the ability to control how your account is authorized, including the capability to take control of your account! Make sure you completely trust the caller's legitimacy.
        ",
    }
    functions {
        None => [get_owner],
        Low => [],
        Medium => [new_account],
        High => [set_owner],
    }
}

struct AuthDelegate;

fn get_account_number(name: &str) -> Result<AccountNumber, Error> {
    AccountNumber::from_str(name).map_err(|_| Error::from(InvalidAccountName))
}

/// THE OWNER'S CLAIM: the sign-in key of `owner` (an account under
/// auth-sig) and the verifier stored with it, exactly as auth-sig's own
/// plugin gives them for that account (`wrap`, `on_user_auth_claim`): the
/// key record's verifier, and the key's PEM turned to DER by the host. The
/// key record is public; it is read through auth-sig's plugin.
fn claim_of(owner: &logic::Answerer) -> Result<Claim, Error> {
    let status = bindings::auth_sig::plugin::queries::get_status(&owner.account)?
        .ok_or_else(|| NobodyAnswers(format!("{} has no key.", owner.account)))?;
    Ok(Claim {
        verify_service: status.active.verifier,
        raw_data: bindings::host::crypto::keyvault::to_der(&status.active.key)?,
    })
}

/// Who signs for `account`: the account at the top of its chain of
/// owners, by this service's own word, when its one key is enough.
fn answerer_of(account: &str) -> Result<logic::Answerer, Error> {
    let query = logic::owner_chain_query(account).ok_or(InvalidAccountName)?;
    let data = logic::answer_data(&post_graphql_get_json(&query)?).map_err(QueryError)?;
    let owner = logic::answerer(account, &data).map_err(NobodyAnswers)?;
    if !logic::signs_alone(&owner) {
        return Err(NobodyAnswers(logic::NOT_ONE_KEY.to_string()).into());
    }
    Ok(owner)
}

/// THE ACCOUNT SIGNED IN HERE, as the host says it to this plugin
/// (`host:accounts/api.get-current-user`).
///
/// In the claim and the proof hooks (asked by the transact plugin) that is
/// the person, or, while an app's call runs in a role, the account that app
/// is told (the supervisor answers that, never the person: host/acting.ts
/// `legacySaid`); either way an owner that is not that account is refused.
/// NOT USED IN `wrap`: there the host answers `parent`, the rung below,
/// whoever is signed in, so it says nothing about the person.
fn signed_in() -> Option<String> {
    bindings::host::accounts::api::get_current_user()
}

// A TRANSACTION SENT AS AN OWNED ACCOUNT is signed by whoever signs for the
// account at the top of its chain of owners: the chain asks this service,
// which asks that account's auth service (`checkAuthSys`). So the claim for
// an owned account is that owner's key, and the proof is a signature by it,
// which auth-sig's plugin makes under the owner's name.
//
// (This plugin is of the old kind (WIT) and goes with the plugin clean-up;
// what is here is the least that lets an owned account send directly.)
impl HookUserAuth for AuthDelegate {
    fn on_user_auth_claim(account_name: String) -> Result<Option<Claim>, Error> {
        if !logic::only_transact(&bindings::host::client::api::get_sender()) {
            return Err(Unauthorized("on_user_auth_claim").into());
        }
        let owner = answerer_of(&account_name)?;
        let owner =
            logic::signed_in_owner(&owner, signed_in().as_deref()).map_err(NobodyAnswers)?;
        Ok(Some(claim_of(owner)?))
    }

    // THE PROOF IS PASSED TO AUTH-SIG'S PLUGIN, which lets this plugin (and
    // no other but transact) ask for one. WHY: the transact plugin asks the
    // sender's auth plugin for the proof; for an owned account that is this
    // plugin, which has no key; the signature is the owner's, and only
    // auth-sig's plugin may have the host's key store make one. It rests on
    // two things held here: nobody but transact is answered, and the hash
    // passed on is the hash given, unchanged (`logic::only_transact`,
    // `logic::proof_ask`). REMOVE WITH THE OLD-STYLE PLUGINS.
    fn on_user_auth_proof(
        account_name: String,
        transaction_hash: Vec<u8>,
        claim: Option<Claim>,
    ) -> Result<Option<Proof>, Error> {
        if !logic::only_transact(&bindings::host::client::api::get_sender()) {
            return Err(Unauthorized("on_user_auth_proof").into());
        }
        // (Refused, and auth-sig's plugin is not asked, unless the owner
        // that would sign is the account signed in here: `logic::proof_ask`.)
        let ask = logic::proof_ask(
            &answerer_of(&account_name)?,
            signed_in().as_deref(),
            &transaction_hash,
        )
        .map_err(NobodyAnswers)?;
        owner_plugin::on_user_auth_proof(
            PluginRef::new(&ask.service, ask.plugin, ask.interface),
            &ask.account,
            &ask.hash,
            claim.as_ref(),
        )
    }
}

impl Api for AuthDelegate {
    fn set_owner(owner: String) -> Result<(), Error> {
        use psibase::services::auth_delegate::action_structs::setOwner as set_owner_action;

        assert_authorized_with_whitelist(FunctionName::set_owner, vec!["workshop".into()])?;

        let set_owner = set_owner_action {
            owner: get_account_number(owner.as_str())?,
        };
        Ok(add_action_to_transaction(
            <set_owner_action as psio::interface::Method>::NAME,
            &psio::to_pssz(&set_owner),
        )?)
    }

    fn new_account(name: String, owner: String) -> Result<(), Error> {
        use psibase::services::auth_delegate::action_structs::newAccount as new_account_action;

        // Who is not asked first: `logic::NEW_ACCOUNT_CALLERS` (Workshop, and
        // Home's dock for its "New account"). Any other app: the person is asked.
        assert_authorized_with_whitelist(
            FunctionName::new_account,
            logic::NEW_ACCOUNT_CALLERS
                .iter()
                .map(|app| app.to_string())
                .collect(),
        )?;

        let new_account = new_account_action {
            name: get_account_number(name.as_str())?,
            owner: get_account_number(owner.as_str())?,
            mode: psibase::services::accounts::NewAccountMode::RequireNew,
        };
        Ok(add_action_to_transaction(
            <new_account_action as psio::interface::Method>::NAME,
            &psio::to_pssz(&new_account),
        )?)
    }
}

#[derive(Deserialize)]
struct OwnerRecord {
    owner: AccountNumber,
}

#[derive(Deserialize)]
struct OwnerData {
    owner: Option<OwnerRecord>,
}

#[derive(Deserialize)]
struct OwnerResponse {
    data: OwnerData,
}

impl Queries for AuthDelegate {
    fn get_owner(account: String) -> Result<Option<String>, Error> {
        assert_authorized(FunctionName::get_owner)?;

        let account = AccountNumber::from_exact(&account).map_err(|_| InvalidAccountName)?;
        let json = post_graphql_get_json(&format!(
            "query {{ owner(account: \"{}\") {{ owner }} }}",
            account
        ))?;
        let response: OwnerResponse =
            serde_json::from_str(&json).map_err(|e| QueryError(e.to_string()))?;
        Ok(response.data.owner.map(|record| record.owner.to_string()))
    }
}

// THE AUTH PLUGIN CONTRACT (supervisor:roles): an owned account sends its
// own actions, and its owner's signature acts for it. `wrap` answers the
// key of the account at the top of the chain of owners, as that account's
// own auth plugin (auth-sig) answers it: the host then signs the actions AS
// THEY ARE, their sender the owned account. Nothing is asked on a page and
// nothing is wrapped. An owner that is not under auth-sig: refused in words.
// (`actAs`, which the service keeps, is what such an owner would send; this
// plugin answers it for nobody yet, and `render` says what one holds.)
mod roles {
    pub use crate::bindings::exports::supervisor::roles::roles_hook_auth::Guest;
    pub use crate::bindings::supervisor::roles::types::{
        Action, KeySet, Level, Rendered, Working, WorkingState, WrapAnswer,
    };
}

fn act(action: &roles::Action) -> logic::Act {
    logic::Act {
        sender: action.sender.clone(),
        service: action.service.clone(),
        method: action.method.clone(),
        data: action.raw_data.clone(),
    }
}

/// The `data` of this service's answer (`auth-delg+1`) to `query`.
fn ask(query: Option<String>) -> Result<serde_json::Value, Error> {
    let json = post_graphql_get_json(&query.ok_or(InvalidAccountName)?)?;
    Ok(logic::answer_data(&json).map_err(QueryError)?)
}

impl roles::Guest for AuthDelegate {
    fn wrap(
        account: String,
        parent: Option<String>,
        actions: Vec<roles::Action>,
        _said: Option<Vec<u8>>,
    ) -> Result<roles::WrapAnswer, Error> {
        // It is handed the whole of what the account sends, and its answer
        // is taken as the account's: only the host asks.
        if bindings::host::client::api::get_sender() != "home" {
            return Err(Unauthorized("wrap is the host's to ask").into());
        }
        get_account_number(&account)?;
        let acts: Vec<logic::Act> = actions.iter().map(act).collect();
        let data = match &parent {
            Some(parent) => ask(logic::wrap_query(&account, parent))?,
            None => serde_json::Value::Null,
        };
        if let Some(reason) = logic::unsendable(&account, parent.as_deref(), &acts, &data) {
            return Ok(roles::WrapAnswer::Refused(reason));
        }
        let owner = match logic::answerer(&account, &data) {
            Ok(owner) => owner,
            Err(reason) => return Ok(roles::WrapAnswer::Refused(reason)),
        };
        if !logic::signs_alone(&owner) {
            // (Where an owner that several must approve would be answered
            // `ParentActions([logic::act_as(account, actions)])`: not decided.)
            return Ok(roles::WrapAnswer::Refused(logic::NOT_ONE_KEY.to_string()));
        }
        // The owner's one key, needed once. The actions are not touched:
        // their sender stays the owned account.
        Ok(roles::WrapAnswer::Keys(roles::KeySet {
            keys: vec![claim_of(&owner)?],
            needed: 1,
        }))
    }

    fn render(action: roles::Action) -> Result<roles::Rendered, Error> {
        if action.service != logic::SERVICE_NAME {
            return Err(NotThisService.into());
        }
        Ok(roles::Rendered {
            headline: logic::headline(&act(&action)),
            detail: None,
        })
    }

    /// An owned account sends at once or not at all: it is never "working
    /// on" a send.
    fn working_on(_account: String, _action: roles::Action) -> Result<roles::Working, Error> {
        Ok(roles::Working {
            state: roles::WorkingState::None,
            headline: String::new(),
            link: None,
        })
    }

    fn page(account: String) -> Result<String, Error> {
        get_account_number(&account)?;
        Ok("/".to_string())
    }

    /// Approve for the owner, by the service's own word; nobody else.
    fn level(account: String, person: String) -> Result<roles::Level, Error> {
        Ok(
            if logic::owns(&ask(logic::may_act_query(&account, &person))?) {
                roles::Level::Approve
            } else {
                roles::Level::None
            },
        )
    }
}

bindings::export!(AuthDelegate with_types_in bindings);
