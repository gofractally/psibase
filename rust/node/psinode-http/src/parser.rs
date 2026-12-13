//! Reading one HTTP/1.x request from a connection, with the limits of the
//! C++ server.
//!
//! The C++ reads with `boost::beast::http::request_parser<vector_body>`
//! (`http_session.hpp:101-113`): `body_limit` is the configured
//! `max_request_size`; the header limit is Beast's default. A request the
//! parser refuses is not answered: the session logs `read: <reason>` and
//! closes the connection (`http_session_base.cpp:105-109`). So every
//! failure here is "close"; [`ParseError`] says why, for the log.
//!
//! What is refused (each a Beast error, by its name there):
//!
//! * a head larger than [`HEADER_LIMIT`] (`header_limit`);
//! * a `Content-Length` larger than the body limit, or a chunked body that
//!   grows past it (`body_limit`);
//! * a start line or header field that is not HTTP (`bad_method`,
//!   `bad_target`, `bad_version`, `bad_field`, `bad_value`,
//!   `bad_line_ending`);
//! * an HTTP version other than 1.0 and 1.1 (`bad_version`);
//! * two `Content-Length` fields, or one that is not a number
//!   (`bad_content_length`); `Content-Length` together with
//!   `Transfer-Encoding: chunked` (`bad_transfer_encoding` /
//!   `bad_content_length`);
//! * a chunk size that is not hexadecimal, or a chunk not ended by CRLF
//!   (`bad_chunk`);
//! * the end of the stream inside a request (`partial_message`).
//!
//! Bytes after a request stay in the buffer: they are the next request of
//! a pipelining client. A connection holds a [`Reader`]; what it buffers is
//! bounded: a head up to the header limit, then a body up to the body
//! limit (declared, or counted chunk by chunk).

use crate::message::{Field, Fields, Request};

/// Beast's `basic_parser` default `header_limit`: the request line and the
/// header fields with their line ends may not exceed this many bytes.
pub const HEADER_LIMIT: usize = 8192;

/// More header fields than this are refused. Beast has no such limit of its
/// own (the byte limit bounds it at about 2,000 fields of the shortest
/// possible form); httparse needs a bound.
pub const MAX_FIELDS: usize = 2048;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    HeaderLimit,
    BodyLimit,
    BadHead(&'static str),
    BadVersion,
    BadContentLength,
    BadTransferEncoding,
    BadChunk,
    /// The stream ended inside a request.
    PartialMessage,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ParseError::HeaderLimit => f.write_str("header limit exceeded"),
            ParseError::BodyLimit => f.write_str("body limit exceeded"),
            ParseError::BadHead(what) => write!(f, "bad {what}"),
            ParseError::BadVersion => f.write_str("bad version"),
            ParseError::BadContentLength => f.write_str("bad Content-Length"),
            ParseError::BadTransferEncoding => f.write_str("bad Transfer-Encoding"),
            ParseError::BadChunk => f.write_str("bad chunk"),
            ParseError::PartialMessage => f.write_str("partial message"),
        }
    }
}

/// What the bytes read so far amount to.
#[derive(Debug, PartialEq, Eq)]
pub enum Parsed {
    /// A whole request, and how many bytes of the buffer it took.
    Request(Box<Request>, usize),
    /// Not all of a request yet.
    NeedMore,
}

enum Framing {
    None,
    Length(usize),
    Chunked,
}

struct Head {
    request: Request,
    len: usize,
    framing: Framing,
}

fn is_tchar(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b)
}

