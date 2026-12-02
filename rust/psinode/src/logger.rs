//! A logger for the binary: one line per record on stderr,
//! `<UTC time> [<level>] [<channel>] <text>`. The channels are the C++
//! node's (`chain`, `block`, `consensus`, `p2p`) and the texts are its
//! phrases ("Accepted block", "New head block", "Committing block N", ...),
//! so that the same test harness can read both nodes' logs.

use log::{Level, LevelFilter, Log, Metadata, Record};
use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

struct Logger {
    level: LevelFilter,
}

/// `YYYY-MM-DDTHH:MM:SS.mmmZ` (civil-from-days, no dependency).
pub fn utc_now() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let secs = now.as_secs() as i64;
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60,
        now.subsec_millis()
    )
}

impl Log for Logger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        // The node's own channels at the level asked for; other crates
        // (the compiler logs every function at trace) only their warnings.
        const OURS: [&str; 5] = ["chain", "block", "consensus", "p2p", "p2p-link"];
        if OURS.contains(&metadata.target()) {
            metadata.level() <= self.level
        } else {
            metadata.level() <= self.level.min(LevelFilter::Warn)
        }
    }
    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let level = match record.level() {
            Level::Error => "error",
            Level::Warn => "warning",
            Level::Info => "info",
            Level::Debug => "debug",
            Level::Trace => "trace",
        };
        let stderr = std::io::stderr();
        let mut out = stderr.lock();
        let _ = writeln!(out, "{} [{}] [{}] {}", utc_now(), level, record.target(), record.args());
    }
    fn flush(&self) {
        let _ = std::io::stderr().flush();
    }
}

pub fn parse_level(text: &str) -> Option<LevelFilter> {
    Some(match text {
        "off" => LevelFilter::Off,
        "error" => LevelFilter::Error,
        "warning" | "warn" => LevelFilter::Warn,
        "info" => LevelFilter::Info,
        "debug" => LevelFilter::Debug,
        "trace" => LevelFilter::Trace,
        _ => return None,
    })
}

pub fn install(level: LevelFilter) {
    let logger: &'static Logger = Box::leak(Box::new(Logger { level }));
    if log::set_logger(logger).is_ok() {
        log::set_max_level(level);
    }
}
