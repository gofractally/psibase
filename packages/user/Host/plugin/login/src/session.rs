use crate::bindings::host::accounts::admin as HostAccounts;
use crate::bindings::host::auth::api as HostAuth;
use crate::bindings::host::types::types::Error;
use crate::bindings::transact::query_auth::api as QueryAuth;

pub(crate) fn login(user: &str, app: &str) -> Result<(), Error> {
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