/// The request line as Beast's `basic_parser` reads it
/// (`parse_method`, `parse_target`, `parse_version`): a method of token
/// characters, one space, a target of any bytes from `!` up except DEL
/// (bytes above 0x7F included), one space, `HTTP/d.d`, CRLF. Nothing may
/// come before it, not even an empty line.
fn parse_request_line(line: &[u8]) -> Result<(String, Vec<u8>, u8), ParseError> {
    let method_end = line
        .iter()
        .position(|b| !is_tchar(*b))
        .unwrap_or(line.len());
    if method_end == 0 || line.get(method_end) != Some(&b' ') {
        return Err(ParseError::BadHead("method"));
    }
    let rest = &line[method_end + 1..];
    let target_end = rest
        .iter()
        .position(|b| !(*b > 0x20 && *b != 0x7f))
        .unwrap_or(rest.len());
    if target_end == 0 || rest.get(target_end) != Some(&b' ') {
        return Err(ParseError::BadHead("target"));
    }
    let version = &rest[target_end + 1..];
    let version = match version {
        [b'H', b'T', b'T', b'P', b'/', major, b'.', minor]
            if major.is_ascii_digit() && minor.is_ascii_digit() =>
        {
            (major - b'0') * 10 + (minor - b'0')
        }
        _ => return Err(ParseError::BadVersion),
    };
    if version != 10 && version != 11 {
        return Err(ParseError::BadVersion);
    }
    Ok((
        String::from_utf8_lossy(&line[..method_end]).into_owned(),
        rest[..target_end].to_vec(),
        version,
    ))
}

/// The header fields in `block` (everything after the request line, the
/// empty line included), with room for `capacity` fields.
fn parse_fields(block: &[u8], capacity: usize) -> Result<Option<Fields>, httparse::Error> {
    let mut fields = vec![httparse::EMPTY_HEADER; capacity];
    Ok(match httparse::parse_headers(block, &mut fields)? {
        httparse::Status::Partial => None,
        httparse::Status::Complete((_, parsed)) => {
            let mut headers = Fields::default();
            for field in parsed {
                headers.0.push(Field {
                    name: field.name.to_string(),
                    // Beast trims optional whitespace around a value.
                    value: field.value.trim_ascii().to_vec(),
                });
            }
            Some(headers)
        }
    })
}

/// Beast accepts obsolete line folding (a field value continued on a line
/// that starts with a space or a tab) and gives the value with each fold
/// as one space. httparse refuses folds, so they are taken out first.
fn unfold(block: &[u8]) -> std::borrow::Cow<'_, [u8]> {
    let folded = |i: usize| {
        block[i..].starts_with(b"\r\n") && matches!(block.get(i + 2), Some(b' ' | b'\t'))
    };
    if !(0..block.len()).any(folded) {
        return std::borrow::Cow::Borrowed(block);
    }
    let mut out = Vec::with_capacity(block.len());
    let mut i = 0;
    while i < block.len() {
        if folded(i) {
            i += 2;
            while matches!(block.get(i), Some(b' ' | b'\t')) {
                i += 1;
            }
            // Whitespace before the fold goes too.
            while matches!(out.last(), Some(b' ' | b'\t')) {
                out.pop();
            }
            out.push(b' ');
        } else {
            out.push(block[i]);
            i += 1;
        }
    }
    std::borrow::Cow::Owned(out)
}

