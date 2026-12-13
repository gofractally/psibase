//! The file logger: file name patterns, rotation by size and by time, and
//! the collection of rotated files (`maxFiles`, `maxSize`).
//!
//! The C++ node gets all of this from Boost.Log's `text_file_backend`
//! (1.90, `libs/log/src/text_file_backend.cpp`) driven by `FileSinkConfig`
//! and `parse_rotation_time` (`log.cpp:727-1194`). The rules are written
//! out in `rust/node/psinode/LOGGING.md`, section "File logger"; where this
//! differs from the C++ on purpose the section says so.
//!
//! Nothing here stops the node: every failure of the file system is an
//! `Err` of [`FileSink::consume`] (the record is lost and counted by the
//! caller) or is passed over (a rename, a delete, a scan).

use super::config::{validate_rotation_time, FileSinkConfig};
use super::{civil_from_days, days_from_civil, days_in_month, LogError, TimeStamp};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const DAY: i64 = 86_400_000_000;
const SECOND: i64 = 1_000_000;

/// The time, as the file logger reads it (rotation times and the dates in
/// file names). The node's is [`SystemClock`]; the tests have their own.
pub trait Clock: Send + Sync {
    fn now(&self) -> TimeStamp;
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> TimeStamp {
        TimeStamp::now()
    }
}

/// How the file logger reaches the files it writes. The node's is
/// [`RealFiles`]; the test of a full disk has one whose writes fail.
pub trait Files: Send + Sync {
    /// Opens `path` for appending (made if it is not there) and says how
    /// long it is.
    fn open_append(&self, path: &Path) -> std::io::Result<(Box<dyn Write + Send>, u64)>;
}

pub struct RealFiles;

impl Files for RealFiles {
    fn open_append(&self, path: &Path) -> std::io::Result<(Box<dyn Write + Send>, u64)> {
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        let size = file.metadata()?.len();
        Ok((Box::new(file), size))
    }
}

// ---------------------------------------------------------------------------
// rotationTime

/// A parsed `rotationTime` (C++ `parse_rotation_time`):
///
/// * `[[MM-]DDT]hh:mm:ssZ`: every day, month or year at that time (UTC)
/// * `PnYnMnDTnHnMnS` or `PnW`: so long after the first record written
/// * `R/YYYY-MM-DDThh:mm:ssZ/<duration>`: every such duration from a start
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Schedule {
    At {
        month: Option<i64>,
        day: Option<i64>,
        micros: i64,
    },
    Every {
        months: i64,
        micros: i64,
    },
    Repeating {
        base: TimeStamp,
        months: i64,
        micros: i64,
    },
}

fn two_digits(text: &[u8]) -> i64 {
    ((text[0] - b'0') as i64) * 10 + (text[1] - b'0') as i64
}

/// `hh:mm:ssZ`, already checked
fn time_of_day(text: &[u8]) -> i64 {
    (two_digits(&text[0..2]) * 3600 + two_digits(&text[3..5]) * 60 + two_digits(&text[6..8]))
        * SECOND
}

/// `PnYnMnDTnHnMnS` or `PnW`, already checked: calendar months and the rest
fn duration(text: &[u8]) -> (i64, i64) {
    let mut d = &text[1..];
    let (mut months, mut micros) = (0i64, 0i64);
    let mut in_time = false;
    while !d.is_empty() {
        if d[0] == b'T' {
            in_time = true;
            d = &d[1..];
            continue;
        }
        let digits = d.iter().take_while(|c| c.is_ascii_digit()).count();
        let value: i64 = std::str::from_utf8(&d[..digits])
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let seconds = |per: i64| value.saturating_mul(per).saturating_mul(SECOND);
        match (d[digits], in_time) {
            (b'Y', _) => months = months.saturating_add(value.saturating_mul(12)),
            (b'M', false) => months = months.saturating_add(value),
            (b'D', _) => micros = micros.saturating_add(seconds(86_400)),
            (b'W', _) => micros = micros.saturating_add(seconds(7 * 86_400)),
            (b'H', _) => micros = micros.saturating_add(seconds(3600)),
            (b'M', true) => micros = micros.saturating_add(seconds(60)),
            _ => micros = micros.saturating_add(seconds(1)),
        }
        d = &d[digits + 1..];
    }
    (months, micros)
}

/// `t` moved by `months` calendar months; a day the month does not have is
/// its last day.
fn add_months(t: TimeStamp, months: i64) -> TimeStamp {
    let days = t.0.div_euclid(DAY);
    let in_day = t.0.rem_euclid(DAY);
    let (y, m, d) = civil_from_days(days);
    let total = y * 12 + (m - 1) + months;
    let (y, m) = (total.div_euclid(12), total.rem_euclid(12) + 1);
    let d = d.min(days_in_month(y, m));
    TimeStamp(days_from_civil(y, m, d) * DAY + in_day)
}

impl Schedule {
    /// Fails with the C++ texts ([`validate_rotation_time`]).
    pub fn parse(text: &str) -> Result<Schedule, LogError> {
        validate_rotation_time(text)?;
        let s = text.as_bytes();
        Ok(match s[0] {
            b'R' => {
                let (base, rest) = TimeStamp::parse(&s[2..]).expect("validated");
                let (months, micros) = duration(&rest[1..]);
                Schedule::Repeating {
                    base,
                    months,
                    micros,
                }
            }
            b'P' => {
                let (months, micros) = duration(s);
                Schedule::Every { months, micros }
            }
            _ => {
                let mut time = s;
                let (mut month, mut day) = (None, None);
                if time.len() == 15 {
                    month = Some(two_digits(time));
                    time = &time[3..];
                }
                if time.len() == 12 {
                    day = Some(two_digits(time));
                    time = &time[3..];
                }
                if time.len() == 10 {
                    time = &time[1..];
                }
                Schedule::At {
                    month,
                    day,
                    micros: time_of_day(time),
                }
            }
        })
    }

    /// The next time to rotate, for a file whose period began at `now`
    /// (C++ `time_rotation::update`).
    pub fn next(&self, now: TimeStamp) -> TimeStamp {
        match *self {
            Schedule::At { month, day, micros } => {
                let (y, m, d) = civil_from_days(now.0.div_euclid(DAY));
                let (mut y, mut m) = (y, month.unwrap_or(m));
                let d = day.unwrap_or(d);
                // The first time point that matches. A day the month does
                // not have is its last day.
                let at = |y: i64, m: i64| {
                    TimeStamp(days_from_civil(y, m, d.min(days_in_month(y, m))) * DAY + micros)
                };
                // (Strictly after: the C++ answers `now` itself for a record
                // written at the very time, and rotates twice.)
                if at(y, m) <= now {
                    if month.is_some() {
                        y += 1;
                    } else if day.is_some() {
                        m += 1;
                        if m > 12 {
                            m = 1;
                            y += 1;
                        }
                    } else {
                        return TimeStamp(at(y, m).0 + DAY);
                    }
                }
                at(y, m)
            }
            Schedule::Every { months, micros } => {
                TimeStamp(add_months(now, months).0.saturating_add(micros))
            }
            Schedule::Repeating {
                base,
                months,
                micros,
            } => {
                if now < base {
                    base
                } else if months == 0 {
                    TimeStamp(base.0 + ((now.0 - base.0) / micros + 1) * micros)
                } else if micros == 0 {
                    // Whole calendar months from the start
                    let (by, bm, _) = civil_from_days(base.0.div_euclid(DAY));
                    let (ny, nm, _) = civil_from_days(now.0.div_euclid(DAY));
                    let mut k = (((ny - by) * 12 + (nm - bm)) / months).max(0);
                    while add_months(base, k * months) <= now {
                        k += 1;
                    }
                    add_months(base, k * months)
                } else {
                    // At least a month each, so not many steps
                    let mut at = base;
                    while at <= now {
                        at = TimeStamp(add_months(at, months).0.saturating_add(micros));
                    }
                    at
                }
            }
        }
    }
}

