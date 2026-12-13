//! The node's loggers (`libraries/psibase/native/src/log.cpp`): what a log
//! record is, the filter and format languages of a logger's configuration,
//! and the configuration itself.
//!
//! The C++ is built on Boost.Log; this is not a binding to anything. It
//! keeps the things that are interface:
//!
//! * the **attributes** of a record and the type of each ([`Value`]): a
//!   filter or a format reads an attribute only if it has the type the
//!   attribute was registered with (`do_init`, `log.cpp:2705`);
//! * the **filter language** ([`filter`]) and the **format language**
//!   ([`format`]), parsed by ports of the C++ parsers, so that the same
//!   texts are accepted and mean the same;
//! * the **output of every format**, byte for byte: operators' tools and
//!   the tests read log lines (plan 6.4);
//! * the **logger configuration** ([`config`]): `[logger.<name>]` sections
//!   of the config file, the `loggers` object of the host configuration
//!   JSON, and what is written back to the file.
//!
//! [`core`] is the logger of a process: the configured loggers
//! ([`rotation`] is the file logger) and the readers of the admin log
//! stream ([`stream`]), fed records; [`scope`] is the attributes of what a
//! thread is doing. `rust/node/psinode/LOGGING.md` is the contract.

pub mod config;
pub mod core;
pub mod filter;
pub mod format;
pub mod rotation;
pub mod scope;
pub mod stream;

use psibase::{AccountNumber, BlockHeader, Checksum256, TransactionTrace};
use std::sync::Arc;

/// C++ `loggers::level`
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u32)]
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

    /// The name the C++ prints (`operator<<`)
    pub fn name(self) -> &'static str {
        match self {
            Level::Debug => "debug",
            Level::Info => "info",
            Level::Notice => "notice",
            Level::Warning => "warning",
            Level::Error => "error",
            Level::Critical => "critical",
        }
    }

    pub fn from_name(name: &str) -> Option<Level> {
        Level::ALL.into_iter().find(|l| l.name() == name)
    }

    /// The syslog severity (C++ `to_syslog`)
    pub fn syslog(self) -> u32 {
        match self {
            Level::Debug => 7,
            Level::Info => 6,
            Level::Notice => 5,
            Level::Warning => 4,
            Level::Error => 3,
            Level::Critical => 2,
        }
    }

    /// The severity of a service's `LogMessage` (`LogSocket.cpp`)
    pub fn from_u32(value: u32) -> Option<Level> {
        Level::ALL.get(value as usize).copied()
    }
}

impl std::fmt::Display for Level {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// A point in time: microseconds since 1970-01-01T00:00:00Z (C++
/// `std::chrono::system_clock::time_point`)
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct TimeStamp(pub i64);

impl TimeStamp {
    pub fn now() -> Self {
        let now = std::time::SystemTime::now();
        match now.duration_since(std::time::UNIX_EPOCH) {
            Ok(d) => TimeStamp(d.as_micros() as i64),
            Err(e) => TimeStamp(-(e.duration().as_micros() as i64)),
        }
    }

    pub fn from_secs(secs: i64) -> Self {
        TimeStamp(secs * 1_000_000)
    }

    /// `YYYY-MM-DDThh:mm:ss.mmmZ` (C++ `format_timestamp`)
    pub fn write(self, out: &mut Vec<u8>) {
        let days = self.0.div_euclid(86_400_000_000);
        let in_day_ms = self.0.rem_euclid(86_400_000_000) / 1000;
        let (y, m, d) = civil_from_days(days);
        let (h, min, s, ms) = (
            in_day_ms / 3_600_000,
            in_day_ms / 60_000 % 60,
            in_day_ms / 1000 % 60,
            in_day_ms % 1000,
        );
        out.extend_from_slice(
            format!("{y:04}-{m:02}-{d:02}T{h:02}:{min:02}:{s:02}.{ms:03}Z").as_bytes(),
        );
    }

