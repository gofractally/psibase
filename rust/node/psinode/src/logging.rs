//! The node's own log, through the loggers of its configuration
//! (`psinode-config`, the port of `libraries/psibase/native/src/log.cpp`).
//!
//! The node crates log with the `log` crate (`log::info!(target: "chain",
//! ...)`); this is the `log::Log` that turns each of those into a record
//! of the C++ kind and gives it to every configured logger, which filters
//! and formats it as the C++ does (`[logger.<name>]` sections of the config
//! file: `type`, `filter`, `format`, ...). With no logger configured
//! nothing is logged, as in the C++.
//!
//! | `log` | Record |
//! |---|---|
//! | the target | `Channel` (`chain`, `block`, `consensus`, `p2p`, as the C++ channels) |
//! | the level | `Severity`: error, warning (`warn`), info, debug; `trace` is debug and only passes with `PSINODE_RS_TRACE=1` |
//! | a text that starts with `block <num> <id>: ` | `BlockId` (the C++ sets it as a scoped attribute), and the text without it |
//! | a text that starts with `[peer <n>] ` | `PeerId`, and the text without it |
//! | | `TimeStamp`, `Host`, `Process`, `ProcessId` as on every record |
//!
//! `notice` and `critical` have no `log` level: [`critical`] and
//! [`notice`] make such records directly.
//!
//! Records of other crates (the compiler logs every function at trace) pass
//! only as warnings and errors, with their module path as the channel.

use psinode_config::log::config::Config;
use psinode_config::log::core::Core;
use psinode_config::log::{Level, LogError, Record, Value};
use std::path::Path;
use std::sync::{Mutex, OnceLock};

/// The channels of the node's own crates.
pub const CHANNELS: [&str; 5] = ["chain", "block", "consensus", "p2p", "p2p-link"];

/// The target of records that have no channel: the C++ `loggers::generic`
/// (storage, start and stop, the options).
pub const GENERIC: &str = "psinode";

struct Bridge {
    core: Mutex<Option<Core>>,
    trace: bool,
}

static BRIDGE: OnceLock<Bridge> = OnceLock::new();

fn bridge() -> &'static Bridge {
    BRIDGE.get_or_init(|| Bridge {
        core: Mutex::new(None),
        trace: std::env::var("PSINODE_RS_TRACE").is_ok_and(|v| !v.is_empty() && v != "0"),
    })
}

/// A leading `block <num> <64 hex digits>: `: the id and the rest.
fn block_prefix(text: &str) -> Option<(psibase::Checksum256, &str)> {
    let rest = text.strip_prefix("block ")?;
    let (num, rest) = rest.split_once(' ')?;
    if num.is_empty() || !num.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let id = rest.get(..64)?;
    let rest = rest.get(64..)?.strip_prefix(": ")?;
    let mut bytes = [0u8; 32];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(id.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    Some((psibase::Checksum256::from(bytes), rest))
}

/// A leading `[peer <n>] `: the number and the rest.
fn peer_prefix(text: &str) -> Option<(i32, &str)> {
    let rest = text.strip_prefix("[peer ")?;
    let (num, rest) = rest.split_once("] ")?;
    Some((num.parse().ok()?, rest))
}

/// The record of the C++ kind for a text logged on `channel`.
pub fn record(severity: Level, channel: &str, text: &str) -> Record {
    let (block, text) = match block_prefix(text) {
        Some((id, rest)) => (Some(id), rest),
        None => (None, text),
    };
    let (peer, text) = match peer_prefix(text) {
        Some((peer, rest)) => (Some(peer), rest),
        None => (None, text),
    };
    let mut record = Record::new(severity, text.as_bytes().to_vec());
    if channel != GENERIC {
        record.set("Channel", channel);
    }
    if let Some(id) = block {
        record.set("BlockId", Value::Hash(id));
    }
    if let Some(peer) = peer {
        record.set("PeerId", Value::Int(peer));
    }
    record
}

impl log::Log for Bridge {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        if CHANNELS.contains(&metadata.target()) || metadata.target() == GENERIC {
            metadata.level() <= log::Level::Debug || self.trace
        } else {
            metadata.level() <= log::Level::Warn
        }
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
        emit(&record(severity, entry.target(), &entry.args().to_string()));
    }

    fn flush(&self) {}
}

pub(crate) fn emit(record: &Record) {
    // A panic while a record was being written must not silence the log.
    let mut core = bridge().core.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(core) = core.as_mut() {
        core.log(record);
    }
}

/// Starts the loggers of `config` (C++ `loggers::configure`) and makes them
/// the destination of the `log` crate. `root` is the database directory
/// (C++ `loggers::set_path`). Called again, it replaces the loggers (the
/// C++ does that when the host configuration changes).
pub fn configure(config: &Config, root: &Path) -> Result<(), LogError> {
    let core = Core::new(config, root)?;
    let bridge = bridge();
    *bridge.core.lock().unwrap_or_else(|e| e.into_inner()) = Some(core);
    if log::set_logger(bridge).is_ok() {
        log::set_max_level(if bridge.trace {
            log::LevelFilter::Trace
        } else {
            log::LevelFilter::Debug
        });
    }
    Ok(())
}

/// Stops every logger (a `pipe` logger's command gets its end of input).
pub fn shutdown() {
    *bridge().core.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// A record of any severity (for parts that have the C++ levels already).
pub fn emit_record(severity: Level, channel: &str, text: &str) {
    emit(&record(severity, channel, text));
}

/// A record of severity `critical` (C++ `PSIBASE_LOG(logger, critical)`).
pub fn critical(channel: &str, text: &str) {
    emit(&record(Level::Critical, channel, text));
}

/// A record of severity `notice`.
pub fn notice(channel: &str, text: &str) {
    emit(&record(Level::Notice, channel, text));
}

#[cfg(test)]
mod tests {
    use super::*;
    use psinode_config::log::format::Format;

    #[test]
    fn prefixes_become_attributes() {
        let id = "0000002A".to_string() + &"AB".repeat(28);
        let r = record(Level::Info, "block", &format!("block 42 {id}: Accepted block"));
        assert_eq!(r.str("Message"), Some(&b"Accepted block"[..]));
        assert_eq!(r.str("Channel"), Some(&b"block"[..]));
        assert!(matches!(r.get("BlockId"), Some(Value::Hash(_))));
        // The line a C++ node writes with the format of the stock config
        // ("{?: {BlockId}}" is " <id>" when the record has one.)
        let format = Format::parse("[{Severity}]{?: [{Service}]}: {Message}{?: {BlockId}}").unwrap();
        assert_eq!(
            String::from_utf8(format.format(&r)).unwrap(),
            format!("[info]: Accepted block {id}")
        );

        let r = record(Level::Warning, "p2p", "[peer 3] Invalid producer for block");
        assert_eq!(r.str("Message"), Some(&b"Invalid producer for block"[..]));
        assert!(matches!(r.get("PeerId"), Some(Value::Int(3))));

        // Not a block prefix: left as it is
        for text in ["block 42 abc: x", "block x: y", "blocks 1 2", "Read head block"] {
            let r = record(Level::Debug, "chain", text);
            assert_eq!(r.str("Message"), Some(text.as_bytes()));
            assert!(!r.has("BlockId"));
        }
    }
}
