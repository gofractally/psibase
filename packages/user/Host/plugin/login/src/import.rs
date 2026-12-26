use crate::adopt;
use crate::bindings::accounts::query::api as AccountsQuery;
use crate::bindings::auth_sig::plugin as AuthSig;
use crate::bindings::exports::host::login::admin::Credential;
use crate::bindings::host::accounts::admin as HostAccounts;
use crate::bindings::host::types::types::Error;
use crate::errors::ErrorType::{
    AccountNotFound, AuthorizationFailed, NotAnApp, UnknownAccount, UnsupportedAuthService,
};
use crate::helpers::HOST_APP;
use crate::session;

/// The plugins, as `adopt` asks for them.
struct Plugins;

impl adopt::Host for Plugins {
    type Failed = Error;

    fn check_account(&mut self, account: &str) -> Result<(), Error> {
        let Some(details) = AccountsQuery::get_account(account)? else {
            return Err(AccountNotFound(account.to_string()).into());
        };
        if details.auth_service != "auth-sig" {
            return Err(UnsupportedAuthService(details.auth_service).into());
        }
        Ok(())
    }

    // THE KEY IS HANDED TO auth-sig AS A `&String`, here and in `import_key`.
    // Its type in auth-sig's wit is a named one (`pem`, a string), and the
    // bindings take it as `&Pem` or as `&str`, by the generator that wrote
    // them: a `&String` is taken by both, a `&str` only by the second.
    fn check_key(&mut self, account: &str, key: &str) -> Result<(), Error> {
        let key = key.to_string();
        if !AuthSig::api::can_authorize(&key, account) {
            return Err(AuthorizationFailed(account.to_string()).into());
        }
        Ok(())
    }

    fn import_key(&mut self, key: &str) -> Result<(), Error> {
        let key = key.to_string();
        AuthSig::keyvault::import_key(&key)?;
        Ok(())
    }

    fn known(&mut self, account: &str) -> Result<(), Error> {
        if !known_accounts().iter().any(|known| known == account) {
            return Err(UnknownAccount(account.to_string()).into());
        }
        Ok(())
    }

    fn make_known(&mut self, account: &str) {
        HostAccounts::connect(account, HOST_APP);
    }

    fn login(&mut self, account: &str, app: &str) -> Result<(), Error> {
        session::login(account, app)
    }

    fn add_connected_app(&mut self, account: &str, app: &str) {
        HostAccounts::add_connected_app(account, app);
    }

    fn not_an_app(&mut self, words: String) -> Error {
        NotAnApp(words).into()
    }
}

/// Adopts an account with the key the visitor gave for it. Nothing is stored
/// unless every check passes (adopt.rs).
pub fn adopt_account(account: String, private_key: String, app: &str) -> Result<(), Error> {
    adopt::adopt_account(&mut Plugins, &account, &private_key, app)
}

/// Adopts an account whose active key the key vault holds already. Nothing is
/// stored unless the login, which that key signs, succeeds (adopt.rs).
pub fn adopt_vault_account(account: String, app: &str) -> Result<(), Error> {
    adopt::adopt_vault_account(&mut Plugins, &account, app)
}

/// The accounts known to this device
pub fn known_accounts() -> Vec<String> {
    HostAccounts::get_connected_accounts(HOST_APP)
}

/// Logs a known account in to `app` and connects the two. Nothing changes
/// if the login fails (adopt.rs).
pub fn login_for(app: &str, account: &str) -> Result<(), Error> {
    adopt::login_for(&mut Plugins, app, account)
}

fn import_credential(credential: &Credential) -> Result<(), Error> {
    let account = &credential.account;
    let Some(details) = AccountsQuery::get_account(account)? else {
        return Err(AccountNotFound(account.clone()).into());
    };

    match details.auth_service.as_str() {
        "auth-any" => {}
        "auth-sig" => {
            if !AuthSig::api::can_authorize(&credential.key, account) {
                return Err(AuthorizationFailed(account.clone()).into());
            }
            AuthSig::keyvault::import_key(&credential.key)?;
        }
        service => return Err(UnsupportedAuthService(service.to_string()).into()),
    }

    HostAccounts::connect(account, HOST_APP);
    Ok(())
}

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
