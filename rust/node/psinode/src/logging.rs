//! The node's own log, through the loggers of its configuration and to the
//! readers of the admin log stream. The contract (logger types and keys,
//! attributes, rotation, the stream's protocol, what differs from the C++
//! node) is `rust/node/psinode/LOGGING.md`.
//!
//! # Changing the loggers while the node runs
//!
//! ```ignore
//! pub fn reload(config: &psinode_config::log::config::Config) -> Result<(), LogError>
//! ```
//!
//! [`reload`] replaces the whole set of loggers with those of `config`, at
//! once: every record is written by the old set or by the new one, never
//! by half of each. On `Err` (the text is the reason, as the C++ words it
//! where the C++ has the same refusal) nothing has changed. A logger that
//! keeps its name and what it writes to (the same `filename` and `target`,
//! the same `path`, the same `command`) keeps it open and takes the new
//! filter, format, limits and rotation time; any other is closed (a file
//! with records in it is rotated, a command gets its end of input) and
//! the new one started. An empty `config` stops logging. It may be called
//! from any thread, at any time after [`configure`]; it takes the lock
//! that only reloads and stream readers take, never one a logging thread
//! waits on.
//!
//! A `Config` is made with `Config::from_json(&loggers_json, root())` (the
//! `loggers` member of the host configuration, as x-admin sends it) or
//! `Config::from_options` (the `logger.*` options of a config file);
//! relative file names in it are below [`root`], the database directory.
//! [`current`] is the configuration that is running.
//!
//! # Where records come from
//!
//! The node crates log with the `log` crate (`log::info!(target: "chain",
//! ...)`); this is the `log::Log` that turns each of those into a record
//! of the C++ kind and gives it to the logger
//! ([`psinode_config::log::core::Logger`]), which filters and formats it
//! for every configured logger and stream reader as the C++ does. With no
//! logger configured and no reader nothing is logged, as in the C++.
//!
//! | `log` | Record |
//! |---|---|
//! | the target | `Channel` (`chain`, `block`, `consensus`, `p2p`, `transaction`, ..., as the C++ channels) |
//! | the level | `Severity`: error, warning (`warn`), info, debug; `trace` is debug and only passes with `PSINODE_RS_TRACE=1` |
//! | a text that starts with `block <num> <id>: ` | `BlockId` (the C++ sets it as a scoped attribute), and the text without it |
//! | a text that starts with `[peer <n>] ` | `PeerId`, `RemoteEndpoint` if the peer's is known ([`set_peer_endpoint`]), and the text without it |
//! | on `chain`, `Transaction failed: <why> <id>` | `TransactionId`, and the text without the id |
//! | the thread's scopes ([`psinode_config::log::scope`]) | `BlockHeader`, `Trace`, whatever is in scope |
//! | | `TimeStamp`, `Host`, `Process`, `ProcessId` as on every record |
//!
//! `notice` and `critical` have no `log` level: [`critical`] and
//! [`notice`] make such records directly. A record of a node-local service
//! (the log socket) arrives through [`emit_record`] as `[<service>] text`
//! and gets `Channel` `service` and `Service`.
//!
//! Records of other crates (the compiler logs every function at trace) pass
//! only as warnings and errors, with their module path as the channel.
//!
//! # What a record costs
//!
//! A record nobody wants (no logger's or reader's filter could pass its
//! channel and severity) costs one comparison in the `log` macro, or that
//! and one atomic load: its text is not formatted, nothing is allocated
//! and no lock is taken (`tests/logging_cost.rs` counts). Use
//! [`wants`] before making anything expensive for a record that is not a
//! `log` macro.

use psinode_config::log::config::Config;
use psinode_config::log::core::{self, Logger};
use psinode_config::log::stream::{Sent, Wake};
use psinode_config::log::{scope, Level, LogError, Record, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};

/// The channels of the node's own crates.
pub const CHANNELS: [&str; 9] = core::CHANNELS;

/// The target of records that have no channel: the C++ `loggers::generic`
/// (storage, start and stop, the options).
pub const GENERIC: &str = "psinode";

struct Bridge {
    trace: bool,
    root: RwLock<PathBuf>,
    /// The endpoint of each connected peer, for `RemoteEndpoint`
    peers: RwLock<HashMap<i32, String>>,
}

