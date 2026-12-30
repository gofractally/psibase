//! The tool's log: one console logger on standard error, configured as the
//! C++ `psitestc` configures Boost.Log (`ConsoleLog` in `main.cpp`), over
//! the port of the node's loggers (`psinode-config`).
//!
//! `-v` shows records of severity info and above, `-v -v` debug,
//! `--log-filter` any filter of the node's filter language. Without them
//! nothing passes (`Severity > critical`).
//!
//! A record made while a host function works on a chain carries the chain's
//! name as `Host` and the time of the block being built as `TimeStamp`
//! (`BOOST_LOG_SCOPED_THREAD_TAG` in the C++): [`ChainScope`].

use psibase::Checksum256;
use psinode_config::log::config::Config;
use psinode_config::log::core::Logger;
use psinode_config::log::{Level, Record, TimeStamp, Value};
use std::cell::RefCell;

/// `ConsoleLog::filter`
pub const DEFAULT_FILTER: &str = "Severity > critical";

/// `ConsoleLog::format`
pub const FORMAT: &str =
    "[{TimeStamp}] [{Severity}] [{Host}]{?: [{Service}]}: {Message}{?: {TransactionId}}{?: \
     {BlockId}: \
     {BlockHeader}}{?RequestMethod:: {RequestMethod} {RequestHost}{RequestTarget}{?: \
     {ResponseStatus}{?: {ResponseBytes}}}}{?: {ResponseTime} µs}{Indent:4:{TraceConsole}}";

thread_local! {
    static CORE: RefCell<Option<Logger>> = const { RefCell::new(None) };
    static SCOPE: RefCell<Vec<(TimeStamp, String)>> = const { RefCell::new(Vec::new()) };
    static TRANSACTION: RefCell<Vec<Checksum256>> = const { RefCell::new(Vec::new()) };
}

struct Bridge;
static BRIDGE: Bridge = Bridge;

impl log::Log for Bridge {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        // The node crates and this tool; the compiler logs every function.
        let target = metadata.target();
        metadata.level() <= log::Level::Debug
            && !target.starts_with("cranelift")
            && !target.starts_with("wasmtime")
            && !target.starts_with("regalloc")
    }
    fn log(&self, entry: &log::Record) {
        if !self.enabled(entry.metadata()) {
            return;
        }
        let severity = match entry.level() {
            log::Level::Error => Level::Error,
            log::Level::Warn => Level::Warning,
            log::Level::Info => Level::Info,
            log::Level::Debug | log::Level::Trace => Level::Debug,
        };
        emit(Record::new(severity, entry.args().to_string()));
    }
    fn flush(&self) {}
}

/// `loggers::configure` with the one console logger.
pub fn configure(filter: &str) -> Result<(), String> {
    let config = Config::from_options(
        [
            ("logger.stderr.filter", filter),
            ("logger.stderr.format", FORMAT),
            ("logger.stderr.type", "console"),
        ],
        std::path::Path::new("."),
    )
    .map_err(|e| e.to_string())?;
    let core = Logger::new();
    core.reload(&config, std::path::Path::new("."))
        .map_err(|e| e.to_string())?;
    CORE.with(|c| *c.borrow_mut() = Some(core));
    if log::set_logger(&BRIDGE).is_ok() {
        log::set_max_level(log::LevelFilter::Debug);
    }
    Ok(())
}

/// Gives a record to the logger, with the chain's tags if a host function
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
    // (A record made on another thread, or after the logger is gone, is
    // dropped.)
    let _ = CORE.try_with(|c| {
        if let Ok(mut core) = c.try_borrow_mut() {
            if let Some(core) = core.as_mut() {
                core.log(&record);
            }
        }
    });
}

/// `BOOST_LOG_SCOPED_THREAD_TAG("TimeStamp", ...)` and `("Host", ...)`.
pub struct ChainScope;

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
pub struct TransactionScope;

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
