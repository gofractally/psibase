//! The filter language of a logger (`filter = Severity >= info`), a port of
//! `filter_parser` (`log.cpp:1607-1943`).
//!
//! ```text
//! filter  := term (("and" | "&" | "or" | "|") term)*
//! term    := ("not" | "!") term | "(" filter ")" | test
//! test    := Attribute                       the record has the attribute
//!          | Attribute op value              = != < > <= >=
//! value   := "quoted \" text" | text up to white space or one of & | : { } ( ) "
//! ```
//!
//! `and` binds tighter than `or`. The words `and`, `or`, `not` need white
//! space or `(` after them. A comparison is false when the record does not
//! have the attribute (so `not Service = x` is true for a record with no
//! `Service`). Which operators an attribute has, and how its value is
//! written, depends on its type; see [`Operand`].
//!
//! The parser is the C++ one, state for state, because what it accepts is
//! the interface: operators' config files are written against it.

use super::{attribute, err, Kind, Level, LogError, Record, TimeStamp, Value};
use psibase::AccountNumber;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
}

impl Op {
    fn parse(text: &[u8]) -> Option<Op> {
        Some(match text {
            b"=" => Op::Eq,
            b"!=" => Op::Ne,
            b"<" => Op::Lt,
            b">" => Op::Gt,
            b"<=" => Op::Le,
            b">=" => Op::Ge,
            _ => return None,
        })
    }

    fn test(self, ordering: std::cmp::Ordering) -> bool {
        use std::cmp::Ordering::*;
        match self {
            Op::Eq => ordering == Equal,
            Op::Ne => ordering != Equal,
            Op::Lt => ordering == Less,
            Op::Gt => ordering == Greater,
            Op::Le => ordering != Greater,
            Op::Ge => ordering != Less,
        }
    }
}

/// The right side of a comparison, read as the attribute's type reads it
/// (C++ `make_simple_filter_factory<T>`):
///
/// | Type | Written as | Operators |
/// |---|---|---|
/// | string | the text | all, comparing bytes |
/// | severity | `debug` `info` `notice` `warning` `error` `critical` | all |
/// | time | `YYYY-MM-DDThh:mm:ssZ` | all |
/// | checksum | 64 hex digits | all |
/// | account | an account name | `=` `!=` |
/// | numbers, durations (microseconds), process id | decimal | all |
/// | `BlockHeader`, `Trace` | | none |
#[derive(Debug, Clone, PartialEq)]
pub enum Operand {
    Str(Vec<u8>),
    Level(Level),
    Time(TimeStamp),
    Hash([u8; 32]),
    Account(AccountNumber),
    Int(i32),
    Unsigned(u32),
    U64(u64),
    Micros(i64),
    ProcessId(u64),
}

/// A parsed filter
#[derive(Debug, Clone, PartialEq)]
pub enum Filter {
    /// The record has the attribute (or, negated, does not)
    Exists {
        name: String,
        negate: bool,
    },
    /// The attribute has the type it is registered with and compares so.
    /// False when it is missing, before `negate`.
    Compare {
        name: String,
        op: Op,
        operand: Operand,
        negate: bool,
    },
    And(Box<Filter>, Box<Filter>),
    Or(Box<Filter>, Box<Filter>),
}

impl Filter {
    /// Parses a logger's `filter`. Fails with the C++ texts: "Invalid
    /// filter", "Unknown attribute X", "X does not support op", and the
    /// reasons a value does not read as its type.
    pub fn parse(text: &str) -> Result<Filter, LogError> {
        let mut parser = FilterParser::new(text.as_bytes(), 0);
        if !parser.parse(false)? {
            return err("Invalid filter");
        }
        Ok(parser.result.remove(0))
    }

    /// Whether a logger with this filter takes the record.
    ///
    /// A logger's filter runs before the record has its message (Boost.Log
    /// filters on the attributes, and composes the message of a record
    /// that passed). So in a logger's filter `Message` is never there:
    /// `Message > "P"` passes nothing and `not Message` passes everything.
    /// Verified against the C++ node (`tests/cpp_log_lines.rs`). Inside a
    /// format (`{?Message = x:...}`) the message is there; that is
    /// [`matches`](Self::matches).
    pub fn passes(&self, record: &Record) -> bool {
        self.eval(record, true)
    }

