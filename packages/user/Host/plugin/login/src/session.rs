use crate::bindings::auth_sig::plugin as AuthSig;
use crate::bindings::host::accounts::admin as HostAccounts;
use crate::bindings::host::auth::api as HostAuth;
use crate::bindings::host::crypto::keyvault as HostCrypto;
use crate::bindings::host::types::types::Error;
use crate::bindings::transact::query_auth::api as QueryAuth;
use crate::errors::ErrorType::{NotAnApp, SessionRefused};
use crate::helpers::HOST_APP;
use crate::kept_token;
use crate::passed_over;
use crate::sign_out;

/// The host's plugins and `transact:query-auth`, as `kept_token`, `sign_out`
/// and `passed_over` ask for them.
struct Plugins;

impl kept_token::Host for Plugins {
    type Failed = Error;

    fn current_user(&mut self, app: &str) -> Option<String> {
        HostAccounts::get_current_user(app)
    }

    fn kept_token(&mut self, app: &str, user: &str) -> Option<String> {
        HostAuth::get_active_query_token(app, user)
    }

    fn sign_in(&mut self, app: &str, user: &str) -> Result<String, Error> {
        QueryAuth::get_query_token(app, user)
    }

    fn set_session(&mut self, user: &str, app: &str, token: &str) -> Result<bool, Error> {
        HostAuth::set_session(user, app, token)
    }

    fn retire_user_token(&mut self, user: &str, app: &str) {
        HostAuth::retire_user_token(user, app);
    }

    fn set_current_user(&mut self, user: &str, app: &str) {
        HostAccounts::set_current_user(user, app);
    }

    fn connect(&mut self, user: &str, app: &str) {
        HostAccounts::connect(user, app);
    }

    fn new_token_refused(&mut self, words: String) -> Error {
        SessionRefused(words).into()
    }

    fn not_an_app(&mut self, words: String) -> Error {
        NotAnApp(words).into()
    }
}

/// `user` is logged in to `app` (kept_token.rs: the token kept for the app
/// where the node still takes it, a log-in signed anew where it does not).
pub(crate) fn login(user: &str, app: &str) -> Result<(), Error> {
    kept_token::login(&mut Plugins, user, app)
}

impl sign_out::Host for Plugins {
    type Failed = Error;

    fn current_user(&mut self, app: &str) -> Option<String> {
        HostAccounts::get_current_user(app)
    }

    fn clear_session(&mut self, user: &str, app: &str) -> Result<(), Error> {
        HostAuth::clear_session(user, app)
    }

    fn clear_current_user(&mut self, app: &str) {
        HostAccounts::clear_current_user(app);
    }

    fn disconnect(&mut self, user: &str, app: &str) {
        HostAccounts::disconnect(user, app);
    }

    fn connected_accounts(&mut self, app: &str) -> Vec<String> {
        HostAccounts::get_connected_accounts(app)
    }

    fn connected_apps(&mut self, account: &str) -> Vec<String> {
        HostAccounts::get_connected_apps(account)
    }

    fn remove_connected_app(&mut self, account: &str, app: &str) {
        HostAccounts::remove_connected_app(account, app);
    }

    fn delete_key(&mut self, account: &str) {
        // The key that is stored is the one for the account's active key, as
        // the chain has it now. If that cannot be found out (the account is
        // gone, or the node cannot be reached), the account is forgotten all
        // the same.
        if let Ok(Some(public_key)) = AuthSig::queries::get_pubkey(account) {
            if let Ok(der) = HostCrypto::to_der(&public_key) {
                let _ = HostCrypto::delete_key(&der);
            }
        }
    }
}

/// Whoever is logged in to `app` is logged out of it (sign_out.rs: an error,
/// and nothing changed, where the app's cookie could not be taken away).
pub(crate) fn logout(app: &str) -> Result<(), Error> {
    sign_out::logout(&mut Plugins, app)
}

/// `user` is disconnected from `app`, and logged out of it first where it is
/// the account logged in (sign_out.rs).
pub(crate) fn disconnect(user: &str, app: &str) -> Result<(), Error> {
    sign_out::disconnect(&mut Plugins, user, app)
}

/// `account`, and the key stored for it, are removed from this device
/// (sign_out.rs: it stops at the first app that could not be left).
pub(crate) fn forget_account(account: &str) -> Result<(), Error> {
    sign_out::forget_account(&mut Plugins, account, HOST_APP)
}

impl passed_over::Host for Plugins {
    fn current_user(&mut self, app: &str) -> Option<String> {
        HostAccounts::get_current_user(app)
    }

    fn forget_passed_over(&mut self, user: &str, app: &str, token: &str) -> bool {
        HostAuth::forget_passed_over(user, app, token)
    }
}

/// `token` is given up where it is the one kept at `app` for the account
/// logged in to it (passed_over.rs: the node is asked nothing, and nobody is
/// logged out).
pub(crate) fn forget_passed_over(app: &str, token: &str) -> bool {
    passed_over::give_up(&mut Plugins, app, token)
}