/// When a file is due to be rotated by time (C++ `time_rotation`). It is
/// asked when a record is about to be written, and only then: the first
/// time it only notes when the next rotation is.
#[derive(Debug, Clone)]
pub struct TimeRotation {
    pub schedule: Schedule,
    pub start: Option<TimeStamp>,
    pub next: Option<TimeStamp>,
}

impl TimeRotation {
    pub fn new(schedule: Schedule) -> TimeRotation {
        TimeRotation {
            schedule,
            start: None,
            next: None,
        }
    }

    /// A schedule that replaces another while the logger runs (C++
    /// `parse_rotation_time(s, previous_start)`): a duration or a repeating
    /// interval counts from when the file's period began, not from now.
    pub fn replacing(schedule: Schedule, previous_start: Option<TimeStamp>) -> TimeRotation {
        let mut result = TimeRotation::new(schedule);
        if let (Some(start), false) = (
            previous_start,
            matches!(result.schedule, Schedule::At { .. }),
        ) {
            result.start = Some(start);
            result.next = Some(result.schedule.next(start));
        }
        result
    }

    pub fn due(&mut self, now: TimeStamp) -> bool {
        match self.next {
            None => {
                self.next = Some(self.schedule.next(now));
                self.start = Some(now);
                false
            }
            Some(next) if now >= next => {
                self.next = Some(self.schedule.next(now));
                self.start = Some(now);
                true
            }
            Some(_) => false,
        }
    }
}

// ---------------------------------------------------------------------------
// File name patterns

#[derive(Debug, Clone, PartialEq, Eq)]
enum Piece {
    Text(String),
    /// `%N`, `%5N`: the file counter, at least so many digits
    Counter(usize),
    /// One of `y Y m d H M S f`
    Date(u8),
}

/// A file name with placeholders (`psinode-%Y%m%d-%3N.log`):
///
/// | | |
/// |---|---|
/// | `%N`, `%<width>N` | the file counter, zero filled to the width |
/// | `%Y` `%y` `%m` `%d` `%H` `%M` `%S` | the date and time (UTC) when the name is made |
/// | `%f` | microseconds, six digits |
/// | `%%` | `%` |
///
/// Any other placeholder is refused. (Boost formats the name with its
/// date-time facet, which knows more, but cannot find such files again
/// when it scans: "Unsupported placeholder used in pattern for file
/// scanning".)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern {
    pieces: Vec<Piece>,
}

impl Pattern {
    pub fn parse(name: &str) -> Result<Pattern, LogError> {
        let bytes = name.as_bytes();
        let mut pieces = Vec::new();
        let mut text = String::new();
        let mut has_counter = false;
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] != b'%' || i + 1 == bytes.len() {
                // (a lone % at the end is itself)
                let ch = name[i..].chars().next().expect("in range");
                text.push(ch);
                i += ch.len_utf8();
                continue;
            }
            i += 1;
            if bytes[i] == b'%' {
                text.push('%');
                i += 1;
                continue;
            }
            let piece = if b"yYmdHMSf".contains(&bytes[i]) {
                i += 1;
                Piece::Date(bytes[i - 1])
            } else {
                // C++ `parse_counter_placeholder`: [0 +-] [width] [.digits] N
                let mut j = i;
                if b"0 +-".contains(&bytes[j]) {
                    j += 1;
                }
                let digits = bytes[j..].iter().take_while(|c| c.is_ascii_digit()).count();
                let width = name[j..j + digits].parse::<usize>().unwrap_or(0).min(64);
                j += digits;
                if bytes.get(j) == Some(&b'.') {
                    j += 1;
                    j += bytes[j..].iter().take_while(|c| c.is_ascii_digit()).count();
                }
                if bytes.get(j) != Some(&b'N') || has_counter {
                    return Err(LogError(format!(
                        "file logger: unsupported placeholder in the file name pattern: {name}"
                    )));
                }
                has_counter = true;
                i = j + 1;
                Piece::Counter(width)
            };
            if !text.is_empty() {
                pieces.push(Piece::Text(std::mem::take(&mut text)));
            }
            pieces.push(piece);
        }
        if !text.is_empty() {
            pieces.push(Piece::Text(text));
        }
        Ok(Pattern { pieces })
    }

    pub fn has_counter(&self) -> bool {
        self.pieces.iter().any(|p| matches!(p, Piece::Counter(_)))
    }

    /// The name for a counter value at a time
    pub fn generate(&self, counter: u32, now: TimeStamp) -> String {
        use std::fmt::Write;
        let (y, mo, d) = civil_from_days(now.0.div_euclid(DAY));
        let in_day = now.0.rem_euclid(DAY);
        let mut out = String::new();
        for piece in &self.pieces {
            let _ = match piece {
                Piece::Text(text) => {
                    out.push_str(text);
                    Ok(())
                }
                Piece::Counter(width) => write!(out, "{counter:0width$}"),
                Piece::Date(b'Y') => write!(out, "{y:04}"),
                Piece::Date(b'y') => write!(out, "{:02}", y.rem_euclid(100)),
                Piece::Date(b'm') => write!(out, "{mo:02}"),
                Piece::Date(b'd') => write!(out, "{d:02}"),
                Piece::Date(b'H') => write!(out, "{:02}", in_day / (3600 * SECOND)),
                Piece::Date(b'M') => write!(out, "{:02}", in_day / (60 * SECOND) % 60),
                Piece::Date(b'S') => write!(out, "{:02}", in_day / SECOND % 60),
                Piece::Date(_) => write!(out, "{:06}", in_day % SECOND),
            };
        }
        out
    }

    /// Whether a file name could have been made from the pattern, and the
    /// counter it has (C++ `match_pattern`). Digits after the whole pattern
    /// are let through, as in the C++ (the suffix the collector adds to a
    /// name that is taken).
    pub fn matches(&self, name: &str) -> Option<Option<u32>> {
        let mut rest = name.as_bytes();
        let mut counter = None;
        fn digits(rest: &mut &[u8], n: usize) -> bool {
            if rest.len() < n || !rest[..n].iter().all(u8::is_ascii_digit) {
                return false;
            }
            *rest = &rest[n..];
            true
        }
        for piece in &self.pieces {
            match piece {
                Piece::Text(text) => rest = rest.strip_prefix(text.as_bytes())?,
                Piece::Date(b'Y') => digits(&mut rest, 4).then_some(())?,
                Piece::Date(b'f') => digits(&mut rest, 6).then_some(())?,
                Piece::Date(_) => digits(&mut rest, 2).then_some(())?,
                Piece::Counter(width) => {
                    let n = rest.iter().take_while(|c| c.is_ascii_digit()).count();
                    if n < *width || n == 0 {
                        return None;
                    }
                    counter = Some(std::str::from_utf8(&rest[..n]).ok()?.parse::<u32>().ok()?);
                    rest = &rest[n..];
                }
            }
        }
        rest.iter().all(u8::is_ascii_digit).then_some(counter)
    }
}