    /// Reads `YYYY-MM-DDThh:mm:ssZ` and nothing else (C++ `parse_timestamp`)
    pub fn parse(text: &[u8]) -> Option<(TimeStamp, &[u8])> {
        fn fixed(text: &[u8], pos: usize, n: usize) -> Option<i64> {
            let digits = text.get(pos..pos + n)?;
            let mut value = 0i64;
            for &c in digits {
                if !c.is_ascii_digit() {
                    return None;
                }
                value = value * 10 + (c - b'0') as i64;
            }
            Some(value)
        }
        let ch = |pos: usize, c: u8| text.get(pos).copied() == Some(c);
        let year = fixed(text, 0, 4)?;
        if !ch(4, b'-') {
            return None;
        }
        let month = fixed(text, 5, 2).filter(|m| (1..=12).contains(m))?;
        if !ch(7, b'-') {
            return None;
        }
        let day = fixed(text, 8, 2).filter(|d| (1..=31).contains(d))?;
        if !ch(10, b'T') {
            return None;
        }
        let hours = fixed(text, 11, 2).filter(|h| *h <= 23)?;
        if !ch(13, b':') {
            return None;
        }
        let minutes = fixed(text, 14, 2).filter(|m| *m <= 59)?;
        if !ch(16, b':') {
            return None;
        }
        let seconds = fixed(text, 17, 2).filter(|s| *s <= 59)?;
        if !ch(19, b'Z') {
            return None;
        }
        // year_month_day::ok()
        if day > days_in_month(year, month) {
            return None;
        }
        let days = days_from_civil(year, month, day);
        Some((
            TimeStamp::from_secs(days * 86400 + hours * 3600 + minutes * 60 + seconds),
            &text[20..],
        ))
    }
}

pub(crate) fn is_leap(y: i64) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}

pub(crate) fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => 28 + is_leap(y) as i64,
    }
}

/// Days since 1970-01-01 of a date of the proleptic Gregorian calendar
pub(crate) fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub(crate) fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// The value of an attribute of a log record, with the C++ type it has.
///
/// The type is part of the behaviour: the C++ reads an attribute with
/// `boost::log::extract<T>`, which finds nothing when the value has another
/// type. `PeerId` is the example: connections attach an `int`, the format
/// `{PeerId}` reads an `int`, and the JSON format reads an `unsigned` and
/// so never prints it.
#[derive(Debug, Clone)]
pub enum Value {
    /// `std::string`. Bytes: a service may log anything.
    Str(Vec<u8>),
    Level(Level),
    Time(TimeStamp),
    /// `Checksum256`
    Hash(Checksum256),
    Account(AccountNumber),
    /// `int`
    Int(i32),
    /// `unsigned`
    Unsigned(u32),
    /// `std::uint64_t`
    U64(u64),
    /// `std::chrono::microseconds`
    Micros(i64),
    /// `boost::log::process_id`
    ProcessId(u64),
    BlockHeader(Arc<BlockHeader>),
    Trace(Arc<TransactionTrace>),
}

impl From<&str> for Value {
    fn from(s: &str) -> Self {
        Value::Str(s.as_bytes().to_vec())
    }
}
impl From<String> for Value {
    fn from(s: String) -> Self {
        Value::Str(s.into_bytes())
    }
}
impl From<Level> for Value {
    fn from(l: Level) -> Self {
        Value::Level(l)
    }
}
impl From<TimeStamp> for Value {
    fn from(t: TimeStamp) -> Self {
        Value::Time(t)
    }
}
impl From<AccountNumber> for Value {
    fn from(a: AccountNumber) -> Self {
        Value::Account(a)
    }
}

/// The C++ type an attribute is registered with (`add_attribute<T>`)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Str,
    Level,
    Time,
    Hash,
    Account,
    Int,
    Unsigned,
    U64,
    Micros,
    ProcessId,
    BlockHeader,
    Trace,
}

