//! THE LOGIN PROMPT AND THE ACTIVE INVITE: what `can-create-account`,
//! `create-account` and `connect-account` answer, and in what order
//! `connect-account` acts.
//!
//! The invite plugin answers a read of the invite that FAILED as an error
//! (`invite:plugin/redemption`). The three exports hand it on, each in its
//! `result`:
//!
//! - `can-create-account`: a failed read is the error. It is never `false`:
//!   "no account can be created here" is an answer about an invite, and none
//!   was read.
//! - `create-account`: a failed read is the error. It is not "Cannot create
//!   account", which is said only where nobody is logged in and the invite
//!   plugin answers that no invite can make one.
//! - `connect-account` READS THE INVITE FIRST, before the account is
//!   connected and logged in: a read that failed has changed nothing. (The
//!   read came last, after the log-in.) And A LOG-IN THAT FAILED IS THE
//!   ERROR: the connection is taken back and the invite is not accepted. (It
//!   was dropped, and the call answered as after a log-in.)
//!
//! This file names nothing else of the plugin: what it asks of the host's
//! plugins and of the invite plugin is the trait `Prompt`. So it is under a
//! test on the build machine's own target (tests/invited.rs), where a played
//! host answers; the rest of the plugin is built for wasm only.

/// What the three exports ask of the host's plugins and the invite plugin.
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

/// `connect-account`.
pub fn connect_account<P: Prompt>(prompt: &mut P, account: &str) -> Result<(), P::Failed> {
    // THE READ COMES FIRST: where it fails, nothing was connected.
    let invite = prompt.active_invite()?;

    prompt.connect(account);
    if let Err(failed) = prompt.log_in(account) {
        prompt.disconnect(account);
        return Err(failed);
    }

    if invite.is_some() {
        prompt.accept_invite()?;
    }
    Ok(())
}
