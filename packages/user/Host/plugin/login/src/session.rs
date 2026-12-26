use crate::bindings::host::accounts::admin as HostAccounts;
use crate::bindings::host::auth::api as HostAuth;
use crate::bindings::host::types::types::Error;
use crate::bindings::transact::query_auth::api as QueryAuth;
use crate::errors::ErrorType::SessionRefused;
use crate::kept_token;

/// The host's plugins and `transact:query-auth`, as `kept_token` asks for
/// them.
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
}

/// `user` is logged in to `app` (kept_token.rs: the token kept for the app
/// where the node still takes it, a log-in signed anew where it does not).
pub(crate) fn login(user: &str, app: &str) -> Result<(), Error> {
    kept_token::login(&mut Plugins, user, app)
}

pub(crate) fn logout(app: &str) {
    if let Some(user) = HostAccounts::get_current_user(app) {
        HostAuth::clear_session(&user, app);
    }
    HostAccounts::clear_current_user(app);
}

pub(crate) fn disconnect(user: &str, app: &str) {
    if HostAccounts::revoke_login(user, app) {
        HostAuth::clear_session(user, app);
    }
    HostAccounts::disconnect(user, app);
}
