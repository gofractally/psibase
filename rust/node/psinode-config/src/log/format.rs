//! The format language of a logger, a port of `formatter_parser` and the
//! formatters of `log.cpp` (`:1946-2190`, `:2366-2702`, and the JSON and
//! syslog formatters at `:194-655`).
//!
//! ```text
//! text {Attribute} {{ }}              an attribute's value; a literal brace
//! {Attribute:spec}                    Severity takes d (the syslog number) or s
//! {?: ... {A} ... {B} ...}            only if the record has every attribute
//!                                     named directly inside
//! {?filter: ...}                      only if the filter matches
//! {Json}                              the record as one JSON object
//! {Syslog:facility;format}            a syslog header: bsd / rfc3164 (default),
//!                                     rfc5424, glibc; facility by name or number
//! {Escape:chars:format}               backslash before each of chars
//! {Indent:N:format}                   on lines of its own, indented N
//! {FrameDec:format}                   "<length> <format's output>"
//! {TraceConsole}                      what the services of a transaction printed
//! ```
//!
//! An attribute that the record does not have, or has with another type
//! than the one it is registered with, prints nothing.

use super::filter::{Filter, FilterParser};
use super::{attribute, err, hash_to_string, sanitize, Kind, Level, LogError, Record, Value};
use psibase::{ActionTrace, InnerTraceEnum};

/// `local0`, the default facility of `{Syslog}`
const DEFAULT_FACILITY: i32 = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyslogStyle {
    /// `<PRI>Mmm dd hh:mm:ss host tag[pid]: ` (`bsd`, `rfc3164`)
    Rfc3164,
    /// The same without the host (`glibc`): what `/dev/log` expects
    Glibc,
    /// `<PRI>1 time host app pid channel [timeQuality ...] `
    Rfc5424,
}

