use crate::bindings::accounts::query::api as AccountsQuery;
use crate::bindings::auth_any::plugin::session as AuthAny;
use crate::bindings::auth_none::plugin::session as AuthNone;
use crate::bindings::auth_recover::plugin::session as AuthRecover;
use crate::bindings::auth_sig::plugin::session as AuthSig;
use crate::bindings::exports::host::login_prompt::api::Credential;
use crate::bindings::host::types::types::Error;
use crate::errors::ErrorType::{AccountNotFound, UnsupportedAuthService};

fn import_credential(credential: &Credential) -> Result<(), Error> {
    let (account, key) = (&credential.account, &credential.key);
    let Some(details) = AccountsQuery::get_account(account)? else {
        return Err(AccountNotFound(account.clone()).into());
    };

    match details.auth_service.as_str() {
        "auth-sig" => AuthSig::add_account(account, key),
        "auth-any" => AuthAny::add_account(account, key),
        "auth-none" => AuthNone::add_account(account, key),
        "auth-rcovr" => AuthRecover::add_account(account, key),
        service => Err(UnsupportedAuthService(service.to_string()).into()),
    }
}

/// Adds each credential's account to this device through the account's auth service.
/// Returns the accounts that could not be added, with the reason for each.
pub fn import_existing(credentials: Vec<Credential>) -> Result<(), Vec<(String, Error)>> {
    let invalid_accounts: Vec<_> = credentials
        .into_iter()
        .filter_map(|credential| {
            import_credential(&credential)
                .err()
                .map(|e| (credential.account, e))
        })
        .collect();

    if invalid_accounts.is_empty() {
        Ok(())
    } else {
        Err(invalid_accounts)
    }
}