    /// Whether the record, message included, matches: the meaning of a
    /// filter inside a format.
    pub fn matches(&self, record: &Record) -> bool {
        self.eval(record, false)
    }

    fn eval(&self, record: &Record, before_message: bool) -> bool {
        let hidden = |name: &str| before_message && name == "Message";
        match self {
            Filter::Exists { name, negate } => (record.has(name) && !hidden(name)) != *negate,
            Filter::Compare {
                name,
                op,
                operand,
                negate,
            } => {
                let value = if hidden(name) { None } else { record.get(name) };
                let found = match (value, operand) {
                    (Some(Value::Str(a)), Operand::Str(b)) => Some(a.as_slice().cmp(b.as_slice())),
                    (Some(Value::Level(a)), Operand::Level(b)) => Some(a.cmp(b)),
                    (Some(Value::Time(a)), Operand::Time(b)) => Some(a.cmp(b)),
                    (Some(Value::Hash(a)), Operand::Hash(b)) => Some(a.cmp(&(*b).into())),
                    (Some(Value::Account(a)), Operand::Account(b)) => Some(a.value.cmp(&b.value)),
                    (Some(Value::Int(a)), Operand::Int(b)) => Some(a.cmp(b)),
                    (Some(Value::Unsigned(a)), Operand::Unsigned(b)) => Some(a.cmp(b)),
                    (Some(Value::U64(a)), Operand::U64(b)) => Some(a.cmp(b)),
                    (Some(Value::Micros(a)), Operand::Micros(b)) => Some(a.cmp(b)),
                    (Some(Value::ProcessId(a)), Operand::ProcessId(b)) => Some(a.cmp(b)),
                    _ => None,
                };
                found.is_some_and(|ordering| op.test(ordering)) != *negate
            }
            Filter::And(a, b) => a.eval(record, before_message) && b.eval(record, before_message),
            Filter::Or(a, b) => a.eval(record, before_message) || b.eval(record, before_message),
        }
    }
}

/// What is known of a record's `Channel` before the record is made
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelIs<'a> {
    /// The record has no channel
    Absent,
    Named(&'a [u8]),
    /// It has one, not known here
    Unknown,
}

impl Filter {
    /// Whether a record of this severity and channel could pass, whatever
    /// its other attributes are: false only when the filter refuses every
    /// such record. This is what lets a logging call be skipped before its
    /// text is made ([`super::core::Logger::wants`]).
    pub fn could_pass(&self, severity: Level, channel: ChannelIs<'_>) -> bool {
        self.known(severity, channel) != Some(false)
    }

    /// `None`: depends on attributes that are not known.
    fn known(&self, severity: Level, channel: ChannelIs<'_>) -> Option<bool> {
        match self {
            Filter::Exists { name, negate } => {
                let has = match name.as_str() {
                    // (a logger's filter does not see the message)
                    "Message" => Some(false),
                    "Severity" | "TimeStamp" | "Host" | "Process" | "ProcessId" => Some(true),
                    "Channel" => match channel {
                        ChannelIs::Absent => Some(false),
                        ChannelIs::Named(_) => Some(true),
                        ChannelIs::Unknown => None,
                    },
                    _ => None,
                };
                has.map(|has| has != *negate)
            }
            Filter::Compare {
                name,
                op,
                operand,
                negate,
            } => {
                let found = match (name.as_str(), operand) {
                    ("Message", _) => Some(false),
                    ("Severity", Operand::Level(b)) => Some(op.test(severity.cmp(b))),
                    ("Channel", Operand::Str(b)) => match channel {
                        ChannelIs::Absent => Some(false),
                        ChannelIs::Named(a) => Some(op.test(a.cmp(b.as_slice()))),
                        ChannelIs::Unknown => None,
                    },
                    _ => None,
                };
                found.map(|found| found != *negate)
            }
            Filter::And(a, b) => match (a.known(severity, channel), b.known(severity, channel)) {
                (Some(false), _) | (_, Some(false)) => Some(false),
                (Some(true), Some(true)) => Some(true),
                _ => None,
            },
            Filter::Or(a, b) => match (a.known(severity, channel), b.known(severity, channel)) {
                (Some(true), _) | (_, Some(true)) => Some(true),
                (Some(false), Some(false)) => Some(false),
                _ => None,
            },
        }
    }
}

const BAD_CAST: &str = "bad lexical cast: source type value could not be interpreted as target";