fn parse_head(buf: &[u8], body_limit: u64) -> Result<Option<Head>, ParseError> {
    // Beast: the head must end within the limit; a head that has not ended
    // after that many bytes is refused without waiting for more.
    let window = &buf[..buf.len().min(HEADER_LIMIT)];
    let incomplete = || {
        if buf.len() >= HEADER_LIMIT {
            Err(ParseError::HeaderLimit)
        } else {
            Ok(None)
        }
    };
    let Some(line_end) = window.windows(2).position(|w| w == b"\r\n") else {
        // What is there of the request line must already be one.
        if window.contains(&b'\n') {
            return Err(ParseError::BadHead("line ending"));
        }
        return incomplete();
    };
    let (method, target, version) = parse_request_line(&window[..line_end])?;
    let block = &window[line_end + 2..];
    let Some(head_end) = (if block.starts_with(b"\r\n") {
        Some(2)
    } else {
        block
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .map(|p| p + 4)
    }) else {
        return incomplete();
    };
    let len = line_end + 2 + head_end;
    let block = unfold(&block[..head_end]);
    let fields = match parse_fields(&block, 64) {
        Err(httparse::Error::TooManyHeaders) => parse_fields(&block, MAX_FIELDS),
        other => other,
    };
    let headers = match fields {
        Ok(Some(headers)) => headers,
        Ok(None) => return Err(ParseError::BadHead("field")),
        Err(e) => {
            return Err(match e {
                httparse::Error::HeaderName => ParseError::BadHead("field"),
                httparse::Error::HeaderValue => ParseError::BadHead("value"),
                httparse::Error::NewLine => ParseError::BadHead("line ending"),
                httparse::Error::TooManyHeaders => ParseError::HeaderLimit,
                _ => ParseError::BadHead("field"),
            })
        }
    };
    // Beast takes a Content-Length that is repeated, as fields or as a
    // list in one field, when every value is the same number.
    let mut content_length: Option<u64> = None;
    for field in headers
        .0
        .iter()
        .filter(|f| f.name.eq_ignore_ascii_case("content-length"))
    {
        for item in field.value.split(|b| *b == b',') {
            let text =
                std::str::from_utf8(item.trim_ascii()).map_err(|_| ParseError::BadContentLength)?;
            if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
                return Err(ParseError::BadContentLength);
            }
            let value: u64 = text.parse().map_err(|_| ParseError::BadContentLength)?;
            if content_length.is_some_and(|seen| seen != value) {
                return Err(ParseError::BadContentLength);
            }
            content_length = Some(value);
        }
    }
    // Beast: chunked applies when it is the last transfer coding.
    let chunked = headers
        .0
        .iter()
        .rfind(|f| f.name.eq_ignore_ascii_case("transfer-encoding"))
        .is_some_and(|f| {
            f.value
                .rsplit(|b| *b == b',')
                .next()
                .is_some_and(|t| t.trim_ascii().eq_ignore_ascii_case(b"chunked"))
        });
    let framing = match (content_length, chunked) {
        (Some(_), true) => return Err(ParseError::BadTransferEncoding),
        (Some(n), false) => {
            if n > body_limit {
                return Err(ParseError::BodyLimit);
            }
            if n == 0 {
                Framing::None
            } else {
                Framing::Length(n as usize)
            }
        }
        (None, true) => Framing::Chunked,
        (None, false) => Framing::None,
    };
    Ok(Some(Head {
        request: Request {
            method,
            target,
            version,
            headers,
            body: Vec::new(),
        },
        len,
        framing,
    }))
}

/// Reads requests from the bytes of a connection as they arrive. The work
/// is linear in the bytes: a body is taken once it is there, a chunked body
/// chunk by chunk.
pub struct Reader {
    body_limit: u64,
    /// What has been read and not yet taken; `pos` is the front.
    buf: Vec<u8>,
    pos: usize,
    state: State,
}

enum State {
    Head,
    Length(Box<Request>, usize),
    /// A chunk header line is next.
    ChunkSize(Box<Request>),
    /// The chunk's bytes and its CRLF are next.
    ChunkData(Box<Request>, usize),
    /// Trailer fields, then an empty line; the bytes of them so far.
    Trailers(Box<Request>, usize),
}

impl Reader {
    pub fn new(body_limit: u64) -> Reader {
        Reader {
            body_limit,
            buf: Vec::new(),
            pos: 0,
            state: State::Head,
        }
    }

    /// Where the connection's bytes go. Call [`Reader::next_request`] after
    /// appending.
    pub fn buffer(&mut self) -> &mut Vec<u8> {
        if self.pos > 0 && (self.pos == self.buf.len() || self.pos >= 65536) {
            self.buf.drain(..self.pos);
            self.pos = 0;
        }
        &mut self.buf
    }

