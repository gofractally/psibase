//! What execution fails with.
//!
//! The C++ throws exceptions and relies on which type arrives (plan R5):
//! `TimeoutException` and `accounting::Cancelled` are re-thrown where other
//! errors are swallowed, `TransactionDeferred` is told apart from a failure,
//! and everything else is a `std::runtime_error` whose `what()` becomes the
//! `error` of a trace. Here each is a variant, and every place the C++
//! catches is an explicit `match`.
//!
//! A service's own abort (`abortMessage`) is not a variant: as in the C++ it
//! is an ordinary failure plus the flag `TransactionContext::service_abort`,
//! which is what `call` reads when `return_aborts` is on.

use psizam::engine::{CallError, HostError};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// `TimeoutException`: the transaction's time ran out. Never raised on
    /// the replay path (no watchdog), but every swallow site lets it through.
    Timeout,
    /// `TransactionDeferred`: a producer puts the transaction off. Never
    /// raised on the replay path.
    Deferred(String),
    /// `std::runtime_error`, `psibase::check`, a wasm trap, an engine
    /// failure: `what()` is the text.
    Other(String),
    /// The store refused a write for lack of room (C++
    /// `psitri::storage_full`, which is a `std::runtime_error` there and
    /// caught as one): the text is the engine's. Kept apart so that what
    /// failed for it is not taken for something that is wrong in itself: a
    /// block that had no room is not an invalid block (`fork_db.rs`
    /// `execute_fork`). Everywhere else it is an `Other`.
    StorageFull(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn msg(text: impl Into<String>) -> Error {
        Error::Other(text.into())
    }
    /// C++ `e.what()`.
    pub fn what(&self) -> String {
        self.to_string()
    }
    /// Whether this is the store's refusal of a write for lack of room.
    pub fn is_storage_full(&self) -> bool {
        matches!(self, Error::StorageFull(_))
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Timeout => f.write_str("transaction timed out"),
            Error::Deferred(text) | Error::Other(text) | Error::StorageFull(text) => f.write_str(text),
        }
    }
}
impl std::error::Error for Error {}

/// C++ `psibase::check(condition, message)` in native code: a
/// `std::runtime_error`.
pub fn check(condition: bool, message: &str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(Error::Other(message.to_string()))
    }
}

impl From<crate::db::Error> for Error {
    fn from(e: crate::db::Error) -> Error {
        match &e {
            crate::db::Error::Storage(storage) if storage.is_storage_full() => Error::StorageFull(e.to_string()),
            _ => Error::Other(e.to_string()),
        }
    }
}

impl From<Error> for HostError {
    fn from(e: Error) -> HostError {
        HostError::new(e)
    }
}

impl From<crate::db::Error> for HostError {
    fn from(e: crate::db::Error) -> HostError {
        HostError::new(Error::from(e))
    }
}

/// The failure of a call into wasm as the C++ sees the exception that comes
/// out of the engine: the host's own error unchanged (whatever depth it was
/// raised at), or the trap's or the engine's text.
impl From<CallError> for Error {
    fn from(e: CallError) -> Error {
        match e {
            CallError::Host(host) => match host.downcast::<Error>() {
                Ok(error) => error,
                // A span or pointer outside the caller's memory, or the
                // failure of a nested call that was not one of ours.
                Err(other) => Error::Other(other.to_string()),
            },
            other => Error::Other(other.to_string()),
        }
    }
}
