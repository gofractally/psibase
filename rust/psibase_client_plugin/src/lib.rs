//! The runtime of a psibase client plugin and of a view.
//!
//! A client plugin is an app's client side: its state, its logic, its
//! commands. A view draws. Both are plain wasm modules with one way in and
//! one way out:
//!
//! ```text
//! imports (module "psi"):  send(ptr, len)          one packed envelope out; returns at once
//!                          log(ptr, len)           a line for the developer
//!                          now_ms() -> u64         the clock
//! exports:                 alloc(len) -> ptr       where the host writes an incoming envelope
//!                          deliver(ptr, len)       one packed envelope in; runs tasks until all wait
//!                          schema(out) -> len      the packed schema (out = 0: only its length)
//!                          memory
//! ```
//!
//! This crate is everything between that and the `async fn`s an author
//! writes:
//!
//! - [`envelope`]: the one message.
//! - [`rt`]: the executor. Every incoming request is its own task, woken by
//!   the reply it awaits; nothing blocks. Who sent a request, and on whose
//!   behalf, belong to the task ([`host::sender`], [`host::origin`]).
//! - [`interface!`]: an interface declared once; psio makes the argument
//!   records, the proxy and the schema, and this crate the async dispatcher.
//! - [`call`]: what a proxy's functions return: [`Call`] (awaited),
//!   [`Stream`] (a subscription), nothing (an event).
//! - [`table`]: tables, transient or persistent, with one async API.
//! - [`page`]: every list is a connection.
//! - [`host`]: the broker's services.
//! - [`term`]: a terminal view's side of the screen.
//!
//! Built natively the three imports are a thread-local outbox and clock
//! ([`rt::testing`]), so a module's logic is tested with `cargo test`.

pub mod call;
pub mod envelope;
pub mod host;
mod macros;
pub mod page;
pub mod rt;
pub mod store;
pub mod table;
pub mod term;

pub use call::{Call, Notify, Remote, Signal, Stream, Streaming};
pub use envelope::Envelope;
pub use page::{Connection, Edge, Page, PageInfo};
pub use rt::{log, now_ms, spawn, Incoming, LocalFuture};
pub use table::{Batch, Row, Table};

#[doc(hidden)]
pub use paste;

/// Why a call did not give its result: what the callee replied, or that no
/// reply came. Text, for a person; a module that must tell failures apart
/// models them in its results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(String);

const TIMEOUT: &str = "timed out";
const UNKNOWN_METHOD: &str = "no such method: ";

impl Error {
    pub fn new(message: impl Into<String>) -> Error {
        Error(message.into())
    }
    pub fn timeout() -> Error {
        Error(TIMEOUT.to_string())
    }
    pub fn is_timeout(&self) -> bool {
        self.0 == TIMEOUT
    }
    pub fn unknown_method(method: &str) -> Error {
        Error(format!("{UNKNOWN_METHOD}{method}"))
    }
    pub fn is_unknown_method(&self) -> bool {
        self.0.starts_with(UNKNOWN_METHOD)
    }
    pub fn message(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<String> for Error {
    fn from(message: String) -> Error {
        Error(message)
    }
}

impl From<&str> for Error {
    fn from(message: &str) -> Error {
        Error(message.to_string())
    }
}

impl From<psio::pssz::PsszError> for Error {
    fn from(error: psio::pssz::PsszError) -> Error {
        Error(error.to_string())
    }
}

pub type Result<T> = core::result::Result<T, Error>;