    /// Plan T32: the buffer goes back to its thread's pool while the
    /// connection has nothing in it (an idle connection keeps no buffer).
    /// `None` if bytes are waiting or there is no buffer.
    pub fn release_buffer(&mut self) -> Option<Vec<u8>> {
        if self.pos == self.buf.len() && self.buf.capacity() > 0 {
            self.pos = 0;
            self.buf.clear();
            Some(std::mem::take(&mut self.buf))
        } else {
            None
        }
    }
    /// Gives the reader a buffer to read into, if it has none.
    pub fn install_buffer(&mut self, buffer: Vec<u8>) {
        if self.buf.capacity() == 0 {
            debug_assert!(buffer.is_empty());
            self.buf = buffer;
            self.pos = 0;
        }
    }
    pub fn buffer_capacity(&self) -> usize {
        self.buf.capacity()
    }

    /// Whether nothing of a request has been read.
    pub fn is_idle(&self) -> bool {
        matches!(self.state, State::Head) && self.pos == self.buf.len()
    }

    /// What was read beyond the last request taken (for a connection that
    /// stops being HTTP).
    pub fn into_rest(mut self) -> Vec<u8> {
        self.buf.drain(..self.pos);
        self.buf
    }

    /// How many bytes wait for a request to be complete.
    pub fn buffered(&self) -> usize {
        self.buf.len() - self.pos
    }

    fn rest(&self) -> &[u8] {
        &self.buf[self.pos..]
    }

    /// The next request, if all of it is there.
    pub fn next_request(&mut self) -> Result<Option<Request>, ParseError> {
        loop {
            match std::mem::replace(&mut self.state, State::Head) {
                State::Head => {
                    let Some(head) = parse_head(self.rest(), self.body_limit)? else {
                        return Ok(None);
                    };
                    self.pos += head.len;
                    match head.framing {
                        Framing::None => return Ok(Some(head.request)),
                        Framing::Length(n) => self.state = State::Length(Box::new(head.request), n),
                        Framing::Chunked => self.state = State::ChunkSize(Box::new(head.request)),
                    }
                }
                State::Length(mut request, n) => {
                    if self.rest().len() < n {
                        self.state = State::Length(request, n);
                        return Ok(None);
                    }
                    request.body = self.rest()[..n].to_vec();
                    self.pos += n;
                    return Ok(Some(*request));
                }
                State::ChunkSize(request) => {
                    let rest = self.rest();
                    let Some(line_end) = rest.windows(2).position(|w| w == b"\r\n") else {
                        // A chunk header line is short; one that goes on is
                        // not one.
                        if rest.len() > 4096 {
                            return Err(ParseError::BadChunk);
                        }
                        self.state = State::ChunkSize(request);
                        return Ok(None);
                    };
                    let size_text = rest[..line_end].split(|b| *b == b';').next().unwrap_or(&[]);
                    if size_text.is_empty() {
                        return Err(ParseError::BadChunk);
                    }
                    // Any number of hexadecimal digits whose value fits 64
                    // bits.
                    let mut size: u64 = 0;
                    for digit in size_text {
                        let value = (*digit as char).to_digit(16).ok_or(ParseError::BadChunk)?;
                        size = size
                            .checked_mul(16)
                            .and_then(|s| s.checked_add(u64::from(value)))
                            .ok_or(ParseError::BadChunk)?;
                    }
                    self.pos += line_end + 2;
                    if size == 0 {
                        self.state = State::Trailers(request, 0);
                    } else {
                        if request.body.len() as u64 + size > self.body_limit {
                            return Err(ParseError::BodyLimit);
                        }
                        self.state = State::ChunkData(request, size as usize);
                    }
                }
                State::ChunkData(mut request, size) => {
                    let rest = self.rest();
                    if rest.len() < size + 2 {
                        self.state = State::ChunkData(request, size);
                        return Ok(None);
                    }
                    if &rest[size..size + 2] != b"\r\n" {
                        return Err(ParseError::BadChunk);
                    }
                    request.body.extend_from_slice(&rest[..size]);
                    self.pos += size + 2;
                    self.state = State::ChunkSize(request);
                }
                State::Trailers(request, seen) => {
                    let rest = self.rest();
                    let Some(end) = rest.windows(2).position(|w| w == b"\r\n") else {
                        if seen + rest.len() > HEADER_LIMIT {
                            return Err(ParseError::BadChunk);
                        }
                        self.state = State::Trailers(request, seen);
                        return Ok(None);
                    };
                    self.pos += end + 2;
                    if end == 0 {
                        return Ok(Some(*request));
                    }
                    if seen + end + 2 > HEADER_LIMIT {
                        return Err(ParseError::BadChunk);
                    }
                    self.state = State::Trailers(request, seen + end + 2);
                }
            }
        }
    }
}

