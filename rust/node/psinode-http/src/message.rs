//! A request as it was read and a response as it is written: what crosses
//! from the I/O thread to the execution thread and back. Plain data, `Send`.
//!
//! The rules are those of the Beast types the C++ uses
//! (`http::request<vector_body>`, `http::response<vector_body>`): header
//! names compare without case, `set` replaces every field of that name,
//! `insert` adds one, a response's `Content-Length` is always the size of
//! its body, and `keep_alive` is written the way `message::keep_alive(bool)`
//! writes it for the request's HTTP version.

use psibase::SocketEndpoint;

/// A header field. The value is bytes: a field value may hold any byte
/// above 0x7F.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub name: String,
    pub value: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fields(pub Vec<Field>);

impl Fields {
    pub fn get(&self, name: &str) -> Option<&[u8]> {
        self.0
            .iter()
            .find(|f| f.name.eq_ignore_ascii_case(name))
            .map(|f| f.value.as_slice())
    }
    /// The field as text; empty if it is absent (Beast `req[field]`) or not
    /// UTF-8.
    pub fn text(&self, name: &str) -> &str {
        self.get(name)
            .and_then(|v| std::str::from_utf8(v).ok())
            .unwrap_or("")
    }
    pub fn contains(&self, name: &str) -> bool {
        self.get(name).is_some()
    }
    /// Beast `fields::set`: replaces every field of this name.
    pub fn set(&mut self, name: &str, value: impl Into<Vec<u8>>) {
        self.0.retain(|f| !f.name.eq_ignore_ascii_case(name));
        self.0.push(Field {
            name: name.to_string(),
            value: value.into(),
        });
    }
    /// Beast `fields::insert`: one more field of this name.
    pub fn insert(&mut self, name: &str, value: impl Into<Vec<u8>>) {
        self.0.push(Field {
            name: name.to_string(),
            value: value.into(),
        });
    }
    pub fn erase(&mut self, name: &str) {
        self.0.retain(|f| !f.name.eq_ignore_ascii_case(name));
    }
    /// Whether a comma-separated field has `token` (Beast `token_list`).
    pub fn has_token(&self, name: &str, token: &str) -> bool {
        self.0
            .iter()
            .filter(|f| f.name.eq_ignore_ascii_case(name))
            .any(|f| {
                f.value
                    .split(|b| *b == b',')
                    .any(|t| t.trim_ascii().eq_ignore_ascii_case(token.as_bytes()))
            })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub method: String,
    pub target: Vec<u8>,
    /// 10 or 11.
    pub version: u8,
    pub headers: Fields,
    pub body: Vec<u8>,
}

impl Request {
    /// Beast `message::keep_alive()`.
    pub fn keep_alive(&self) -> bool {
        if self.version >= 11 {
            !self.headers.has_token("connection", "close")
        } else {
            self.headers.has_token("connection", "keep-alive")
        }
    }
    /// Beast `websocket::is_upgrade`.
    pub fn is_upgrade(&self) -> bool {
        self.version >= 11
            && self.method == "GET"
            && self.headers.has_token("connection", "upgrade")
            && self.headers.has_token("upgrade", "websocket")
            && self.headers.contains("sec-websocket-key")
    }
}

/// The usage record something is charged to (`psinode_native::usage_meter`).
/// It travels with a request or a reply and is no part of either: two
/// values compare equal whatever they hold.
#[derive(Clone, Default)]
pub struct Charged(pub Option<psinode_native::usage_meter::UsageHandle>);

impl PartialEq for Charged {
    fn eq(&self, _: &Charged) -> bool {
        true
    }
}
impl Eq for Charged {}
impl std::fmt::Debug for Charged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.0 {
            Some(record) => write!(f, "Charged({})", record.identity),
            None => f.write_str("Charged(nobody)"),
        }
    }
}

/// Who a connection is from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Peer {
    pub endpoint: Option<SocketEndpoint>,
    pub secure: bool,
    /// Whom the request in hand is charged to while nothing says it is an
    /// account's: the connection's record (C++ `http_session_base::usage`).
    pub usage: Charged,
}

/// `length` bytes of a file from `offset`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilePart {
    pub path: std::path::PathBuf,
    pub offset: u64,
    pub length: u64,
}

impl FilePart {
    /// The bytes of one write.
    pub const PIECE: usize = 64 * 1024;

