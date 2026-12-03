//! A WebSocket held by a service (plan T19, "WebSocket upgrades handed to
//! services"): the echo service of the C++ test packages (`WSEcho.psi`,
//! which `programs/psinode/tests/test_websocket.py` uses), installed
//! through `x-admin` the way that test installs it, then driven by a
//! client written here frame by frame.
//!
//! Without the package (`<prefix>/test-packages/WSEcho.psi`) the tests
//! print SKIPPED; under `PSINODE_REQUIRE=1` they fail.

mod support;
use psibase::{SocketInfo, SocketRow};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;
use support::{missing, post, prefix, read_reply, Setup, TestNode, ROOT};

const KEY: &str = "dGhlIHNhbXBsZSBub25jZQ==";
/// RFC 6455's own example: the accept value of `KEY`.
const ACCEPT: &str = "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=";

fn echo_node(name: &str) -> Option<TestNode> {
    let Some(prefix) = prefix() else {
        missing(&format!(
            "{name}: no share/psibase/packages/index.json; PSINODE_CPP_BUILD (or PSINODE_HTTP_PREFIX) must name the C++ build directory"
        ));
        return None;
    };
    let package = prefix.join("test-packages/WSEcho.psi");
    if !package.exists() {
        missing(&format!(
            "{name}: {} not found; PSINODE_CPP_BUILD (or PSINODE_HTTP_PREFIX) must name a C++ build directory with test-packages/",
            package.display()
        ));
        return None;
    }
    let node = TestNode::start(name, Setup::default())?;
    let mut archive = zip::ZipArchive::new(std::fs::File::open(&package).unwrap()).unwrap();
    let mut read = |name: &str| {
        let mut out = Vec::new();
        archive.by_name(name).unwrap().read_to_end(&mut out).unwrap();
        out
    };
    let code = read("service/x-echo.wasm");
    let info: serde_json::Value = serde_json::from_slice(&read("service/x-echo.json")).unwrap();
    if let Some(server) = info["server"].as_str() {
        let body = format!(r#"{{"service":"x-echo","server":"{server}"}}"#);
        let reply = node
            .exchange(&post("x-http", "/register_server", "application/json", body.as_bytes()))
            .unwrap();
        assert_eq!(reply.status, 200, "{}", reply.text());
    }
    let flags: Vec<String> = info["flags"]
        .as_array()
        .map(|f| f.iter().map(|f| format!("{}=1", f.as_str().unwrap())).collect())
        .unwrap_or_default();
    let query = if flags.is_empty() {
        String::new()
    } else {
        format!("?{}", flags.join("&"))
    };
    let mut raw = format!(
        "PUT /services/x-echo{query} HTTP/1.1\r\nHost: x-admin.{ROOT}\r\nContent-Type: application/wasm\r\nContent-Length: {}\r\n\r\n",
        code.len()
    )
    .into_bytes();
    raw.extend_from_slice(&code);
    let reply = node.exchange(&raw).unwrap();
    assert_eq!(reply.status, 200, "{}", reply.text());
    Some(node)
}

struct Ws {
    stream: UnixStream,
    buf: Vec<u8>,
}

impl Ws {
    fn connect(node: &TestNode) -> Ws {
        let mut stream = node.connect();
        stream
            .write_all(
                format!(
                    "GET /echo HTTP/1.1\r\nHost: x-echo.{ROOT}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
                     Sec-WebSocket-Key: {KEY}\r\nSec-WebSocket-Version: 13\r\n\r\n"
                )
                .as_bytes(),
            )
            .unwrap();
        // The handshake reply has no body; read to the empty line only.
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            assert_eq!(stream.read(&mut byte).unwrap(), 1, "the handshake reply ended early");
            head.push(byte[0]);
        }
        let head = String::from_utf8(head).unwrap();
        assert!(head.starts_with("HTTP/1.1 101 Switching Protocols\r\n"), "{head}");
        let lower = head.to_ascii_lowercase();
        assert!(lower.contains("upgrade: websocket\r\n"), "{head}");
        assert!(lower.contains("connection: upgrade\r\n"), "{head}");
        assert!(head.contains(&format!("Sec-WebSocket-Accept: {ACCEPT}\r\n")), "{head}");
        assert!(!lower.contains("psibase-block"), "an upgrade carries no block: {head}");
        assert!(!lower.contains("content-length"), "{head}");
        Ws {
            stream,
            buf: Vec::new(),
        }
    }

    fn send(&mut self, opcode: u8, payload: &[u8], fin: bool) {
        let mask = [0x12u8, 0x34, 0x56, 0x78];
        let mut frame = vec![if fin { 0x80 } else { 0 } | opcode];
        match payload.len() {
            n if n < 126 => frame.push(0x80 | n as u8),
            n if n < 65536 => {
                frame.push(0x80 | 126);
                frame.extend_from_slice(&(n as u16).to_be_bytes());
            }
            n => {
                frame.push(0x80 | 127);
                frame.extend_from_slice(&(n as u64).to_be_bytes());
            }
        }
        frame.extend_from_slice(&mask);
        frame.extend(payload.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
        self.stream.write_all(&frame).unwrap();
    }

    fn need(&mut self, n: usize) -> Option<Vec<u8>> {
        let mut chunk = [0u8; 65536];
        while self.buf.len() < n {
            match self.stream.read(&mut chunk) {
                Ok(0) | Err(_) => return None,
                Ok(read) => self.buf.extend_from_slice(&chunk[..read]),
            }
        }
        Some(self.buf.drain(..n).collect())
    }

    /// One message (fragments joined), or a control frame; `None` when the
    /// stream ends.
    fn recv(&mut self) -> Option<(u8, Vec<u8>)> {
        let mut opcode = 0;
        let mut payload = Vec::new();
        loop {
            let head = self.need(2)?;
            assert_eq!(head[1] & 0x80, 0, "a server frame is masked");
            let len = match head[1] & 0x7f {
                126 => u16::from_be_bytes(self.need(2)?.try_into().unwrap()) as usize,
                127 => u64::from_be_bytes(self.need(8)?.try_into().unwrap()) as usize,
                n => n as usize,
            };
            let data = self.need(len)?;
            let op = head[0] & 0x0f;
            if op >= 8 {
                return Some((op, data));
            }
            if op != 0 {
                opcode = op;
            }
            payload.extend_from_slice(&data);
            if head[0] & 0x80 != 0 {
                return Some((opcode, payload));
            }
        }
    }
}

const TEXT: u8 = 1;
const BINARY: u8 = 2;
const CLOSE: u8 = 8;
const PING: u8 = 9;
const PONG: u8 = 10;

#[test]
fn messages_are_echoed() {
    let Some(node) = echo_node("ws-echo") else {
        return;
    };
    assert_eq!(node.sockets(), (1, 1));
    let mut ws = Ws::connect(&node);
    for message in ["lorem", "ipsum", "dolor", "sit", "amet", ""] {
        ws.send(TEXT, message.as_bytes(), true);
        assert_eq!(ws.recv(), Some((TEXT, message.as_bytes().to_vec())));
    }
    // While it is open the node has a socket for it, and the row says it
    // is a WebSocket (the HTTP request's socket was replaced in place).
    assert_eq!(node.sockets(), (2, 2));
    let kinds = node.on_node(|node| {
        let key = psio::to_key(&psibase::socket_prefix());
        let mut kinds = Vec::new();
        node.system
            .shared_database
            .kv_scan_subjective(&node.writer, SocketRow::DB, &key, |_, value| {
                let row: SocketRow = psio::from_pssz(value).unwrap();
                kinds.push(match row.info {
                    SocketInfo::LogSocketInfo(_) => "log",
                    SocketInfo::WebSocketInfo(_) => "websocket",
                    SocketInfo::HttpSocketInfo(_) => "http",
                    _ => "other",
                });
            })
            .unwrap();
        kinds
    });
    assert_eq!(kinds, ["log", "websocket"]);
    // Binary, large (several reads, a 64-bit length), fragmented.
    let big: Vec<u8> = (0..300 * 256).map(|i| (i % 251) as u8).collect();
    ws.send(BINARY, &[0, 1, 2], true);
    assert_eq!(ws.recv(), Some((BINARY, vec![0, 1, 2])));
    ws.send(BINARY, &big, true);
    assert_eq!(ws.recv(), Some((BINARY, big.clone())));
    ws.send(TEXT, b"frag", false);
    ws.send(0, b"ment", false);
    ws.send(0, b"ed", true);
    assert_eq!(ws.recv(), Some((TEXT, b"fragmented".to_vec())));
    // A ping is answered by the node, not given to the service.
    ws.send(PING, b"p", true);
    assert_eq!(ws.recv(), Some((PONG, b"p".to_vec())));
    // Two messages before the first echo is read: both come back, in order.
    ws.send(TEXT, b"one", true);
    ws.send(TEXT, b"two", true);
    assert_eq!(ws.recv(), Some((TEXT, b"one".to_vec())));
    assert_eq!(ws.recv(), Some((TEXT, b"two".to_vec())));
    // The client closes: its close frame is answered, the stream ends, and
    // the socket leaves the set.
    ws.send(CLOSE, &[3, 0xe8], true);
    assert_eq!(ws.recv(), Some((CLOSE, vec![3, 0xe8])));
    assert_eq!(ws.recv(), None);
    node.eventually("the socket is removed", || node.sockets() == (1, 1));
    // The node still serves.
    assert_eq!(node.get("x-admin", "/native/admin/status").unwrap().status, 200);
}

#[test]
fn websockets_that_vanish_are_removed() {
    let Some(node) = echo_node("ws-vanish") else {
        return;
    };
    // Forty at once, each used, then dropped without a close frame; a
    // few dropped in the middle of a frame.
    let mut all: Vec<Ws> = (0..40).map(|_| Ws::connect(&node)).collect();
    for (i, ws) in all.iter_mut().enumerate() {
        let message = format!("message {i}");
        ws.send(TEXT, message.as_bytes(), true);
        assert_eq!(ws.recv(), Some((TEXT, message.into_bytes())));
    }
    assert_eq!(node.sockets(), (41, 41));
    for (i, ws) in all.iter_mut().enumerate() {
        if i % 3 == 0 {
            // half a frame
            ws.stream.write_all(&[0x81, 0x85, 1, 2]).unwrap();
        } else if i % 3 == 1 {
            // a message nobody waits for the echo of
            ws.send(TEXT, b"last words", true);
        }
    }
    drop(all);
    node.eventually("every WebSocket's socket is removed", || node.sockets() == (1, 1));
    // An upgrade request where no service takes it is an ordinary reply.
    let mut stream = node.connect();
    stream
        .write_all(
            format!(
                "GET /native/admin/status HTTP/1.1\r\nHost: x-admin.{ROOT}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
                 Sec-WebSocket-Key: {KEY}\r\nSec-WebSocket-Version: 13\r\n\r\n"
            )
            .as_bytes(),
        )
        .unwrap();
    let reply = read_reply(&mut stream).unwrap();
    assert_eq!(reply.status, 200);
    // A WebSocket that sends garbage instead of frames is dropped.
    let mut ws = Ws::connect(&node);
    ws.stream.write_all(&[0xff; 64]).unwrap();
    ws.stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let mut rest = Vec::new();
    let _ = ws.stream.read_to_end(&mut rest);
    node.eventually("the socket is removed", || node.sockets() == (1, 1));
}
