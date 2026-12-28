//! A TOKEN THE NODE PASSED OVER IS GIVEN UP (`forget-passed-over-for`,
//! gofractally/psibase#3440).
//!
//! host:auth keeps the token an app held for an account, and every request
//! the plugins make for that app goes out under it. THE NODE MAY NO LONGER
//! TAKE THAT TOKEN (it ran out, it was retired elsewhere, or the node takes
//! none made before the account's keys were replaced), and says so on the
//! request it refuses. The supervisor's own page reads that and asks here,
//! with the app and the very token that was refused. Then:
//!
//! - THE ACCOUNT IS THE ONE LOGGED IN TO THAT APP, as a log-out reads it
//!   (sign_out.rs). Nobody is: nothing is given up, and host:auth is not
//!   asked.
//! - host:auth's `forget-passed-over` is asked, AND NOTHING ELSE. It deletes
//!   the row kept for that account at the app where the row holds that very
//!   token, and no other row.
//!
//! IT IS NOT A SIGN-OUT. The node is asked nothing (it has said that the
//! token is no session: there is nothing to end, and the token is not sent
//! once more); no cookie is set or taken away; the account stays the one
//! logged in to the app and stays connected. The log-in that follows finds
//! no token kept and is signed anew, once (kept_token.rs).
//!
//! This file names nothing else of the plugin: what it asks of the host's
//! plugins is the trait `Host`. So it is under a test on the build machine's
//! own target (tests/kept_token.rs, in one played world with host:auth's
//! src/cookie.rs and the log-in), where a played host answers; the rest of
//! the plugin is built for wasm only.

/// What the give-up asks of the host's plugins.
pub trait Host {
    /// The account logged in to `app`.
    fn current_user(&mut self, app: &str) -> Option<String>;
    /// host:auth's `forget-passed-over`. `true`: the row kept for `user` at
    /// `app` held that very `token` and is deleted. `false`: it holds
    /// another token, or there is none; nothing changed.
    fn forget_passed_over(&mut self, user: &str, app: &str, token: &str) -> bool;
}

/// The token kept at `app` for the account logged in to it is given up,
/// where it is `token`. `true`: its row is deleted. `false`: nobody is
/// logged in to `app`, or what is kept there is another token or none.
pub fn give_up<H: Host>(host: &mut H, app: &str, token: &str) -> bool {
    match host.current_user(app) {
        Some(user) => host.forget_passed_over(&user, app, token),
        None => false,
    }
}