// ---------------------------------------------------------------------------
// The collector

#[derive(Debug, Clone)]
struct Stored {
    path: PathBuf,
    size: u64,
    modified: std::time::SystemTime,
}

/// The rotated files of one logger, oldest first, and the limits on them
/// (Boost's `file_collector`). The file being written is not one of them.
///
/// **What it may delete.** Only a file this logger rotated itself, and
/// recorded: the names are kept in a manifest beside the files
/// (`.<pattern>.rotated`, one name a line, rewritten at each rotation).
/// Nothing is ever deleted because its name matches a pattern. A name of
/// the manifest is deleted only if it has no directory part, is a name the
/// pattern can make, and is at that moment a regular file (not a symbolic
/// link) in the collector's own directory; anything else is forgotten and
/// left alone. Boost deletes whatever a scan of the directory finds that
/// matches the pattern.
#[derive(Debug)]
pub struct Collector {
    dir: PathBuf,
    manifest: PathBuf,
    pattern: Pattern,
    max_size: u64,
    max_files: u64,
    files: Vec<Stored>,
    total: u64,
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// The file's own description (a symbolic link is not followed), if it is
/// a regular file
fn regular_file(path: &Path) -> Option<std::fs::Metadata> {
    std::fs::symlink_metadata(path)
        .ok()
        .filter(|meta| meta.file_type().is_file())
}

impl Collector {
    /// `pattern_name` is the pattern as it is written (it names the
    /// manifest); `pattern` is what a rotated file of this logger is
    /// called.
    pub fn new(
        dir: &Path,
        pattern_name: &str,
        pattern: Pattern,
        max_size: u64,
        max_files: u64,
    ) -> Collector {
        let _ = std::fs::create_dir_all(dir);
        let mut collector = Collector {
            dir: dir.to_path_buf(),
            manifest: dir.join(format!(".{pattern_name}.rotated")),
            pattern,
            max_size,
            max_files,
            files: Vec::new(),
            total: 0,
        };
        collector.load();
        collector
    }

    pub fn set_limits(&mut self, max_size: u64, max_files: u64) {
        self.max_size = max_size;
        self.max_files = max_files;
    }

    /// The rotated files it knows, oldest first
    pub fn files(&self) -> Vec<PathBuf> {
        self.files.iter().map(|f| f.path.clone()).collect()
    }

    /// The file of the manifest
    pub fn manifest(&self) -> &Path {
        &self.manifest
    }

    /// A name of the manifest that this logger could have rotated to: in
    /// the directory itself, and a name the pattern makes.
    fn own_name(&self, name: &str) -> bool {
        !name.is_empty()
            && !name.contains(['/', '\\', '\0'])
            && name != "."
            && name != ".."
            && self.pattern.matches(name).is_some()
    }

    /// Reads the manifest: the files rotated by the runs before, those
    /// that are still there.
    fn load(&mut self) {
        let Ok(text) = std::fs::read_to_string(&self.manifest) else {
            return;
        };
        for name in text.lines() {
            let path = self.dir.join(name);
            if !self.own_name(name) || self.files.iter().any(|f| f.path == path) {
                continue;
            }
            let Some(meta) = regular_file(&path) else {
                continue;
            };
            self.total += meta.len();
            self.files.push(Stored {
                path,
                size: meta.len(),
                modified: meta.modified().unwrap_or(std::time::UNIX_EPOCH),
            });
        }
        self.files
            .sort_by(|a, b| (a.modified, &a.path).cmp(&(b.modified, &b.path)));
    }

    /// Writes the manifest (a new file, renamed into place). A manifest
    /// that cannot be written costs the collection of those files by a
    /// later run, never a file.
    fn save(&self) {
        let mut text = String::new();
        for name in self
            .files
            .iter()
            .filter_map(|f| f.path.file_name().and_then(|n| n.to_str()))
        {
            text.push_str(name);
            text.push('\n');
        }
        let mut temporary = self.manifest.clone().into_os_string();
        temporary.push(".new");
        let temporary = PathBuf::from(temporary);
        if std::fs::write(&temporary, text).is_ok() {
            let _ = std::fs::rename(&temporary, &self.manifest);
        }
    }

    /// The counter of the newest name in `dir` that the pattern could have
    /// made, whoever made it. Only names are read: this is so that the
    /// next name is one that is not taken, and nothing else.
    pub fn newest_counter(dir: &Path, pattern: &Pattern) -> Option<u32> {
        let mut last = None;
        for entry in std::fs::read_dir(dir).ok()?.flatten() {
            let counter = entry
                .file_name()
                .to_str()
                .and_then(|name| pattern.matches(name));
            // Allowing for the counter's wrap (as the C++ does)
            if let Some(Some(n)) = counter {
                if last.map_or(true, |l: u32| n.wrapping_sub(l) < 0x8000_0000) {
                    last = Some(n);
                }
            }
        }
        last
    }

    /// Whether `path` is a file this logger rotated
    pub fn owns(&self, path: &Path) -> bool {
        self.files.iter().any(|f| f.path == path)
    }

    /// Whether `path` is a regular file in the collector's directory
    fn holds(&self, path: &Path) -> bool {
        regular_file(path).is_some() && path.parent().is_some_and(|dir| same_dir(dir, &self.dir))
    }

    /// Takes a file that has been rotated: makes room for it by deleting
    /// the oldest files this logger rotated, and moves it into the
    /// directory if it is not there.
    pub fn store(&mut self, path: &Path) {
        let Some(meta) = regular_file(path) else {
            return;
        };
        let Some(name) = path.file_name() else { return };
        let inside = path.parent().is_some_and(|dir| same_dir(dir, &self.dir));
        let mut kept = self.dir.join(name);
        if inside {
            // The file may be known already (a file with no pattern in
            // its name is rotated to itself).
            if let Some(i) = self.files.iter().position(|f| f.path == kept) {
                self.total -= self.files[i].size;
                self.files.remove(i);
            }
        } else {
            // A name that is taken gets a number after it.
            let mut n = 0u32;
            while std::fs::symlink_metadata(&kept).is_ok() {
                kept = self.dir.join(format!("{}{n:05}", name.to_string_lossy()));
                n += 1;
            }
            let _ = std::fs::create_dir_all(&self.dir);
        }
        let mut i = 0;
        while i < self.files.len()
            && (self.total.saturating_add(meta.len()) > self.max_size
                || self.max_files <= self.files.len() as u64)
        {
            let old = &self.files[i];
            let own = old
                .path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| self.own_name(n) && self.dir.join(n) == old.path);
            // Deleted: a regular file, by its own recorded name, in this
            // directory. Anything else (gone, replaced by a link or a
            // directory) is forgotten and not touched.
            if own && regular_file(&old.path).is_some() && std::fs::remove_file(&old.path).is_err()
            {
                // It cannot be deleted now; the next one, then.
                i += 1;
                continue;
            }
            self.total -= old.size;
            self.files.remove(i);
        }
        if !inside && move_file(path, &kept).is_err() {
            self.save();
            return;
        }
        self.total += meta.len();
        self.files.push(Stored {
            path: kept,
            size: meta.len(),
            modified: meta.modified().unwrap_or(std::time::UNIX_EPOCH),
        });
        self.save();
    }
}

