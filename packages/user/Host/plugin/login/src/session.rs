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
    let token = match HostAuth::get_active_query_token(app, user) {
        Some(t) => t,
        None => QueryAuth::get_query_token(app, user)?,
    };
    start_session(user, app, &token);
    HostAccounts::connect(user, app);
    Ok(())
}

pub(crate) fn logout(app: &str) {
    if let Some(user) = HostAccounts::get_current_user(app) {
        HostAuth::clear_session(&user, app);
        HostAccounts::clear_current_user(app);
    }
}

pub(crate) fn disconnect(user: &str, app: &str) {
    if HostAccounts::get_current_user(app).as_deref() == Some(user) {
        HostAuth::clear_session(user, app);
        HostAccounts::revoke_login(user, app);
    }
    HostAccounts::disconnect(user, app);
}
