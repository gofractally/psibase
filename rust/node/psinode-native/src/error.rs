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
//! which is what `call` reads to return it to the caller.

use psizam::engine::{CallError, HostError};
use std::fmt;

/// The node's fixed cause codes (`causes` of doc/consensus/host-api.json):
/// what a pusher is handed for a failure the node raised, in place of a
/// text. A service's own abort has none (its cause is the service).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Cause {
    Timeout = 1,
    Stack = 2,
    Trap = 3,
    Memory = 4,
    Storage = 5,
    Gas = 6,
    Refused = 7,
    Argument = 8,
    Alloc = 9,
    Code = 10,
    Limit = 11,
    Node = 12,
}

/// The text of a failure, and the cause the place that raised it gave it.
/// It reads as its text; two are equal when their texts are.
#[derive(Debug, Clone)]
pub struct Text {
    text: String,
    cause: Option<Cause>,
}

impl Text {
    pub fn cause(&self) -> Option<Cause> {
        self.cause
    }
}

impl PartialEq for Text {
    fn eq(&self, other: &Text) -> bool {
        self.text == other.text
    }
}
impl Eq for Text {}

impl std::ops::Deref for Text {
    type Target = str;
    fn deref(&self) -> &str {
        &self.text
    }
}

impl fmt::Display for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl From<String> for Text {
    fn from(text: String) -> Text {
        Text { text, cause: None }
    }
}