static BRIDGE: OnceLock<Bridge> = OnceLock::new();

fn bridge() -> &'static Bridge {
    BRIDGE.get_or_init(|| Bridge {
        trace: std::env::var("PSINODE_RS_TRACE").is_ok_and(|v| !v.is_empty() && v != "0"),
        root: RwLock::new(PathBuf::new()),
        peers: RwLock::new(HashMap::new()),
    })
}

/// A leading `block <num> <64 hex digits>: `: the id and the rest.
fn block_prefix(text: &str) -> Option<(psibase::Checksum256, &str)> {
    let rest = text.strip_prefix("block ")?;
    let (num, rest) = rest.split_once(' ')?;
    if num.is_empty() || !num.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let id = hash(rest.get(..64)?)?;
    let rest = rest.get(64..)?.strip_prefix(": ")?;
    Some((id, rest))
}

/// 64 hex digits
fn hash(text: &str) -> Option<psibase::Checksum256> {
    if text.len() != 64 {
        return None;
    }
    let mut bytes = [0u8; 32];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(text.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    Some(bytes.into())
}

/// A leading `[peer <n>] `: the number and the rest.
fn peer_prefix(text: &str) -> Option<(i32, &str)> {
    let rest = text.strip_prefix("[peer ")?;
    let (num, rest) = rest.split_once("] ")?;
    Some((num.parse().ok()?, rest))
}

/// `Transaction failed: <why> <64 hex digits>`: the text without the id,
/// and the id (the C++ line, with `TransactionId` as a scoped attribute).
fn failed_transaction(text: &str) -> Option<(&str, psibase::Checksum256)> {
    if !text.starts_with("Transaction failed: ") {
        return None;
    }
    let (rest, id) = text.rsplit_once(' ')?;
    Some((rest, hash(id)?))
}

/// A leading `[<account>] `: the service and the rest (what the log
/// socket's records arrive as).
fn service_prefix(text: &str) -> Option<(psibase::AccountNumber, &str)> {
    let (name, rest) = text.strip_prefix('[')?.split_once("] ")?;
    let account = psibase::AccountNumber::from_exact(name).ok()?;
    (account.value != 0).then_some((account, rest))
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
    let (transaction, text) = match channel == "chain" {
        true => failed_transaction(text).map_or((None, text), |(rest, id)| (Some(id), rest)),
        false => (None, text),
    };
    let mut record = Record::new(severity, text.as_bytes().to_vec());
    if channel != GENERIC {
        record.set("Channel", channel);
    }
    if let Some(id) = block {
        record.set("BlockId", Value::Hash(id));
    }
    if let Some(id) = transaction {
        record.set("TransactionId", Value::Hash(id));
    }
    if let Some(peer) = peer {
        record.set("PeerId", Value::Int(peer));
        let peers = bridge().peers.read().unwrap_or_else(|e| e.into_inner());
        if let Some(endpoint) = peers.get(&peer) {
            record.set("RemoteEndpoint", endpoint.as_str());
        }
    }
    scope::apply(&mut record);
    record
}

fn severity_of(level: log::Level) -> Level {
    match level {
        log::Level::Error => Level::Error,
        log::Level::Warn => Level::Warning,
        log::Level::Info => Level::Info,
        log::Level::Debug | log::Level::Trace => Level::Debug,
    }
}

fn slot(channel: &str) -> usize {
    if channel == GENERIC {
        core::NO_CHANNEL
    } else {
        core::slot(Some(channel))
    }
}

impl log::Log for Bridge {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        let slot = slot(metadata.target());
        let level = metadata.level();
        if (slot == core::OTHER && level > log::Level::Warn)
            || (level == log::Level::Trace && !self.trace)
        {
            return false;
        }
        Logger::global().wants(slot, severity_of(level))
    }

    fn log(&self, entry: &log::Record) {
        if !self.enabled(entry.metadata()) {
            return;
        }
        // Somebody may want it: only now is the text made.
        emit(&record(
            severity_of(entry.level()),
            entry.target(),
            &entry.args().to_string(),
        ));
    }

    fn flush(&self) {}
}

/// Whether any logger or stream reader could want a record of this channel
/// ([`GENERIC`]: none) and severity. One atomic load: ask before making
/// anything expensive for a record.
pub fn wants(channel: &str, severity: Level) -> bool {
    Logger::global().wants(slot(channel), severity)
}

