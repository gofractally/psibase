//! TLS listeners (`src/tls.rs`; C++ `tls_http_session`, and the
//! `ssl::context` of `programs/psinode/main.cpp`): a node that listens
//! with the certificate of `tests/data/tls` (test fixtures: see
//! `support::tls_fixture`), and a rustls client that trusts its CA.
//!
//! Without the packages of the local services the tests that need a node
//! print SKIPPED; under `PSINODE_REQUIRE=1` they fail.

mod support;
use psibase::{SocketInfo, SocketRow};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::time::Duration;
use support::{echo_node, read_reply, tls_fixture, Reply, Setup, TestNode, ROOT};
use tokio_rustls::rustls;
use tokio_rustls::rustls::pki_types::pem::PemObject;
use tokio_rustls::rustls::pki_types::{CertificateDer, ServerName};

type Tls = rustls::StreamOwned<rustls::ClientConnection, TcpStream>;

fn tcp(node: &TestNode) -> TcpStream {
    let stream = TcpStream::connect(node.tls.unwrap()).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    stream
}

/// A client that trusts the fixture CA and nothing else, and asks for
/// `name`.
fn client(
    versions: &[&'static rustls::SupportedProtocolVersion],
    alpn: &[&str],
    name: &str,
) -> rustls::ClientConnection {
    let mut roots = rustls::RootCertStore::empty();
    for cert in CertificateDer::pem_file_iter(tls_fixture("ca.pem")).unwrap() {
        roots.add(cert.unwrap()).unwrap();
    }
    let mut config = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_protocol_versions(versions)
    .unwrap()
    .with_root_certificates(roots)
    .with_no_client_auth();
    config.alpn_protocols = alpn.iter().map(|p| p.as_bytes().to_vec()).collect();
    rustls::ClientConnection::new(
        Arc::new(config),
        ServerName::try_from(name.to_string()).unwrap(),
    )
    .unwrap()
}

fn connect(node: &TestNode, name: &str) -> Tls {
    let mut stream =
        rustls::StreamOwned::new(client(&[&rustls::version::TLS13], &[], name), tcp(node));
    // The handshake, so that a failure is seen here.
    while stream.conn.is_handshaking() {
        stream.conn.complete_io(&mut stream.sock).unwrap();
    }
    stream
}

fn request(node: &TestNode, name: &str, raw: &str) -> Reply {
    let mut stream = connect(node, name);
    stream.write_all(raw.as_bytes()).unwrap();
    read_reply(&mut stream).expect("a reply over TLS")
}

/// A request over TLS is answered, the certificate is the configured one
/// (the client trusts only its CA and checks the name), and the request
/// reaches the services marked secure: `x-http` builds the redirect of an
/// unbooted node from the socket's `tls` member, `https://` here and
/// `http://` for the same request on the unix socket. The node's own
/// `Strict-Transport-Security` is on the replies of a TLS connection for
/// a host that is not a localhost name, and on no other.
#[test]
fn a_request_over_tls_is_served_and_marked_secure() {
    let setup = Setup {
        tls: true,
        hosts: &[ROOT, "node.example"],
        ..Setup::default()
    };
    let Some(node) = TestNode::start("tls-request", setup) else {
        return;
    };
    let port = node.tls.unwrap().port();

    let reply = request(
        &node,
        ROOT,
        &format!("GET / HTTP/1.1\r\nHost: {ROOT}:{port}\r\n\r\n"),
    );
    assert_eq!(reply.status, 302, "{}", reply.text());
    assert_eq!(
        reply.header("location"),
        Some(format!("https://x-admin.{ROOT}:{port}/").as_str())
    );
    assert_eq!(
        reply.header("strict-transport-security"),
        None,
        "a localhost name: {reply:?}"
    );

    // The same host on the unix socket: not TLS, and the service says so.
    let plain = node
        .exchange(format!("GET / HTTP/1.1\r\nHost: {ROOT}:{port}\r\n\r\n").as_bytes())
        .unwrap();
    assert_eq!(plain.status, 302, "{}", plain.text());
    assert_eq!(
        plain.header("location"),
        Some(format!("http://x-admin.{ROOT}:{port}/").as_str())
    );

    // Another name of the certificate, which is no localhost name.
    let reply = request(
        &node,
        "x-admin.node.example",
        "GET /native/admin/status HTTP/1.1\r\nHost: x-admin.node.example\r\n\r\n",
    );
    assert_eq!(reply.status, 200, "{}", reply.text());
    assert_eq!(
        reply.header("strict-transport-security"),
        Some("max-age=31536000; includeSubDomains")
    );
    let plain = node
        .exchange(b"GET /native/admin/status HTTP/1.1\r\nHost: x-admin.node.example\r\n\r\n")
        .unwrap();
    assert_eq!(plain.status, 200, "{}", plain.text());
    assert_eq!(plain.header("strict-transport-security"), None);

    // Keep-alive: several requests on one TLS connection.
    let mut stream = connect(&node, ROOT);
    for _ in 0..3 {
        stream
            .write_all(
                format!("GET /native/admin/status HTTP/1.1\r\nHost: x-admin.{ROOT}\r\n\r\n")
                    .as_bytes(),
            )
            .unwrap();
        assert_eq!(read_reply(&mut stream).unwrap().status, 200);
    }
}

/// What the C++ context offers and no more: TLS 1.3 only, and no ALPN
/// protocol named (a browser that offers `h2` speaks HTTP/1.1).
#[test]
fn the_listener_speaks_tls_1_3_and_names_no_protocol() {
    let Some(node) = TestNode::start(
        "tls-versions",
        Setup {
            tls: true,
            ..Setup::default()
        },
    ) else {
        return;
    };
    let mut stream = rustls::StreamOwned::new(
        client(&[&rustls::version::TLS13], &["h2", "http/1.1"], ROOT),
        tcp(&node),
    );
    stream
        .write_all(
            format!("GET /native/admin/status HTTP/1.1\r\nHost: x-admin.{ROOT}\r\n\r\n").as_bytes(),
        )
        .unwrap();
    assert_eq!(read_reply(&mut stream).unwrap().status, 200);
    assert_eq!(
        stream.conn.protocol_version(),
        Some(rustls::ProtocolVersion::TLSv1_3)
    );
    assert_eq!(stream.conn.alpn_protocol(), None);

    // A name the certificate does not have: the client refuses it.
    let mut wrong = rustls::StreamOwned::new(
        client(&[&rustls::version::TLS13], &[], "other.example"),
        tcp(&node),
    );
    let mut failed = false;
    while wrong.conn.is_handshaking() {
        if wrong.conn.complete_io(&mut wrong.sock).is_err() {
            failed = true;
            break;
        }
    }
    assert!(failed, "the certificate is not other.example's");
}

/// A client that does not speak TLS 1.3 to the port gets no HTTP reply and
/// the connection is closed, as the C++ session drops a connection whose
/// handshake fails (`tls_http_session::run`): a plain HTTP request,
/// garbage, a client that says nothing until the idle time is over, and
/// one that hangs up at once. The node serves the next client.
#[test]
fn a_client_that_does_not_speak_tls_is_dropped_without_a_reply() {
    let setup = Setup {
        tls: true,
        http_timeout: "1",
        ..Setup::default()
    };
    let Some(node) = TestNode::start("tls-plain", setup) else {
        return;
    };
    let dropped = |what: &str, bytes: &[u8]| {
        let mut stream = tcp(&node);
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let _ = stream.write_all(bytes);
        let mut answer = Vec::new();
        // Ends with the connection: end of stream, or a reset.
        let _ = stream.read_to_end(&mut answer);
        assert!(
            !answer.starts_with(b"HTTP/"),
            "{what}: {:?}",
            String::from_utf8_lossy(&answer)
        );
        // Nothing but a TLS alert record (type 21), if anything.
        assert!(answer.is_empty() || answer[0] == 21, "{what}: {answer:?}");
        assert!(answer.len() <= 7, "{what}: {answer:?}");
    };
    dropped(
        "a plain HTTP request",
        format!("GET /native/admin/status HTTP/1.1\r\nHost: x-admin.{ROOT}\r\n\r\n").as_bytes(),
    );
    dropped("garbage", &[0xffu8; 300]);
    let start = std::time::Instant::now();
    dropped("silence", b"");
    assert!(
        start.elapsed() < Duration::from_secs(8),
        "the handshake has the idle time, 1 s"
    );
    drop(tcp(&node));
    // TLS 1.2 only: refused by the handshake.
    let mut old =
        rustls::StreamOwned::new(client(&[&rustls::version::TLS12], &[], ROOT), tcp(&node));
    let mut failed = false;
    while old.conn.is_handshaking() {
        if old.conn.complete_io(&mut old.sock).is_err() {
            failed = true;
            break;
        }
    }
    assert!(failed, "TLS 1.2 is not offered");

    let reply = request(
        &node,
        ROOT,
        &format!("GET /native/admin/status HTTP/1.1\r\nHost: x-admin.{ROOT}\r\n\r\n"),
    );
    assert_eq!(reply.status, 200);
    node.eventually("no connection is left open", || {
        node.stats.open.load(std::sync::atomic::Ordering::Relaxed) == 0
    });
}

/// wss: the upgrade and the frames over a TLS connection, with the echo
/// service of the C++ test packages; the socket the service holds says it
/// is a TLS one (`WebSocketInfo::tls`, taken from the request's socket).
#[test]
fn a_websocket_over_tls_is_echoed_and_marked_secure() {
    let Some(node) = echo_node(
        "tls-ws",
        Setup {
            tls: true,
            ..Setup::default()
        },
    ) else {
        return;
    };
    let mut stream = connect(&node, &format!("x-echo.{ROOT}"));
    stream
        .write_all(
            format!(
                "GET /echo HTTP/1.1\r\nHost: x-echo.{ROOT}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
                 Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
            )
            .as_bytes(),
        )
        .unwrap();
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        assert_eq!(
            stream.read(&mut byte).unwrap(),
            1,
            "the handshake reply ended early"
        );
        head.push(byte[0]);
    }
    let head = String::from_utf8(head).unwrap();
    assert!(
        head.starts_with("HTTP/1.1 101 Switching Protocols\r\n"),
        "{head}"
    );
    // RFC 6455's own example: the accept value of that key.
    assert!(
        head.contains("Sec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n"),
        "{head}"
    );

    for message in ["lorem", "ipsum", ""] {
        // A masked text frame, and its echo: an unmasked text frame.
        let mask = [0x12u8, 0x34, 0x56, 0x78];
        let mut frame = vec![0x81, 0x80 | message.len() as u8];
        frame.extend_from_slice(&mask);
        frame.extend(message.bytes().enumerate().map(|(i, b)| b ^ mask[i % 4]));
        stream.write_all(&frame).unwrap();
        let mut answer = vec![0u8; 2 + message.len()];
        stream.read_exact(&mut answer).unwrap();
        assert_eq!(answer[0], 0x81);
        assert_eq!(answer[1] as usize, message.len());
        assert_eq!(&answer[2..], message.as_bytes());
    }

    let secure = node.on_node(|node| {
        let key = psio::to_key(&psibase::socket_prefix());
        let mut secure = Vec::new();
        node.system
            .shared_database
            .kv_scan_subjective(&node.writer, SocketRow::DB, &key, |_, value| {
                let row: SocketRow = psio::from_pssz(value).unwrap();
                if let SocketInfo::WebSocketInfo(info) = row.info {
                    secure.push(info.tls.is_some());
                }
            })
            .unwrap();
        secure
    });
    assert_eq!(secure, [true]);

    // A close frame is answered and the connection ends.
    stream.write_all(&[0x88, 0x80, 1, 2, 3, 4]).unwrap();
    let mut rest = Vec::new();
    let _ = stream.read_to_end(&mut rest);
    assert_eq!(rest.first(), Some(&0x88), "{rest:?}");
    node.eventually("the socket is gone", || node.sockets() == (1, 1));
}