impl Value {
    pub fn kind(&self) -> Kind {
        match self {
            Value::Str(_) => Kind::Str,
            Value::Level(_) => Kind::Level,
            Value::Time(_) => Kind::Time,
            Value::Hash(_) => Kind::Hash,
            Value::Account(_) => Kind::Account,
            Value::Int(_) => Kind::Int,
            Value::Unsigned(_) => Kind::Unsigned,
            Value::U64(_) => Kind::U64,
            Value::Micros(_) => Kind::Micros,
            Value::ProcessId(_) => Kind::ProcessId,
            Value::BlockHeader(_) => Kind::BlockHeader,
            Value::Trace(_) => Kind::Trace,
        }
    }
}

/// The attributes the filter and format languages know, with the type each
/// is read as (C++ `do_init`). Names with static storage, as in the C++.
pub const ATTRIBUTES: [(&str, Kind); 24] = [
    ("Message", Kind::Str),
    ("Severity", Kind::Level),
    ("TimeStamp", Kind::Time),
    ("RemoteEndpoint", Kind::Str),
    ("BlockId", Kind::Hash),
    ("TransactionId", Kind::Hash),
    ("Process", Kind::Str),
    ("Channel", Kind::Str),
    ("Service", Kind::Account),
    ("Host", Kind::Str),
    ("PeerId", Kind::Int),
    ("ProcessId", Kind::ProcessId),
    ("BlockHeader", Kind::BlockHeader),
    ("Trace", Kind::Trace),
    ("RequestMethod", Kind::Str),
    ("RequestTarget", Kind::Str),
    ("RequestHost", Kind::Str),
    ("ResponseStatus", Kind::Unsigned),
    ("ResponseBytes", Kind::U64),
    ("PackTime", Kind::Micros),
    ("ServiceLoadTime", Kind::Micros),
    ("DatabaseTime", Kind::Micros),
    ("WasmExecTime", Kind::Micros),
    ("ResponseTime", Kind::Micros),
];

/// The registered attribute with this name
pub fn attribute(name: &str) -> Option<(&'static str, Kind)> {
    ATTRIBUTES.iter().copied().find(|(n, _)| *n == name)
}

/// One log record: its attributes by name. `Message` is the text;
/// `Severity`, `TimeStamp`, `Host`, `Process` and `ProcessId` are on every
/// record the node makes ([`Record::new`]).
#[derive(Debug, Clone, Default)]
pub struct Record {
    /// The name of a registered attribute is the table's (no allocation).
    attrs: Vec<(std::borrow::Cow<'static, str>, Value)>,
}

impl Record {
    /// A record with no attribute at all (for tests and replays)
    pub fn empty() -> Self {
        Record::default()
    }

    /// A record as the node's loggers make it: the message and severity,
    /// the time now, and the process attributes (`do_init`: `TimeStamp`,
    /// `Host`, `Process`, `ProcessId`).
    pub fn new(severity: Level, message: impl Into<Vec<u8>>) -> Self {
        let mut record = Record::empty();
        record.set("Message", Value::Str(message.into()));
        record.set("Severity", Value::Level(severity));
        record.set("TimeStamp", Value::Time(TimeStamp::now()));
        let process = process_attributes();
        record.set("Host", Value::Str(process.host.clone().into_bytes()));
        record.set("Process", Value::Str(process.process.clone().into_bytes()));
        record.set("ProcessId", Value::ProcessId(process.pid));
        record
    }

    pub fn set(&mut self, name: &str, value: impl Into<Value>) -> &mut Self {
        let value = value.into();
        match self.attrs.iter_mut().find(|(n, _)| n == name) {
            Some(slot) => slot.1 = value,
            None => {
                let name = match attribute(name) {
                    Some((name, _)) => std::borrow::Cow::Borrowed(name),
                    None => std::borrow::Cow::Owned(name.to_string()),
                };
                self.attrs.push((name, value));
            }
        }
        self
    }

