//! The configuration of the loggers (`log.cpp:660-1570`, `:2772-3062`).
//!
//! A node has any number of loggers, each with a name, a type, a filter, a
//! format and the options of its type:
//!
//! ```text
//! [logger.stderr]
//! type   = console
//! filter = Severity >= info
//! format = [{TimeStamp}] [{Severity}]: {Message}
//!
//! [logger.file]
//! type         = file          # filename, target, rotationSize, rotationTime,
//! filename     = psinode.log   # maxFiles, maxSize, flush
//! [logger.syslog]
//! type = local                 # path: a unix datagram socket
//! path = /dev/log
//! [logger.cmd]
//! type    = pipe               # command: run by /bin/sh, fed the records
//! command = logger -t psinode
//! ```
//!
//! The same configuration is the `loggers` member of the host configuration
//! JSON (`{"stderr": {"type": "console", "filter": ..., "format": ...}}`),
//! which is how the admin service shows and changes it.

use super::filter::Filter;
use super::format::Format;
use super::{err, LogError, TimeStamp};
use crate::config_file::{ConfigFile, ConfigFileError};
use psio::json::{JsonNumber, JsonValue};
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

/// The options of a sink that are not `type`, `filter` or `format`, as JSON
/// values (C++ `sink_args_type`)
type SinkArgs = BTreeMap<String, JsonValue>;

const UNSET: u64 = u64::MAX;

/// A sink option that must be a string
fn as_string(value: &JsonValue) -> Result<&str, LogError> {
    match value.as_str() {
        Some(s) => Ok(s),
        None => err("Expected string"),
    }
}

/// `std::from_chars` for an unsigned 64-bit number that must be all of
/// `text`
fn all_digits_u64(text: &str) -> Option<u64> {
    if text.is_empty() || !text.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// `std::filesystem::weakly_canonical` of an absolute path: the part that
/// exists with its symlinks resolved, the rest made lexically normal.
fn weakly_canonical(path: &Path) -> PathBuf {
    let components: Vec<Component> = path.components().collect();
    let mut existing = PathBuf::new();
    let mut count = 0;
    for (i, component) in components.iter().enumerate() {
        let candidate = existing.join(component);
        if candidate.symlink_metadata().is_err() {
            break;
        }
        existing = candidate;
        count = i + 1;
    }
    let mut result = if count == 0 {
        PathBuf::new()
    } else {
        std::fs::canonicalize(&existing).unwrap_or(existing)
    };
    for component in &components[count..] {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                result.pop();
            }
            other => result.push(other),
        }
    }
    result
}

/// C++ `make_canonical_dir`: resolve symlinks except for the file name,
/// which is a pattern
fn make_canonical_dir(path: PathBuf) -> PathBuf {
    // has_filename(): false for a path that ends in a separator
    let text = path.as_os_str().to_string_lossy();
    if text.is_empty() || text.ends_with('/') {
        return path;
    }
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => weakly_canonical(parent).join(name),
        _ => path,
    }
}

fn path_text(path: &Path) -> String {
    path.as_os_str().to_string_lossy().into_owned()
}

