use crate::bindings::accounts::query::api as AccountsQuery;
use crate::bindings::auth_any::plugin::session as AuthAny;
use crate::bindings::auth_none::plugin::session as AuthNone;
use crate::bindings::auth_recover::plugin::session as AuthRecover;
use crate::bindings::auth_sig::plugin::session as AuthSig;
use crate::bindings::exports::host::login_prompt::api::Credential;
use crate::bindings::host::login::admin as HostLoginAdmin;
use crate::bindings::host::types::types::{Claim, Error, Pem};
use crate::errors::ErrorType::{AccountNotFound, UnsupportedAuthService};
use crate::HOST_APP;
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

    fn import_credential(&self, account: &str, key: &Pem) -> Result<(), Error> {
        match self {
            Self::AuthSig => AuthSig::import_credential(account, key),
            Self::AuthAny => AuthAny::import_credential(account, key),
            Self::AuthNone => AuthNone::import_credential(account, key),
            Self::AuthRecover => AuthRecover::import_credential(account, key),
        }
    }

    fn login_claim(&self, account: &str) -> Result<Option<Claim>, Error> {
        match self {
            Self::AuthSig => AuthSig::login_claim(account),
            Self::AuthAny => AuthAny::login_claim(account),
            Self::AuthNone => AuthNone::login_claim(account),
            Self::AuthRecover => AuthRecover::login_claim(account),
        }
    }
}

fn import_credential(credential: &Credential) -> Result<(), Error> {
    let account = &credential.account;
    AuthService::of(account)?.import_credential(account, &credential.key)?;
    HostLoginAdmin::connect(account, HOST_APP);
    Ok(())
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

/// Logs `account` into `app` with the login claim from the account's auth service.
pub fn login(account: &str, app: &str) -> Result<(), Error> {
    let claim = AuthService::of(account)?.login_claim(account)?;
    HostLoginAdmin::login_to_app(account, app, claim.as_ref())
}