    pub fn open(&self) -> std::io::Result<std::fs::File> {
        std::fs::File::open(&self.path)
    }

    /// The piece at `done` bytes into the part. An error if the file has
    /// become shorter than the reply said.
    pub fn piece(&self, file: &std::fs::File, done: u64) -> std::io::Result<Vec<u8>> {
        use std::os::unix::fs::FileExt;
        let want = (self.length - done).min(Self::PIECE as u64) as usize;
        let mut piece = vec![0u8; want];
        file.read_exact_at(&mut piece, self.offset + done)?;
        Ok(piece)
    }
}

/// A body that is parts of files, one after the other, `length` bytes in
/// all: read a piece at a time as the client takes it, never whole, and a
/// file opened when its part's turn comes (a reply of a thousand parts
/// holds one file open, not a thousand).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileBody {
    pub parts: Vec<FilePart>,
    pub length: u64,
}

impl FileBody {
    /// The most parts of one reply.
    pub const MAX_PARTS: usize = 1024;

    /// None if the lengths do not add up to a number.
    pub fn new(parts: Vec<FilePart>) -> Option<FileBody> {
        let length = parts
            .iter()
            .try_fold(0u64, |sum, part| sum.checked_add(part.length))?;
        Some(FileBody { parts, length })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    /// The request's version.
    pub version: u8,
    pub headers: Fields,
    pub body: Vec<u8>,
    /// The body is sent from rows of the state, after the head, and
    /// `body` is empty (`rows.rs`).
    pub rows: Option<crate::rows::RowsBody>,
    /// The body is sent from files of the node's file store, after the
    /// head, and `body` is empty (`HttpFilesReply`).
    pub file: Option<Box<FileBody>>,
    /// Whether the connection goes on after this response.
    pub keep_alive: bool,
    /// Whom the bytes of this reply are charged to, if not the connection
    /// (C++ `reply_usage`: the request's identity when it was answered).
    pub usage: Charged,
}

impl Response {
    pub fn new(status: u16, version: u8) -> Response {
        Response {
            status,
            version,
            headers: Fields::default(),
            body: Vec::new(),
            rows: None,
            file: None,
            keep_alive: true,
            usage: Charged::default(),
        }
    }

    /// Beast `message::keep_alive(bool)` for a response.
    pub fn set_keep_alive(&mut self, keep_alive: bool) {
        self.keep_alive = keep_alive;
        // Beast edits the tokens of an existing Connection field; a reply
        // has none but "close" and "keep-alive" unless a service set one.
        let others: Vec<Vec<u8>> = self
            .headers
            .0
            .iter()
            .filter(|f| f.name.eq_ignore_ascii_case("connection"))
            .flat_map(|f| f.value.split(|b| *b == b','))
            .map(|t| t.trim_ascii().to_vec())
            .filter(|t| {
                !t.is_empty()
                    && !t.eq_ignore_ascii_case(b"close")
                    && !t.eq_ignore_ascii_case(b"keep-alive")
            })
            .collect();
        let mut tokens = others;
        if self.version >= 11 {
            if !keep_alive {
                tokens.push(b"close".to_vec());
            }
        } else if keep_alive {
            tokens.push(b"keep-alive".to_vec());
        }
        if tokens.is_empty() {
            self.headers.erase("connection");
        } else {
            self.headers.set("Connection", tokens.join(&b", "[..]));
        }
    }

    /// The status line and the fields, without the empty line: a `101`.
    pub fn serialize_head_only(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(256);
        self.write_head(&mut out);
        out
    }

    /// The bytes on the wire. `Content-Length` is the size of the body
    /// (Beast `prepare_payload`), whatever a service said. For a body
    /// that is sent from rows: the head, with the length of what follows.
    pub fn serialize(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(256 + self.body.len());
        self.write_head(&mut out);
        out.extend_from_slice(format!("Content-Length: {}\r\n\r\n", self.body_len()).as_bytes());
        out.extend_from_slice(&self.body);
        out
    }

    /// The bytes of the body as the client is told.
    pub fn body_len(&self) -> u64 {
        match (&self.rows, &self.file) {
            (Some(rows), _) => rows.length,
            (None, Some(file)) => file.length,
            (None, None) => self.body.len() as u64,
        }
    }