/// Checks a rotation time as `parse_rotation_time` reads it
/// (`log.cpp:755-1046`):
///
/// * `[[MM-]DDT]hh:mm:ssZ`: every day, month or year at that time (UTC)
/// * `PnYnMnDTnHnMnS` or `PnW`: every such duration (ISO 8601)
/// * `R/YYYY-MM-DDThh:mm:ssZ/<duration>`: every such duration from a start
///
/// Only the check is here; [`super::rotation::Schedule`] is what it means.
pub fn validate_rotation_time(s: &str) -> Result<(), LogError> {
    let s = s.as_bytes();
    fn from_chars(text: &[u8]) -> Option<(u32, usize)> {
        let digits = text.iter().take_while(|c| c.is_ascii_digit()).count();
        if digits == 0 {
            return None;
        }
        let value = std::str::from_utf8(&text[..digits])
            .ok()?
            .parse::<u32>()
            .ok()?;
        Some((value, digits))
    }
    fn parse_time(time: &[u8]) -> Result<(), LogError> {
        // hh:mm:ssZ
        if time.len() != 9 || time[2] != b':' || time[5] != b':' || time[8] != b'Z' {
            return err("invalid time");
        }
        let convert_int = |s: &[u8]| match from_chars(s) {
            Some((value, 2)) => Ok(value),
            _ => err("Invalid time"),
        };
        let hours = convert_int(&time[0..2])?;
        let minutes = convert_int(&time[3..5])?;
        let seconds = convert_int(&time[6..8])?;
        if hours >= 24 || minutes >= 60 || seconds >= 60 {
            return err("Invalid time");
        }
        Ok(())
    }
    fn parse_date_time(mut time: &[u8]) -> Result<(), LogError> {
        // [[[MM-]DD]T]hh:mm:ssZ
        if time.len() == 15 {
            match from_chars(time) {
                Some((month, 2)) if (1..=12).contains(&month) => {}
                _ => return err("Invalid month"),
            }
            // The character after the month is not looked at.
            time = &time[3..];
        }
        if time.len() == 12 {
            match from_chars(time) {
                Some((day, 2)) if (1..=31).contains(&day) => {}
                _ => return err("Invalid day"),
            }
            if time[2] != b'T' {
                return err("Expected time");
            }
            time = &time[3..];
        }
        if time.len() == 10 && time[0] == b'T' {
            time = &time[1..];
        }
        parse_time(time)
    }
    // ISO 8601 time duration: PnYnMnDTnHnMnS or PnW
    fn parse_duration(d: &[u8]) -> Result<(), LogError> {
        let invalid = || err::<()>("Invalid duration");
        if d.len() < 2 || d[0] != b'P' {
            return invalid();
        }
        let mut d = &d[1..];
        let mut state = 0;
        // A duration of nothing is refused here. (The C++ takes it: `P0D`
        // rotates on every record, and a repeating interval of nothing
        // divides by zero, `log.cpp:970`.)
        let mut nothing = true;
        loop {
            if state < 4 && d.first() == Some(&b'T') {
                state = 4;
                d = &d[1..];
            }
            let Some((value, len)) = from_chars(d) else {
                return invalid();
            };
            nothing &= value == 0;
            if len == d.len() {
                return invalid();
            }
            let designator = d[len];
            d = &d[len + 1..];
            state = match designator {
                b'Y' if state == 0 => 1,
                b'M' if state < 2 => 2,
                b'D' if state < 3 => 3,
                b'W' if state == 0 => 7,
                b'H' if state == 4 => 5,
                b'M' if (4..6).contains(&state) => 6,
                b'S' if (4..7).contains(&state) => 7,
                _ => return invalid(),
            };
            if d.is_empty() {
                return if nothing { invalid() } else { Ok(()) };
            }
        }
    }
    match s.first() {
        None => err("Invalid rotation time"),
        Some(b'R') => {
            // R/<time point>/<duration>
            if !s.starts_with(b"R/") {
                return err("Invalid repeating interval");
            }
            let Some((_, rest)) = TimeStamp::parse(&s[2..]) else {
                return err("Invalid time point");
            };
            match rest.split_first() {
                Some((b'/', duration)) => parse_duration(duration),
                _ => err("Expected /"),
            }
        }
        Some(b'P') => parse_duration(s),
        Some(_) => parse_date_time(s),
    }
}

/// C++ `FileSinkConfig`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileSinkConfig {
    pub target_directory: PathBuf,
    /// The log file pattern
    pub filename: PathBuf,
    /// The pattern for rotated log files
    pub target: PathBuf,
    /// The most rotated files kept; `u64::MAX`: not set
    pub max_files: u64,
    /// The most bytes of rotated files kept; `u64::MAX`: not set
    pub max_size: u64,
    /// Rotate when the file reaches this size; `u64::MAX`: not set
    pub rotation_size: u64,
    /// When to rotate ([`validate_rotation_time`]); empty: not set
    pub rotation_time: String,
    /// Whether every record is flushed
    pub flush: bool,
}

