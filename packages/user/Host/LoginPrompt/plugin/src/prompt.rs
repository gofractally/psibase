//! THE LOGIN PROMPT: what `can-create-account`, `create-account` and
//! `connect-account` answer.
//!
//! - `can-create-account`: an account can be created here exactly where an
//!   account is logged in to the app the prompt is for. Nothing else is asked,
//!   so the answer has no failure of its own.
//! - `create-account`: the account that is logged in creates the new one. It
//!   asks `can_create_account`, so the two cannot come apart: with nobody
//!   logged in the answer is "Cannot create account" and nothing is made. A
//!   creation that failed is the error as it was said, not "Cannot create
//!   account".
//! - `connect-account` connects the account and logs it in, AND NOTHING ELSE.
//!   A LOG-IN THAT FAILED IS THE ERROR, and the connection is taken back.
//!   (The failure was dropped once, and the call answered as after a log-in.)
//!
//! This file names nothing else of the plugin: what it asks of the host's
//! plugins and of the auth plugin is the trait `Prompt`. So it is under a
//! test on the build machine's own target (tests/prompt.rs), where a played
//! host answers; the rest of the plugin is built for wasm only.

/// What the exports ask of the host's plugins and the auth plugin.
pub trait Prompt {
    /// A failure, as the plugin that failed said it.
    type Failed;

    /// Whether an account is logged in to the app the prompt is for.
    fn is_logged_in(&mut self) -> bool;
    /// The account that is logged in creates the account. The new private key.
    fn create_as_user(&mut self, name: &str) -> Result<String, Self::Failed>;
    /// The error for: nobody is logged in, so no account can be created.
    fn cannot_create(&mut self) -> Self::Failed;
    /// The account is connected to the app.
    fn connect(&mut self, account: &str);
    /// The account is logged in to the app.
    fn log_in(&mut self, account: &str) -> Result<(), Self::Failed>;
    /// The account's connection to the app is taken back.
    fn disconnect(&mut self, account: &str);
}

/// `can-create-account`.
pub fn can_create_account<P: Prompt>(prompt: &mut P) -> bool {
    prompt.is_logged_in()
}

/// `create-account`: the new account's private key.
pub fn create_account<P: Prompt>(prompt: &mut P, name: &str) -> Result<String, P::Failed> {
    if can_create_account(prompt) {
        return prompt.create_as_user(name);
    }
    Err(prompt.cannot_create())
}

/// `connect-account`: the account is connected and logged in.
pub fn connect_account<P: Prompt>(prompt: &mut P, account: &str) -> Result<(), P::Failed> {
    prompt.connect(account);
    if let Err(failed) = prompt.log_in(account) {
        prompt.disconnect(account);
        return Err(failed);
    }
    Ok(())
}
