#![allow(dead_code)]
//! A node for the tests: a new database with the node-local services of
//! the C++ build installed, serving on a unix socket (and optionally a
//! loopback TCP port) from a thread of its own.
//!
//! The local services are the C++ build's packages
//! (`<prefix>/share/psibase/packages`, where the prefix is
//! `PSINODE_HTTP_PREFIX` or else `PSINODE_CPP_BUILD`, the C++ build
//! directory). Without them a test prints SKIPPED and passes: the crate has
//! no services of its own to serve. Under `PSINODE_REQUIRE=1` it fails.
//!
//! Every wait has a timeout, and a node is stopped when its handle is
//! dropped.

use psinode_http::handle_request::HttpConfig;
use psinode_http::node::{Executor, Level, Node, NodeExecutor};
use psinode_http::server::{Bound, ListenSpec, ServerStats};
use psinode_native::db::SharedDatabase;
use psinode_native::system_context::SystemContext;
use psinode_native::vm_engine::WasmCache;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const ROOT: &str = "psibase.localhost";

/// An input a test needs is not there. The test passes without it, except
/// under `PSINODE_REQUIRE=1` (CI), where it fails.
pub fn missing(what: &str) {
    if std::env::var_os("PSINODE_REQUIRE").is_some_and(|v| v == "1") {
        panic!("PSINODE_REQUIRE=1: {what}");
    }
    eprintln!("SKIPPED: {what}");
}

/// The C++ build directory the packages are taken from:
/// `PSINODE_HTTP_PREFIX`, or else `PSINODE_CPP_BUILD`. There is no default.
pub fn prefix() -> Option<PathBuf> {
    let prefix = std::env::var_os("PSINODE_HTTP_PREFIX")
        .or_else(|| std::env::var_os("PSINODE_CPP_BUILD"))
        .map(PathBuf::from)?;
    prefix
        .join("share/psibase/packages/index.json")
        .exists()
        .then_some(prefix)
}

pub struct TestNode {
    pub dir: tempfile::TempDir,
    pub sock: PathBuf,
    pub tcp: Option<std::net::SocketAddr>,
    /// The TLS listener (`Setup::tls`).
    pub tls: Option<std::net::SocketAddr>,
    pub executor: NodeExecutor,
    pub stats: Arc<ServerStats>,
    /// Every thread's counters (plan T32).
    pub status: Arc<psinode_http::threads::ThreadsStatus>,
    pub p2p: P2P,
    thread: Option<std::thread::JoinHandle<()>>,
}

pub struct Setup {
    /// `--http-timeout`
    pub http_timeout: &'static str,
    pub tcp: bool,
    /// A TLS listener on a loopback port, with the certificate and the key
    /// of `tests/data/tls` ([`tls_fixture`]).
    pub tls: bool,
    /// `--host`, in order; the first is the node's own name.
    pub hosts: &'static [&'static str],
    /// `--p2p`, and a peer manager for the test ([`P2P`]): without one a
    /// service cannot make a socket a peer connection.
    pub p2p: bool,
    /// More of the command line (the thread options).
    pub args: &'static [&'static str],
    /// `service-threads`; `None`: PSINODE_HTTP_TEST_THREADS, or 2.
    pub service_threads: Option<usize>,
    /// The node's health recorder, made on the node thread from the
    /// node's database; `None`: the node has none.
    pub health: Option<HealthMaker>,
}

pub type HealthMaker = Box<dyn FnOnce(&SharedDatabase) -> psinode_http::health::Health + Send>;