/// A rename, or a copy and a delete where a rename cannot be (another file
/// system), as the C++ does it.
fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    std::fs::copy(from, to)?;
    std::fs::remove_file(from)
}

// ---------------------------------------------------------------------------
// The sink

/// Buffers a file's records when the logger does not flush each one.
struct Open {
    out: Box<dyn Write + Send>,
    path: PathBuf,
}

/// A file logger's file: opened when the first record comes, rotated by
/// size and by time, the rotated files collected.
pub struct FileSink {
    config: FileSinkConfig,
    dir: PathBuf,
    name: Pattern,
    target: Option<(PathBuf, Pattern)>,
    collector: Collector,
    rotation: Option<TimeRotation>,
    clock: Arc<dyn Clock>,
    files: Arc<dyn Files>,
    open: Option<Open>,
    /// The size of the open file
    written: u64,
    counter: u32,
    counter_is_last_used: bool,
    first_file: bool,
    /// Files rotated since the logger started (for the tests and the
    /// status)
    pub rotations: u64,
}

fn split(path: &Path, what: &str) -> Result<(PathBuf, Pattern), LogError> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    if name.is_empty() {
        return Err(LogError(format!("file logger: no {what}")));
    }
    Ok((
        path.parent().map(PathBuf::from).unwrap_or_default(),
        Pattern::parse(name)?,
    ))
}

impl FileSink {
    /// Checks what [`FileSink::new`] needs of a configuration, and nothing
    /// else: no file or directory is touched.
    pub fn check(config: &FileSinkConfig) -> Result<(), LogError> {
        split(&config.filename, "filename")?;
        if !config.target.as_os_str().is_empty() {
            split(&config.target, "target")?;
        }
        if !config.rotation_time.is_empty() {
            Schedule::parse(&config.rotation_time)?;
        }
        Ok(())
    }

    /// The directory rotated files are kept in: the target's, or the
    /// file's own when there is no target.
    fn collector_dir(config: &FileSinkConfig) -> PathBuf {
        if config.target.as_os_str().is_empty() {
            config
                .filename
                .parent()
                .map(PathBuf::from)
                .unwrap_or_default()
        } else {
            config.target_directory.clone()
        }
    }

    /// Reads the manifest of the files this logger rotated before (they
    /// count toward the limits) and takes the counter on from the newest
    /// name there is. The file itself is opened by the first record.
    pub fn new(
        config: &FileSinkConfig,
        clock: Arc<dyn Clock>,
        files: Arc<dyn Files>,
    ) -> Result<FileSink, LogError> {
        Self::check(config)?;
        let (dir, name) = split(&config.filename, "filename")?;
        let target = match config.target.as_os_str().is_empty() {
            true => None,
            false => Some(split(&config.target, "target")?),
        };
        // What a rotated file of this logger is called, and where
        let (scan_dir, pattern, written) = match &target {
            Some((target_dir, pattern)) => (target_dir.clone(), pattern.clone(), &config.target),
            None => (dir.clone(), name.clone(), &config.filename),
        };
        let pattern_name = written
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        let collector = Collector::new(
            &Self::collector_dir(config),
            pattern_name,
            pattern.clone(),
            config.max_size,
            config.max_files,
        );
        let scanned = Collector::newest_counter(&scan_dir, &pattern);
        let rotation = match config.rotation_time.is_empty() {
            true => None,
            false => Some(TimeRotation::new(Schedule::parse(&config.rotation_time)?)),
        };
        Ok(FileSink {
            config: config.clone(),
            dir,
            name,
            target,
            collector,
            rotation,
            clock,
            files,
            open: None,
            written: 0,
            counter: scanned.unwrap_or(0),
            counter_is_last_used: scanned.is_some(),
            first_file: true,
            rotations: 0,
        })
    }

    pub fn config(&self) -> &FileSinkConfig {
        &self.config
    }

    /// The file being written, if one is open
    pub fn current(&self) -> Option<&Path> {
        self.open.as_ref().map(|o| o.path.as_path())
    }

    /// The rotated files kept, oldest first
    pub fn kept(&self) -> Vec<PathBuf> {
        self.collector.files()
    }

    /// Whether this sink can go on as the logger of `config`: the same
    /// files. The limits, the times and `flush` may differ.
    pub fn same_files(&self, config: &FileSinkConfig) -> bool {
        self.config.filename == config.filename
            && self.config.target == config.target
            && self.config.target_directory == config.target_directory
    }

    /// Takes the limits and times of a configuration with the same files
    /// (C++ `FileSinkConfig::setPrevious` and `apply`). The open file stays
    /// open.
    pub fn reconfigure(&mut self, config: &FileSinkConfig) {
        if self.config.rotation_time != config.rotation_time {
            let previous_start = self.rotation.as_ref().and_then(|r| r.start);
            self.rotation = Schedule::parse(&config.rotation_time)
                .ok()
                .map(|schedule| TimeRotation::replacing(schedule, previous_start));
        }
        self.collector.set_limits(config.max_size, config.max_files);
        self.config = config.clone();
    }

    fn size_due(&self, len: usize) -> bool {
        let limit = self.config.rotation_size;
        self.written > limit || limit - self.written < len as u64
    }

    /// Writes one record's text, and a newline unless it ends with one.
    /// An error is a record that was not written (or not all of it).
    pub fn consume(&mut self, text: &[u8]) -> std::io::Result<()> {
        let now = self.clock.now();
        if self.open.is_some() {
            // An empty file is not rotated for a record too long for any
            // file (the C++ makes an empty rotated file of it).
            let by_size = self.written > 0 && self.size_due(text.len());
            if by_size || self.rotation.as_mut().is_some_and(|r| r.due(now)) {
                self.rotate(now);
            }
        }
        if self.open.is_none() {
            self.open_file(now, text.len())?;
        }
        let open = self.open.as_mut().expect("opened");
        let newline = text.last() != Some(&b'\n');
        let mut result = open.out.write_all(text);
        if result.is_ok() && newline {
            result = open.out.write_all(b"\n");
        }
        if result.is_ok() && self.config.flush {
            result = open.out.flush();
        }
        if result.is_ok() {
            self.written += text.len() as u64 + newline as u64;
        }
        result
    }

