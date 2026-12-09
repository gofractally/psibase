use crate::bindings::accounts::query::api as AccountsQuery;
use crate::bindings::auth_any::plugin::session as AuthAny;
use crate::bindings::auth_none::plugin::session as AuthNone;
use crate::bindings::auth_recover::plugin::session as AuthRecover;
use crate::bindings::auth_sig::plugin::session as AuthSig;
use crate::bindings::exports::host::login_prompt::api::Credential;
use crate::bindings::host::types::types::{Error, Pem};
use crate::errors::ErrorType::{AccountNotFound, UnsupportedAuthService};
use psibase::services::{auth_any, auth_none, auth_recover, auth_sig};
use psibase::AccountNumber;

/// Auth services whose plugin can add accounts to this device and log them in.
enum AuthService {
    AuthSig,
    AuthAny,
    AuthNone,
    AuthRecover,
}

impl AuthService {
    fn of(account: &str) -> Result<Self, Error> {
        let Some(details) = AccountsQuery::get_account(account)? else {
            return Err(AccountNotFound(account.to_string()).into());
        };

        match AccountNumber::from_exact(&details.auth_service) {
            Ok(auth_sig::SERVICE) => Ok(Self::AuthSig),
            Ok(auth_any::SERVICE) => Ok(Self::AuthAny),
            Ok(auth_none::SERVICE) => Ok(Self::AuthNone),
            Ok(auth_recover::SERVICE) => Ok(Self::AuthRecover),
            _ => Err(UnsupportedAuthService(details.auth_service).into()),
        }
    }

    fn add_account(&self, account: &str, key: &Pem) -> Result<(), Error> {
        match self {
            Self::AuthSig => AuthSig::add_account(account, key),
            Self::AuthAny => AuthAny::add_account(account, key),
            Self::AuthNone => AuthNone::add_account(account, key),
            Self::AuthRecover => AuthRecover::add_account(account, key),
        }
    }

    fn login(&self, account: &str) -> Result<(), Error> {
        match self {
            Self::AuthSig => AuthSig::login(account),
            Self::AuthAny => AuthAny::login(account),
            Self::AuthNone => AuthNone::login(account),
            Self::AuthRecover => AuthRecover::login(account),
        }
    }
}

fn import_credential(credential: &Credential) -> Result<(), Error> {
    AuthService::of(&credential.account)?.add_account(&credential.account, &credential.key)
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

/// Logs `account` into the active app through the account's auth service.
pub fn login(account: &str) -> Result<(), Error> {
    AuthService::of(account)?.login(account)
}
