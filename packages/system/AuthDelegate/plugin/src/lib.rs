#[allow(warnings)]
mod bindings;
use std::str::FromStr;

use bindings::*;
mod errors;
mod logic;
use errors::ErrorType::*;
use exports::auth_delegate::plugin::api::{Error, Guest as Api};
use exports::auth_delegate::plugin::queries::Guest as Queries;
use exports::auth_delegate::plugin::session::{Guest as Session, Pem};
use exports::transact_hook_user_auth::{Guest as HookUserAuth, Proof};
use host::http::api::post_graphql_get_json;
use host::types::types::Claim;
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

impl HookUserAuth for AuthDelegate {
    fn on_user_auth_claim(_account_name: String) -> Result<Option<Claim>, Error> {
        Err(NotYetImplemented("get_claims"))?
    }

    fn on_user_auth_proof(
        _account_name: String,
        _transaction_hash: Vec<u8>,
        _claim: Option<Claim>,
    ) -> Result<Option<Proof>, Error> {
        Err(NotYetImplemented("get_proofs"))?
    }
}

impl Session for AuthDelegate {
    fn import_credential(account_name: String, _private_key: Pem) -> Result<(), Error> {
        Err(UsedThroughOwner(account_name))?
    }

    fn login_claim(account_name: String) -> Result<Option<Claim>, Error> {
        Err(UsedThroughOwner(account_name))?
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

// THE AUTH PLUGIN CONTRACT (supervisor:roles): an owned account is sent by
// its owner. `wrap` turns what the account is to send into ONE action of
// this service, `actAs(account, actions)`, which the owner (the next account
// toward the person) sends; the service runs the actions as the account
// after asking the owner's own auth service about each. Nothing is asked
// on a page.
mod roles {
    pub use crate::bindings::exports::supervisor::roles::roles_hook_auth::Guest;
    pub use crate::bindings::supervisor::roles::types::{
        Action, Level, Rendered, Working, WorkingState, WrapAnswer,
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

/// The service's own word on `person` and `account` (`auth-delg+1`).
fn may_act(account: &str, person: &str) -> Result<serde_json::Value, Error> {
    let query = logic::may_act_query(account, person).ok_or(InvalidAccountName)?;
    let json = post_graphql_get_json(&query)?;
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
            Some(parent) => may_act(&account, parent)?,
            None => serde_json::Value::Null,
        };
        if let Some(reason) = logic::unsendable(&account, parent.as_deref(), &acts, &data) {
            return Ok(roles::WrapAnswer::Refused(reason));
        }
        Ok(match logic::act_as(&account, &acts) {
            Ok(wrapped) => roles::WrapAnswer::ParentActions(vec![roles::Action {
                sender: wrapped.sender,
                service: wrapped.service,
                method: wrapped.method,
                raw_data: wrapped.data,
            }]),
            Err(reason) => roles::WrapAnswer::Refused(reason),
        })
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
        Ok(if logic::owns(&may_act(&account, &person)?) {
            roles::Level::Approve
        } else {
            roles::Level::None
        })
    }
}

bindings::export!(AuthDelegate with_types_in bindings);
