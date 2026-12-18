#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[cfg_attr(target_family = "wasm", derive(psibase_plugin::ErrorEnum))]
#[repr(u32)]
pub enum ErrorType {
    #[error("Sign in first")]
    NotSignedIn = 1,
    #[error("Query failed: {0}")]
    Query(String),
    #[error("Not an account name: {0}")]
    InvalidAccount(String),
    #[error("Not an amount of this token: {0}")]
    InvalidAmount(String),
    #[error("Amount must be more than zero")]
    AmountIsZero,
    #[error("There is no token {0}")]
    TokenNotFound(u32),
    #[error("A memo may be at most 80 bytes")]
    MemoTooLong,
    #[error("A description may be at most 80 bytes")]
    DescriptionTooLong,
    #[error("Not a ticket's number: a ticket's number is never 0")]
    InvalidTicket,
    #[error("No such ticket, or it is not yours to read")]
    NoTicket,
    #[error("A term is at most 365 days")]
    TermTooLong,
    #[error("Buyer, seller and agent must be three accounts")]
    SameParty,
    #[error("Nothing of this ticket waits for you to collect")]
    NothingToCollect,
    #[error("A deal's seed is a number other than 0")]
    ZeroSeed,
    #[error("Nothing is set aside for the escrow under this seed")]
    NothingSetAside,
}
