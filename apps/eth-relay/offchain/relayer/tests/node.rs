//! The relayer and the node's address: `https://` only, no redirect
//! followed, and the certificate authority `PSIBASE_CA` names trusted
//! beside the machine's own. Each test runs the built program against a
//! server of its own on this machine, under an authority made for the run:
//! no machine's store trusts it, so what passes here passes by the
//! relayer's own rule and not by what a keychain happens to hold.

use std::io::{ErrorKind, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Arc, Mutex};

const RELAYER: &str = env!("CARGO_BIN_EXE_eth-relayer");

/// An empty directory of this test's own.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("eth-relayer-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `eth-relayer submit <address> <a bundle> <a key>`, with `PSIBASE_CA` as
/// given. The bundle is one action and no witness, and its service's
/// schema is given by no file: so the first thing a run asks of a node is
/// that schema, at `packages.<the node's name>`. The key is never read:
/// each of these runs ends before it.
fn submit(address: &str, dir: &Path, ca: Option<&Path>) -> Output {
    let bundle = dir.join("bundle.json");
    std::fs::write(
        &bundle,
        r#"{"actions":[{"sender":"alice","service":"ethrelay","method":"update","data":{}}],"witnesses":[]}"#,
    )
    .unwrap();
    let mut command = Command::new(RELAYER);
    command
        .args(["submit", address])
        .arg(&bundle)
        .arg(dir.join("no-such-key.pem"))
        .env_remove("ETH_RELAYER_SCHEMAS")
        .env_remove("PSIBASE_CA");
    for proxy in [
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "http_proxy",
        "https_proxy",
        "all_proxy",
    ] {
        command.env_remove(proxy);
    }
    if let Some(ca) = ca {
        command.env("PSIBASE_CA", ca);
    }
    command.output().unwrap()
}

fn said(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).to_string()
}

/// A port of this machine that is listened on and never served: whether
/// anything connected to it is all it tells.
struct Untouched(TcpListener);
impl Untouched {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        Untouched(listener)
    }
    fn port(&self) -> u16 {
        self.0.local_addr().unwrap().port()
    }
    fn untouched(&self) -> bool {
        matches!(self.0.accept(), Err(e) if e.kind() == ErrorKind::WouldBlock)
    }
}

/// What the tests' node answers every request with.
#[derive(Clone)]
enum Answer {
    /// 404, as a node that has no such schema.
    NotFound,
    /// 308 to this address.
    Redirect(String),
}

/// A node of the tests' own: https at `relay.localhost` and every name
/// under it, with a certificate of an authority made here. `ca`: the
/// directory that holds that authority's `ca.pem`. `requests`: the first
/// line of each request it READ, which it does only after a client took
/// its certificate.
struct Node {
    port: u16,
    ca: PathBuf,
    requests: Arc<Mutex<Vec<String>>>,
}

fn node(dir: &Path, answer: Answer) -> Node {
    use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, KeyPair};
    let authority_key = KeyPair::generate().unwrap();
    let mut authority = CertificateParams::new(Vec::<String>::new()).unwrap();
    authority.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    authority
        .distinguished_name
        .push(DnType::CommonName, "eth-relayer test authority");
    let authority = authority.self_signed(&authority_key).unwrap();
    let key = KeyPair::generate().unwrap();
    let certificate = CertificateParams::new(vec![
        "relay.localhost".to_string(),
        "*.relay.localhost".to_string(),
    ])
    .unwrap()
    .signed_by(&key, &authority, &authority_key)
    .unwrap();
    let ca = dir.join("authority");
    std::fs::create_dir_all(&ca).unwrap();
    std::fs::write(ca.join("ca.pem"), authority.pem()).unwrap();

    let config = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::aws_lc_rs::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(
        vec![certificate.der().clone()],
        rustls::pki_types::PrivateKeyDer::try_from(key.serialize_der()).unwrap(),
    )
    .unwrap();
    let config = Arc::new(config);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let seen = requests.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(10)));
            let Ok(connection) = rustls::ServerConnection::new(config.clone()) else {
                continue;
            };
            let mut tls = rustls::StreamOwned::new(connection, stream);
            // (A client that does not take the certificate ends the
            // handshake: nothing is read, and nothing is recorded.)
            let mut head = Vec::new();
            let mut byte = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") && head.len() < 16_384 {
                match tls.read(&mut byte) {
                    Ok(1) => head.push(byte[0]),
                    _ => break,
                }
            }
            if !head.ends_with(b"\r\n\r\n") {
                continue;
            }
            let head = String::from_utf8_lossy(&head).to_string();
            seen.lock()
                .unwrap()
                .push(head.lines().next().unwrap_or("").to_string());
            let reply = match &answer {
                Answer::NotFound => {
                    let body = r#"{"error":"no such schema"}"#;
                    format!(
                        "HTTP/1.1 404 Not Found\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    )
                }
                Answer::Redirect(to) => format!(
                    "HTTP/1.1 308 Permanent Redirect\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                ),
            };
            let _ = tls.write_all(reply.as_bytes());
            let _ = tls.flush();
            tls.conn.send_close_notify();
            let _ = tls.flush();
        }
    });
    Node { port, ca, requests }
}