    /// C++ `text_file_backend::consume`, the part that opens the next file
    fn open_file(&mut self, now: TimeStamp, len: usize) -> std::io::Result<()> {
        let last_counter = self.counter.wrapping_sub(1);
        loop {
            // (The counter moves only when the file could be opened: a
            // disk that is full does not use the names up.)
            let mut counter = self.counter;
            if self.counter_is_last_used {
                // The first file of a run is the last one of the run
                // before, if the pattern counts and that file is where the
                // rotated files are kept; else a new name.
                let resume = self.first_file
                    && self.name.has_counter()
                    && self
                        .collector
                        .holds(&self.dir.join(self.name.generate(counter, now)));
                if !resume {
                    counter = counter.wrapping_add(1);
                }
            }
            let path = self.dir.join(self.name.generate(counter, now));
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let (out, size) = self.files.open_append(&path)?;
            let out: Box<dyn Write + Send> = match self.config.flush {
                true => out,
                false => Box::new(std::io::BufWriter::new(out)),
            };
            self.counter = counter;
            self.counter_is_last_used = true;
            self.open = Some(Open { out, path });
            self.first_file = false;
            self.written = size;
            // A file from before that is full already: the next one, unless
            // the names do not count (there is no next one then).
            if size > 0
                && self.size_due(len)
                && self.name.has_counter()
                && self.counter != last_counter
            {
                self.rotate(now);
                continue;
            }
            return Ok(());
        }
    }

    /// Closes the file and gives it its rotated name (C++ `rotate_file`).
    /// With no target and a file name without a pattern the same file is
    /// opened again and goes on growing, as in the C++.
    fn rotate(&mut self, now: TimeStamp) {
        let Some(mut open) = self.open.take() else {
            return;
        };
        let _ = open.out.flush();
        drop(open.out);
        self.written = 0;
        let mut path = open.path;
        if regular_file(&path).is_none() {
            return;
        }
        if let Some((target_dir, pattern)) = &self.target {
            let mut renamed = target_dir.join(pattern.generate(self.counter, now));
            if renamed != path {
                // A name that is taken by a file this logger did not
                // rotate is not written over: a number goes after it. (Its
                // own file of the same name is replaced, as in the C++: a
                // target pattern should make names that differ.)
                let name = renamed
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let mut n = 0u32;
                while std::fs::symlink_metadata(&renamed).is_ok() && !self.collector.owns(&renamed)
                {
                    renamed = target_dir.join(format!("{name}{n:05}"));
                    n += 1;
                }
                let _ = std::fs::create_dir_all(target_dir);
                if move_file(&path, &renamed).is_err() {
                    // It stays where it is and is appended to again.
                    return;
                }
                path = renamed;
            }
        }
        self.collector.store(&path);
        self.rotations += 1;
    }

    /// The end of the logger: what is buffered is written and a file that
    /// has anything in it is rotated (Boost's `enable_final_rotation`, on
    /// by default and so in the C++ node).
    pub fn close(&mut self) {
        if self.open.is_some() {
            let now = self.clock.now();
            if self.written > 0 {
                self.rotate(now);
            } else if let Some(mut open) = self.open.take() {
                let _ = open.out.flush();
            }
        }
    }
}