/// Tries to take one request from the front of `buf` (all of it at once;
/// a connection uses a [`Reader`]).
pub fn parse(buf: &[u8], body_limit: u64) -> Result<Parsed, ParseError> {
    let mut reader = Reader::new(body_limit);
    reader.buffer().extend_from_slice(buf);
    Ok(match reader.next_request()? {
        Some(request) => Parsed::Request(Box::new(request), reader.pos),
        None => Parsed::NeedMore,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(bytes: &[u8]) -> (Request, usize) {
        match parse(bytes, 1024).expect("parses") {
            Parsed::Request(r, n) => (*r, n),
            Parsed::NeedMore => panic!("need more"),
        }
    }

    #[test]
    fn a_get() {
        let (r, n) = ok(b"GET /a?b=c HTTP/1.1\r\nHost: x.y\r\nX-A:  v \r\n\r\nrest");
        assert_eq!(r.method, "GET");
        assert_eq!(r.target, b"/a?b=c");
        assert_eq!(r.version, 11);
        assert_eq!(r.headers.text("host"), "x.y");
        assert_eq!(r.headers.text("x-a"), "v");
        assert!(r.keep_alive());
        assert_eq!(n, 44);
    }

    #[test]
    fn keep_alive_by_version() {
        assert!(!ok(b"GET / HTTP/1.0\r\n\r\n").0.keep_alive());
        assert!(ok(b"GET / HTTP/1.0\r\nConnection: Keep-Alive\r\n\r\n")
            .0
            .keep_alive());
        assert!(!ok(b"GET / HTTP/1.1\r\nConnection: foo, Close\r\n\r\n")
            .0
            .keep_alive());
    }

    #[test]
    fn a_body_by_length() {
        let (r, n) = ok(b"POST / HTTP/1.1\r\nContent-Length: 3\r\n\r\nabcGET");
        assert_eq!(r.body, b"abc");
        assert_eq!(n, 41);
        assert_eq!(
            parse(b"POST / HTTP/1.1\r\nContent-Length: 3\r\n\r\nab", 1024),
            Ok(Parsed::NeedMore)
        );
    }

    #[test]
    fn a_chunked_body() {
        let (r, _) = ok(b"POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2;x=y\r\nde\r\n0\r\nT: v\r\n\r\n");
        assert_eq!(r.body, b"abcde");
        for bad in [
            &b"POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\n"[..],
            b"POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabcXX",
            b"POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n\r\n",
            b"POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n11111111111111111\r\n",
            b"POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n3 \r\nabc\r\n0\r\n\r\n",
        ] {
            assert_eq!(
                parse(bad, 1024),
                Err(ParseError::BadChunk),
                "{:?}",
                String::from_utf8_lossy(bad)
            );
        }
    }

    #[test]
    fn limits() {
        assert_eq!(
            parse(b"POST / HTTP/1.1\r\nContent-Length: 1025\r\n\r\n", 1024),
            Err(ParseError::BodyLimit)
        );
        assert!(matches!(
            parse(b"POST / HTTP/1.1\r\nContent-Length: 1024\r\n\r\n", 1024),
            Ok(Parsed::NeedMore)
        ));
        assert_eq!(
            parse(
                b"POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n401\r\n",
                1024
            ),
            Err(ParseError::BodyLimit)
        );
        let mut big = b"GET / HTTP/1.1\r\nX: ".to_vec();
        big.resize(HEADER_LIMIT, b'a');
        assert_eq!(parse(&big, 1024), Err(ParseError::HeaderLimit));
        big.truncate(HEADER_LIMIT - 5);
        assert_eq!(parse(&big, 1024), Ok(Parsed::NeedMore));
        big.extend_from_slice(b"\r\n\r\n");
        assert!(matches!(parse(&big, 1024), Ok(Parsed::Request(..))));
    }

    #[test]
    fn refused() {
        for bad in [
            &b"GET / HTTP/2.0\r\n\r\n"[..],
            b"GET  / HTTP/1.1\r\n\r\n",
            b"G(T / HTTP/1.1\r\n\r\n",
            b"GET / HTTP/1.1\nHost: x\n\n",
            b"GET / HTTP/1.1\r\nBad Name: x\r\n\r\n",
            b"POST / HTTP/1.1\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\na",
            b"\r\nGET / HTTP/1.1\r\n\r\n",
            b"GET /a\x7fb HTTP/1.1\r\n\r\n",
            b"GET / HTTP/1.1 \r\n\r\n",
            b"POST / HTTP/1.1\r\nContent-Length: -1\r\n\r\n",
            b"POST / HTTP/1.1\r\nContent-Length: 1x\r\n\r\n",
            b"POST / HTTP/1.1\r\nContent-Length: 1\r\nTransfer-Encoding: chunked\r\n\r\n",
            b"\x00\x01\x02\x03\r\n\r\n",
        ] {
            assert!(
                parse(bad, 1024).is_err(),
                "{:?}",
                String::from_utf8_lossy(bad)
            );
        }
    }

    #[test]
    fn what_beast_takes_and_a_stricter_parser_would_not() {
        let (r, _) = ok(b"GET /a\xffb HTTP/1.1\r\nX-A: a\r\n\t b \r\n  c\r\nX-B: \xfc\r\n\r\n");
        assert_eq!(r.target, b"/a\xffb");
        assert_eq!(r.headers.get("x-a"), Some(&b"a b c"[..]));
        assert_eq!(r.headers.get("x-b"), Some(&b"\xfc"[..]));
        let (r, n) = ok(b"POST / HTTP/1.1\r\nContent-Length: 2\r\nContent-Length: 2, 2\r\n\r\nabX");
        assert_eq!((r.body.as_slice(), n), (&b"ab"[..], 62));
        let (r, _) = ok(b"POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n00000000000000003\r\nabc\r\n0\r\n\r\n");
        assert_eq!(r.body, b"abc");
        let (r, _) = ok(b"M-SEARCH * HTTP/1.0\r\n\r\n");
        assert_eq!(
            (r.method.as_str(), r.target.as_slice(), r.version),
            ("M-SEARCH", &b"*"[..], 10)
        );
    }

    #[test]
    fn many_fields() {
        let mut text = b"GET / HTTP/1.1\r\n".to_vec();
        for i in 0..300 {
            text.extend_from_slice(format!("h{i}: v\r\n").as_bytes());
        }
        text.extend_from_slice(b"\r\n");
        let (r, _) = ok(&text);
        assert_eq!(r.headers.0.len(), 300);
    }

    #[test]
    fn websocket_upgrade() {
        let (r, _) = ok(b"GET /ws HTTP/1.1\r\nHost: a\r\nConnection: keep-alive, Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Key: x\r\n\r\n");
        assert!(r.is_upgrade());
        let (r, _) = ok(
            b"GET /ws HTTP/1.1\r\nHost: a\r\nUpgrade: websocket\r\nSec-WebSocket-Key: x\r\n\r\n",
        );
        assert!(!r.is_upgrade());
    }
}