#[derive(Debug, Clone)]
enum Node {
    Text(Vec<u8>),
    /// A registered attribute printed as its type prints
    Attr(&'static str, Kind),
    /// `{Message}`: the text with control characters replaced
    Message,
    /// `{Severity:d}`
    LevelNumber(&'static str),
    TraceConsole,
    Json,
    Syslog(i32, SyslogStyle),
    Escape(Vec<u8>, Format),
    Indent(u32, Format),
    FrameDec(Format),
    IfAttrs(Vec<&'static str>, Format),
    IfFilter(Filter, Format),
}

/// A parsed format
#[derive(Debug, Clone, Default)]
pub struct Format {
    nodes: Vec<Node>,
}

impl Format {
    /// Parses a logger's `format`. Fails with the C++ texts: "Invalid
    /// formatter" and the reasons a format spec is refused.
    pub fn parse(text: &str) -> Result<Format, LogError> {
        parse_formatter(text.as_bytes(), false)
    }

    /// `{Json}`: the format of the HTTP log stream when it asks for none
    pub fn json() -> Format {
        Format {
            nodes: vec![Node::Json],
        }
    }

    /// The text of a record. A sink adds the newline (unless the text
    /// already ends with one; see [`super::core`]).
    pub fn format(&self, record: &Record) -> Vec<u8> {
        let mut out = Vec::new();
        self.render(record, &mut out);
        out
    }

    fn render(&self, record: &Record, out: &mut Vec<u8>) {
        for node in &self.nodes {
            node.render(record, out);
        }
    }
}

fn parse_formatter(text: &[u8], in_expansion: bool) -> Result<Format, LogError> {
    let mut parser = FormatterParser {
        text,
        pos: 0,
        buffer: Vec::new(),
        result: Vec::new(),
    };
    if !parser.parse(in_expansion, None)? {
        return err("Invalid formatter");
    }
    Ok(parser.reduce(0))
}

struct FormatterParser<'a> {
    text: &'a [u8],
    pos: usize,
    /// literal text not yet made a node (C++ `text`)
    buffer: Vec<u8>,
    result: Vec<Node>,
}

impl<'a> FormatterParser<'a> {
    fn at_end(&self) -> bool {
        self.pos >= self.text.len()
    }

    fn peek(&self) -> u8 {
        self.text[self.pos]
    }

    fn reduce(&mut self, pos: usize) -> Format {
        Format {
            nodes: self.result.split_off(pos),
        }
    }

    fn end_text(&mut self) {
        if !self.buffer.is_empty() {
            self.result
                .push(Node::Text(std::mem::take(&mut self.buffer)));
        }
    }

    fn parse(
        &mut self,
        in_expansion: bool,
        mut condition: Option<&mut Vec<&'static str>>,
    ) -> Result<bool, LogError> {
        let mut prev_close = false;
        while !self.at_end() {
            if self.peek() == b'{' {
                prev_close = false;
                self.pos += 1;
                if !self.parse_expansion(condition.as_deref_mut())? {
                    return Ok(false);
                }
            } else if self.peek() == b'}' {
                if in_expansion {
                    self.end_text();
                    return Ok(true);
                } else if prev_close {
                    prev_close = false;
                } else {
                    prev_close = true;
                    self.buffer.push(b'}');
                }
                self.pos += 1;
            } else {
                prev_close = false;
                self.buffer.push(self.peek());
                self.pos += 1;
            }
        }
        self.end_text();
        Ok(true)
    }

    fn parse_expansion(
        &mut self,
        condition: Option<&mut Vec<&'static str>>,
    ) -> Result<bool, LogError> {
        if self.at_end() {
            Ok(false)
        } else if self.peek() == b'{' {
            self.buffer.push(b'{');
            self.pos += 1;
            Ok(true)
        } else if self.peek() == b'?' {
            self.pos += 1;
            self.end_text();
            self.parse_conditional()
        } else {
            self.end_text();
            self.parse_attribute(condition)
        }
    }

    fn parse_attribute(
        &mut self,
        condition: Option<&mut Vec<&'static str>>,
    ) -> Result<bool, LogError> {
        let name_start = self.pos;
        while !self.at_end() {
            if self.peek() == b':' {
                let name_end = self.pos;
                self.pos += 1;
                let mut count = 1usize;
                while !self.at_end() {
                    if self.peek() == b'}' {
                        count -= 1;
                        if count == 0 {
                            break;
                        }
                    } else if self.peek() == b'{' {
                        count += 1;
                    }
                    self.pos += 1;
                }
                if self.at_end() {
                    return Ok(false);
                }
                let spec_end = self.pos;
                self.pos += 1;
                let text = self.text;
                return self.push_attribute(
                    &text[name_start..name_end],
                    &text[name_end + 1..spec_end],
                    condition,
                );
            } else if self.peek() == b'}' {
                let name_end = self.pos;
                self.pos += 1;
                let text = self.text;
                return self.push_attribute(&text[name_start..name_end], b"", condition);
            }
            self.pos += 1;
        }
        Ok(false)
    }

    fn push_attribute(
        &mut self,
        name: &[u8],
        spec: &[u8],
        condition: Option<&mut Vec<&'static str>>,
    ) -> Result<bool, LogError> {
        let Ok(name) = std::str::from_utf8(name) else {
            return Ok(false);
        };
        // (the attribute a condition waits for, the node)
        let (attr, node): (Option<&'static str>, Node) = match name {
            "Message" => {
                no_spec(spec, "std::format not supported yet")?;
                (Some("Message"), Node::Message)
            }
            "TraceConsole" => {
                no_spec(spec, "No formats defined for TraceConsole")?;
                (Some("Trace"), Node::TraceConsole)
            }
            "Json" => {
                no_spec(spec, "Unexpected format spec for Json")?;
                (None, Node::Json)
            }
            "Syslog" => (None, make_syslog(spec)?),
            "Escape" => {
                let Some(pos) = spec.iter().position(|&c| c == b':') else {
                    return err("Escape: missing format");
                };
                let nested = parse_formatter(&spec[pos + 1..], true)?;
                (None, Node::Escape(spec[..pos].to_vec(), nested))
            }
            "Indent" => {
                let Some(pos) = spec.iter().position(|&c| c == b':') else {
                    return err("Indent: missing format");
                };
                // std::from_chars<unsigned>: digits only, all of them
                let width = std::str::from_utf8(&spec[..pos])
                    .ok()
                    .filter(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()))
                    .and_then(|s| s.parse::<u32>().ok());
                let Some(width) = width else {
                    return err("Indent: invalid width");
                };
                let nested = parse_formatter(&spec[pos + 1..], true)?;
                (None, Node::Indent(width, nested))
            }
            "FrameDec" => (None, Node::FrameDec(parse_formatter(spec, true)?)),
            _ => {
                let Some((name, kind)) = attribute(name) else {
                    return Ok(false);
                };
                let node = match kind {
                    Kind::Level if spec == b"d" => Node::LevelNumber(name),
                    Kind::Level if spec.is_empty() || spec == b"s" => Node::Attr(name, kind),
                    Kind::Hash | Kind::BlockHeader | Kind::Trace | Kind::Account => {
                        no_spec(spec, &format!("Unexpected format spec for {name}"))?;
                        Node::Attr(name, kind)
                    }
                    _ => {
                        no_spec(spec, "std::format not supported yet")?;
                        Node::Attr(name, kind)
                    }
                };
                (Some(name), node)
            }
        };
        self.result.push(node);
        if let (Some(condition), Some(attr)) = (condition, attr) {
            condition.push(attr);
        }
        Ok(true)
    }

    fn parse_conditional(&mut self) -> Result<bool, LogError> {
        if self.at_end() {
            return Ok(false);
        }
        if self.peek() == b':' {
            self.pos += 1;
            let mut cond = Vec::new();
            let pos = self.result.len();
            if !self.parse(true, Some(&mut cond))? {
                return Ok(false);
            }
            if self.at_end() || self.peek() != b'}' {
                return Ok(false);
            }
            self.pos += 1;
            let nested = self.reduce(pos);
            self.result.push(Node::IfAttrs(cond, nested));
        } else {
            let mut parser = FilterParser::new(self.text, self.pos);
            if !parser.parse(true)? {
                return Ok(false);
            }
            self.pos = parser.pos;
            let filter = parser.result.remove(0);
            if self.at_end() || self.peek() != b':' {
                return Ok(false);
            }
            let pos = self.result.len();
            self.pos += 1;
            // The C++ does not look at what this returns; what it checks is
            // the closing brace.
            let _ = self.parse(true, None)?;
            if self.at_end() || self.peek() != b'}' {
                return Ok(false);
            }
            self.pos += 1;
            let nested = self.reduce(pos);
            self.result.push(Node::IfFilter(filter, nested));
        }
        Ok(true)
    }
}

fn no_spec(spec: &[u8], message: &str) -> Result<(), LogError> {
    if spec.is_empty() {
        Ok(())
    } else {
        err(message)
    }
}

/// C++ `parse_facility`
fn parse_facility(facility: &[u8]) -> Result<i32, LogError> {
    const NAMES: [(&str, i32); 21] = [
        ("kern", 0),
        ("user", 1),
        ("mail", 2),
        ("daemon", 3),
        ("auth", 4),
        ("syslog", 5),
        ("lpr", 6),
        ("news", 7),
        ("uucp", 8),
        ("cron", 9),
        ("authpriv", 10),
        ("ftp", 11),
        ("ntp", 12),
        ("local0", 16),
        ("local1", 17),
        ("local2", 18),
        ("local3", 19),
        ("local4", 20),
        ("local5", 21),
        ("local6", 22),
        ("local7", 23),
    ];
    if let Some((_, num)) = NAMES.iter().find(|(name, _)| name.as_bytes() == facility) {
        return Ok(*num);
    }
    // std::from_chars<int>: an optional minus sign and digits, all of it
    let digits = facility.strip_prefix(b"-").unwrap_or(facility);
    let number = std::str::from_utf8(facility)
        .ok()
        .filter(|_| !digits.is_empty() && digits.iter().all(u8::is_ascii_digit))
        .and_then(|s| s.parse::<i32>().ok())
        .filter(|n| (0..=23).contains(n));
    match number {
        Some(n) => Ok(n),
        None => err(format!(
            "{} is not a valid syslog facility",
            String::from_utf8_lossy(facility)
        )),
    }
}

/// C++ `make_syslog_formatter`. args (';' separated keywords):
/// - facility: a name or a number. default local0
/// - format: rfc3164, rfc5424, glibc, bsd (the same as rfc3164). default bsd
fn make_syslog(spec: &[u8]) -> Result<Node, LogError> {
    let mut facility = DEFAULT_FACILITY;
    let mut style = SyslogStyle::Rfc3164;
    let mut has_format = false;
    if !spec.is_empty() {
        for keyword in spec.split(|&c| c == b';') {
            let named = match keyword {
                b"bsd" | b"rfc3164" => Some(SyslogStyle::Rfc3164),
                b"rfc5424" => Some(SyslogStyle::Rfc5424),
                b"glibc" => Some(SyslogStyle::Glibc),
                _ => None,
            };
            match named {
                Some(named) => {
                    if has_format {
                        return err("Syslog: multiple formats specified");
                    }
                    has_format = true;
                    style = named;
                }
                // The C++ means to refuse a second facility ("Syslog:
                // multiple facilities specified") but never records the
                // first: the last one wins.
                None => facility = parse_facility(keyword)?,
            }
        }
    }
    Ok(Node::Syslog(facility, style))
}

/// The I-JSON of a string attribute (C++ `logJson<std::string>`). A logger
/// must not fail on what it is asked to log: a string with no JSON text
/// (bytes that are not UTF-8, a Unicode noncharacter) is written with every
/// byte outside ASCII replaced by U+FFFD.
fn log_json_string(value: &[u8], out: &mut Vec<u8>) {
    let mut writer = psio::json::Writer::new(true);
    if writer.string(value).is_ok() {
        out.extend_from_slice(&writer.into_bytes());
        return;
    }
    let mut ascii = Vec::with_capacity(value.len());
    for &ch in value {
        if ch < 0x80 {
            ascii.push(ch);
        } else {
            ascii.extend_from_slice("\u{FFFD}".as_bytes());
        }
    }
    let mut writer = psio::json::Writer::new(true);
    if writer.string(&ascii).is_ok() {
        out.extend_from_slice(&writer.into_bytes());
    } else {
        out.extend_from_slice(b"null");
    }
}

/// The I-JSON of any other attribute, or `null` if it has none
fn log_json<T: psio::json::JsonText>(value: &T, out: &mut Vec<u8>) {
    match psio::json::try_encode::<psio::json::IJson, T>(value) {
        Ok(text) => out.extend_from_slice(text.as_bytes()),
        Err(_) => out.extend_from_slice(b"null"),
    }
}

fn print_trace_console(out: &mut Vec<u8>, trace: &ActionTrace) {
    for inner in &trace.inner_traces {
        match &inner.inner {
            InnerTraceEnum::ConsoleTrace(console) => {
                out.extend_from_slice(console.console.as_bytes())
            }
            InnerTraceEnum::ActionTrace(action) => print_trace_console(out, action),
        }
    }
}

fn decimal(out: &mut Vec<u8>, value: impl std::fmt::Display) {
    out.extend_from_slice(value.to_string().as_bytes());
}

fn render_json(record: &Record, out: &mut Vec<u8>) {
    let string = |name: &str| record.str(name);
    let micros = |name: &str| match record.get(name) {
        Some(Value::Micros(v)) => Some(*v),
        _ => None,
    };
    out.push(b'{');
    // If there is no message, what follows starts with a comma. So does
    // the C++.
    if let Some(message) = string("Message") {
        out.extend_from_slice(b"\"Message\":");
        log_json_string(message, out);
    }
    if let Some(host) = string("Host") {
        out.extend_from_slice(b",\"Host\":");
        log_json_string(host, out);
    }
    if let Some(process) = string("Process") {
        out.extend_from_slice(b",\"Process\":");
        log_json_string(process, out);
    }
    if let Some(Value::ProcessId(pid)) = record.get("ProcessId") {
        out.extend_from_slice(b",\"ProcessId\":");
        decimal(out, pid);
    }
    if let Some(Value::Time(time)) = record.get("TimeStamp") {
        out.extend_from_slice(b",\"TimeStamp\":\"");
        time.write(out);
        out.push(b'"');
    }
    if let Some(Value::Level(level)) = record.get("Severity") {
        out.extend_from_slice(b",\"Severity\":\"");
        out.extend_from_slice(level.name().as_bytes());
        out.push(b'"');
    }
    // Read as `unsigned`. Connections attach an `int`, so this never
    // prints; `{PeerId}` does.
    if let Some(Value::Unsigned(peer)) = record.get("PeerId") {
        out.extend_from_slice(b",\"PeerId\":");
        decimal(out, peer);
    }
    if let Some(endpoint) = string("RemoteEndpoint") {
        out.extend_from_slice(b",\"RemoteEndpoint\":");
        log_json_string(endpoint, out);
    }
    if let Some(Value::Hash(id)) = record.get("BlockId") {
        out.extend_from_slice(b",\"BlockId\":");
        log_json(id, out);
    }
    if let Some(Value::BlockHeader(header)) = record.get("BlockHeader") {
        out.extend_from_slice(b",\"BlockHeader\":");
        log_json(&**header, out);
    }
    if let Some(Value::Hash(id)) = record.get("TransactionId") {
        out.extend_from_slice(b",\"TransactionId\":");
        log_json(id, out);
    }
    if let Some(method) = string("RequestMethod") {
        out.extend_from_slice(b",\"Request\":{\"Method\":");
        log_json_string(method, out);
        if let Some(target) = string("RequestTarget") {
            out.extend_from_slice(b",\"Target\":");
            log_json_string(target, out);
        }
        if let Some(host) = string("RequestHost") {
            out.extend_from_slice(b",\"Host\":");
            log_json_string(host, out);
        }
        out.push(b'}');
    }
    if let Some(Value::Unsigned(status)) = record.get("ResponseStatus") {
        out.extend_from_slice(b",\"Response\":{\"Status\":");
        decimal(out, status);
        // The C++ writes std::endl after these two numbers; the line
        // breaks are inside the JSON object, where they are white space.
        if let Some(Value::U64(bytes)) = record.get("ResponseBytes") {
            out.extend_from_slice(b",\"Bytes\":");
            decimal(out, bytes);
            out.push(b'\n');
        }
        if let Some(time) = micros("ResponseTime") {
            out.extend_from_slice(b",\"Time\":");
            decimal(out, time);
            out.push(b'\n');
        }
        out.push(b'}');
    }
    for name in [
        "PackTime",
        "ServiceLoadTime",
        "DatabaseTime",
        "WasmExecTime",
    ] {
        if let Some(time) = micros(name) {
            out.extend_from_slice(format!(",\"{name}\":").as_bytes());
            decimal(out, time);
        }
    }
    out.push(b'}');
}

fn priority(record: &Record, facility: i32, out: &mut Vec<u8>) {
    let level = match record.get("Severity") {
        Some(Value::Level(level)) => *level,
        _ => Level::Info,
    };
    out.extend_from_slice(format!("<{}>", facility as u32 * 8 + level.syslog()).as_bytes());
}

fn time_or_now(record: &Record) -> super::TimeStamp {
    match record.get("TimeStamp") {
        Some(Value::Time(time)) => *time,
        _ => super::TimeStamp::now(),
    }
}

fn render_rfc5424(record: &Record, facility: i32, out: &mut Vec<u8>) {
    priority(record, facility, out);
    // VERSION
    out.extend_from_slice(b"1 ");
    time_or_now(record).write(out);
    out.push(b' ');
    // HOSTNAME, APPNAME
    for name in ["Host", "Process"] {
        out.extend_from_slice(record.str(name).unwrap_or(b"-"));
        out.push(b' ');
    }
    // PROCID
    match record.get("ProcessId") {
        Some(Value::ProcessId(pid)) => decimal(out, pid),
        _ => out.push(b'-'),
    }
    out.push(b' ');
    // MSGID
    out.extend_from_slice(record.str("Channel").unwrap_or(b"-"));
    out.extend_from_slice(b" [timeQuality tzKnown=\"1\" isSynced=\"1\"] ");
}

fn render_rfc3164(record: &Record, facility: i32, include_host: bool, out: &mut Vec<u8>) {
    priority(record, facility, out);
    {
        // The timestamp must be in local time and follows an odd format
        let seconds = time_or_now(record).0.div_euclid(1_000_000) as libc::time_t;
        // SAFETY: localtime_r writes the broken-down time into tm, which
        // it is given whole; a zeroed tm is a valid value of the type.
        let tm = unsafe {
            let mut tm: libc::tm = std::mem::zeroed();
            libc::localtime_r(&seconds, &mut tm);
            tm
        };
        // Not strftime: it depends on the locale
        const MONTHS: [&str; 12] = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        out.extend_from_slice(
            format!(
                "{} {:2} {:02}:{:02}:{:02}",
                MONTHS[tm.tm_mon.clamp(0, 11) as usize],
                tm.tm_mday,
                tm.tm_hour,
                tm.tm_min,
                tm.tm_sec
            )
            .as_bytes(),
        );
    }
    out.push(b' ');
    // HOSTNAME
    if include_host {
        match record.str("Host") {
            // The domain name MUST NOT be included (unlike rfc5424 which
            // prefers FQDN)
            Some(host) => {
                let end = host.iter().position(|&c| c == b'.').unwrap_or(host.len());
                out.extend_from_slice(&host[..end]);
            }
            // This isn't correct for BSD syslog, but there is nothing to
            // put here if a host attribute wasn't set.
            None => out.push(b'-'),
        }
        out.push(b' ');
    }
    // TAG
    out.extend_from_slice(record.str("Process").unwrap_or(b"psibase"));
    if let Some(Value::ProcessId(pid)) = record.get("ProcessId") {
        out.extend_from_slice(format!("[{pid}]").as_bytes());
    }
    out.extend_from_slice(b": ");
}

impl Node {
    fn render(&self, record: &Record, out: &mut Vec<u8>) {
        match self {
            Node::Text(text) => out.extend_from_slice(text),
            Node::Message => {
                if let Some(message) = record.str("Message") {
                    out.extend_from_slice(&sanitize(message));
                }
            }
            Node::Attr(name, kind) => {
                let Some(value) = record.get(name) else {
                    return;
                };
                // extract<T>: nothing unless the value has the registered type
                if value.kind() != *kind {
                    return;
                }
                match value {
                    Value::Str(s) => out.extend_from_slice(s),
                    Value::Level(level) => out.extend_from_slice(level.name().as_bytes()),
                    Value::Time(time) => time.write(out),
                    Value::Hash(hash) => out.extend_from_slice(hash_to_string(hash).as_bytes()),
                    Value::Account(account) => decimal(out, account),
                    Value::Int(v) => decimal(out, v),
                    Value::Unsigned(v) => decimal(out, v),
                    Value::U64(v) => decimal(out, v),
                    Value::Micros(v) => decimal(out, v),
                    Value::ProcessId(v) => decimal(out, v),
                    Value::BlockHeader(header) => log_json(&**header, out),
                    Value::Trace(trace) => log_json(&**trace, out),
                }
            }
            Node::LevelNumber(name) => {
                if let Some(Value::Level(level)) = record.get(name) {
                    decimal(out, level.syslog());
                }
            }
            Node::TraceConsole => {
                // possible formats: raw, escaped string, quoted string
                if let Some(Value::Trace(trace)) = record.get("Trace") {
                    for action in &trace.action_traces {
                        print_trace_console(out, action);
                    }
                }
            }
            Node::Json => render_json(record, out),
            Node::Syslog(facility, SyslogStyle::Rfc5424) => render_rfc5424(record, *facility, out),
            Node::Syslog(facility, style) => {
                render_rfc3164(record, *facility, *style == SyslogStyle::Rfc3164, out)
            }
            Node::Escape(chars, nested) => {
                for ch in nested.format(record) {
                    if chars.contains(&ch) {
                        out.push(b'\\');
                    }
                    out.push(ch);
                }
            }
            Node::FrameDec(nested) => {
                let data = nested.format(record);
                decimal(out, data.len());
                out.push(b' ');
                out.extend_from_slice(&data);
            }
            Node::Indent(width, nested) => {
                let data = nested.format(record);
                // A break before the block, unless the text so far
                // already ends with one (the C++ node's formatter, as
                // corrected in gofractally/psibase#2651: it wrote the
                // break after a line break too, an empty line).
                if !data.is_empty() && !out.is_empty() && out.last() != Some(&b'\n') {
                    out.push(b'\n');
                }
                let mut indenting = true;
                for &ch in &data {
                    if ch == b'\n' {
                        indenting = true;
                    } else {
                        if indenting {
                            out.extend(std::iter::repeat(b' ').take(*width as usize));
                        }
                        indenting = false;
                    }
                    out.push(ch);
                }
                if !data.is_empty() && data.last() != Some(&b'\n') {
                    out.push(b'\n');
                }
            }
            Node::IfAttrs(attrs, nested) => {
                if attrs.iter().all(|attr| record.has(attr)) {
                    nested.render(record, out);
                }
            }
            Node::IfFilter(filter, nested) => {
                if filter.matches(record) {
                    nested.render(record, out);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log::TimeStamp;
    use psibase::AccountNumber;

    /// The format of the stock config file (`programs/psinode/config.in`)
    pub const DEFAULT: &str = "[{TimeStamp}] [{Severity}]{?: [{Service}]}{?: [{RemoteEndpoint}]}: {Message}{?: {TransactionId}}{?: {BlockId}}{?RequestMethod:: {RequestMethod} {RequestHost}{RequestTarget}{?: {ResponseStatus}{?: {ResponseBytes}}}}{?: {ResponseTime} µs}{Indent:4:{TraceConsole}}";

    fn base() -> Record {
        Record::empty()
            .with("Message", "Produced block")
            .with("Severity", Level::Info)
            .with("TimeStamp", TimeStamp(1_764_665_340_301_000))
            .with("Host", "node1.example.com")
            .with("Process", "psinode")
            .with("ProcessId", Value::ProcessId(4242))
    }

    fn f(format: &str, record: &Record) -> String {
        String::from_utf8(Format::parse(format).unwrap().format(record)).unwrap()
    }

    fn e(format: &str) -> String {
        Format::parse(format).unwrap_err().0
    }

    #[test]
    fn default_format() {
        assert_eq!(
            f(DEFAULT, &base()),
            "[2025-12-02T08:49:00.301Z] [info]: Produced block"
        );
        let block = base().with("BlockId", Value::Hash([0xab; 32].into()));
        assert_eq!(
            f(DEFAULT, &block),
            format!(
                "[2025-12-02T08:49:00.301Z] [info]: Produced block {}",
                "AB".repeat(32)
            )
        );
        let http = base()
            .with("Message", "Handled HTTP request")
            .with("RemoteEndpoint", "")
            .with("RequestMethod", "POST")
            .with("RequestHost", "x-admin.a")
            .with("RequestTarget", "/shutdown")
            .with("ResponseStatus", Value::Unsigned(200))
            .with("ResponseBytes", Value::U64(0))
            .with("ResponseTime", Value::Micros(435));
        assert_eq!(
            f(DEFAULT, &http),
            "[2025-12-02T08:49:00.301Z] [info] []: Handled HTTP request: POST x-admin.a/shutdown 200 0 435 µs"
        );
        let service = base()
            .with("Service", AccountNumber::from_exact("x-admin").unwrap())
            .with("Channel", "service");
        assert_eq!(
            f(DEFAULT, &service),
            "[2025-12-02T08:49:00.301Z] [info] [x-admin]: Produced block"
        );
    }

    #[test]
    fn braces_and_text() {
        assert_eq!(f("a{{b}}c", &base()), "a{b}c");
        assert_eq!(f("a}b", &base()), "a}b");
        assert_eq!(
            f("{Severity}{Severity:s}{Severity:d}", &base()),
            "infoinfo6"
        );
        assert_eq!(f("", &base()), "");
        assert_eq!(f("{Channel}|{PeerId}|", &base()), "||");
        // the type decides: an attribute with another type prints nothing
        assert_eq!(
            f("{PeerId}", &base().with("PeerId", Value::Unsigned(7))),
            ""
        );
        assert_eq!(f("{PeerId}", &base().with("PeerId", Value::Int(7))), "7");
        assert_eq!(
            f("{Message}", &base().with("Message", "a\nb\x07c")),
            "a b c"
        );
    }

    #[test]
    fn conditions() {
        let with = base().with("Channel", "p2p").with("PeerId", Value::Int(2));
        assert_eq!(f("{?:<{Channel}>}", &base()), "");
        assert_eq!(f("{?:<{Channel}>}", &with), "<p2p>");
        // every attribute named directly inside
        assert_eq!(f("{?:{Channel} {RemoteEndpoint}}", &with), "");
        // ...but not the ones of a nested condition
        assert_eq!(f("{?:{Channel}{?: {RemoteEndpoint}}}", &with), "p2p");
        // presence, whatever the type
        assert_eq!(
            f("{?:[{PeerId}]}", &base().with("PeerId", Value::Unsigned(1))),
            "[]"
        );
        assert_eq!(
            f("{?Severity >= warning:!}{?Severity < warning:.}", &base()),
            "."
        );
        assert_eq!(f("{?Channel=p2p and PeerId=2:{PeerId}}", &with), "2");
        assert_eq!(f("{?:text only}", &base()), "text only");
    }

    #[test]
    fn compound_formats() {
        assert_eq!(
            f("{FrameDec:{Severity} {Message}}", &base()),
            "19 info Produced block"
        );
        assert_eq!(
            f("{Escape:od:{Message}}", &base()),
            "Pr\\o\\duce\\d bl\\ock"
        );
        assert_eq!(
            f("x{Indent:2:{Message}}", &base().with("Message", "a")),
            "x\n  a\n"
        );
        assert_eq!(
            f("{Indent:2:{Message}}", &base().with("Message", "a")),
            "  a\n"
        );
        assert_eq!(f("x{Indent:2:{Channel}}", &base()), "x");
        // A block right after a line break gets no empty line before it
        // (two of the cases of gofractally/psibase#2651; a value that itself
        // ends with a line break is not made here: the record's values are
        // written on one line).
        assert_eq!(
            f(
                "x{Indent:2:{Message}}{Indent:4:{Channel}}",
                &base().with("Message", "m").with("Channel", "c")
            ),
            "x\n  m\n    c\n"
        );
        assert_eq!(
            f("head\n{Indent:2:{Message}}", &base().with("Message", "m")),
            "head\n  m\n"
        );
        assert_eq!(
            f("{Syslog:rfc5424}{Message}", &base().with("Channel", "chain")),
            "<134>1 2025-12-02T08:49:00.301Z node1.example.com psinode 4242 chain [timeQuality tzKnown=\"1\" isSynced=\"1\"] Produced block"
        );
        assert_eq!(
            f(
                "{Syslog:daemon;rfc5424}",
                &Record::empty().with("TimeStamp", TimeStamp(0))
            ),
            "<30>1 1970-01-01T00:00:00.000Z - - - - [timeQuality tzKnown=\"1\" isSynced=\"1\"] "
        );
        let bsd = f("{Syslog}", &base());
        assert!(
            bsd.starts_with("<134>Dec  ") && bsd.ends_with(" node1 psinode[4242]: "),
            "{bsd}"
        );
        let glibc = f(
            "{Syslog:glibc;3;user}",
            &base().with("Severity", Level::Critical),
        );
        assert!(
            glibc.starts_with("<10>Dec  ") && glibc.ends_with(" psinode[4242]: "),
            "{glibc}"
        );
        assert!(!glibc.contains("node1"));
    }

    #[test]
    fn json() {
        let record = base()
            .with("RemoteEndpoint", "127.0.0.1:1")
            .with("BlockId", Value::Hash([1; 32].into()))
            .with("PeerId", Value::Int(3))
            .with("RequestMethod", "GET")
            .with("RequestTarget", "/a\"b")
            .with("ResponseStatus", Value::Unsigned(200))
            .with("ResponseBytes", Value::U64(12))
            .with("ResponseTime", Value::Micros(99))
            .with("PackTime", Value::Micros(5));
        assert_eq!(
            f("{Json}", &record),
            format!(
                "{{\"Message\":\"Produced block\",\"Host\":\"node1.example.com\",\"Process\":\"psinode\",\"ProcessId\":4242,\"TimeStamp\":\"2025-12-02T08:49:00.301Z\",\"Severity\":\"info\",\"RemoteEndpoint\":\"127.0.0.1:1\",\"BlockId\":\"{}\",\"Request\":{{\"Method\":\"GET\",\"Target\":\"/a\\\"b\"}},\"Response\":{{\"Status\":200,\"Bytes\":12\n,\"Time\":99\n}},\"PackTime\":5}}",
                "01".repeat(32)
            )
        );
        // a message that is not UTF-8
        let odd = Record::empty().with("Message", Value::Str(b"a\xffb".to_vec()));
        assert_eq!(f("{Json}", &odd), "{\"Message\":\"a\u{FFFD}b\"}");
    }

    #[test]
    fn refused() {
        assert_eq!(e("{Nothing}"), "Invalid formatter");
        assert_eq!(e("{Message"), "Invalid formatter");
        assert_eq!(e("{"), "Invalid formatter");
        assert_eq!(e("{?:{Message}"), "Invalid formatter");
        assert_eq!(e("{?Severity >= info}"), "Invalid formatter");
        assert_eq!(e("{?Nothing:x}"), "Unknown attribute Nothing");
        assert_eq!(e("{Message:x}"), "std::format not supported yet");
        assert_eq!(e("{Severity:x}"), "std::format not supported yet");
        assert_eq!(e("{BlockId:x}"), "Unexpected format spec for BlockId");
        assert_eq!(e("{Json:x}"), "Unexpected format spec for Json");
        assert_eq!(e("{TraceConsole:x}"), "No formats defined for TraceConsole");
        assert_eq!(e("{Indent:4}"), "Indent: missing format");
        assert_eq!(e("{Indent:x:{Message}}"), "Indent: invalid width");
        assert_eq!(e("{Escape:abc}"), "Escape: missing format");
        assert_eq!(e("{Syslog:nope}"), "nope is not a valid syslog facility");
        assert_eq!(e("{Syslog:24}"), "24 is not a valid syslog facility");
        assert_eq!(
            e("{Syslog:bsd;glibc}"),
            "Syslog: multiple formats specified"
        );
        assert!(Format::parse("{Syslog:user;mail}").is_ok());
        assert!(Format::parse(DEFAULT).is_ok());
    }
}
