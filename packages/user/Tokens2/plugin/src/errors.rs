#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[cfg_attr(target_family = "wasm", derive(psibase_plugin::ErrorEnum))]
#[repr(u32)]
pub enum ErrorType {
    #[error("Sign in first")]
    NotSignedIn = 1,
    #[error("Query failed: {0}")]
    Query(String),
    #[error("The saved view could not be read; start it again")]
    BadState,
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
    #[error("A sub-account name must be 1 to 80 bytes")]
    BadSubName,
    #[error("A token may have at most 18 decimal places")]
    BadPrecision,
    #[error("An icon may be at most 32 KiB")]
    IconTooLarge,
    #[error("The icon is empty")]
    IconEmpty,
    #[error("An icon must be image/png, image/jpeg or image/webp, not {0}")]
    IconType(String),
    #[error("Not a place in the history: {0}")]
    BadCursor(String),
    #[error("At most 100 tokens may be watched")]
    TooManyWatched,
}
