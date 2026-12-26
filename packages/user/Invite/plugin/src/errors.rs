#[derive(Debug, psibase_plugin::ErrorEnum, thiserror::Error)]
#[repr(u32)]
pub enum ErrorTypes {
    #[error("Graphql error: {0}")]
    QueryError(String),
    #[error("Error: Invite is no longer valid or expired")]
    InviteNotValid,
    // (The three that stopped the plugin while the exports that meet them
    // had no `result`, in the words they stopped with: src/active.rs.)
    #[error("No active invite token")]
    NoActiveInvite,
    #[error("Active invite token cannot be used to create an account")]
    CannotCreateAccount,
    #[error("Invalid account name")]
    InvalidAccountName,
    // (The two that an invite link can bring about. A link is text anybody
    // can write: it stopped the plugin. src/token.rs.)
    #[error("This invite link cannot be read. It may be incomplete: ask for it to be sent again.")]
    TokenNotRead,
    #[error("This invite link does not open its invite. It may be incomplete or changed: ask for it to be sent again.")]
    TokenDoesNotOpen,
}