    pub fn with(mut self, name: &str, value: impl Into<Value>) -> Self {
        self.set(name, value);
        self
    }

    pub fn get(&self, name: &str) -> Option<&Value> {
        self.attrs.iter().find(|(n, _)| n == name).map(|(_, v)| v)
    }

    /// Whether the record has the attribute, whatever its type (C++
    /// `attribute_values().count(name)`)
    pub fn has(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    pub fn str(&self, name: &str) -> Option<&[u8]> {
        match self.get(name) {
            Some(Value::Str(s)) => Some(s),
            _ => None,
        }
    }
}

struct ProcessAttributes {
    host: String,
    process: String,
    pid: u64,
}

fn process_attributes() -> &'static ProcessAttributes {
    static ATTRS: std::sync::OnceLock<ProcessAttributes> = std::sync::OnceLock::new();
    ATTRS.get_or_init(|| {
        let mut buf = [0u8; 256];
        // SAFETY: gethostname writes at most buf.len() bytes into buf.
        let host = if unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) } == 0 {
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len() - 1);
            String::from_utf8_lossy(&buf[..len]).into_owned()
        } else {
            String::new()
        };
        // boost::log::attributes::current_process_name: the file name of
        // the executable
        let process = std::env::current_exe()
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_default();
        ProcessAttributes {
            host,
            process,
            pid: std::process::id() as u64,
        }
    })
}

/// Fixes anything that is not allowed in a log message: control characters
/// except tabs become spaces (C++ `loggers::sanitize`). This conversion is
/// not reversible.
pub fn sanitize(message: &[u8]) -> Vec<u8> {
    message
        .iter()
        .map(|&ch| {
            if (ch < 32 && ch != b'\t') || ch == 127 {
                b' '
            } else {
                ch
            }
        })
        .collect()
}

/// `Checksum256` as the logs print it: upper case hex (C++
/// `loggers::to_string`)
pub fn hash_to_string(hash: &Checksum256) -> String {
    hash.iter().map(|b| format!("{b:02X}")).collect()
}

/// A configuration that is refused, with the text of the C++ exception
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogError(pub String);

impl std::fmt::Display for LogError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for LogError {}

pub(crate) fn err<T>(text: impl Into<String>) -> Result<T, LogError> {
    Err(LogError(text.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps() {
        let mut out = Vec::new();
        TimeStamp(1_764_665_340_301_999).write(&mut out);
        assert_eq!(out, b"2025-12-02T08:49:00.301Z");
        let (t, rest) = TimeStamp::parse(b"2025-12-02T08:49:00Z rest").unwrap();
        assert_eq!(t, TimeStamp::from_secs(1_764_665_340));
        assert_eq!(rest, b" rest");
        for bad in [
            "2025-02-30T00:00:00Z",
            "2025-13-01T00:00:00Z",
            "2025-12-02 08:49:00Z",
            "2025-12-02T24:00:00Z",
            "2025-12-02T08:49:00",
            "25-12-02T08:49:00Z",
        ] {
            assert!(TimeStamp::parse(bad.as_bytes()).is_none(), "{bad}");
        }
        assert!(TimeStamp::parse(b"2024-02-29T23:59:59Z").is_some());
        let mut out = Vec::new();
        TimeStamp(-1).write(&mut out);
        assert_eq!(out, b"1969-12-31T23:59:59.999Z");
        for days in [-800_000i64, -1, 0, 59, 60, 365, 11_016, 20_000, 500_000] {
            let (y, m, d) = civil_from_days(days);
            assert_eq!(days_from_civil(y, m, d), days);
        }
    }

    #[test]
    fn sanitizing() {
        assert_eq!(
            sanitize(b"a\tb\nc\x7fd\x1be\xc2\xb5"),
            b"a\tb c d e\xc2\xb5"
        );
    }
}