/// The files of `tls-cert` and `tls-key` are read when the node starts,
/// and one that cannot be used is an error there (the C++ node ends with
/// the exception of `use_certificate_chain_file` or
/// `use_private_key_file`).
#[test]
fn a_certificate_or_key_that_cannot_be_used_is_an_error() {
    use psinode_http::tls::Acceptor;
    let dir = tempfile::tempdir().unwrap();
    let (cert, key) = (tls_fixture("cert.pem"), tls_fixture("key.pem"));
    assert!(Acceptor::from_pem_files(&cert, &key).is_ok());
    let error = |cert: &std::path::Path, key: &std::path::Path| {
        Acceptor::from_pem_files(cert, key).err().unwrap()
    };

    let missing = dir.path().join("nosuch.pem");
    let e = error(&cert, &missing);
    assert!(
        e.starts_with("use_private_key_file: ")
            && e.contains("nosuch.pem")
            && e.contains("No such file"),
        "{e}"
    );
    let e = error(&missing, &key);
    assert!(
        e.starts_with("use_certificate_chain_file: ") && e.contains("No such file"),
        "{e}"
    );
    // C++: `tls-key` not set is the file "".
    let e = error(&cert, std::path::Path::new(""));
    assert!(e.starts_with("use_private_key_file: "), "{e}");

    // A key that is another certificate's.
    let e = error(&cert, &tls_fixture("other-key.pem"));
    assert!(e.starts_with("use_private_key_file: "), "{e}");
    // The files the wrong way round, and files with nothing in them.
    let e = error(&key, &cert);
    assert!(e.starts_with("use_certificate_chain_file: "), "{e}");
    let empty = dir.path().join("empty.pem");
    std::fs::write(&empty, "not PEM\n").unwrap();
    let e = error(&empty, &key);
    assert!(e.starts_with("use_certificate_chain_file: "), "{e}");
    let e = error(&cert, &empty);
    assert!(e.starts_with("use_private_key_file: "), "{e}");
}