thread_local! {
    /// The peer connections handed to this thread's node, in order.
    pub static CONNECTIONS: std::cell::RefCell<Vec<Rc<dyn psinode_native::socket::ConnectionBase>>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// What the test's peer manager saw: `connect <socket>`, `message <socket>
/// <hex>`, `end <socket>`, `written <socket> <ok>`.
pub type P2P = Arc<std::sync::Mutex<Vec<String>>>;

fn read_loop(connection: Rc<dyn psinode_native::socket::ConnectionBase>, log: P2P) {
    let next = connection.clone();
    connection.async_read(Box::new(move |message| match message {
        Some(data) => {
            // (A large message is recorded by its size and its type.)
            let hex: String = if data.len() > 64 {
                format!("large {} {:02x}", data.len(), data[0])
            } else {
                data.iter().map(|b| format!("{b:02x}")).collect()
            };
            log.lock()
                .unwrap()
                .push(format!("message {} {hex}", next.socket()));
            // A message of type 62 is answered with one of type 61.
            if data.first() == Some(&62) {
                let mut answer = data.clone();
                answer[0] = 61;
                let (socket, log) = (next.socket(), log.clone());
                next.async_write(
                    answer,
                    Some(Box::new(move |ok| {
                        log.lock().unwrap().push(format!("written {socket} {ok}"))
                    })),
                );
            }
            read_loop(next, log);
        }
        None => log.lock().unwrap().push(format!("end {}", next.socket())),
    }));
}

/// The `socketP2P` callback of a test node: what `peer_manager.hpp` does
/// with a connection, recorded.
fn peer_manager(log: P2P) -> Box<psinode_native::socket::SocketP2P> {
    Box::new(move |connection| {
        log.lock()
            .unwrap()
            .push(format!("connect {}", connection.socket()));
        CONNECTIONS.with(|c| c.borrow_mut().push(connection.clone()));
        // `InitMessage{0}`
        connection.async_write(vec![1, 0, 0, 0, 0], None);
        read_loop(connection, log.clone());
    })
}

impl Default for Setup {
    fn default() -> Setup {
        Setup {
            http_timeout: "4",
            tcp: false,
            tls: false,
            hosts: &[ROOT],
            p2p: false,
            args: &[],
            service_threads: None,
            health: None,
        }
    }
}

impl TestNode {
    /// `None`: the packages of the local services are not on this machine.
    pub fn start(name: &str, setup: Setup) -> Option<TestNode> {
        let Some(prefix) = prefix() else {
            missing(&format!(
                "{name}: no share/psibase/packages/index.json; PSINODE_CPP_BUILD (or PSINODE_HTTP_PREFIX) must name the C++ build directory"
            ));
            return None;
        };
        // A short path: a unix socket's path is limited to about 100 bytes.
        let dir = tempfile::Builder::new()
            .prefix("psinode-rs-http-t")
            .tempdir_in("/tmp")
            .unwrap();
        let sock = dir.path().join("s");
        let database = dir.path().join("db");
        let (ready_tx, ready_rx) = mpsc::channel();
        let p2p = P2P::default();
        let p2p_log = p2p.clone();
        let mut setup = setup;
        let health = setup.health.take();
        let thread = {
            let (sock, database) = (sock.clone(), database.clone());
            std::thread::Builder::new()
                .name(format!("node-{name}"))
                .spawn(move || {
                    let mut argv: Vec<String> = [
                        database.to_str().unwrap(),
                        "-l",
                        sock.to_str().unwrap(),
                        "--http-timeout",
                        setup.http_timeout,
                    ]
                    .iter()
                    .map(|s| s.to_string())
                    .collect();
                    for host in setup.hosts {
                        argv.push("--host".into());
                        argv.push(host.to_string());
                    }
                    if setup.p2p {
                        argv.push("--p2p".into());
                    }
                    argv.extend(setup.args.iter().map(|a| a.to_string()));
                    let env = psinode_options::options::Environment {
                        current_dir: PathBuf::from("/"),
                        prefix,
                        passphrase: None,
                    };
                    let options = match psinode_options::options::parse(&argv, &env) {
                        psinode_options::options::Outcome::Run(options) => options,
                        psinode_options::options::Outcome::Error(e) => panic!("options: {e}"),
                        _ => panic!("options"),
                    };
                    let startup =
                        psinode_options::startup::prepare(&options, &env.current_dir, None, None)
                            .unwrap();
                    let shared = SharedDatabase::open(
                        &database,
                        &psinode_storage::DatabaseConfig::with_sizes(1 << 27),
                        psinode_storage::OpenMode::Create,
                    )
                    .unwrap();
                    // Compiled once for all tests and runs.
                    let artifacts = Path::new(env!("CARGO_TARGET_TMPDIR")).join("artifacts");
                    std::fs::create_dir_all(&artifacts).unwrap();
                    let cache = WasmCache::new(
                        64,
                        Some(psizam::engine::ArtifactCache::in_directory(&artifacts)),
                    )
                    .unwrap();
                    // Plan T32: how the test node spreads requests over
                    // threads. PSINODE_HTTP_TEST_THREADS: service threads
                    // (default 2); PSINODE_HTTP_TEST_LOCAL=0: every request
                    // on the node thread, as before phase 2.
                    let quiet = std::env::var_os("PSINODE_HTTP_TEST_LOG").is_none();
                    let mut threads = psinode_http::threads::ThreadsConfig::of(
                        &options,
                        (std::env::var("PSINODE_HTTP_TEST_LOCAL").as_deref() != Ok("0")).then(
                            || psinode_http::threads::LocalConfig {
                                database: shared.share(),
                                artifacts: Some(artifacts.clone()),
                                cache_size: 64,
                                logger: Arc::new(move |level: Level, message: &str| {
                                    if !quiet {
                                        eprintln!("[{level:?}] {message}");
                                    }
                                }),
                                validate_host_config: None,
                                trial_indexing: None,
                            },
                        ),
                    );
                    threads.service_threads = setup.service_threads.unwrap_or_else(|| {
                        std::env::var("PSINODE_HTTP_TEST_THREADS")
                            .ok()
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(2)
                    });
                    let writer = shared.create_writer();
                    let system = Rc::new(SystemContext::new(shared, cache));
                    // A test node (the node's --insecure-test-mode): its
                    // vault says `development`, so x-admin starts it on a
                    // socket with no passkey and its socket is an admin's.
                    if let Some(vault) = &*system.vault.borrow() {
                        vault
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .unlock_for_development(&psinode_vault::INSECURE_TEST_SECRET)
                            .unwrap();
                    }
                    // Usage metering as a node has it by default: one
                    // meter for every thread. (Nothing is flushed here.)
                    // PSINODE_HTTP_TEST_USAGE=0: no meter.
                    let usage = (std::env::var("PSINODE_HTTP_TEST_USAGE").as_deref() != Ok("0"))
                        .then(|| {
                            Arc::new(psinode_native::usage_meter::UsageMeter::new(
                                Default::default(),
                            ))
                        });
                    *system.usage.borrow_mut() = usage.clone();
                    threads.usage = usage;
                    // The names this node answers to, as the node binary
                    // says them when it starts. One list for the process:
                    // the first node's (every node of these tests has
                    // `ROOT` among its names).
                    psinode_http::handle_request::set_node_hosts(setup.hosts);
                    let mut http =
                        HttpConfig::new(options.http_timeout.0, None).with_native_defaults();
                    if setup.p2p {
                        http.socket_p2p = Some(peer_manager(p2p_log));
                    }
                    if let Some(make) = health {
                        http.health = Some(make(&system.shared_database));
                    }
                    let node = psinode_http::prepare(
                        system,
                        writer,
                        psinode_http::Options {
                            http,
                            host_config: psibase::HostConfigRow {
                                hostVersion: psinode_options::config::host_version(),
                                config: startup.config.to_json_text(),
                            },
                            local_packages: Some((env.package_path(), "XDefault".to_string())),
                            logger: Box::new(move |level: Level, message: &str| {
                                if !quiet {
                                    eprintln!("[{level:?}] {message}");
                                }
                            }),
                        },
                    )
                    .unwrap();
                    let mut listen = vec![ListenSpec::Local(sock)];
                    if setup.tcp {
                        listen.push(ListenSpec::Tcp("127.0.0.1:0".parse().unwrap()));
                    }
                    let mut acceptor: Option<Arc<dyn psinode_http::server::TlsAcceptor>> = None;
                    if setup.tls {
                        listen.push(ListenSpec::Tls("127.0.0.1:0".parse().unwrap()));
                        acceptor = Some(
                            psinode_http::tls::Acceptor::from_pem_files(
                                &tls_fixture("cert.pem"),
                                &tls_fixture("key.pem"),
                            )
                            .unwrap(),
                        );
                    }
                    let serving = psinode_http::start(node, listen, acceptor, threads).unwrap();
                    // In the order they were asked for: plain, then TLS.
                    let mut ports = serving.server.bound.iter().filter_map(|b| match b {
                        Bound::Tcp(addr) => Some(*addr),
                        _ => None,
                    });
                    let tcp = if setup.tcp { ports.next() } else { None };
                    let tls = if setup.tls { ports.next() } else { None };
                    drop(ports);
                    ready_tx
                        .send((
                            serving.executor.clone(),
                            serving.server.stats.clone(),
                            serving.server.status.clone(),
                            tcp,
                            tls,
                        ))
                        .unwrap();
                    let psinode_http::Serving {
                        node,
                        queue,
                        mut server,
                        ..
                    } = serving;
                    node.run(queue);
                    server.stop();
                    node.shutdown_sockets();
                    CONNECTIONS.with(|c| c.borrow_mut().clear());
                })
                .unwrap()
        };
        let (executor, stats, status, tcp, tls) = ready_rx
            .recv_timeout(Duration::from_secs(300))
            .expect("the node serves within five minutes");
        Some(TestNode {
            dir,
            sock,
            tcp,
            tls,
            executor,
            stats,
            status,
            p2p,
            thread: Some(thread),
        })
    }

    /// Runs `f` on the node's thread and returns what it returns.
    pub fn on_node<R: Send + 'static>(&self, f: impl FnOnce(&Rc<Node>) -> R + Send + 'static) -> R {
        let (tx, rx) = mpsc::channel();
        assert!(self.executor.post(Box::new(move |node| {
            let _ = tx.send(f(node));
        })));
        rx.recv_timeout(Duration::from_secs(60))
            .expect("the node answers")
    }

    /// How many sockets the node has, and how many `SocketRow`s.
    pub fn sockets(&self) -> (usize, usize) {
        self.on_node(|node| {
            let key = psio::to_key(&psibase::socket_prefix());
            let mut rows = 0;
            node.system
                .shared_database
                .kv_scan_subjective(&node.writer, psibase::SocketRow::DB, &key, |_, _| rows += 1)
                .unwrap();
            (node.sockets.count(), rows)
        })
    }

    pub fn connect(&self) -> UnixStream {
        // A unix listener's backlog is 128 here, and a test that connects
        // faster than the node accepts (200 connects in a row while other
        // tests load the machine) is refused when it is full: that is the
        // test's pace, not the node's fault. Tried again for a moment.
        let mut tries = 0;
        let stream = loop {
            match UnixStream::connect(&self.sock) {
                Ok(stream) => break stream,
                Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused && tries < 500 => {
                    tries += 1;
                    std::thread::sleep(Duration::from_millis(4));
                }
                Err(e) => panic!("connect to {}: {e}", self.sock.display()),
            }
        };
        stream
            .set_read_timeout(Some(Duration::from_secs(30)))
            .unwrap();
        stream
            .set_write_timeout(Some(Duration::from_secs(30)))
            .unwrap();
        stream
    }

    /// One request on a new connection; the reply, or `None` if the
    /// connection was closed without one.
    pub fn exchange(&self, raw: &[u8]) -> Option<Reply> {
        let mut stream = self.connect();
        let _ = stream.write_all(raw);
        read_reply(&mut stream)
    }

    pub fn get(&self, service: &str, target: &str) -> Option<Reply> {
        self.exchange(&get(service, target))
    }

    /// Waits until `f` holds.
    pub fn eventually(&self, what: &str, f: impl Fn() -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        while Instant::now() < end {
            if f() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("not within 20 s: {what}");
    }
}

impl Drop for TestNode {
    fn drop(&mut self) {
        self.executor.post(Box::new(|node| node.stop()));
        if let Some(thread) = self.thread.take() {
            // The node stops within its poll interval; do not wait for a
            // thread that panicked while this one unwinds.
            let end = Instant::now() + Duration::from_secs(30);
            while !thread.is_finished() && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(10));
            }
            if thread.is_finished() {
                let _ = thread.join();
            }
        }
    }
}

