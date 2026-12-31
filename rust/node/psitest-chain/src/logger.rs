//! The records the chains of a test make (`BOOST_LOG_SEV` in
//! `programs/psitest/main.cpp`), as attributes in the order they are set,
//! and the one who is given them ([`set_sink`]).
//!
//! A record made while a host function works on a chain carries the chain's
//! name as `Host` and the time of the block being built as `TimeStamp`
//! (`BOOST_LOG_SCOPED_THREAD_TAG` in the C++): [`ChainScope`].

use psibase::{AccountNumber, BlockHeader, Checksum256, TransactionTrace};
use std::cell::RefCell;
use std::sync::Arc;

/// C++ `loggers::level`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Debug,
    Info,
    Notice,
    Warning,
    Error,
    Critical,
}

impl Level {
    pub const ALL: [Level; 6] = [
        Level::Debug,
        Level::Info,
        Level::Notice,
        Level::Warning,
        Level::Error,
        Level::Critical,
    ];

    pub fn from_u32(value: u32) -> Option<Level> {
        Level::ALL.get(value as usize).copied()
    }
}

/// A point in time: microseconds since 1970-01-01T00:00:00Z (C++
/// `std::chrono::system_clock::time_point`)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeStamp(pub i64);

impl TimeStamp {
    pub fn now() -> Self {
        let now = std::time::SystemTime::now();
        match now.duration_since(std::time::UNIX_EPOCH) {
            Ok(d) => TimeStamp(d.as_micros() as i64),
            Err(e) => TimeStamp(-(e.duration().as_micros() as i64)),
        }
    }
}

/// The value of an attribute, by the C++ type the loggers read it as.
#[derive(Debug, Clone)]
pub enum Value {
    /// `std::string`. Bytes: a service may log anything.
    Str(Vec<u8>),
    Time(TimeStamp),
    /// `Checksum256`
    Hash(Checksum256),
    Account(AccountNumber),
    /// `unsigned`
    Unsigned(u32),
    /// `std::chrono::microseconds`
    Micros(i64),
    BlockHeader(Arc<BlockHeader>),
    Trace(Arc<TransactionTrace>),
}

impl From<&str> for Value {
    fn from(s: &str) -> Self {
        Value::Str(s.as_bytes().to_vec())
    }
}

/// A record: its severity, its message, and the attributes set on it, in
/// the order they were set.
#[derive(Debug, Clone)]
pub struct Record {
    pub severity: Level,
    pub message: Vec<u8>,
    pub attributes: Vec<(&'static str, Value)>,
}

impl Record {
    pub fn new(severity: Level, message: impl Into<Vec<u8>>) -> Self {
        Record {
            severity,
            message: message.into(),
            attributes: Vec::new(),
        }
    }

    /// A name set again keeps its place and takes the new value.
    pub fn set(&mut self, name: &'static str, value: impl Into<Value>) -> &mut Self {
        let value = value.into();
        match self.attributes.iter_mut().find(|(n, _)| *n == name) {
            Some(slot) => slot.1 = value,
            None => self.attributes.push((name, value)),
        }
        self
    }
}

type Sink = Box<dyn Fn(&Record)>;

thread_local! {
    static SINK: RefCell<Option<Sink>> = const { RefCell::new(None) };
    static SCOPE: RefCell<Vec<(TimeStamp, String)>> = const { RefCell::new(Vec::new()) };
    static TRANSACTION: RefCell<Vec<Checksum256>> = const { RefCell::new(Vec::new()) };
}

/// Who is given the records of this thread from here on. Until it is set a
/// record is dropped.
pub fn set_sink(sink: Sink) {
    SINK.with(|s| *s.borrow_mut() = Some(sink));
}

/// Gives a record to the sink, with the chain's tags if a host function
/// is working on a chain.
pub fn emit(mut record: Record) {
    SCOPE.with(|s| {
        if let Some((time, host)) = s.borrow().last() {
            record.set("TimeStamp", Value::Time(*time));
            record.set("Host", Value::Str(host.clone().into_bytes()));
        }
    });
    TRANSACTION.with(|t| {
        if let Some(id) = t.borrow().last() {
            record.set("TransactionId", Value::Hash(*id));
        }
    });
    // (A record made on another thread, or after the sink is gone, is
    // dropped.)
    let _ = SINK.try_with(|s| {
        if let Ok(sink) = s.try_borrow() {
            if let Some(sink) = sink.as_ref() {
                sink(&record);
            }
        }
    });
}

/// `BOOST_LOG_SCOPED_THREAD_TAG("TimeStamp", ...)` and `("Host", ...)`.
pub(crate) struct ChainScope;

impl ChainScope {
    pub fn new(time: TimeStamp, host: &str) -> ChainScope {
        SCOPE.with(|s| s.borrow_mut().push((time, host.to_string())));
        ChainScope
    }
}

impl Drop for ChainScope {
    fn drop(&mut self) {
        SCOPE.with(|s| {
            s.borrow_mut().pop();
        });
    }
}

/// `BOOST_LOG_SCOPED_THREAD_TAG("TransactionId", id)` of
/// `BlockContext::exec` and `verifyProof`: every record made while a
/// transaction, or one of its proofs, is executed carries the
/// transaction's id.
pub(crate) struct TransactionScope;

impl TransactionScope {
    pub fn new(id: Checksum256) -> TransactionScope {
        TRANSACTION.with(|t| t.borrow_mut().push(id));
        TransactionScope
    }
}

impl Drop for TransactionScope {
    fn drop(&mut self) {
        TRANSACTION.with(|t| {
            t.borrow_mut().pop();
        });
    }
}
