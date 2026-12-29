//! THE ACTIVE INVITE: what the exports that ask about it, or act on it,
//! answer, and in what order they act.
//!
//! `is-active-invite` (interface `invitee`), `get-active-invite`,
//! `create-new-account` and `accept` (interface `redemption`). Each has a
//! `result`, and each holds to the same two things:
//!
//! - A READ OF THE INVITE THAT FAILED IS THE EXPORT'S ERROR, in the words the
//!   read failed with. It is never `false`, `none` or "cannot create an
//!   account": those are answers about an invite, and none was read.
//! - WHAT CANNOT BE DONE IS AN ERROR TOO (`Refused`), and it is found out
//!   BEFORE anything is done: for a call that is refused, or whose read
//!   failed, no credential is used, nothing is added to the transaction and
//!   nothing is noted on this device.
//!
//! (They stopped the plugin instead, while their interface had no `result`:
//! the caller was not answered, and the words went to the console only.)
//!
//! This file names nothing else of the plugin: what it asks of the token
//! table, the host and the transaction is the trait `Invites`. So it is under
//! a test on the build machine's own target (tests/read.rs), where a played
//! table answers; the rest of the plugin is built for wasm only.

/// Why an export did not do what it was asked, where no read failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// There is no invite for the active application on this device.
    NoActiveInvite,
    /// The active invite cannot be used to create an account: it has none
    /// left, or one was made with it on this device.
    CannotCreateAccount,
    /// The name asked for is not a name an account can have.
    InvalidAccountName,
}

/// What the exports ask of the token table, the host and the transaction.
pub trait Invites {
    /// A failure: a read that failed, in its words, or a `Refused`.
    type Failed: From<Refused>;

    /// The id of the active invite. `None`: there is none.
    fn active_id(&mut self) -> Result<Option<u32>, Self::Failed>;
    /// Whether the active invite can still be used to create an account.
    fn can_create(&mut self) -> Result<bool, Self::Failed>;
    /// Whether `account` is a name an account can have.
    fn is_account_name(&self, account: &str) -> bool;
    /// The active invite's credential signs the transaction being made.
    fn use_credential(&mut self) -> Result<(), Self::Failed>;
    /// The new account's keys are made and its creation is added to the
    /// transaction. The answer is the new private key.
    fn add_creation(&mut self, account: &str) -> Result<String, Self::Failed>;
    /// This device notes that an account was made with the active invite.
    fn note_created(&mut self) -> Result<(), Self::Failed>;
    /// The acceptance of invite `id` is added to the transaction.
    fn add_acceptance(&mut self, id: u32);
    /// This device notes that the active invite was accepted.
    fn note_accepted(&mut self) -> Result<(), Self::Failed>;
}

/// `is-active-invite`: whether there is an invite for the active application.
pub fn is_active<I: Invites>(invites: &mut I) -> Result<bool, I::Failed> {
    Ok(invites.active_id()?.is_some())
}

/// `get-active-invite`. `None` ONLY WHERE THERE IS NO INVITE; otherwise
/// whether the invite can be used to create an account.
pub fn active_invite<I: Invites>(invites: &mut I) -> Result<Option<bool>, I::Failed> {
    if invites.active_id()?.is_none() {
        return Ok(None);
    }
    Ok(Some(invites.can_create()?))
}

/// `create-new-account`: the new account's private key. Everything that can
/// refuse the call is asked first; only then is the credential used and the
/// creation added.
pub fn create_new_account<I: Invites>(invites: &mut I, account: &str) -> Result<String, I::Failed> {
    if !invites.is_account_name(account) {
        return Err(Refused::InvalidAccountName.into());
    }
    if invites.active_id()?.is_none() {
        return Err(Refused::NoActiveInvite.into());
    }
    if !invites.can_create()? {
        return Err(Refused::CannotCreateAccount.into());
    }

    invites.use_credential()?;
    let private_key = invites.add_creation(account)?;
    invites.note_created()?;
    Ok(private_key)
}

/// `accept`: the active invite is accepted by the account that is logged in.
/// With no active invite there is nothing to accept, and that is said.
pub fn accept<I: Invites>(invites: &mut I) -> Result<(), I::Failed> {
    let Some(id) = invites.active_id()? else {
        return Err(Refused::NoActiveInvite.into());
    };

    invites.use_credential()?;
    invites.add_acceptance(id);
    invites.note_accepted()
}