/// A file of `tests/data/tls`: a CA (`ca.pem`), a server certificate for
/// `psibase.localhost`, `node.example` and their subdomains followed by
/// that CA (`cert.pem`), its key (`key.pem`), and a key that is not its
/// (`other-key.pem`). Made with `openssl` for these tests, valid for a
/// hundred years; the keys are test keys and protect nothing.
pub fn tls_fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/tls")
        .join(name)
}

/// A node with the echo service of the C++ test packages (`WSEcho.psi`,
/// which `programs/psinode/tests/test_websocket.py` uses), installed
/// through `x-admin` the way that test installs it. `None`: the package is
/// not on this machine.
pub fn echo_node(name: &str, setup: Setup) -> Option<TestNode> {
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
    let node = TestNode::start(name, setup)?;
    let mut archive = zip::ZipArchive::new(std::fs::File::open(&package).unwrap()).unwrap();
    let mut read = |name: &str| {
        let mut out = Vec::new();
        archive
            .by_name(name)
            .unwrap()
            .read_to_end(&mut out)
            .unwrap();
        out
    };
    let code = read("service/x-echo.wasm");
    let info: serde_json::Value = serde_json::from_slice(&read("service/x-echo.json")).unwrap();
    if let Some(server) = info["server"].as_str() {
        let body = format!(r#"{{"service":"x-echo","server":"{server}"}}"#);
        let reply = node
            .exchange(&post(
                "x-http",
                "/register_server",
                "application/json",
                body.as_bytes(),
            ))
            .unwrap();
        assert_eq!(reply.status, 200, "{}", reply.text());
    }
    let flags: Vec<String> = info["flags"]
        .as_array()
        .map(|f| {
            f.iter()
                .map(|f| format!("{}=1", f.as_str().unwrap()))
                .collect()
        })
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

pub fn host(service: &str) -> String {
    if service.is_empty() {
        ROOT.to_string()
    } else {
        format!("{service}.{ROOT}")
    }
}

pub fn get(service: &str, target: &str) -> Vec<u8> {
    format!("GET {target} HTTP/1.1\r\nHost: {}\r\n\r\n", host(service)).into_bytes()
}

pub fn post(service: &str, target: &str, content_type: &str, body: &[u8]) -> Vec<u8> {
    let mut raw = format!(
        "POST {target} HTTP/1.1\r\nHost: {}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\r\n",
        host(service),
        body.len()
    )
    .into_bytes();
    raw.extend_from_slice(body);
    raw
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

/// One reply from the stream; `None` if it ends (or times out) first.
pub fn read_reply(stream: &mut impl Read) -> Option<Reply> {
    let mut data = Vec::new();
    let mut buf = [0u8; 16384];
    let head_end = loop {
        if let Some(pos) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        match stream.read(&mut buf) {
            Ok(0) | Err(_) => return None,
            Ok(n) => data.extend_from_slice(&buf[..n]),
        }
    };
    let head = String::from_utf8_lossy(&data[..head_end]).into_owned();
    let mut lines = head.split("\r\n");
    let status: u16 = lines.next()?.split(' ').nth(1)?.parse().ok()?;
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(n, v)| (n.to_string(), v.trim().to_string()))
        .collect();
    let length: usize = headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.parse().ok())
        .unwrap_or(0);
    let mut body = data[head_end + 4..].to_vec();
    while body.len() < length {
        match stream.read(&mut buf) {
            Ok(0) | Err(_) => return None,
            Ok(n) => body.extend_from_slice(&buf[..n]),
        }
    }
    // (Bytes of a following reply are dropped: one reply per call is for
    // connections that carry one. Pipelining tests read by hand.)
    body.truncate(length);
    Some(Reply {
        status,
        headers,
        body,
    })
}

/// Replies from one connection until it yields `count` or ends.
pub fn read_replies(stream: &mut impl Read, count: usize) -> Vec<Reply> {
    let mut data = Vec::new();
    let mut buf = [0u8; 16384];
    let mut replies = Vec::new();
    loop {
        // Take every whole reply in the buffer.
        while let Some(head_end) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&data[..head_end]).into_owned();
            let mut lines = head.split("\r\n");
            let status: u16 = lines
                .next()
                .and_then(|l| l.split(' ').nth(1))
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
            let headers: Vec<(String, String)> = lines
                .filter_map(|l| l.split_once(':'))
                .map(|(n, v)| (n.to_string(), v.trim().to_string()))
                .collect();
            let length: usize = headers
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case("content-length"))
                .and_then(|(_, v)| v.parse().ok())
                .unwrap_or(0);
            if data.len() < head_end + 4 + length {
                break;
            }
            let body = data[head_end + 4..head_end + 4 + length].to_vec();
            data.drain(..head_end + 4 + length);
            replies.push(Reply {
                status,
                headers,
                body,
            });
        }
        if replies.len() >= count {
            return replies;
        }
        match stream.read(&mut buf) {
            Ok(0) | Err(_) => return replies,
            Ok(n) => data.extend_from_slice(&buf[..n]),
        }
    }
}

/// How long until the peer closes the stream; `None` if it does not within
/// `limit`.
pub fn closed_after(stream: &mut UnixStream, limit: Duration) -> Option<Duration> {
    let started = Instant::now();
    // (macOS refuses the option on a socket whose peer has closed.)
    if stream.set_read_timeout(Some(limit)).is_err() {
        return Some(started.elapsed());
    }
    let mut buf = [0u8; 4096];
    loop {
        match stream.read(&mut buf) {
            Ok(0) => return Some(started.elapsed()),
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => {
                return Some(started.elapsed())
            }
            Err(_) => return None,
        }
        if started.elapsed() > limit {
            return None;
        }
    }
}
