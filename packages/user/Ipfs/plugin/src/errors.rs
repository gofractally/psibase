#[derive(Debug, psibase_plugin::ErrorEnum, thiserror::Error)]
#[repr(u32)]
pub enum ErrorType {
    #[error("That is not the content id of a directory")]
    NotADirectoryCid,
    #[error("That is not the content id of a file")]
    NotAFileCid,
    #[error("Not an account name: {0}")]
    NotAnAccount(String),
    #[error("A run needs a time budget of 1 ms to {0} ms")]
    RunTimeOutOfRange(u64),
    #[error("Environment entries are NAME=VALUE: {0}")]
    BadEnvironment(String),
}
