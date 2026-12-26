//! THE LOGIN PROMPT AND THE ACTIVE INVITE: what `can-create-account`,
//! `create-account`, `connect-account` and `accept-invite` answer.
//!
//! The invite plugin answers a read of the invite that FAILED as an error
//! (`invite:plugin/redemption`). The exports hand it on, each in its
//! `result`:
//!
//! - `can-create-account`: a failed read is the error. It is never `false`:
//!   "no account can be created here" is an answer about an invite, and none
//!   was read.
//! - `create-account`: a failed read is the error. It is not "Cannot create
//!   account", which is said only where nobody is logged in and the invite
//!   plugin answers that no invite can make one.
//!
//! THE SIGN-IN AND THE INVITE ARE TWO CALLS. What a call wrote outside its
//! transaction is kept where the call fails (the supervisor writes it down
//! all the same), and an acceptance is only ADDED to the transaction here: it
//! is sent after the plugin has answered. So one call that logged in and
//! then accepted could fail with the log-in standing, and nothing in it could
//! tell its caller which of the two had happened. Apart, each failure says
//! one thing:
//!
//! - `connect-account` connects the account and logs it in, AND NOTHING ELSE.
//!   It does not read the invite and does not accept it: an invite cannot
//!   stand between a person and their sign-in. A LOG-IN THAT FAILED IS THE
//!   ERROR, and the connection is taken back. (The failure was dropped once,
//!   and the call answered as after a log-in.)
//! - `accept-invite` accepts the active invite as the account that is logged
//!   in, and touches nothing of the log-in. No invite: nothing to do, and no
//!   error. Nobody logged in, a read of the invite that failed, an acceptance
//!   that could not be added: the error, with nothing added.
//!
//! This file names nothing else of the plugin: what it asks of the host's
//! plugins and of the invite plugin is the trait `Prompt`. So it is under a
//! test on the build machine's own target (tests/invited.rs), where a played
//! host answers; the rest of the plugin is built for wasm only.

/// What the exports ask of the host's plugins and the invite plugin.
pub trait Prompt {
    /// A failure, as the plugin that failed said it.
    type Failed;

    /// Whether an account is logged in to the app the prompt is for.
    fn is_logged_in(&mut self) -> bool;
    /// The active invite, as the invite plugin answers it. `None`: there is
    /// none. `Some(x)`: whether it can be used to create an account.
    fn active_invite(&mut self) -> Result<Option<bool>, Self::Failed>;
    /// The account that is logged in creates the account. The new private key.
    fn create_as_user(&mut self, name: &str) -> Result<String, Self::Failed>;
    /// The active invite creates the account. The new private key.
    fn create_with_invite(&mut self, name: &str) -> Result<String, Self::Failed>;
    /// The error for: nobody is logged in, and no invite can create an account.
    fn cannot_create(&mut self) -> Self::Failed;
    /// The account is connected to the app.
    fn connect(&mut self, account: &str);
    /// The account is logged in to the app.
    fn log_in(&mut self, account: &str) -> Result<(), Self::Failed>;
    /// The account's connection to the app is taken back.
    fn disconnect(&mut self, account: &str);
    /// The error for: there is an invite, and nobody is logged in to accept it.
    fn nobody_to_accept(&mut self) -> Self::Failed;
    /// The account that is logged in accepts the active invite.
    fn accept_invite(&mut self) -> Result<(), Self::Failed>;
}

/// `can-create-account`.
pub fn can_create_account<P: Prompt>(prompt: &mut P) -> Result<bool, P::Failed> {
    if prompt.is_logged_in() {
        return Ok(true);
    }
    Ok(prompt.active_invite()?.unwrap_or(false))
}

/// `create-account`: the new account's private key.
pub fn create_account<P: Prompt>(prompt: &mut P, name: &str) -> Result<String, P::Failed> {
    if prompt.is_logged_in() {
        return prompt.create_as_user(name);
    }
    if prompt.active_invite()?.unwrap_or(false) {
        return prompt.create_with_invite(name);
    }
    Err(prompt.cannot_create())
}

/// `connect-account`: the account is connected and logged in. The invite is
/// not asked for here and not accepted (`accept_invite`).
pub fn connect_account<P: Prompt>(prompt: &mut P, account: &str) -> Result<(), P::Failed> {
    prompt.connect(account);
    if let Err(failed) = prompt.log_in(account) {
        prompt.disconnect(account);
        return Err(failed);
    }
    Ok(())
}

/// `accept-invite`: the active invite is accepted by the account that is
/// logged in. Everything that can refuse it is asked before anything is
/// added, and the log-in is not touched.
pub fn accept_invite<P: Prompt>(prompt: &mut P) -> Result<(), P::Failed> {
    // NO INVITE: nothing to accept, and that is no failure.
    if prompt.active_invite()?.is_none() {
        return Ok(());
    }
    if !prompt.is_logged_in() {
        return Err(prompt.nobody_to_accept());
    }
    prompt.accept_invite()
}