impl Node {
    fn address(&self) -> String {
        format!("https://relay.localhost:{}/", self.port)
    }
    fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

#[test]
fn a_plain_http_address_is_refused_in_words_before_a_connection_is_made() {
    let dir = scratch("plain");
    let plain = Untouched::new();
    let out = submit(
        &format!("http://relay.localhost:{}/", plain.port()),
        &dir,
        None,
    );
    assert!(
        !out.status.success(),
        "the relayer went on with a plain http address"
    );
    // FAULT CAUGHT: an http address taken and followed to wherever its
    // port's redirect leads; or refused only by the HTTP library, in its
    // words.
    assert!(
        said(&out).contains(
            "The node's address must be https:// (this one is http://): nothing is sent over plain HTTP"
        ),
        "{}",
        said(&out)
    );
    // FAULT CAUGHT: the first request sent in clear before the refusal.
    assert!(plain.untouched(), "a connection was made to the plain port");
}

#[test]
fn the_authority_psibase_ca_names_is_trusted_and_without_it_the_node_is_not_asked() {
    let dir = scratch("authority");
    let node = node(&dir, Answer::NotFound);

    // Without it nothing vouches for the node's certificate (no store has
    // this run's authority): the node is asked nothing.
    let out = submit(&node.address(), &dir, None);
    assert!(!out.status.success());
    assert_eq!(node.requests(), Vec::<String>::new(), "{}", said(&out));

    // With it the relayer takes the certificate and asks: here for the
    // schema, which this node does not have, and the run ends there.
    // FAULT CAUGHT: PSIBASE_CA not read, so that a run passes only where a
    // machine's store holds the network's authority.
    let out = submit(&node.address(), &dir, Some(&node.ca));
    assert!(!out.status.success());
    assert_eq!(
        node.requests(),
        vec!["GET /schema?service=ethrelay HTTP/1.1".to_string()],
        "{}",
        said(&out)
    );
    // (The file itself is taken as well as its directory.)
    let out = submit(&node.address(), &dir, Some(&node.ca.join("ca.pem")));
    assert!(!out.status.success());
    assert_eq!(node.requests().len(), 2, "{}", said(&out));
}

#[test]
fn a_redirect_is_not_followed() {
    let dir = scratch("redirect");
    let elsewhere = Untouched::new();
    let node = node(
        &dir,
        Answer::Redirect(format!(
            "https://packages.relay.localhost:{}/schema?service=ethrelay",
            elsewhere.port()
        )),
    );
    let out = submit(&node.address(), &dir, Some(&node.ca));
    assert!(!out.status.success());
    assert_eq!(node.requests().len(), 1, "{}", said(&out));
    // FAULT CAUGHT: the redirect followed, to a host the node named.
    assert!(
        said(&out).contains("the node answered a redirect: none is followed"),
        "{}",
        said(&out)
    );
    assert!(elsewhere.untouched(), "the redirect was followed");
}
