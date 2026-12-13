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
    #[error("A token may have at most 8 decimal places")]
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
    #[error(
        "{0} has no permission to take payments in this token. It asks for one at the wallet."
    )]
    NoStanding(String),
    #[error("One payment may be at most {0}")]
    OverEach(String),
    #[error("More than is left of what the app may take for now: {0}")]
    OverTotal(String),
    #[error("Not limits a permission can have: one payment more than nothing, the total at least one payment, over 1 to 366 days")]
    BadLimits,
    #[error("A payment is taken by the app the user is in, from the account its page showed")]
    NotAsShown,
    #[error("Too many apps have a permission on this browser. Take one back first.")]
    TooManyStanding,
    #[error("An app has no permission from itself")]
    StandingForSelf,
}
