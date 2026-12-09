use crate::bindings::host::accounts::admin as HostAccounts;
use crate::bindings::host::auth::api as HostAuth;
use crate::bindings::host::types::types::{Claim, Error};
use crate::bindings::transact::query_auth::api as QueryAuth;
use crate::errors::ErrorType::SessionExpired;

fn start_session(user: &str, app: &str, token: &str) {
    HostAuth::set_session(user, app, token);
    HostAccounts::set_current_user(user, app);
}

pub(crate) fn resume(user: &str, app: &str) -> Result<(), Error> {
    let Some(token) = HostAuth::get_active_query_token(app, user) else {
        return Err(SessionExpired(user).into());
    };
    start_session(user, app, &token);
    Ok(())
}

pub(crate) fn login(user: &str, app: &str, claim: Option<&Claim>) -> Result<(), Error> {
    let token = HostAuth::get_active_query_token(app, user)
        .map_or_else(|| QueryAuth::get_query_token(app, user, claim), Ok)?;
    start_session(user, app, &token);
    HostAccounts::connect(user, app);
    Ok(())
}

/// Clears the current user of `app` if their session has expired.
/// The cookie expires with the token, so it needs no clearing.
pub(crate) fn clear_expired(app: &str) {
    if let Some(user) = HostAccounts::get_current_user(app) {
        if HostAuth::get_active_query_token(app, &user).is_none() {
            HostAccounts::clear_current_user(app);
        }
    }
}

pub(crate) fn logout(app: &str) {
    if HostAccounts::get_current_user(app).is_some() {
        HostAuth::clear_cookie(app);
        HostAccounts::clear_current_user(app);
    }
}

pub(crate) fn disconnect(user: &str, app: &str) {
    if HostAccounts::get_current_user(app).as_deref() == Some(user) {
        HostAuth::clear_cookie(app);
    }
    HostAuth::forget_token(user, app);
    HostAccounts::disconnect(user, app);
}
