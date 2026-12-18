use crate::bindings::host::accounts::admin as HostAccounts;
use crate::bindings::host::auth::api as HostAuth;
use crate::bindings::host::types::types::Error;
use crate::bindings::transact::query_auth::api as QueryAuth;

pub(crate) fn login(user: &str, app: &str) -> Result<(), Error> {
    // A current user whose session has expired would have host:http refuse
    // the queries that minting a new token makes.
    clear_expired(app);
    let previous = HostAccounts::get_current_user(app).filter(|p| p != user);

    // Get the user's query token and set the app's cookie before recording
    // the login, so that a failure (or a trap) in there leaves the app with
    // whoever was logged in before rather than with a user that has no token.
    let token = match HostAuth::get_active_query_token(app, user) {
        Some(token) => token,
        None => QueryAuth::get_query_token(app, user)?,
    };
    HostAuth::set_session(user, app, &token);

    // An app is one account at a time (gofractally/psibase#2328). The
    // token it held for the account before is retired, so nothing that
    // still has it can go on acting as that account in this app. The
    // app's cookie is already the new account's: only the stored token
    // is given up here, not the cookie.
    if let Some(previous) = previous {
        HostAuth::retire_user_token(&previous, app);
    }

    HostAccounts::set_current_user(user, app);
    HostAccounts::connect(user, app);
    Ok(())
}

/// Clears the current user of `app` if their session has expired. The cookie
/// expires with the token, so it needs no clearing.
pub(crate) fn clear_expired(app: &str) {
    if let Some(user) = HostAccounts::get_current_user(app) {
        if HostAuth::get_active_query_token(app, &user).is_none() {
            HostAccounts::clear_current_user(app);
        }
    }
}

pub(crate) fn logout(app: &str) {
    if let Some(user) = HostAccounts::get_current_user(app) {
        HostAuth::clear_session(&user, app);
    }
    HostAccounts::clear_current_user(app);
}

pub(crate) fn disconnect(user: &str, app: &str) {
    if HostAccounts::get_current_user(app).as_deref() == Some(user) {
        HostAuth::clear_session(user, app);
    } else {
        HostAuth::retire_user_token(user, app);
    }
    HostAccounts::disconnect(user, app);
}