impl From<&str> for Text {
    fn from(text: &str) -> Text {
        Text {
            text: text.to_string(),
            cause: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// `TimeoutException`: the transaction's time ran out. Never raised on
    /// the replay path (no watchdog), but every swallow site lets it through.
    Timeout,
    /// `TransactionDeferred`: a producer puts the transaction off. Never
    /// raised on the replay path.
    Deferred(String),
    /// `std::runtime_error`, `psibase::check`, a wasm trap, an engine
    /// failure: `what()` is the text. With the cause, where the place
    /// that raised it gave one.
    Other(Text),
    /// The store refused a write for lack of room (C++
    /// `psitri::storage_full`, which is a `std::runtime_error` there and
    /// caught as one): the text is the engine's. Kept apart so that what
    /// failed for it is not taken for something that is wrong in itself: a
    /// block that had no room is not an invalid block (`fork_db.rs`
    /// `execute_fork`). Everywhere else it is an `Other`.
    StorageFull(String),
    /// The store failed under a read or a write, and not for lack of room:
    /// an I/O error, a damaged file, a store that is closed or read-only,
    /// the caller's storage budget (every kind of `psinode_storage::Error`
    /// but "full"). It says nothing of what was being read or written: it
    /// is this node's. Kept apart for the index threads, where a node
    /// whose store fails must stop and not take the failure for an
    /// event's (`index_threads::is_node_failure`). Everywhere else it is
    /// an `Other`.
    Storage(String),
    /// The engine could not do what it was asked, and no wasm outcome is
    /// behind it: no instance could be made (no free slot in the pool),
    /// or the engine reported something that is neither a trap nor a host
    /// function's failure. It says nothing of the code that was to run.
    /// Kept apart for the index threads, where an event's failure is a
    /// fact every node must agree on (`index_threads::is_node_failure`).
    /// Everywhere else it is an `Other`.
    Engine(String),
}

pub type Result<T> = std::result::Result<T, Error>;

/// The body of a node's answer to a run of `serve` that failed
/// (doc/consensus/host-api.md, section 16), status 500 and
/// `application/json`: the refusal, with no action and no transaction.
/// `cause` is the trace's: 0 for a service's abort, otherwise the node's
/// code; `text` the failure's words.
pub fn serve_refusal(cause: u32, text: String) -> Vec<u8> {
    let hex = |bytes: &[u8]| {
        bytes
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    };
    let refusal = psibase::PushRefusal {
        cause: if cause == 0 { "service" } else { "node" }.to_string(),
        error: psibase::PushRefusalError {
            trx_id: String::new(),
            action_index: None,
            service: None,
            method: None,
            bytes: if cause == 0 {
                hex(text.as_bytes())
            } else {
                hex(&cause.to_le_bytes())
            },
        },
        text,
    };
    serde_json::to_vec(&refusal).expect("a record of text")
}

/// Writes a failure into a transaction's trace: the text, and who failed
/// it (`TransactionTrace::cause`): the node's cause code, or 0 when the
/// trace was taken from a context whose top-level service aborted
/// (`TransactionContext::take_trace` marks it).
pub fn fail_trace(trace: &mut psibase::TransactionTrace, error: &Error) {
    let service = trace.cause == Some(0);
    trace.error = Some(error.what().into());
    trace.cause = Some(match error.cause() {
        Some(cause) => cause as u32 as u8,
        None if service => 0,
        None => Cause::Node as u32 as u8,
    });
}

impl Error {
    pub fn msg(text: impl Into<String>) -> Error {
        Error::Other(text.into().into())
    }
    /// A failure with the node's cause for it.
    pub fn caused(cause: Cause, text: impl Into<String>) -> Error {
        Error::Other(Text {
            text: text.into(),
            cause: Some(cause),
        })
    }
    /// The node's cause code for this failure, if it has one: `None` for a
    /// transaction that was put off, and for a failure whose place gave
    /// none (a service's own abort among them: `service_abort` tells).
    /// What reaches a pusher without one, and is not a service's abort,
    /// is the node's (12).
    pub fn cause(&self) -> Option<Cause> {
        match self {
            Error::Timeout => Some(Cause::Timeout),
            Error::Deferred(_) => None,
            Error::Other(text) => text.cause,
            Error::StorageFull(_) => Some(Cause::Storage),
            Error::Storage(_) | Error::Engine(_) => Some(Cause::Node),
        }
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
            Error::Other(text) => f.write_str(text),
            Error::Deferred(text)
            | Error::StorageFull(text)
            | Error::Storage(text)
            | Error::Engine(text) => f.write_str(text),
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
        Err(Error::msg(message))
    }
}

/// [check] with the node's cause for the failure.
pub fn check_as(condition: bool, cause: Cause, message: &str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(Error::caused(cause, message))
    }
}

impl From<crate::db::Error> for Error {
    fn from(e: crate::db::Error) -> Error {
        match &e {
            crate::db::Error::Storage(storage) if storage.is_storage_full() => {
                Error::StorageFull(e.to_string())
            }
            // Whatever else the store itself reports is the store's
            crate::db::Error::Storage(_) => Error::Storage(e.to_string()),
            // A refusal of what was asked (a key that may not be
            // written, a session that is not open): the caller's doing
            crate::db::Error::Message(text) if text.contains("nesting exceeded limit") => {
                Error::caused(Cause::Limit, e.to_string())
            }
            crate::db::Error::Message(_) => Error::caused(Cause::Refused, e.to_string()),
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
        let e_text = e.to_string();
        match e {
            CallError::Host(host) => match host.downcast::<Error>() {
                Ok(error) => error,
                // A span or pointer outside the caller's memory, or the
                // failure of a nested call that was not one of ours.
                Err(other) => Error::caused(Cause::Argument, other.to_string()),
            },
            // A trap is what the code did. So is an export that is
            // missing.
            CallError::Trap {
                kind: psizam::engine::TrapKind::StackOverflow,
                ..
            } => Error::caused(Cause::Stack, e_text),
            CallError::Trap { .. } => Error::caused(Cause::Trap, e_text),
            CallError::NoExport(_) => Error::caused(Cause::Code, e_text),
            // What is left is the engine's own.
            other @ (CallError::PoolFull(_)
            | CallError::Instantiation(_)
            | CallError::Engine(_)) => Error::Engine(other.to_string()),
        }
    }
}