impl FileSinkConfig {
    fn new(args: &SinkArgs, root: &Path) -> Result<Self, LogError> {
        let mut target = PathBuf::new();
        let mut filename = PathBuf::new();
        let mut target_directory = PathBuf::new();
        if let Some(value) = args.get("target") {
            target = make_canonical_dir(root.join(as_string(value)?));
            target_directory = target.parent().map(PathBuf::from).unwrap_or_default();
        }
        if let Some(value) = args.get("filename") {
            filename = make_canonical_dir(root.join(as_string(value)?));
            // (The C++ takes the directory of `target` here too, which is
            // empty when there is no target.)
        }
        if target_directory.as_os_str().is_empty() {
            target_directory = root.to_path_buf();
        }
        let get_int = |key: &str| -> Result<u64, LogError> {
            let Some(value) = args.get(key) else {
                return Ok(UNSET);
            };
            // A number, or (64-bit integers beyond 2^53 - 1, and the values
            // read from the config file) its decimal string
            if let Some(number) = value.as_number() {
                return match number.as_u64() {
                    Some(v) => Ok(v),
                    None => err("Expected an integer"),
                };
            }
            match all_digits_u64(as_string(value)?) {
                Some(v) => Ok(v),
                None => err("Expected an integer"),
            }
        };
        let max_files = get_int("maxFiles")?;
        let max_size = get_int("maxSize")?;
        let rotation_size = get_int("rotationSize")?;
        let mut rotation_time = String::new();
        if let Some(value) = args.get("rotationTime") {
            rotation_time = as_string(value)?.to_string();
            validate_rotation_time(&rotation_time)?;
        }
        let mut flush = true;
        if let Some(value) = args.get("flush") {
            match value.as_bool() {
                Some(b) => flush = b,
                None => return err("Expected Bool"),
            }
        }
        Ok(FileSinkConfig {
            target_directory,
            filename,
            target,
            max_files,
            max_size,
            rotation_size,
            rotation_time,
            flush,
        })
    }
}

/// A 64-bit integer as I-JSON has it: a number up to 2^53 - 1, a decimal
/// string beyond
fn ijson_integer(value: u64) -> JsonValue {
    if value < (1u64 << 53) {
        JsonValue::from(JsonNumber::new(value.to_string()).expect("digits are a number"))
    } else {
        JsonValue::from(value.to_string())
    }
}

/// Write to a local (unix domain) datagram socket (C++
/// `LocalSocketSinkConfig`)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalSocketSinkConfig {
    pub path: PathBuf,
}

/// Feed the records to a shell command (C++ `PipeSinkConfig`)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PipeSinkConfig {
    pub command: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Backend {
    /// Standard error. Also what a logger with a type that is not one of
    /// the four gets (the C++ never refuses a type).
    Console,
    File(FileSinkConfig),
    Local(LocalSocketSinkConfig),
    Pipe(PipeSinkConfig),
}

impl Backend {
    fn new(type_: &str, args: &SinkArgs, root: &Path) -> Result<Backend, LogError> {
        Ok(match type_ {
            "file" => Backend::File(FileSinkConfig::new(args, root)?),
            "local" => match args.get("path") {
                Some(path) => Backend::Local(LocalSocketSinkConfig {
                    path: root.join(as_string(path)?),
                }),
                None => return err("Missing path for local socket"),
            },
            "pipe" => match args.get("command") {
                Some(command) => Backend::Pipe(PipeSinkConfig {
                    command: as_string(command)?.to_string(),
                }),
                None => return err("Missing command"),
            },
            _ => Backend::Console,
        })
    }
}

/// One logger (C++ `sink_config`)
#[derive(Debug, Clone)]
pub struct SinkConfig {
    /// `None`: the record's message as it is
    pub format: Option<Format>,
    /// `None`: every record
    pub filter: Option<Filter>,
    pub format_str: String,
    pub filter_str: String,
    pub type_: String,
    pub backend: Backend,
}

impl SinkConfig {
    /// `{"type": <text>, "filter": <text>, "format": <text>, <backend
    /// options>}` (C++ `parse_sink_config`)
    fn from_json(json: &JsonValue, root: &Path) -> Result<SinkConfig, LogError> {
        let Some(members) = json.as_object() else {
            return err("Expected a logger configuration object");
        };
        let mut format = None;
        let mut filter = None;
        let mut format_str = String::new();
        let mut filter_str = String::new();
        let mut type_ = String::new();
        let mut args = SinkArgs::new();
        for (key, value) in members {
            match key.as_str() {
                "format" => {
                    format_str = as_string(value)?.to_string();
                    format = Some(Format::parse(&format_str)?);
                }
                "filter" => {
                    filter_str = as_string(value)?.to_string();
                    filter = Some(Filter::parse(&filter_str)?);
                }
                "type" => type_ = as_string(value)?.to_string(),
                _ => {
                    args.insert(key.clone(), value.clone());
                }
            }
        }
        let backend = Backend::new(&type_, &args, root)?;
        Ok(SinkConfig {
            format,
            filter,
            format_str,
            filter_str,
            type_,
            backend,
        })
    }