pub(crate) fn emit(record: &Record) {
    Logger::global().log(record);
}

/// What the `log` crate lets through, from what is wanted
fn set_max_level(logger: &Logger) {
    log::set_max_level(match logger.least_wanted() {
        Some(Level::Debug) if bridge().trace => log::LevelFilter::Trace,
        Some(Level::Debug) => log::LevelFilter::Debug,
        Some(Level::Info) => log::LevelFilter::Info,
        Some(Level::Notice | Level::Warning) => log::LevelFilter::Warn,
        Some(Level::Error) => log::LevelFilter::Error,
        Some(Level::Critical) | None => log::LevelFilter::Off,
    });
}

/// Starts the loggers of `config` (C++ `loggers::configure`) and makes them
/// the destination of the `log` crate. `root` is the database directory
/// (C++ `loggers::set_path`).
pub fn configure(config: &Config, root: &Path) -> Result<(), LogError> {
    *bridge().root.write().unwrap_or_else(|e| e.into_inner()) = root.to_path_buf();
    Logger::global().reload(config, root)?;
    if log::set_logger(bridge()).is_ok() {
        Logger::global().on_change(set_max_level);
    }
    Ok(())
}

/// Replaces the set of loggers, at once; on `Err` nothing has changed.
/// See the top of this module.
pub fn reload(config: &Config) -> Result<(), LogError> {
    Logger::global().reload(config, &root())
}

/// The database directory: what relative file names of a logger
/// configuration are below, and where a `pipe` command runs.
pub fn root() -> PathBuf {
    bridge()
        .root
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// The configuration of the running loggers (C++ `loggers::Config::get`)
pub fn current() -> Config {
    Logger::global().config()
}

/// Stops every logger (a file with records in it is rotated, a `pipe`
/// logger's command gets its end of input).
pub fn shutdown() {
    Logger::global().shutdown();
}

/// A record of any severity (for parts that have the C++ levels already).
/// On no channel, a text `[<service>] ...` is a record of that service
/// (channel `service`).
pub fn emit_record(severity: Level, channel: &str, text: &str) {
    let logger = Logger::global();
    if channel == GENERIC {
        let service = logger.wants(core::slot(Some("service")), severity);
        if !service && !logger.wants(core::NO_CHANNEL, severity) {
            return;
        }
        if let Some((account, rest)) = service_prefix(text) {
            if service {
                let mut record = record(severity, "service", rest);
                record.set("Service", account);
                logger.log(&record);
            }
            return;
        }
        if !logger.wants(core::NO_CHANNEL, severity) {
            return;
        }
    } else if !logger.wants(slot(channel), severity) {
        return;
    }
    logger.log(&record(severity, channel, text));
}

/// A record of severity `critical` (C++ `PSIBASE_LOG(logger, critical)`).
pub fn critical(channel: &str, text: &str) {
    emit_record(Level::Critical, channel, text);
}

/// A record of severity `notice`.
pub fn notice(channel: &str, text: &str) {
    emit_record(Level::Notice, channel, text);
}

/// A peer has connected: its records carry `RemoteEndpoint` from now on
/// (the C++ connection's logger has the attribute). An empty endpoint is
/// none.
pub fn set_peer_endpoint(peer: i32, endpoint: &str) {
    let mut peers = bridge().peers.write().unwrap_or_else(|e| e.into_inner());
    match endpoint.is_empty() {
        true => peers.remove(&peer),
        false => peers.insert(peer, endpoint.to_string()),
    };
}

/// The peer is gone (after its last record).
pub fn forget_peer(peer: i32) {
    bridge()
        .peers
        .write()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&peer);
}

// ---------------------------------------------------------------------------
// The admin log stream (`/native/admin/log`): the source side.
//
// The WebSocket side is `psinode-http` (`websocket::LogStream`, served by
// the connection in `server.rs`), which is given [`http_log_stream`]:
//
//   upgrade accepted         stream_open(socket_id, wake)
//   a text message arrives   stream_configure(socket_id, text)
//                              Err(e): close the socket, code 1008, reason e.0
//   woken, or writable again stream_deliver_to(socket_id, &mut |frame| ...)
//                              one text message per frame
//   the socket closes        stream_close(socket_id)