    fn write_head(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(
            format!(
                "HTTP/1.{} {} {}\r\n",
                if self.version >= 11 { 1 } else { 0 },
                self.status,
                reason(self.status)
            )
            .as_bytes(),
        );
        for field in &self.headers.0 {
            if field.name.eq_ignore_ascii_case("content-length")
                || field.name.eq_ignore_ascii_case("transfer-encoding")
            {
                continue;
            }
            out.extend_from_slice(field.name.as_bytes());
            out.extend_from_slice(b": ");
            // A value cannot hold a line end (the service's reply is not
            // trusted with the framing).
            out.extend(field.value.iter().filter(|b| **b != b'\r' && **b != b'\n'));
            out.extend_from_slice(b"\r\n");
        }
    }
}

/// Beast `http::obsolete_reason`.
pub fn reason(status: u16) -> &'static str {
    match status {
        100 => "Continue",
        101 => "Switching Protocols",
        102 => "Processing",
        103 => "Early Hints",
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        203 => "Non-Authoritative Information",
        204 => "No Content",
        205 => "Reset Content",
        206 => "Partial Content",
        207 => "Multi-Status",
        208 => "Already Reported",
        226 => "IM Used",
        300 => "Multiple Choices",
        301 => "Moved Permanently",
        302 => "Found",
        303 => "See Other",
        304 => "Not Modified",
        305 => "Use Proxy",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        400 => "Bad Request",
        401 => "Unauthorized",
        402 => "Payment Required",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        406 => "Not Acceptable",
        407 => "Proxy Authentication Required",
        408 => "Request Timeout",
        409 => "Conflict",
        410 => "Gone",
        411 => "Length Required",
        412 => "Precondition Failed",
        413 => "Payload Too Large",
        414 => "URI Too Long",
        415 => "Unsupported Media Type",
        416 => "Range Not Satisfiable",
        417 => "Expectation Failed",
        421 => "Misdirected Request",
        422 => "Unprocessable Entity",
        423 => "Locked",
        424 => "Failed Dependency",
        425 => "Too Early",
        426 => "Upgrade Required",
        428 => "Precondition Required",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        451 => "Unavailable For Legal Reasons",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        505 => "HTTP Version Not Supported",
        506 => "Variant Also Negotiates",
        507 => "Insufficient Storage",
        508 => "Loop Detected",
        510 => "Not Extended",
        511 => "Network Authentication Required",
        _ => "<unknown-status>",
    }
}

#[cfg(test)]
mod file_body_tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn a_file_body_is_the_named_ranges_in_pieces() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, content: &[u8]| {
            let path = dir.path().join(name);
            std::fs::File::create(&path)
                .unwrap()
                .write_all(content)
                .unwrap();
            path
        };
        let content: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let other: Vec<u8> = (0..1000u32).map(|i| (i % 7) as u8).collect();
        let (f, g) = (write("f", &content), write("g", &other));
        let part = |path: &std::path::Path, offset, length| FilePart {
            path: path.to_path_buf(),
            offset,
            length,
        };
        // Parts of two files, one of them twice, one part of no bytes
        let body = FileBody::new(vec![
            part(&f, 7, 150_000),
            part(&g, 0, 0),
            part(&g, 990, 10),
            part(&f, 0, 3),
        ])
        .unwrap();
        assert_eq!(body.length, 150_013);
        let mut response = Response::new(200, 11);
        response.file = Some(Box::new(body.clone()));
        assert_eq!(response.body_len(), 150_013);
        assert!(String::from_utf8(response.serialize())
            .unwrap()
            .ends_with("Content-Length: 150013\r\n\r\n"));
        let mut got = Vec::new();
        for part in &body.parts {
            let file = part.open().unwrap();
            let mut done = 0;
            while done < part.length {
                let piece = part.piece(&file, done).unwrap();
                assert!(!piece.is_empty() && piece.len() <= FilePart::PIECE);
                done += piece.len() as u64;
                got.extend_from_slice(&piece);
            }
        }
        let mut wanted = content[7..150_007].to_vec();
        wanted.extend_from_slice(&other[990..]);
        wanted.extend_from_slice(&content[..3]);
        assert_eq!(got, wanted);
        // A file that became shorter than the reply said: an error, not
        // fewer bytes than the head promised passed off as the body.
        let short = part(&f, 7, 250_000);
        assert!(short.piece(&short.open().unwrap(), 190_000).is_err());
        // Lengths that do not add up to a number are no body
        assert!(FileBody::new(vec![part(&f, 0, u64::MAX), part(&g, 0, 1)]).is_none());
    }
}