    fn to_json(&self) -> JsonValue {
        let mut out = JsonValue::from(Vec::<(String, JsonValue)>::new());
        out.set("type", self.type_.as_str());
        if !self.filter_str.is_empty() {
            out.set("filter", self.filter_str.as_str());
        }
        out.set("format", self.format_str.as_str());
        match &self.backend {
            Backend::File(file) => {
                if !file.filename.as_os_str().is_empty() {
                    out.set("filename", path_text(&file.filename));
                }
                if !file.target.as_os_str().is_empty() {
                    out.set("target", path_text(&file.target));
                }
                if file.rotation_size != UNSET {
                    out.set("rotationSize", ijson_integer(file.rotation_size));
                }
                if !file.rotation_time.is_empty() {
                    out.set("rotationTime", file.rotation_time.as_str());
                }
                if file.max_files != UNSET {
                    out.set("maxFiles", ijson_integer(file.max_files));
                }
                if file.max_size != UNSET {
                    out.set("maxSize", ijson_integer(file.max_size));
                }
                out.set("flush", file.flush);
            }
            Backend::Local(local) => {
                out.set("path", path_text(&local.path));
            }
            // The C++ leaves the command of a pipe logger out of the JSON,
            // so a configuration read back from it has no command and is
            // refused ("Missing command").
            Backend::Pipe(_) | Backend::Console => {}
        }
        out
    }
}

/// C++ `translate_size`: a config file size as a decimal number of bytes.
/// Sizes that do not fit 64 bits wrap, as in the C++.
pub fn translate_size(s: &str) -> Result<String, LogError> {
    let digits = s.bytes().take_while(|c| c.is_ascii_digit()).count();
    let Some(mut v) = s[..digits].parse::<u64>().ok().filter(|_| digits > 0) else {
        return err("Expected number");
    };
    let unit = s[digits..].trim_start_matches([' ', '\t']);
    match unit {
        "" | "B" => {}
        "KiB" => v = v.wrapping_shl(10),
        "MiB" => v = v.wrapping_shl(20),
        "GiB" => v = v.wrapping_shl(30),
        "TiB" => v = v.wrapping_shl(40),
        "PiB" => v = v.wrapping_shl(50),
        "EiB" => v = v.wrapping_shl(60),
        // larger values don't fit in 64 bits
        "KB" => v = v.wrapping_mul(1000),
        "MB" => v = v.wrapping_mul(1_000_000),
        "GB" => v = v.wrapping_mul(1_000_000_000),
        "TB" => v = v.wrapping_mul(1_000_000_000_000),
        "PB" => v = v.wrapping_mul(1_000_000_000_000_000),
        "EB" => v = v.wrapping_mul(1_000_000_000_000_000_000),
        _ => return err(format!("Unknown units: {unit}")),
    }
    Ok(v.to_string())
}

/// C++ `translate_bool`
pub fn translate_bool(value: &str) -> Result<bool, LogError> {
    match value {
        "true" | "yes" | "on" | "1" | "" => Ok(true),
        "false" | "no" | "off" | "0" => Ok(false),
        _ => err(format!("Expected a boolean value: {value}")),
    }
}

fn check_logger_name(name: &str) -> Result<(), LogError> {
    // forbid characters that would cause problems in ini section names
    if name.contains(['#', '\n', '\0']) || name.ends_with('.') {
        return err(format!("Logger name not allowed: {name}"));
    }
    Ok(())
}

/// The loggers of a node, by name (C++ `loggers::Config`)
#[derive(Debug, Clone, Default)]
pub struct Config {
    pub sinks: BTreeMap<String, SinkConfig>,
}

