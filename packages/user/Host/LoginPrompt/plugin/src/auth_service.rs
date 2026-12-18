use crate::bindings::accounts::query::api as AccountsQuery;
use crate::bindings::auth_delegate::plugin::session as AuthDelegate;
use crate::bindings::auth_none::plugin::session as AuthNone;
use crate::bindings::auth_sig::plugin::session as AuthSig;
use crate::bindings::host::types::types::{Claim, Error, Pem};
use crate::errors::ErrorType::{AccountNotFound, UnsupportedAuthService};

fn auth_service(account: &str) -> Result<String, Error> {
    AccountsQuery::get_account(account)?
        .map(|details| details.auth_service)
        .ok_or_else(|| AccountNotFound(account.to_string()).into())
}

pub fn import_credential(account: &str, key: &Pem) -> Result<(), Error> {
    match auth_service(account)?.as_str() {
        "auth-sig" => AuthSig::import_credential(account, key),
        "auth-any" => Ok(()),
        "auth-none" => AuthNone::import_credential(account, key),
        "auth-delg" => AuthDelegate::import_credential(account, key),
        service => Err(UnsupportedAuthService(service.to_string()).into()),
    }
}

pub fn login_claim(account: &str) -> Result<Option<Claim>, Error> {
    match auth_service(account)?.as_str() {
        "auth-sig" => AuthSig::login_claim(account),
        "auth-any" => Ok(None),
        "auth-none" => AuthNone::login_claim(account),
        "auth-delg" => AuthDelegate::login_claim(account),
        service => Err(UnsupportedAuthService(service.to_string()).into()),
    }
}
