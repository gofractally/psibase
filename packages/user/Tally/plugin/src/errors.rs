#[derive(Debug, psibase_plugin::ErrorEnum, thiserror::Error)]
#[repr(u32)]
pub enum ErrorType {
    #[error("Invalid account: {0}")]
    InvalidAccount(String),
    #[error("Not logged in")]
    NotLoggedIn,
    #[error("GraphQL query error: {0}")]
    QueryError(String),
    #[error("Amount conversion error: {0}")]
    ConversionError(String),
    #[error("Asset not found: {0}")]
    AssetNotFound(String),
    #[error("Amount must be greater than zero")]
    AmountIsZero,
}