impl Config {
    /// The loggers of the `logger.*` options of the config file (C++
    /// `log_config::init`). `options` are the option names (`logger.<name>.
    /// <option>`) with their values, in order of name, as a
    /// `boost::program_options::variables_map` has them; names without the
    /// prefix are skipped. `root` is the directory that file names are
    /// relative to: the database directory (C++ `set_path`).
    ///
    /// The logger of an option is everything up to the last `.`, so a
    /// logger name may contain dots. An option of a logger that was already
    /// finished (which happens when another logger's options sort between
    /// its own) is ignored, as in the C++.
    pub fn from_options<'a>(
        options: impl IntoIterator<Item = (&'a str, &'a str)>,
        root: &Path,
    ) -> Result<Config, LogError> {
        let mut sinks: BTreeMap<String, SinkConfig> = BTreeMap::new();
        let mut current_name = "";
        let mut current: Option<(SinkConfig, SinkArgs)> = None;
        let new_sink = || {
            (
                SinkConfig {
                    format: None,
                    filter: None,
                    format_str: String::new(),
                    filter_str: String::new(),
                    type_: String::new(),
                    backend: Backend::Console,
                },
                SinkArgs::new(),
            )
        };
        let push_sink = |sinks: &mut BTreeMap<String, SinkConfig>,
                         name: &str,
                         (mut config, args): (SinkConfig, SinkArgs)|
         -> Result<(), LogError> {
            // A console logger takes no options; another type that is not
            // one of these is a console logger.
            if matches!(config.type_.as_str(), "file" | "local" | "pipe") {
                config.backend = Backend::new(&config.type_, &args, root)?;
            }
            sinks.entry(name.to_string()).or_insert(config);
            Ok(())
        };
        // loggers.sink.var
        for (name, value) in options {
            let Some(rest) = name.strip_prefix("logger.") else {
                continue;
            };
            let Some(pos) = rest.rfind('.') else {
                return err(format!("Unknown option: logger.{rest}"));
            };
            let (logger_name, var_name) = (&rest[..pos], &rest[pos + 1..]);
            // If this logger was already configured, ignore this configuration
            if sinks.contains_key(logger_name) {
                continue;
            }
            if logger_name != current_name {
                if !current_name.is_empty() {
                    push_sink(&mut sinks, current_name, current.take().unwrap())?;
                }
                current_name = logger_name;
                current = Some(new_sink());
            }
            // A logger with the empty name ("[logger.]" is "logger") cannot
            // be reached: "logger..type" names it, and the C++ never pushes
            // a logger whose name is empty.
            let (config, args) = current.get_or_insert_with(new_sink);
            match var_name {
                "type" => config.type_ = value.to_string(),
                "filter" => {
                    config.filter_str = value.to_string();
                    config.filter = Some(Filter::parse(value)?);
                }
                "format" => {
                    config.format_str = value.to_string();
                    config.format = Some(Format::parse(value)?);
                }
                "flush" => {
                    args.entry(var_name.to_string())
                        .or_insert(JsonValue::from(translate_bool(value)?));
                }
                "maxSize" | "rotationSize" => {
                    args.entry(var_name.to_string())
                        .or_insert(JsonValue::from(translate_size(value)?));
                }
                _ => {
                    args.entry(var_name.to_string())
                        .or_insert(JsonValue::from(value));
                }
            }
        }
        if !current_name.is_empty() {
            push_sink(&mut sinks, current_name, current.take().unwrap())?;
        }
        Ok(Config { sinks })
    }

    /// Reads `{"<logger>": {"type", "filter", "format", <options of the
    /// sink type>}, ...}` (C++ `Config::fromJson`). Fails when `json` is
    /// not such a document, or a filter, a format or an option does not
    /// parse.
    pub fn from_json(json: &JsonValue, root: &Path) -> Result<Config, LogError> {
        let Some(members) = json.as_object() else {
            return err("Expected an object of logger configurations");
        };
        let mut sinks = BTreeMap::new();
        for (key, value) in members {
            check_logger_name(key)?;
            sinks.insert(key.clone(), SinkConfig::from_json(value, root)?);
        }
        Ok(Config { sinks })
    }

    /// The same document, for the configuration this holds
    pub fn to_json(&self) -> JsonValue {
        let mut out = JsonValue::from(Vec::<(String, JsonValue)>::new());
        for (name, sink) in &self.sinks {
            out.set(name.as_str(), sink.to_json());
        }
        out
    }

    /// Writes the loggers to the config file editor (C++ `to_config(const
    /// Config&, ConfigFile&)`): a section `logger.<name>` for each.
    pub fn to_config(&self, file: &mut ConfigFile) -> Result<(), ConfigFileError> {
        for (name, sink) in &self.sinks {
            let section = format!("logger.{name}");
            file.set(&section, "type", &sink.type_, "")?;
            file.set(&section, "filter", &sink.filter_str, "")?;
            file.set(&section, "format", &sink.format_str, "")?;
            match &sink.backend {
                Backend::Console => {}
                Backend::File(obj) => {
                    if !obj.filename.as_os_str().is_empty() {
                        file.set(
                            &section,
                            "filename",
                            &path_text(&obj.filename),
                            "The log file pattern",
                        )?;
                    }
                    if !obj.target.as_os_str().is_empty() {
                        file.set(
                            &section,
                            "target",
                            &path_text(&obj.target),
                            "The pattern for rotated log files",
                        )?;
                    }
                    if obj.rotation_size != UNSET {
                        file.set(
                            &section,
                            "rotationSize",
                            &obj.rotation_size.to_string(),
                            "Rotate logs when they reach this size",
                        )?;
                    }
                    if !obj.rotation_time.is_empty() {
                        file.set(
                            &section,
                            "rotationTime",
                            &obj.rotation_time,
                            "Time when logs are rotated",
                        )?;
                    }
                    if obj.max_files != UNSET {
                        file.set(
                            &section,
                            "maxFiles",
                            &obj.max_files.to_string(),
                            "Maximum number of log files retained",
                        )?;
                    }
                    if obj.max_size != UNSET {
                        file.set(
                            &section,
                            "maxSize",
                            &obj.max_size.to_string(),
                            "Maximum total size of log files retained",
                        )?;
                    }
                    file.set(
                        &section,
                        "flush",
                        if obj.flush { "on" } else { "off" },
                        "Whether to flush every log record",
                    )?;
                }
                Backend::Local(obj) => file.set(&section, "path", &path_text(&obj.path), "")?,
                Backend::Pipe(obj) => file.set(&section, "command", &obj.command, "")?,
            }
        }
        Ok(())
    }
}

