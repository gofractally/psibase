use crate::bindings::host::accounts::admin as HostAccounts;
use crate::bindings::host::auth::api as HostAuth;
use crate::bindings::host::types::types::{Claim, Error};
use crate::bindings::transact::query_auth::api as QueryAuth;

pub(crate) fn login(user: &str, app: &str, claim: Option<&Claim>) -> Result<(), Error> {
    let token = match HostAuth::get_active_query_token(app, user) {
        Some(t) => t,
        None => QueryAuth::get_query_token(app, user, claim)?,
    };
    HostAuth::set_session(user, app, &token);
    HostAccounts::connect(user, app);
    HostAccounts::set_current_user(user, app);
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
