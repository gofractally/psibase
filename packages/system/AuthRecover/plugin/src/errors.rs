#[derive(Debug, psibase_plugin::ErrorEnum, thiserror::Error)]
#[repr(u32)]
pub enum ErrorType<'a> {
    #[error("Unauthorized: {0}")]
    Unauthorized(&'a str),
    #[error("JSON decode error: {0}")]
    JsonDecodeError(String),
    #[error("Invalid account name: {0}")]
    InvalidAccountName(&'a str),
    #[error("The node's list of this chain's checkers cannot be read: {0}")]
    CheckersNotRead(String),
    #[error("No claim can be made for the key: {0}")]
    NoChecker(String),
}
