//! LOGGING OUT OF AN APP, DISCONNECTING AN ACCOUNT FROM ONE, AND FORGETTING
//! AN ACCOUNT ON THIS DEVICE.
//!
//! Each of the three ends an account's session at an app through host:auth's
//! `clear-session`, which takes the session cookie at the app's host away
//! FIRST and answers an error where it could not (the cookie door answered
//! otherwise, or was not reached). A SIGN-OUT WHOSE COOKIE WAS NOT TAKEN AWAY
//! FAILS IN THOSE WORDS AND CHANGES NOTHING: the account is still the app's
//! user and still connected to it, and host:auth still keeps its token, so
//! the same call made again can still do all of it.
//!
//! FORGETTING AN ACCOUNT goes through the account's apps one by one and
//! STOPS AT THE FIRST whose cookie could not be taken away, with that app's
//! error. The apps before it stay left; that app and those after it are
//! untouched; the account stays known to this device and ITS KEY IS NOT
//! DELETED. The same call made again goes on from there.
//!
//! (Once the app was recorded as left before its cookie was asked for, and
//! the account's token was forgotten whatever the door had answered; a
//! request that was not answered stopped the plugin there, with half of it
//! done and no words.)
//!
//! This file names nothing else of the plugin: what it asks of the host's
//! plugins is the trait `Host`. So it is under a test on the build machine's
//! own target (tests/sign_out.rs), where a played host answers; the rest of
//! the plugin is built for wasm only.

/// What a sign-out asks of the host's plugins.
pub trait Host {
    /// A failure, as the plugin that failed said it.
    type Failed;

    /// The account logged in to `app`.
    fn current_user(&mut self, app: &str) -> Option<String>;
    /// host:auth's `clear-session`. `Ok`: the host of `app` has no session
    /// cookie any more, and the token kept for `user` there is retired and
    /// forgotten. An error: nothing changed.
    fn clear_session(&mut self, user: &str, app: &str) -> Result<(), Self::Failed>;
    /// Nobody is logged in to `app`.
    fn clear_current_user(&mut self, app: &str);
    /// `user` is not connected to `app` any more.
    fn disconnect(&mut self, user: &str, app: &str);
    /// The accounts connected to `app`.
    fn connected_accounts(&mut self, app: &str) -> Vec<String>;
    /// The apps `account` is connected to.
    fn connected_apps(&mut self, account: &str) -> Vec<String>;
    /// `app` is not one of the apps `account` is connected to any more.
    fn remove_connected_app(&mut self, account: &str, app: &str);
    /// The private key stored for the active key of `account` is deleted
    /// from the key vault, where there is one.
    fn delete_key(&mut self, account: &str);
}

/// Whoever is logged in to `app` is logged out of it. Nothing happens where
/// nobody is.
pub fn logout<H: Host>(host: &mut H, app: &str) -> Result<(), H::Failed> {
    if let Some(user) = host.current_user(app) {
        // The cookie before the record: a failure in there leaves the app
        // with its user, and the call can be made again.
        host.clear_session(&user, app)?;
        host.clear_current_user(app);
    }
    Ok(())
}

/// `user` is disconnected from `app`, and logged out of it first where it is
/// the account logged in.
pub fn disconnect<H: Host>(host: &mut H, user: &str, app: &str) -> Result<(), H::Failed> {
    if host.current_user(app).as_deref() == Some(user) {
        host.clear_session(user, app)?;
        host.clear_current_user(app);
    }
    host.disconnect(user, app);
    Ok(())
}

/// `account`, and the key stored for it, are removed from this device.
/// Nothing happens for an account that is not known here. `device`: the app
/// that stands for this device (an account connected to it is known here).
pub fn forget_account<H: Host>(host: &mut H, account: &str, device: &str) -> Result<(), H::Failed> {
    if !host
        .connected_accounts(device)
        .iter()
        .any(|known| known == account)
    {
        return Ok(());
    }
    // Out of every app first: a logout needs nothing that is removed below.
    // IT STOPS AT THE FIRST APP that could not be left: the account stays
    // known and its key stays, so that the call made again goes on from
    // there.
    for app in host.connected_apps(account) {
        disconnect(host, account, &app)?;
        host.remove_connected_app(account, &app);
    }
    disconnect(host, account, device)?;

    host.delete_key(account);
    Ok(())
}
