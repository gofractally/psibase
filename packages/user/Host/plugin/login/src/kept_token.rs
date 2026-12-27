//! LOGGING IN TO AN APP: THE TOKEN KEPT FOR IT, AND THE ONE SIGNED ANEW.
//!
//! host:auth keeps the token an app held for an account, and a log-in uses
//! it again where there is one: no key signs for it. THE NODE MAY NO LONGER
//! TAKE THAT TOKEN (it ran out, it was retired elsewhere, or the node takes
//! none made before the account's keys were replaced). host:auth's
//! `set-session` says so (`false`) and has dropped the token it kept. Then:
//!
//! - THE LOG-IN IS SIGNED ANEW, ONCE (`transact:query-auth`), and the new
//!   token is set.
//! - Where the node refuses the new token too, the log-in fails in words.
//!   Nothing is signed a second time.
//! - Where the cookie door answered otherwise or was not reached, or the
//!   sign-in failed (this device keeps no key the network takes for the
//!   account: the sign-in pages' asking begins there), the log-in fails in
//!   the words of what failed.
//!
//! A LOG-IN THAT FAILS LEAVES THE APP WITH WHOEVER WAS LOGGED IN BEFORE: the
//! token of the account logged in before is retired, the app's current user
//! is set and the account is connected only after the app's cookie was set.
//!
//! (A token the node refused was once taken for a cookie that was set: the
//! app was recorded as logged in as the account, with no session at its
//! host, and the token of the account logged in before it was retired.)
//!
//! NO ACCOUNT IS LOGGED IN TO ONE OF THE NODE'S OWN SERVICES (node_own.rs,
//! gofractally/psibase#3386): such a log-in fails in words before anything
//! above is asked or done.
//!
//! This file names nothing else of the plugin but that rule: what it asks of
//! the host's plugins and of `transact:query-auth` is the trait `Host`. So it
//! is under a test on the build machine's own target (tests/kept_token.rs,
//! and tests/adopt.rs for that refusal), where a played host answers; the
//! rest of the plugin is built for wasm only.

use crate::node_own::refused;

/// What a log-in asks of the host's plugins and of `transact:query-auth`.
pub trait Host {
    /// A failure, as the plugin that failed said it.
    type Failed;

    /// The account logged in to `app`.
    fn current_user(&mut self, app: &str) -> Option<String>;
    /// The token host:auth keeps for `user` at `app`.
    fn kept_token(&mut self, app: &str, user: &str) -> Option<String>;
    /// A log-in of `user` to `app`, signed now: its token.
    fn sign_in(&mut self, app: &str, user: &str) -> Result<String, Self::Failed>;
    /// host:auth's `set-session`. `true`: the app's cookie is `token`, and
    /// it is the token kept. `false`: the node says `token` is no session;
    /// no cookie was set, and host:auth dropped the row that held it.
    fn set_session(&mut self, user: &str, app: &str, token: &str) -> Result<bool, Self::Failed>;
    /// The token `app` held for `user` is retired and forgotten. The app's
    /// cookie is not touched.
    fn retire_user_token(&mut self, user: &str, app: &str);
    /// `user` is the account logged in to `app`.
    fn set_current_user(&mut self, user: &str, app: &str);
    /// `user` is connected to `app`.
    fn connect(&mut self, user: &str, app: &str);
    /// The error for: the node refused the token of a log-in signed a moment
    /// ago. `words`: `refused_words`.
    fn new_token_refused(&mut self, words: String) -> Self::Failed;
    /// The error for: the app named is one of the node's own services.
    /// `words`: node_own.rs `refused`.
    fn not_an_app(&mut self, words: String) -> Self::Failed;
}

/// What a log-in says where the node refused the token it had just signed.
pub fn refused_words(user: &str, app: &str) -> String {
    format!(
        "Could not log {user} in to {app}: the network did not take the new sign-in. Nothing was changed."
    )
}

/// `user` is logged in to `app`.
pub fn login<H: Host>(host: &mut H, user: &str, app: &str) -> Result<(), H::Failed> {
    // NOT TO ONE OF THE NODE'S OWN SERVICES: refused before the token kept
    // is looked for, so no cookie is asked for and nothing is signed.
    if let Some(words) = refused(app) {
        return Err(host.not_an_app(words));
    }

    let previous = host.current_user(app).filter(|p| p != user);

    // The app's cookie is set before the log-in is recorded, so that a
    // failure in there leaves the app with whoever was logged in before
    // rather than with a user that has no token.
    let kept_is_set = match host.kept_token(app, user) {
        Some(token) => host.set_session(user, app, &token)?,
        None => false,
    };
    if !kept_is_set {
        // SIGNED ANEW, ONCE: a new token the node refuses is not tried for
        // again.
        let token = host.sign_in(app, user)?;
        if !host.set_session(user, app, &token)? {
            return Err(host.new_token_refused(refused_words(user, app)));
        }
    }

    // An app is one account at a time (gofractally/psibase#2328). The
    // token it held for the account before is retired, so nothing that
    // still has it can go on acting as that account in this app. The
    // app's cookie is already the new account's: only the stored token
    // is given up here, not the cookie.
    if let Some(previous) = previous {
        host.retire_user_token(&previous, app);
    }

    host.set_current_user(user, app);
    host.connect(user, app);
    Ok(())
}
