#[allow(warnings)]
mod bindings;
use std::str::FromStr;

use bindings::*;
mod errors;
use errors::ErrorType::*;
use exports::auth_delegate::plugin::api::{Error, Guest as Api};
use exports::auth_delegate::plugin::queries::Guest as Queries;
use exports::auth_delegate::plugin::session::{Guest as Session, Pem};
use exports::transact_hook_user_auth::{Claim, Guest as HookUserAuth, Proof};
use host::http::api::post_graphql_get_json;
use transact::plugin::api::add_action_to_transaction;

use crate::trust::*;
use psibase::fracpack::Pack;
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
    ) -> Result<Option<Proof>, Error> {
        Err(NotYetImplemented("get_proofs"))?
    }
}

impl Session for AuthDelegate {
    fn import_credential(_account_name: String, _private_key: Pem) -> Result<(), Error> {
        Err(NotYetImplemented("session::import_credential"))?
    }

    fn login_claim(_account_name: String) -> Result<Option<Claim>, Error> {
        Err(NotYetImplemented("session::login_claim"))?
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
            set_owner_action::ACTION_NAME,
            &set_owner.packed(),
        )?)
    }

    fn new_account(name: String, owner: String) -> Result<(), Error> {
        use psibase::services::auth_delegate::action_structs::newAccount as new_account_action;

        assert_authorized_with_whitelist(FunctionName::new_account, vec!["workshop".into()])?;

        let new_account = new_account_action {
            name: get_account_number(name.as_str())?,
            owner: get_account_number(owner.as_str())?,
            mode: psibase::services::accounts::NewAccountMode::REQUIRE_NEW,
        };
        Ok(add_action_to_transaction(
            new_account_action::ACTION_NAME,
            &new_account.packed(),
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

bindings::export!(AuthDelegate with_types_in bindings);
