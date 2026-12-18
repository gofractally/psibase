use crate::bindings::host::accounts::admin as HostAccounts;
use crate::bindings::host::auth::api as HostAuth;
use crate::bindings::host::types::types::{Claim, Error};
use crate::query_token;

fn start(user: &str, app: &str, token: &str) {
    clear_expired(app);
    let previous = HostAccounts::get_current_user(app).filter(|p| p != user);

    // The app's cookie is set before the login is recorded, so that a trap in
    // there leaves the app with whoever was logged in before rather than with
    // a user that has no token.
    HostAuth::set_session(user, app, token);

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
}

fn resume(user: &str, app: &str, token: Option<String>) -> bool {
    let Some(token) = token else {
        return false;
    };
    start(user, app, &token);
    true
}

pub(crate) fn resume_recent(user: &str, app: &str) -> bool {
    resume(user, app, HostAuth::get_recent_query_token(app, user))
}

pub(crate) fn resume_live(user: &str, app: &str) -> bool {
    resume(user, app, HostAuth::get_active_query_token(app, user))
}

pub(crate) fn mint(user: &str, app: &str, claim: Option<&Claim>) -> Result<(), Error> {
    let token = query_token::mint(app, user, claim)?;
    start(user, app, &token);
    Ok(())
}

/// As `mint`, but with the token `app` holds for `user` while it is usable
/// if no new one can be had.
pub(crate) fn login(user: &str, app: &str, claim: Option<&Claim>) -> Result<(), Error> {
    mint(user, app, claim).or_else(|e| resume_live(user, app).then_some(()).ok_or(e))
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
