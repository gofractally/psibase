use crate::bindings::host::accounts::admin as HostAccounts;
use crate::bindings::host::auth::api as HostAuth;
use crate::bindings::host::types::types::Error;
use crate::bindings::transact::query_auth::api as QueryAuth;
use crate::errors::ErrorType::SessionExpired;

fn start_session(user: &str, app: &str, token: &str) {
    HostAuth::set_session(user, app, token);
    HostAccounts::set_current_user(user, app);
}

/// Logs `user` into `app` with its cached query token; never mints.
pub(crate) fn resume(user: &str, app: &str) -> Result<(), Error> {
    let Some(token) = HostAuth::get_active_query_token(app, user) else {
        return Err(SessionExpired(user).into());
    };
    start_session(user, app, &token);
    Ok(())
}

pub(crate) fn login(user: &str, app: &str) -> Result<(), Error> {
    let token = HostAuth::get_active_query_token(app, user)
        .map_or_else(|| QueryAuth::get_query_token(app, user), Ok)?;
    start_session(user, app, &token);
    HostAccounts::connect(user, app);
    Ok(())
}

/// Clears the current user and the session cookie for `app`. The cached
/// token and the connection stay, so a later direct login resumes without
/// a prompt until the token expires.
pub(crate) fn logout(app: &str) {
    if HostAccounts::get_current_user(app).is_some() {
        HostAuth::clear_cookie(app);
        HostAccounts::clear_current_user(app);
    }
}

pub(crate) fn disconnect(user: &str, app: &str) {
    let is_current_user = HostAccounts::get_current_user(app).as_deref() == Some(user);
    HostAuth::forget_token(user, app, is_current_user);
    HostAccounts::revoke_login(user, app);
    HostAccounts::disconnect(user, app);
    HostAccounts::remove_connected_app(user, app);
}
