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
//! (`BOOST_LOG_SCOPED_THREAD_TAG` in the C++): the scopes of `psitest-chain`'s
//! logger.

use psinode_config::log::config::Config;
use psinode_config::log::core::Logger;
use psinode_config::log::{Level, Record, TimeStamp, Value};
use psitest_chain::logger as chains;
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
            log::Level::Error => chains::Level::Error,
            log::Level::Warn => chains::Level::Warning,
            log::Level::Info => chains::Level::Info,
            log::Level::Debug | log::Level::Trace => chains::Level::Debug,
        };
        chains::emit(chains::Record::new(severity, entry.args().to_string()));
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
    chains::set_sink(Box::new(write));
    if log::set_logger(&BRIDGE).is_ok() {
        log::set_max_level(log::LevelFilter::Debug);
    }
    Ok(())
}

/// Gives a record of the chains to the logger as the record the node's
/// loggers make: the same attributes, set in the same order.
fn write(record: &chains::Record) {
    let severity = match record.severity {
        chains::Level::Debug => Level::Debug,
        chains::Level::Info => Level::Info,
        chains::Level::Notice => Level::Notice,
        chains::Level::Warning => Level::Warning,
        chains::Level::Error => Level::Error,
        chains::Level::Critical => Level::Critical,
    };
    let mut out = Record::new(severity, record.message.clone());
    for (name, value) in &record.attributes {
        let value = match value {
            chains::Value::Str(bytes) => Value::Str(bytes.clone()),
            chains::Value::Time(time) => Value::Time(TimeStamp(time.0)),
            chains::Value::Hash(hash) => Value::Hash(*hash),
            chains::Value::Account(account) => Value::Account(*account),
            chains::Value::Unsigned(number) => Value::Unsigned(*number),
            chains::Value::Micros(micros) => Value::Micros(*micros),
            chains::Value::BlockHeader(header) => Value::BlockHeader(header.clone()),
            chains::Value::Trace(trace) => Value::Trace(trace.clone()),
        };
        out.set(name, value);
    }
    // (A record made on another thread, or after the logger is gone, is
    // dropped.)
    let _ = CORE.try_with(|c| {
        if let Ok(mut core) = c.try_borrow_mut() {
            if let Some(core) = core.as_mut() {
                core.log(&out);
            }
        }
    });
}
