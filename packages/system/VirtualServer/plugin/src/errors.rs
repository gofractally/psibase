#[derive(Debug, psibase_plugin::ErrorEnum, thiserror::Error)]
#[repr(u32)]
pub enum ErrorType {
    #[error("Billing is not initialized: no billing token")]
    BillingTokenNotFound,
    #[error("No user logged in")]
    NotLoggedIn,
    #[error("Conversion error: {0}")]
    ConversionError(String),
    #[error("Percentage to PPM overflow")]
    Overflow,
    #[error("Query error: {0}")]
    QueryError(String),
    #[error("Not enough of the billing token to fuel a new account: {0} needed")]
    CannotFuelNewAccount(String),
}
