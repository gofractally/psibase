//! REMOVING AN ACCOUNT FROM THIS DEVICE (`remove-account`).
//!
//! The account is disconnected from every app it is connected to, one by
//! one, and then from the app that stands for this device, after which it is
//! no longer one of the accounts known here. host:login's `disconnect` logs
//! the account out of an app it is logged in to first, and answers an error
//! where that app's session cookie could not be taken away.
//!
//! IT STOPS AT THE FIRST APP that could not be left, with that app's error:
//! the apps before it stay left, that app and those after it are untouched,
//! and THE ACCOUNT STAYS KNOWN to this device. The same call made again goes
//! on from there.
//!
//! (host:login's `disconnect` had no result once: a sign-out that could not
//! be done stopped the plugin, with no words.)
//!
//! This file names nothing else of the plugin: what it asks of host:login is
//! the trait `Login`. So it is under a test on the build machine's own
//! target, in host:login's tests/sign_out.rs, where host:login's own
//! `disconnect` answers over a played host; the rest of the plugin is built
//! for wasm only.

/// What `remove-account` asks of host:login.
pub trait Login {
    /// A failure, as host:login said it.
    type Failed;

    /// The apps `account` is connected to.
    fn connected_apps(&mut self, account: &str) -> Vec<String>;
    /// host:login's `disconnect`: `account` is disconnected from `app`, and
    /// logged out of it first where it is logged in. An error: it could not
    /// be logged out, and nothing changed.
    fn disconnect(&mut self, account: &str, app: &str) -> Result<(), Self::Failed>;
}

/// `account` is removed from this device. `device`: the app that stands for
/// this device (an account connected to it is known here).
pub fn remove_account<L: Login>(
    login: &mut L,
    account: &str,
    device: &str,
) -> Result<(), L::Failed> {
    for app in login.connected_apps(account) {
        login.disconnect(account, &app)?;
    }
    login.disconnect(account, device)
}