/// The filter and format of a reader of the HTTP log stream
/// (`/native/admin/log`): `{"filter": <text>, "format": <text>}`, both
/// optional; other members are skipped (C++ `parseLogReaderConfig`). No
/// format is the JSON format.
#[derive(Debug, Clone)]
pub struct LogReaderConfig {
    pub filter: Option<Filter>,
    pub format: Format,
}

impl LogReaderConfig {
    pub fn parse(json: &str) -> Result<LogReaderConfig, LogError> {
        let value: JsonValue = psio::json::decode::<psio::json::IJson, JsonValue>(json)
            .map_err(|e| LogError(e.to_string()))?;
        let Some(members) = value.as_object() else {
            return err("Expected an object");
        };
        let mut result = LogReaderConfig {
            filter: None,
            format: Format::json(),
        };
        // The format is read before the filter, whatever their order.
        if let Some((_, format)) = members.iter().find(|(k, _)| k == "format") {
            if !format.is_null() {
                result.format = Format::parse(as_string(format)?)?;
            }
        }
        if let Some((_, filter)) = members.iter().find(|(k, _)| k == "filter") {
            if !filter.is_null() {
                result.filter = Some(Filter::parse(as_string(filter)?)?);
            }
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config_file::ConfigFileOptions;

    fn root() -> PathBuf {
        // A directory that exists and has no symlink in it
        std::fs::canonicalize(std::env::temp_dir()).unwrap()
    }

    fn json(text: &str) -> JsonValue {
        psio::json::decode::<psio::json::IJson, JsonValue>(text).unwrap()
    }

    fn text(value: &JsonValue) -> String {
        psio::json::encode::<psio::json::IJson, JsonValue>(value)
    }

    #[test]
    fn from_the_config_file() {
        let root = root();
        let options = [
            ("listen", "8080"),
            ("logger.file.filename", "psinode.log"),
            ("logger.file.flush", "off"),
            ("logger.file.maxFiles", "5"),
            ("logger.file.maxSize", "1 GiB"),
            ("logger.file.rotationSize", "64MiB"),
            ("logger.file.rotationTime", "00:00:00Z"),
            ("logger.file.target", "logs/psinode-%Y%m%d.log"),
            ("logger.file.type", "file"),
            ("logger.stderr.filter", "Severity >= info"),
            ("logger.stderr.format", "{Message}"),
            ("logger.stderr.type", "console"),
            ("logger.sys.path", "/dev/log"),
            ("logger.sys.type", "local"),
        ];
        let config = Config::from_options(options, &root).unwrap();
        let r = path_text(&root);
        assert_eq!(
            text(&config.to_json()),
            format!(
                "{{\"file\":{{\"type\":\"file\",\"format\":\"\",\"filename\":\"{r}/psinode.log\",\"target\":\"{r}/logs/psinode-%Y%m%d.log\",\"rotationSize\":67108864,\"rotationTime\":\"00:00:00Z\",\"maxFiles\":5,\"maxSize\":1073741824,\"flush\":false}},\"stderr\":{{\"type\":\"console\",\"filter\":\"Severity >= info\",\"format\":\"{{Message}}\"}},\"sys\":{{\"type\":\"local\",\"format\":\"\",\"path\":\"/dev/log\"}}}}"
            )
        );
        // and back
        let again = Config::from_json(&config.to_json(), &root).unwrap();
        assert_eq!(text(&again.to_json()), text(&config.to_json()));
    }

    #[test]
    fn refused() {
        let root = root();
        let e = |options: &[(&str, &str)]| {
            Config::from_options(options.iter().copied(), &root)
                .unwrap_err()
                .0
        };
        assert_eq!(
            e(&[("logger.type", "console")]),
            "Unknown option: logger.type"
        );
        assert_eq!(e(&[("logger.a.filter", "Severity >=")]), "Invalid filter");
        assert_eq!(e(&[("logger.a.format", "{")]), "Invalid formatter");
        assert_eq!(
            e(&[("logger.a.type", "local")]),
            "Missing path for local socket"
        );
        assert_eq!(e(&[("logger.a.type", "pipe")]), "Missing command");
        assert_eq!(
            e(&[("logger.a.flush", "maybe")]),
            "Expected a boolean value: maybe"
        );
        assert_eq!(
            e(&[("logger.a.maxSize", "1 furlong")]),
            "Unknown units: furlong"
        );
        assert_eq!(e(&[("logger.a.maxSize", "big")]), "Expected number");
        assert_eq!(
            e(&[("logger.a.maxFiles", "x"), ("logger.a.type", "file")]),
            "Expected an integer"
        );
        assert_eq!(
            e(&[("logger.a.rotationTime", "noon"), ("logger.a.type", "file")]),
            "invalid time"
        );
        // Options of a console logger are not looked at; nor is its type.
        assert!(Config::from_options(
            [("logger.a.maxFiles", "x"), ("logger.a.type", "console")],
            &root
        )
        .is_ok());
        assert!(Config::from_options([("logger.a.type", "carrier-pigeon")], &root).is_ok());

        let j = |t: &str| Config::from_json(&json(t), &root).unwrap_err().0;
        assert_eq!(j("[]"), "Expected an object of logger configurations");
        assert_eq!(j(r#"{"a":1}"#), "Expected a logger configuration object");
        assert_eq!(j(r##"{"a#":{}}"##), "Logger name not allowed: a#");
        assert_eq!(j(r#"{"a.":{}}"#), "Logger name not allowed: a.");
        assert_eq!(j(r#"{"a":{"type":1}}"#), "Expected string");
        assert_eq!(j(r#"{"a":{"type":"file","flush":"on"}}"#), "Expected Bool");
        assert_eq!(
            j(r#"{"a":{"type":"file","maxFiles":1.5}}"#),
            "Expected an integer"
        );
        assert_eq!(
            j(r#"{"a":{"type":"file","maxFiles":-1}}"#),
            "Expected an integer"
        );
        assert_eq!(j(r#"{"a":{"type":"pipe"}}"#), "Missing command");
        assert!(Config::from_json(
            &json(r#"{"a":{"type":"file","maxFiles":"18446744073709551615"}}"#),
            &root
        )
        .is_ok());
    }

    #[test]
    fn interleaved_logger_names() {
        // "a.g" sorts between the options of "a": the type of "a" comes
        // after "a" was finished and is ignored. As in the C++.
        let options = [
            ("logger.a.filter", "Severity >= info"),
            ("logger.a.g.type", "console"),
            ("logger.a.type", "file"),
        ];
        let config = Config::from_options(options, &root()).unwrap();
        assert_eq!(config.sinks["a"].type_, "");
        assert_eq!(config.sinks["a"].backend, Backend::Console);
        assert_eq!(config.sinks["a.g"].type_, "console");
    }

    #[test]
    fn rotation_times() {
        for ok in [
            "00:00:00Z",
            "T23:59:59Z",
            "15T12:00:00Z",
            "06-15T12:00:00Z",
            "P1D",
            "P1Y2M3DT4H5M6S",
            "PT1H",
            "P2W",
            "PT30M",
            "P1M",
            "R/2025-01-01T00:00:00Z/P1D",
            "R/2025-01-01T00:00:00Z/PT6H",
            "06x15T12:00:00Z",
        ] {
            assert_eq!(validate_rotation_time(ok), Ok(()), "{ok}");
        }
        for (bad, why) in [
            ("", "Invalid rotation time"),
            ("24:00:00Z", "Invalid time"),
            ("0:00:00Z", "invalid time"),
            ("00:00:00", "invalid time"),
            ("13-15T12:00:00Z", "Invalid month"),
            ("32T12:00:00Z", "Invalid day"),
            ("15 12:00:00Z", "Expected time"),
            ("P", "Invalid duration"),
            ("P1", "Invalid duration"),
            ("P1H", "Invalid duration"),
            ("PT", "Invalid duration"),
            ("P1D1Y", "Invalid duration"),
            ("P1W1D", "Invalid duration"),
            ("R2025-01-01T00:00:00Z/P1D", "Invalid repeating interval"),
            ("R/yesterday/P1D", "Invalid time point"),
            ("R/2025-01-01T00:00:00Z", "Expected /"),
            ("R/2025-01-01T00:00:00Z/1D", "Invalid duration"),
        ] {
            assert_eq!(validate_rotation_time(bad), err(why), "{bad}");
        }
    }

    #[test]
    fn sizes_and_bools() {
        assert_eq!(translate_size("10").unwrap(), "10");
        assert_eq!(translate_size("10B").unwrap(), "10");
        assert_eq!(translate_size("2 KiB").unwrap(), "2048");
        assert_eq!(translate_size("3\tMB").unwrap(), "3000000");
        assert_eq!(translate_size("1EiB").unwrap(), "1152921504606846976");
        assert_eq!(
            translate_size("16EiB").unwrap(),
            "0",
            "wraps, as in the C++"
        );
        assert!(translate_size("1 kb").is_err());
        assert!(translate_size(" 1").is_err());
        assert!(translate_bool("").unwrap());
        assert!(!translate_bool("off").unwrap());
        assert!(translate_bool("On").is_err());
    }

    #[test]
    fn written_to_the_config_file() {
        let root = root();
        let config = Config::from_json(
            &json(r#"{"stderr":{"type":"console","filter":"Severity >= info","format":"{Message} # x"},"file":{"type":"file","filename":"a.log","flush":false,"maxFiles":3}}"#),
            &root,
        )
        .unwrap();
        let mut file = ConfigFile::new(ConfigFileOptions {
            expand_value: |key| !key.ends_with(".command"),
            allow_unregistered: true,
        });
        file.parse(b"a = 1\n\n[logger.stderr]\ntype   = console\nfilter = Severity >= debug\n");
        file.keep("", "a");
        config.to_config(&mut file).unwrap();
        let r = path_text(&root);
        assert_eq!(
            String::from_utf8(file.write(false)).unwrap(),
            format!(
                "a = 1\n\n[logger.stderr]\ntype   = console\nfilter = Severity >= info\nformat = {{Message}} \\# x\n\n[logger.file]\ntype = file\nfilter = \nformat = \n# The log file pattern\nfilename = {r}/a.log\n# Maximum number of log files retained\nmaxFiles = 3\n# Whether to flush every log record\nflush = off\n"
            )
        );
    }

    #[test]
    fn log_reader() {
        let config =
            LogReaderConfig::parse(r#"{"filter":"Severity >= warning","other":1}"#).unwrap();
        assert!(config.filter.is_some());
        assert!(LogReaderConfig::parse(r#"{"format":"{"}"#).is_err());
        assert!(LogReaderConfig::parse("{}").unwrap().filter.is_none());
    }
}