/// The four calls as the HTTP server takes them.
pub fn http_log_stream() -> std::sync::Arc<psinode_http::websocket::LogStream> {
    std::sync::Arc::new(psinode_http::websocket::LogStream {
        open: Box::new(stream_open),
        configure: Box::new(|id, text| stream_configure(id, text).map_err(|e| e.0)),
        deliver: Box::new(|id, send| {
            stream_deliver_to(id, &mut |frame| {
                if send(frame) {
                    Sent::Yes
                } else {
                    Sent::Later
                }
            });
        }),
        close: Box::new(stream_close),
        binary: false,
        outbox: 64,
    })
}

/// One reader's records: [`stream_deliver`] for the socket `socket_id`.
pub fn stream_deliver_to(socket_id: u64, send: &mut dyn FnMut(&[u8]) -> Sent) -> usize {
    Logger::global().stream_deliver(socket_id, send)
}

/// A reader has connected; it is sent nothing until its first
/// configuration. `wake` is called on a thread that logs, when a record is
/// put on the reader's empty queue: it must return at once and must not
/// log (post to the socket's thread, which then calls [`stream_deliver`]).
pub fn stream_open(socket_id: u64, wake: Wake) {
    Logger::global().stream_open(socket_id, wake);
}

/// A message from the reader: `{"filter": <text>, "format": <text>}`, both
/// optional. `Err`: close its socket with code 1008 and this text.
pub fn stream_configure(socket_id: u64, json: &str) -> Result<(), LogError> {
    Logger::global().stream_configure(socket_id, json)
}

/// The reader is gone.
pub fn stream_close(socket_id: u64) {
    Logger::global().stream_close(socket_id);
}

/// Gives every reader what is waiting for it: `send_to_subscriber(socket_id,
/// frame)` once for each record (one WebSocket text message), oldest
/// first, until that reader has no more or the call answers
/// [`Sent::Later`] (the socket cannot take it now: the record stays first
/// in line). Returns how many records were taken. Called by the thread
/// that owns the sockets; it never waits for a thread that logs.
pub fn stream_deliver(send_to_subscriber: &mut dyn FnMut(u64, &[u8]) -> Sent) -> usize {
    Logger::global().stream_deliver_all(send_to_subscriber)
}

#[cfg(test)]
mod tests {
    use super::*;
    use psinode_config::log::format::Format;

    #[test]
    fn prefixes_become_attributes() {
        let id = "0000002A".to_string() + &"AB".repeat(28);
        let r = record(
            Level::Info,
            "block",
            &format!("block 42 {id}: Accepted block"),
        );
        assert_eq!(r.str("Message"), Some(&b"Accepted block"[..]));
        assert_eq!(r.str("Channel"), Some(&b"block"[..]));
        assert!(matches!(r.get("BlockId"), Some(Value::Hash(_))));
        // The line a C++ node writes with the format of the stock config
        // ("{?: {BlockId}}" is " <id>" when the record has one.)
        let format =
            Format::parse("[{Severity}]{?: [{Service}]}: {Message}{?: {BlockId}}").unwrap();
        assert_eq!(
            String::from_utf8(format.format(&r)).unwrap(),
            format!("[info]: Accepted block {id}")
        );

        let r = record(Level::Warning, "p2p", "[peer 3] Invalid producer for block");
        assert_eq!(r.str("Message"), Some(&b"Invalid producer for block"[..]));
        assert!(matches!(r.get("PeerId"), Some(Value::Int(3))));
        assert!(!r.has("RemoteEndpoint"));

        // Not a block prefix: left as it is
        for text in [
            "block 42 abc: x",
            "block x: y",
            "blocks 1 2",
            "Read head block",
        ] {
            let r = record(Level::Debug, "chain", text);
            assert_eq!(r.str("Message"), Some(text.as_bytes()));
            assert!(!r.has("BlockId"));
        }
    }