impl Drop for FileSink {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};

    /// A clock the test moves
    pub struct FakeClock(pub AtomicI64);

    impl FakeClock {
        pub fn at(text: &str) -> Arc<FakeClock> {
            Arc::new(FakeClock(AtomicI64::new(ts(text).0)))
        }
        pub fn set(&self, text: &str) {
            self.0.store(ts(text).0, Ordering::SeqCst);
        }
    }

    impl Clock for FakeClock {
        fn now(&self) -> TimeStamp {
            TimeStamp(self.0.load(Ordering::SeqCst))
        }
    }

    /// Files whose writes and opens fail while the disk is "full"
    pub struct FullDisk(pub Arc<AtomicBool>);

    struct Failing(Box<dyn Write + Send>, Arc<AtomicBool>);

    fn no_space() -> std::io::Error {
        std::io::Error::from_raw_os_error(libc::ENOSPC)
    }

    impl Write for Failing {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            match self.1.load(Ordering::SeqCst) {
                true => Err(no_space()),
                false => self.0.write(buf),
            }
        }
        fn flush(&mut self) -> std::io::Result<()> {
            self.0.flush()
        }
    }

    impl Files for FullDisk {
        fn open_append(&self, path: &Path) -> std::io::Result<(Box<dyn Write + Send>, u64)> {
            if self.0.load(Ordering::SeqCst) {
                return Err(no_space());
            }
            let (file, size) = RealFiles.open_append(path)?;
            Ok((Box::new(Failing(file, self.0.clone())), size))
        }
    }

    pub fn ts(text: &str) -> TimeStamp {
        TimeStamp::parse(text.as_bytes()).expect(text).0
    }

    fn text(t: TimeStamp) -> String {
        let mut out = Vec::new();
        t.write(&mut out);
        String::from_utf8(out).unwrap()
    }

    pub fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("psinode-rs-logs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::canonicalize(&dir).unwrap()
    }

    pub fn file_config(dir: &Path, filename: &str, target: &str) -> FileSinkConfig {
        FileSinkConfig {
            target_directory: match target.is_empty() {
                true => dir.to_path_buf(),
                false => dir.join(target).parent().unwrap().to_path_buf(),
            },
            filename: dir.join(filename),
            target: if target.is_empty() {
                PathBuf::new()
            } else {
                dir.join(target)
            },
            max_files: u64::MAX,
            max_size: u64::MAX,
            rotation_size: u64::MAX,
            rotation_time: String::new(),
            flush: true,
        }
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            // (the collector's manifest is not a log file)
            .filter(|name| !name.starts_with('.'))
            .collect();
        names.sort();
        names
    }

    fn sink(config: &FileSinkConfig, clock: &Arc<FakeClock>) -> FileSink {
        FileSink::new(config, clock.clone(), Arc::new(RealFiles)).unwrap()
    }

    #[test]
    fn schedules() {
        let next =
            |schedule: &str, now: &str| text(Schedule::parse(schedule).unwrap().next(ts(now)));
        // Every day, month, year at a time
        assert_eq!(
            next("00:00:00Z", "2026-12-06T10:00:00Z"),
            "2026-12-07T00:00:00.000Z"
        );
        assert_eq!(
            next("12:30:00Z", "2026-12-06T10:00:00Z"),
            "2026-12-06T12:30:00.000Z"
        );
        assert_eq!(
            next("T12:30:00Z", "2026-12-06T12:30:00Z"),
            "2026-12-07T12:30:00.000Z"
        );
        assert_eq!(
            next("12:30:00Z", "2026-12-31T12:30:01Z"),
            "2027-01-01T12:30:00.000Z"
        );
        assert_eq!(
            next("15T06:00:00Z", "2026-12-06T10:00:00Z"),
            "2026-12-15T06:00:00.000Z"
        );
        assert_eq!(
            next("05T06:00:00Z", "2026-12-06T10:00:00Z"),
            "2027-01-05T06:00:00.000Z"
        );
        assert_eq!(
            next("06-15T12:00:00Z", "2026-12-06T10:00:00Z"),
            "2027-06-15T12:00:00.000Z"
        );
        assert_eq!(
            next("12-25T00:00:00Z", "2026-12-06T10:00:00Z"),
            "2026-12-25T00:00:00.000Z"
        );
        // A day the month does not have is its last day
        assert_eq!(
            next("31T00:00:00Z", "2026-04-02T00:00:00Z"),
            "2026-04-30T00:00:00.000Z"
        );
        assert_eq!(
            next("31T00:00:00Z", "2026-01-31T00:00:01Z"),
            "2026-02-28T00:00:00.000Z"
        );
        assert_eq!(
            next("02-29T00:00:00Z", "2026-03-01T00:00:00Z"),
            "2027-02-28T00:00:00.000Z"
        );
        // So long after
        assert_eq!(
            next("PT8H", "2026-12-06T10:00:00Z"),
            "2026-12-06T18:00:00.000Z"
        );
        assert_eq!(
            next("P1W", "2026-12-06T10:00:00Z"),
            "2026-12-13T10:00:00.000Z"
        );
        assert_eq!(
            next("P1M", "2026-01-31T10:00:00Z"),
            "2026-02-28T10:00:00.000Z"
        );
        assert_eq!(
            next("P1Y2M3DT4H5M6S", "2026-12-06T10:00:00Z"),
            "2028-02-09T14:05:06.000Z"
        );
        // From a start
        assert_eq!(
            next("R/2027-01-01T00:00:00Z/P1D", "2026-12-06T10:00:00Z"),
            "2027-01-01T00:00:00.000Z"
        );
        assert_eq!(
            next("R/2020-01-01T00:00:00Z/P1W", "2026-12-06T10:00:00Z"),
            "2026-12-09T00:00:00.000Z"
        );
        assert_eq!(
            next("R/2026-12-06T00:00:00Z/PT6H", "2026-12-06T12:00:00Z"),
            "2026-12-06T18:00:00.000Z"
        );
        assert_eq!(
            next("R/2020-01-31T06:00:00Z/P1M", "2026-02-28T06:00:00Z"),
            "2026-03-31T06:00:00.000Z"
        );
        assert_eq!(
            next("R/2020-01-31T06:00:00Z/P1M", "2026-02-28T05:59:59Z"),
            "2026-02-28T06:00:00.000Z"
        );
        assert_eq!(
            next("R/2020-01-15T00:00:00Z/P3M", "2026-12-06T00:00:00Z"),
            "2027-01-15T00:00:00.000Z"
        );
        assert_eq!(
            next("R/2026-01-01T00:00:00Z/P1MT12H", "2026-03-10T00:00:00Z"),
            "2026-04-02T12:00:00.000Z"
        );
        // Refused: a duration of nothing (the C++ divides by it)
        for zero in [
            "P0D",
            "PT0S",
            "P0Y0M",
            "R/2026-01-01T00:00:00Z/P0D",
            "R/2026-01-01T00:00:00Z/PT0S",
        ] {
            assert_eq!(
                Schedule::parse(zero),
                Err(LogError("Invalid duration".into())),
                "{zero}"
            );
        }
    }

    #[test]
    fn time_rotation_is_asked_by_records() {
        let mut daily = TimeRotation::new(Schedule::parse("00:00:00Z").unwrap());
        // The first record only sets the time
        assert!(!daily.due(ts("2026-12-06T23:59:00Z")));
        assert!(!daily.due(ts("2026-12-06T23:59:59Z")));
        assert!(daily.due(ts("2026-12-07T00:00:00Z")));
        assert!(!daily.due(ts("2026-12-07T00:00:01Z")));
        // Days with no record are one rotation
        assert!(daily.due(ts("2026-12-10T08:00:00Z")));
        assert!(!daily.due(ts("2026-12-10T23:00:00Z")));

        let mut hours = TimeRotation::new(Schedule::parse("PT2H").unwrap());
        assert!(!hours.due(ts("2026-12-06T10:00:00Z")));
        assert!(!hours.due(ts("2026-12-06T11:59:59Z")));
        assert!(hours.due(ts("2026-12-06T12:30:00Z")));
        // ... and the next is two hours after that record
        assert!(!hours.due(ts("2026-12-06T14:29:59Z")));
        assert!(hours.due(ts("2026-12-06T14:30:00Z")));

        // A schedule changed while running counts from the period's start
        let replaced = TimeRotation::replacing(Schedule::parse("PT1H").unwrap(), hours.start);
        assert_eq!(replaced.next, Some(ts("2026-12-06T15:30:00Z")));
        let replaced = TimeRotation::replacing(Schedule::parse("00:00:00Z").unwrap(), hours.start);
        assert_eq!(replaced.next, None);
    }

    #[test]
    fn patterns() {
        let now = TimeStamp(ts("2026-12-06T07:08:09Z").0 + 123_456);
        let p = Pattern::parse("psinode-%Y%m%d-%H%M%S.%f-%3N.log").unwrap();
        assert!(p.has_counter());
        assert_eq!(p.generate(7, now), "psinode-20261206-070809.123456-007.log");
        assert_eq!(
            p.generate(12345, now),
            "psinode-20261206-070809.123456-12345.log"
        );
        assert_eq!(
            p.matches("psinode-20261206-070809.123456-007.log"),
            Some(Some(7))
        );
        assert_eq!(
            p.matches("psinode-20250101-000000.000000-12345.log"),
            Some(Some(12345))
        );
        assert_eq!(p.matches("psinode-20261206-070809.123456-07.log"), None);
        assert_eq!(p.matches("psinode-2026126-070809.123456-007.log"), None);
        assert_eq!(p.matches("psinode-20261206-070809.123456-007.log.gz"), None);
        // Digits after the pattern (the collector's suffix)
        assert_eq!(
            p.matches("psinode-20261206-070809.123456-007.log00001"),
            Some(Some(7))
        );

        let p = Pattern::parse("a%y%%b%N").unwrap();
        assert_eq!(p.generate(0, now), "a26%b0");
        assert_eq!(p.matches("a26%b0"), Some(Some(0)));
        assert_eq!(p.matches("a26%b"), None);
        assert_eq!(p.matches("a26%b4294967296"), None);

        let p = Pattern::parse("plain.log").unwrap();
        assert!(!p.has_counter());
        assert_eq!(p.generate(3, now), "plain.log");
        assert_eq!(p.matches("plain.log"), Some(None));
        assert_eq!(p.matches("plain.log2"), Some(None));
        assert_eq!(p.matches("plain.logx"), None);

        assert_eq!(Pattern::parse("%05N").unwrap().generate(42, now), "00042");
        assert_eq!(Pattern::parse("%5.3N").unwrap().generate(42, now), "00042");
        assert_eq!(Pattern::parse("100%").unwrap().generate(1, now), "100%");
        for bad in ["%b.log", "%N-%N.log", "%5", "%F.log", "%5x.log"] {
            assert!(Pattern::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn rotation_by_size() {
        let dir = temp_dir("size");
        let clock = FakeClock::at("2026-12-06T10:00:00Z");
        let mut config = file_config(&dir, "node.log", "old/node-%Y%m%d-%2N.log");
        config.rotation_size = 20;
        let mut sink = sink(&config, &clock);
        assert!(sink.current().is_none());
        // 8 bytes with the newline; a record that would pass 20 goes to
        // the next file
        for record in ["one 111", "two 222", "three 3", "four 44", "five 55"] {
            sink.consume(record.as_bytes()).unwrap();
        }
        assert_eq!(names(&dir), ["node.log", "old"]);
        assert_eq!(
            names(&dir.join("old")),
            ["node-20261206-00.log", "node-20261206-01.log"]
        );
        let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
        assert_eq!(read("old/node-20261206-00.log"), "one 111\ntwo 222\n");
        assert_eq!(read("old/node-20261206-01.log"), "three 3\nfour 44\n");
        assert_eq!(read("node.log"), "five 55\n");
        assert_eq!(sink.rotations, 2);
        // A record longer than any file is written, alone; no empty file
        // is rotated for it
        sink.consume(b"a record that is longer than twenty bytes")
            .unwrap();
        sink.consume(b"x").unwrap();
        assert_eq!(read("old/node-20261206-02.log"), "five 55\n");
        assert_eq!(
            read("old/node-20261206-03.log"),
            "a record that is longer than twenty bytes\n"
        );
        assert_eq!(read("node.log"), "x\n");
        // The end of the logger rotates what was written
        drop(sink);
        assert_eq!(names(&dir), ["old"]);
        assert_eq!(read("old/node-20261206-04.log"), "x\n");

        // The next run counts on from the files it finds
        clock.set("2026-12-07T09:00:00Z");
        let mut sink = FileSink::new(&config, clock.clone(), Arc::new(RealFiles)).unwrap();
        assert_eq!(sink.kept().len(), 5);
        sink.consume(b"next day").unwrap();
        drop(sink);
        assert_eq!(read("old/node-20261207-05.log"), "next day\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rotation_by_time() {
        let dir = temp_dir("time");
        let clock = FakeClock::at("2026-12-06T23:50:00Z");
        let mut config = file_config(&dir, "node.log", "node-%Y%m%dT%H%M%S.log");
        config.rotation_time = "00:00:00Z".into();
        let mut sink = sink(&config, &clock);
        sink.consume(b"before midnight").unwrap();
        clock.set("2026-12-06T23:59:59Z");
        sink.consume(b"still before").unwrap();
        assert_eq!(names(&dir), ["node.log"]);
        // Nothing rotates without a record: the file is rotated by the
        // first record after the time, and named for that moment
        clock.set("2026-12-07T00:00:07Z");
        assert_eq!(names(&dir), ["node.log"]);
        sink.consume(b"after midnight").unwrap();
        assert_eq!(names(&dir), ["node-20261207T000007.log", "node.log"]);
        let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
        assert_eq!(
            read("node-20261207T000007.log"),
            "before midnight\nstill before\n"
        );
        clock.set("2026-12-07T23:00:00Z");
        sink.consume(b"same day").unwrap();
        assert_eq!(read("node.log"), "after midnight\nsame day\n");
        clock.set("2026-12-09T03:00:00Z");
        sink.consume(b"two days on").unwrap();
        assert_eq!(
            names(&dir),
            [
                "node-20261207T000007.log",
                "node-20261209T030000.log",
                "node.log"
            ]
        );

        // A new schedule on the running logger: from the period's start
        let mut hourly = config.clone();
        hourly.rotation_time = "PT1H".into();
        assert!(sink.same_files(&hourly));
        sink.reconfigure(&hourly);
        clock.set("2026-12-09T03:59:59Z");
        sink.consume(b"within the hour").unwrap();
        assert_eq!(sink.rotations, 2);
        clock.set("2026-12-09T04:00:00Z");
        sink.consume(b"an hour on").unwrap();
        assert_eq!(sink.rotations, 3);
        assert_eq!(
            read("node-20261209T040000.log"),
            "two days on\nwithin the hour\n"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn collection_deletes_only_what_the_logger_rotated() {
        let dir = temp_dir("collect");
        let outside = temp_dir("collect-outside");
        let clock = FakeClock::at("2026-12-06T10:00:00Z");
        // In the target directory before the logger ever ran: two files
        // whose names its pattern could have made, two that only resemble
        // it, and a symbolic link named like a log file, to a file
        // elsewhere.
        for (name, body) in [
            ("node-1.log", "foreign one\n"),
            ("node-2.log", "foreign two\n"),
            ("other.log", "x"),
            ("node-x.log", "y"),
        ] {
            std::fs::write(dir.join(name), body).unwrap();
        }
        std::fs::write(outside.join("victim.txt"), "not a log\n").unwrap();
        std::os::unix::fs::symlink(outside.join("victim.txt"), dir.join("node-9.log")).unwrap();
        let foreign = [
            "node-1.log",
            "node-2.log",
            "node-9.log",
            "node-x.log",
            "other.log",
        ];
        let untouched = |dir: &Path| {
            assert_eq!(
                std::fs::read_to_string(dir.join("node-1.log")).unwrap(),
                "foreign one\n"
            );
            assert_eq!(
                std::fs::read_to_string(dir.join("node-2.log")).unwrap(),
                "foreign two\n"
            );
            assert!(std::fs::symlink_metadata(dir.join("node-9.log"))
                .unwrap()
                .file_type()
                .is_symlink());
            assert_eq!(
                std::fs::read_to_string(outside.join("victim.txt")).unwrap(),
                "not a log\n"
            );
        };
        let with = |own: &[&str]| {
            let mut all: Vec<String> = foreign.iter().chain(own).map(|n| n.to_string()).collect();
            all.sort();
            all
        };

        let mut config = file_config(&dir, "node.log", "node-%N.log");
        config.rotation_size = 10;
        config.max_files = 3;
        let mut sink = sink(&config, &clock);
        // None of them is the logger's: it rotated nothing yet
        assert!(sink.kept().is_empty());
        for record in [
            "first 111",
            "second 22",
            "third 333",
            "fourth 44",
            "fifth 555",
            "sixth 666",
        ] {
            sink.consume(record.as_bytes()).unwrap();
            // (distinct modification times, in order)
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        // Five rotations. The names go on after the newest name there is
        // (9, the link's), so nothing is written over; at most three of
        // the logger's own files are kept, the oldest deleted; every file
        // that was there before is as it was.
        assert_eq!(
            names(&dir),
            with(&["node-12.log", "node-13.log", "node-14.log", "node.log"])
        );
        untouched(&dir);
        assert_eq!(
            std::fs::read_to_string(dir.join(".node-%N.log.rotated")).unwrap(),
            "node-12.log\nnode-13.log\nnode-14.log\n"
        );

        // By size: 30 bytes of rotated files are 10 too many for 25
        let mut smaller = config.clone();
        smaller.max_files = u64::MAX;
        smaller.max_size = 25;
        sink.reconfigure(&smaller);
        sink.consume(b"seventh 7").unwrap();
        assert_eq!(
            names(&dir),
            with(&["node-14.log", "node-15.log", "node.log"])
        );
        untouched(&dir);
        // (the end of the run rotates the open file: 16)
        drop(sink);
        assert_eq!(names(&dir), with(&["node-15.log", "node-16.log"]));

        // The next run of the same logger knows the files of the run
        // before from the manifest, and collects them
        let mut sink = FileSink::new(&config, clock.clone(), Arc::new(RealFiles)).unwrap();
        assert_eq!(
            sink.kept(),
            [dir.join("node-15.log"), dir.join("node-16.log")]
        );
        for record in ["eighth 88", "ninth 999", "tenth 000", "eleventh "] {
            sink.consume(record.as_bytes()).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        assert_eq!(
            names(&dir),
            with(&["node-17.log", "node-18.log", "node-19.log", "node.log"])
        );
        untouched(&dir);

        // A manifest that names what is not the logger's to delete: paths
        // out of the directory, names the pattern cannot make, and a
        // recorded file that has since become a link.
        drop(sink);
        std::fs::write(outside.join("node-3.log"), "outside\n").unwrap();
        std::fs::remove_file(dir.join("node-18.log")).unwrap();
        std::os::unix::fs::symlink(outside.join("victim.txt"), dir.join("node-18.log")).unwrap();
        let manifest = dir.join(".node-%N.log.rotated");
        let recorded = std::fs::read_to_string(&manifest).unwrap();
        let outside_path = outside.join("node-3.log");
        std::fs::write(
            &manifest,
            format!(
                "../{}/node-3.log\n{}\nother.log\nnode-x.log\n..\n{recorded}",
                outside.file_name().unwrap().to_str().unwrap(),
                outside_path.display()
            ),
        )
        .unwrap();
        let mut none = config.clone();
        none.max_files = 0;
        let mut sink = FileSink::new(&none, clock.clone(), Arc::new(RealFiles)).unwrap();
        // (the link is not a file of the logger's any more)
        assert!(!sink.kept().contains(&dir.join("node-18.log")));
        assert!(sink
            .kept()
            .iter()
            .all(|path| path.parent() == Some(dir.as_path())));
        sink.consume(b"twelfth 2").unwrap();
        sink.consume(b"thirteen ").unwrap();
        drop(sink);
        // Everything of the logger's but the last is deleted (maxFiles =
        // 0 keeps the one just rotated, as the C++); nothing else is
        assert_eq!(std::fs::read_to_string(&outside_path).unwrap(), "outside\n");
        assert!(std::fs::symlink_metadata(dir.join("node-18.log"))
            .unwrap()
            .file_type()
            .is_symlink());
        untouched(&dir);
        let left = names(&dir);
        assert_eq!(
            left.iter()
                .filter(|n| !foreign.contains(&n.as_str()) && *n != "node-18.log")
                .count(),
            1,
            "{left:?}"
        );
        assert!(dir.join("other.log").exists() && dir.join("node-x.log").exists());
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[test]
    fn a_taken_target_name_is_not_written_over() {
        let dir = temp_dir("taken");
        let clock = FakeClock::at("2026-12-06T10:00:00Z");
        // A target without a counter, and a foreign file of that name
        std::fs::write(dir.join("node-20261206.log"), "foreign\n").unwrap();
        let mut config = file_config(&dir, "node.log", "node-%Y%m%d.log");
        config.rotation_size = 10;
        let mut sink = sink(&config, &clock);
        sink.consume(b"first 111").unwrap();
        sink.consume(b"second 22").unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("node-20261206.log")).unwrap(),
            "foreign\n"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("node-20261206.log00000")).unwrap(),
            "first 111\n"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn counted_file_names_resume() {
        let dir = temp_dir("resume");
        let clock = FakeClock::at("2026-12-06T10:00:00Z");
        // No target: the files are rotated by their own names
        let mut config = file_config(&dir, "node-%3N.log", "");
        config.rotation_size = 16;
        let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
        {
            let mut sink = sink(&config, &clock);
            sink.consume(b"one 111").unwrap();
            sink.consume(b"two 222").unwrap();
            sink.consume(b"three 3").unwrap();
            assert_eq!(names(&dir), ["node-000.log", "node-001.log"]);
        }
        // The next run goes on in the last file while there is room
        let mut sink = sink(&config, &clock);
        sink.consume(b"four 44").unwrap();
        assert_eq!(read("node-001.log"), "three 3\nfour 44\n");
        sink.consume(b"five 55").unwrap();
        assert_eq!(
            names(&dir),
            ["node-000.log", "node-001.log", "node-002.log"]
        );
        drop(sink);
        // ... and in a new one when the last is full
        std::fs::write(dir.join("node-002.log"), "five 55\nsix 6666\n").unwrap();
        let mut sink = FileSink::new(&config, clock.clone(), Arc::new(RealFiles)).unwrap();
        sink.consume(b"seven 7").unwrap();
        assert_eq!(read("node-003.log"), "seven 7\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn plain_name_without_target_is_not_rotated() {
        let dir = temp_dir("plain");
        let clock = FakeClock::at("2026-12-06T10:00:00Z");
        let mut config = file_config(&dir, "logs/node.log", "");
        config.rotation_size = 10;
        let mut sink = sink(&config, &clock);
        for record in ["first 111", "second 22", "third 333"] {
            sink.consume(record.as_bytes()).unwrap();
        }
        drop(sink);
        // The file stays in its own directory and holds everything
        assert_eq!(names(&dir), ["logs"]);
        assert_eq!(
            std::fs::read_to_string(dir.join("logs/node.log")).unwrap(),
            "first 111\nsecond 22\nthird 333\n"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn full_disk() {
        let dir = temp_dir("full");
        let clock = FakeClock::at("2026-12-06T10:00:00Z");
        let full = Arc::new(AtomicBool::new(false));
        let mut config = file_config(&dir, "node.log", "node-%N.log");
        config.rotation_size = 16;
        let mut sink =
            FileSink::new(&config, clock.clone(), Arc::new(FullDisk(full.clone()))).unwrap();
        sink.consume(b"one 111").unwrap();
        full.store(true, Ordering::SeqCst);
        // A write that fails is an error and nothing else: no panic, the
        // file stays open, the next record is tried again
        for _ in 0..3 {
            let e = sink.consume(b"lost 00").unwrap_err();
            assert_eq!(e.raw_os_error(), Some(libc::ENOSPC));
        }
        // A rotation that falls due while the disk is full: the rename
        // works (it needs no space), the new file cannot be opened
        sink.consume(b"long enough to be due").unwrap_err();
        assert!(sink.current().is_none());
        assert_eq!(names(&dir), ["node-0.log"]);
        sink.consume(b"lost 01").unwrap_err();
        full.store(false, Ordering::SeqCst);
        sink.consume(b"two 222").unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("node-0.log")).unwrap(),
            "one 111\n"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("node.log")).unwrap(),
            "two 222\n"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