/// `boost::lexical_cast` to a signed integer: an optional sign and digits
fn cast_signed(text: &[u8], min: i128, max: i128) -> Result<i128, LogError> {
    let (negative, digits) = match text.first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return err(BAD_CAST);
    }
    let mut value: i128 = 0;
    for &d in digits {
        value = value * 10 + (d - b'0') as i128;
        if value > u64::MAX as i128 {
            return err(BAD_CAST);
        }
    }
    let value = if negative { -value } else { value };
    if value < min || value > max {
        return err(BAD_CAST);
    }
    Ok(value)
}

/// `boost::lexical_cast` to an unsigned integer: an optional sign and
/// digits that fit the type; with a minus sign the result is negated
/// modulo 2^bits, as Boost has it (`"-1"` is the largest value).
pub fn cast_unsigned(text: &[u8], bits: u32) -> Result<u64, LogError> {
    let (negative, digits) = match text.first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return err(BAD_CAST);
    }
    let max: u128 = if bits == 64 {
        u64::MAX as u128
    } else {
        (1u128 << bits) - 1
    };
    let mut value: u128 = 0;
    for &d in digits {
        value = value * 10 + (d - b'0') as u128;
        if value > max {
            return err(BAD_CAST);
        }
    }
    let value = if negative {
        (max + 1 - value) & max
    } else {
        value
    };
    Ok(value as u64)
}

fn make_operand(name: &str, kind: Kind, op: &[u8], value: &[u8]) -> Result<Operand, LogError> {
    let unsupported = || {
        err::<Operand>(format!(
            "{} does not support {}",
            name,
            String::from_utf8_lossy(op)
        ))
    };
    Ok(match kind {
        Kind::Str => Operand::Str(value.to_vec()),
        Kind::Level => {
            // operator>> reads one word; lexical_cast wants nothing after it
            let word_end = value
                .iter()
                .position(|c| c.is_ascii_whitespace())
                .unwrap_or(value.len());
            let word = &value[..word_end];
            if word.is_empty() {
                return err(BAD_CAST);
            }
            let text = String::from_utf8_lossy(word);
            let Some(level) = Level::from_name(&text) else {
                return err(format!("not a valid log level: \"{text}\""));
            };
            if word_end != value.len() {
                return err(BAD_CAST);
            }
            Operand::Level(level)
        }
        Kind::Time => match TimeStamp::parse(value) {
            // TODO in the C++: allow optional subseconds
            Some((time, [])) => Operand::Time(time),
            _ => return err("invalid timestamp value"),
        },
        Kind::Hash => {
            let invalid = || err::<Operand>(format!("Invalid value for {name}"));
            if value.len() != 64 {
                return invalid();
            }
            let mut hash = [0u8; 32];
            for (i, pair) in value.chunks(2).enumerate() {
                let digit = |c: u8| (c as char).to_digit(16);
                match (digit(pair[0]), digit(pair[1])) {
                    (Some(hi), Some(lo)) => hash[i] = (hi * 16 + lo) as u8,
                    _ => return invalid(),
                }
            }
            Operand::Hash(hash)
        }
        Kind::Account => {
            // AccountNumber{value}: a name that does not parse is 0
            let account = std::str::from_utf8(value)
                .ok()
                .and_then(|s| AccountNumber::from_exact(s).ok())
                .filter(|a| a.value != 0);
            let Some(account) = account else {
                return err("Invalid account");
            };
            if !matches!(op, b"=" | b"!=") {
                return unsupported();
            }
            Operand::Account(account)
        }
        Kind::Int => Operand::Int(cast_signed(value, i32::MIN as i128, i32::MAX as i128)? as i32),
        Kind::Unsigned => Operand::Unsigned(cast_unsigned(value, 32)? as u32),
        Kind::U64 => Operand::U64(cast_unsigned(value, 64)?),
        // TODO in the C++: interpret units
        Kind::Micros => {
            Operand::Micros(cast_signed(value, i64::MIN as i128, i64::MAX as i128)? as i64)
        }
        Kind::ProcessId => Operand::ProcessId(cast_unsigned(value, 64)?),
        Kind::BlockHeader | Kind::Trace => return unsupported(),
    })
}