    #[test]
    fn remote_endpoint_of_a_peer() {
        // (peer numbers no other test uses: the table is the process's)
        set_peer_endpoint(9001, "10.0.0.7:8080");
        set_peer_endpoint(9002, "");
        let r = record(Level::Info, "p2p", "[peer 9001] Disconnected: closed");
        assert_eq!(r.str("RemoteEndpoint"), Some(&b"10.0.0.7:8080"[..]));
        assert!(matches!(r.get("PeerId"), Some(Value::Int(9001))));
        assert!(!record(Level::Info, "p2p", "[peer 9002] Connected").has("RemoteEndpoint"));
        // The C++ node's line for it, with the stock format
        let format = Format::parse("[{Severity}]{?: [{RemoteEndpoint}]}: {Message}").unwrap();
        assert_eq!(
            String::from_utf8(format.format(&r)).unwrap(),
            "[info] [10.0.0.7:8080]: Disconnected: closed"
        );
        forget_peer(9001);
        assert!(!record(Level::Info, "p2p", "[peer 9001] late").has("RemoteEndpoint"));
    }

    #[test]
    fn transaction_id_of_a_failed_transaction() {
        let id = "ab".repeat(32);
        let r = record(
            Level::Info,
            "chain",
            &format!("Transaction failed: transaction is 9 bytes {id}"),
        );
        assert_eq!(
            r.str("Message"),
            Some(&b"Transaction failed: transaction is 9 bytes"[..])
        );
        assert!(matches!(r.get("TransactionId"), Some(Value::Hash(h)) if *h == [0xab; 32]));
        // The stock format writes the id after the message, as the C++
        let format = Format::parse("{Message}{?: {TransactionId}}").unwrap();
        assert_eq!(
            String::from_utf8(format.format(&r)).unwrap(),
            format!(
                "Transaction failed: transaction is 9 bytes {}",
                id.to_uppercase()
            )
        );
        // Only that line, only on that channel, only with an id
        for (channel, text) in [
            ("chain", format!("Transaction succeeded {id}")),
            ("block", format!("Transaction failed: x {id}")),
            ("chain", "Transaction failed: no id here".to_string()),
        ] {
            let r = record(Level::Info, channel, &text);
            assert!(!r.has("TransactionId"), "{text}");
            assert_eq!(r.str("Message"), Some(text.as_bytes()));
        }
    }

    #[test]
    fn service_of_a_service_record() {
        let (service, rest) = service_prefix("[x-admin] started").unwrap();
        assert_eq!(service.to_string(), "x-admin");
        assert_eq!(rest, "started");
        for text in [
            "[peer 3] x",
            "[] x",
            "[Not An Account] x",
            "[x-admin]no space",
            "x-admin] x",
            "[UPPER] x",
        ] {
            assert!(service_prefix(text).is_none(), "{text}");
        }
    }

    #[test]
    fn scopes_reach_the_record() {
        let header = psibase::BlockHeader {
            blockNum: 42,
            ..Default::default()
        };
        let id = [0x2a; 32];
        let trace = psibase::TransactionTrace {
            action_traces: Vec::new(),
            error: Some("why".to_string().into()),
            cause: Some(12),
        };
        {
            let _block = scope::block(&header, &id.into());
            let _trace = scope::scoped("Trace", Value::Trace(std::sync::Arc::new(trace)));
            let r = record(Level::Info, "block", "Accepted block");
            assert!(
                matches!(r.get("BlockHeader"), Some(Value::BlockHeader(h)) if h.blockNum == 42)
            );
            assert!(matches!(r.get("BlockId"), Some(Value::Hash(h)) if *h == id));
            assert!(matches!(r.get("Trace"), Some(Value::Trace(t)) if t.error.is_some()));
            // The JSON a stream reader gets has the header
            let json = String::from_utf8(Format::json().format(&r)).unwrap();
            assert!(json.contains("\"BlockHeader\":{"), "{json}");
            assert!(json.contains("\"blockNum\":42"), "{json}");
            // A block the text names is the record's, whatever the scope,
            // and the header in scope is not that block's
            let other = "CD".repeat(32);
            let r = record(
                Level::Info,
                "block",
                &format!("block 7 {other}: Accepted block"),
            );
            assert!(matches!(r.get("BlockId"), Some(Value::Hash(h)) if *h == [0xcd; 32]));
            assert!(!r.has("BlockHeader"));
            assert!(r.has("Trace"));
            // ... and is when the text names the block in scope
            let same = "2A".repeat(32);
            let r = record(
                Level::Info,
                "block",
                &format!("block 42 {same}: Accepted block"),
            );
            assert!(r.has("BlockHeader"));
        }
        assert!(!record(Level::Info, "block", "Accepted block").has("BlockHeader"));
    }
}