/// C++ `filter_parser`. `pos` is where it starts in `text`; after `parse`
/// it is where it stopped (a format's `{?filter:...}` goes on from there).
pub(crate) struct FilterParser<'a> {
    text: &'a [u8],
    pub(crate) pos: usize,
    pub(crate) result: Vec<Filter>,
    states: Vec<u8>,
    not: bool,
}

impl<'a> FilterParser<'a> {
    pub(crate) fn new(text: &'a [u8], pos: usize) -> Self {
        FilterParser {
            text,
            pos,
            result: Vec::new(),
            states: Vec::new(),
            not: false,
        }
    }

    /// The byte at the position, or NUL at the end (the C++ reads one past
    /// the end of its text in a few places; its text is followed by a NUL
    /// or by the rest of a format).
    fn peek(&self) -> u8 {
        self.text.get(self.pos).copied().unwrap_or(0)
    }

    fn at_end(&self) -> bool {
        self.pos >= self.text.len()
    }

    fn rest(&self) -> &'a [u8] {
        &self.text[self.pos.min(self.text.len())..]
    }

    pub(crate) fn parse(&mut self, in_format: bool) -> Result<bool, LogError> {
        loop {
            self.parse_ws();
            if self.peek() == b'(' {
                self.states.push(b'(');
                self.pos += 1;
            } else if self.parse_not() {
                if self.states.last() != Some(&b'!') {
                    self.states.push(b'!');
                } else {
                    self.states.pop();
                }
                self.not = !self.not;
            } else {
                if !self.parse_attribute()? {
                    return Ok(false);
                }
                loop {
                    if self.states.last() == Some(&b'!') {
                        self.states.pop();
                        self.not = !self.not;
                    }
                    self.parse_ws();
                    if self.at_end() || self.peek() != b')' {
                        break;
                    }
                    self.collect_and();
                    self.collect_or();
                    if self.states.last() != Some(&b'(') {
                        return Ok(false);
                    }
                    self.states.pop();
                    self.pos += 1;
                }
                if self.at_end() || (in_format && self.peek() == b':') {
                    self.collect_and();
                    self.collect_or();
                    return Ok(self.states.is_empty());
                } else if self.parse_and() {
                    self.states.push(b'&');
                } else if self.parse_or() {
                    self.collect_and();
                    self.states.push(b'|');
                } else {
                    return Ok(false);
                }
            }
        }
    }

    fn parse_ws(&mut self) {
        while self.peek() == b' ' || self.peek() == b'\t' {
            self.pos += 1;
        }
    }

    fn parse_word(&mut self, word: &[u8], symbol: u8) -> bool {
        let rest = self.rest();
        if rest.len() > word.len()
            && rest.starts_with(word)
            && matches!(rest[word.len()], b' ' | b'\t' | b'(')
        {
            self.pos += word.len();
            true
        } else if rest.first() == Some(&symbol) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn parse_and(&mut self) -> bool {
        self.parse_word(b"and", b'&')
    }

    fn parse_or(&mut self) -> bool {
        self.parse_word(b"or", b'|')
    }

    fn parse_not(&mut self) -> bool {
        self.parse_word(b"not", b'!')
    }

    fn apply_andor(&mut self, is_and: bool) {
        let rhs = Box::new(self.result.pop().expect("an operator has two operands"));
        let lhs = Box::new(self.result.pop().expect("an operator has two operands"));
        self.result.push(if is_and {
            Filter::And(lhs, rhs)
        } else {
            Filter::Or(lhs, rhs)
        });
        self.states.pop();
    }

    // Under a `not` every test is negated where it is made, and `and` and
    // `or` change places (De Morgan).
    fn collect_and(&mut self) {
        while self.states.last() == Some(&b'&') {
            self.apply_andor(!self.not);
        }
    }

    fn collect_or(&mut self) {
        while self.states.last() == Some(&b'|') {
            self.apply_andor(self.not);
        }
    }

    fn parse_attribute_name(&mut self) -> &'a [u8] {
        let start = self.pos;
        while !self.at_end() {
            let c = self.peek();
            if !c.is_ascii_alphanumeric() && c != b'_' && c != b'.' {
                break;
            }
            self.pos += 1;
        }
        &self.text[start.min(self.text.len())..self.pos.min(self.text.len())]
    }

    fn parse_operand(&mut self, out: &mut Vec<u8>) -> bool {
        if self.at_end() {
            return false;
        }
        if self.peek() == b'"' {
            self.pos += 1;
            while !self.at_end() {
                if self.peek() == b'"' {
                    self.pos += 1;
                    return true;
                } else if self.peek() == b'\\' {
                    self.pos += 1;
                    if self.at_end() {
                        return false;
                    }
                }
                out.push(self.peek());
                self.pos += 1;
            }
            return false;
        }
        while !self.at_end() {
            if matches!(
                self.peek(),
                b' ' | b'\t' | b'&' | b'|' | b':' | b'{' | b'}' | b'(' | b')' | b'"'
            ) {
                return true;
            }
            out.push(self.peek());
            self.pos += 1;
        }
        true
    }

    fn parse_operator(&mut self) -> Option<&'a [u8]> {
        let rest = self.rest();
        let len = match rest {
            [b'=', ..] => 1,
            [b'>' | b'<', b'=', ..] => 2,
            [b'>' | b'<', ..] => 1,
            [b'!', b'=', ..] => 2,
            _ => return None,
        };
        self.pos += len;
        Some(&rest[..len])
    }

    fn parse_attribute(&mut self) -> Result<bool, LogError> {
        self.parse_ws();
        let name = self.parse_attribute_name();
        let name = String::from_utf8_lossy(name).into_owned();
        self.parse_ws();
        // An attribute whose value is derived from another (TraceConsole
        // from Trace): the test is whether the record has the other.
        if name == "TraceConsole" {
            self.result.push(Filter::Exists {
                name: "Trace".into(),
                negate: self.not,
            });
            return Ok(true);
        }
        let unknown = || err::<bool>(format!("Unknown attribute {name}"));
        if let Some(op) = self.parse_operator() {
            self.parse_ws();
            let mut arg = Vec::new();
            if !self.parse_operand(&mut arg) {
                return Ok(false);
            }
            let Some((_, kind)) = attribute(&name) else {
                return unknown();
            };
            let operand = make_operand(&name, kind, op, &arg)?;
            self.result.push(Filter::Compare {
                name,
                op: Op::parse(op).expect("parse_operator returns an operator"),
                operand,
                negate: self.not,
            });
            Ok(true)
        } else {
            if attribute(&name).is_none() {
                return unknown();
            }
            self.result.push(Filter::Exists {
                name,
                negate: self.not,
            });
            Ok(true)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record() -> Record {
        Record::empty()
            .with("Message", "hello world")
            .with("Severity", Level::Warning)
            .with("Channel", "p2p")
            .with("PeerId", Value::Int(3))
            .with("TimeStamp", TimeStamp::from_secs(1_764_665_340))
            .with("Service", AccountNumber::from_exact("transact").unwrap())
            .with("ResponseStatus", Value::Unsigned(404))
            .with("BlockId", Value::Hash([0xab; 32].into()))
    }

    fn m(filter: &str) -> bool {
        Filter::parse(filter)
            .unwrap_or_else(|e| panic!("{filter}: {e}"))
            .matches(&record())
    }

    fn e(filter: &str) -> String {
        Filter::parse(filter).unwrap_err().0
    }

    #[test]
    fn comparisons() {
        assert!(m("Severity >= info"));
        assert!(m("Severity >= warning"));
        assert!(!m("Severity > warning"));
        assert!(m("Severity != error"));
        assert!(m("Severity<error"));
        assert!(m("Channel = p2p"));
        assert!(m("Channel=p2p"));
        assert!(m("Channel = \"p2p\""));
        assert!(!m("Channel = \"p2p \""));
        assert!(m("Message = \"hello world\""));
        assert!(m("Message > hello"));
        assert!(m("PeerId = 3"));
        assert!(m("PeerId >= -1"));
        assert!(m("ResponseStatus >= 400"));
        assert!(
            m("ResponseStatus < -1"),
            "lexical_cast<unsigned>(\"-1\") is the largest value"
        );
        // A time has colons, which end an unquoted value: it has to be quoted.
        assert!(m("TimeStamp >= \"2025-12-02T08:49:00Z\""));
        assert!(!m("TimeStamp > \"2025-12-02T08:49:00Z\""));
        assert!(m("Service = transact"));
        assert!(m("Service != accounts"));
        assert!(m(&format!("BlockId = {}", "AB".repeat(32))));
        assert!(m(&format!("BlockId = {}", "ab".repeat(32))));
    }

    #[test]
    fn presence_and_absence() {
        assert!(m("Channel"));
        assert!(!m("RemoteEndpoint"));
        assert!(m("not RemoteEndpoint"));
        assert!(m("!RemoteEndpoint"));
        // A comparison with a missing attribute is false, whatever the operator.
        assert!(!m("RemoteEndpoint = x"));
        assert!(!m("RemoteEndpoint != x"));
        assert!(m("not RemoteEndpoint = x"));
        assert!(!m("TraceConsole"));
        assert!(m("not TraceConsole"));
        let trace = psibase::TransactionTrace {
            action_traces: vec![],
            error: None,
            cause: None,
        };
        let with_trace = record().with("Trace", Value::Trace(std::sync::Arc::new(trace)));
        assert!(Filter::parse("TraceConsole").unwrap().matches(&with_trace));
    }

    #[test]
    fn logic() {
        assert!(m("Severity >= info and Channel = p2p"));
        assert!(m("Severity >= info & Channel = p2p"));
        assert!(!m("Severity >= error and Channel = p2p"));
        assert!(m("Severity >= error or Channel = p2p"));
        assert!(m("Severity >= error | Channel = p2p"));
        // and binds tighter than or
        assert!(m("Channel = p2p or Channel = x and Severity = debug"));
        assert!(!m("(Channel = p2p or Channel = x) and Severity = debug"));
        assert!(m("not (Channel = x or Severity = debug)"));
        assert!(!m("not (Channel = p2p or Severity = debug)"));
        assert!(m("not (Channel = p2p and Severity = debug)"));
        assert!(!m("not (Channel = p2p and Severity = warning)"));
        assert!(m("not not Channel = p2p"));
        assert!(
            m("not Channel = x and Channel = p2p"),
            "not applies to one test"
        );
        assert!(m("not(Channel = x)"));
        assert!(m("(Severity >= info)and(Channel = p2p)"));
        assert!(m("  Severity\t>=   info  "));
    }

    #[test]
    fn refused() {
        assert_eq!(e(""), "Unknown attribute ");
        assert_eq!(e("Severity >="), "Invalid filter");
        assert_eq!(e("Severity >= info and"), "Invalid filter");
        assert_eq!(e("Severity >= info and "), "Unknown attribute ");
        assert_eq!(e("Severity >= info &"), "Unknown attribute ");
        assert_eq!(e("Severity >= info Channel"), "Invalid filter");
        assert_eq!(e("Severity >= info && Channel"), "Unknown attribute ");
        assert_eq!(e("(Severity >= info"), "Invalid filter");
        assert_eq!(e("Severity >= info)"), "Invalid filter");
        assert_eq!(e("Nothing = 1"), "Unknown attribute Nothing");
        assert_eq!(e("Nothing"), "Unknown attribute Nothing");
        assert_eq!(e("Json"), "Unknown attribute Json");
        assert_eq!(e("Severity >= loud"), "not a valid log level: \"loud\"");
        assert_eq!(e("Severity >= \"info x\""), BAD_CAST);
        assert_eq!(e("Severity >= \"\""), BAD_CAST);
        assert_eq!(e("TimeStamp > yesterday"), "invalid timestamp value");
        assert_eq!(
            e("TimeStamp > \"2025-12-02T08:49:00.5Z\""),
            "invalid timestamp value"
        );
        assert_eq!(
            e("TimeStamp > 2025-12-02T08:49:00Z"),
            "invalid timestamp value"
        );
        assert_eq!(e("BlockId = 00"), "Invalid value for BlockId");
        assert_eq!(e("Service < transact"), "Service does not support <");
        assert_eq!(e("Service = UPPER"), "Invalid account");
        assert_eq!(e("BlockHeader = 1"), "BlockHeader does not support =");
        assert_eq!(e("Trace = 1"), "Trace does not support =");
        assert_eq!(e("PeerId = x"), BAD_CAST);
        assert_eq!(e("PeerId = 99999999999"), BAD_CAST);
        assert_eq!(e("ResponseStatus = 4294967296"), BAD_CAST);
        assert_eq!(e("Message = \"unterminated"), "Invalid filter");
        assert_eq!(e("notSeverity"), "Unknown attribute notSeverity");
        assert_eq!(e("TraceConsole = x"), "Invalid filter");
    }
}
