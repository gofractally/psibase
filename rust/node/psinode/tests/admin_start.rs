//! The binary `psinode-rs` under x-admin's start rules
//! (gofractally/psibase#2395). The rules are the service's, not the node's:
//! a node starts only with an admin passkey or with a one-time password to
//! enrol one in `PSIBASE_ADMIN_ENROLL_PASSWORD`, on a UNIX socket as on a
//! TCP address; no connection is an administrator's by where it comes
//! from; `--admin-reset-passkey` forgets the passkey. A test node
//! (`--insecure-test-mode`) needs neither, and its UNIX socket is its
//! administrator. What the node must do is let the rules work: hand the
//! option and the environment to the service, run its start-of-session
//! code before any listener opens, and end with its message and status 1
//! when it refuses.
//!
//! The node-local services are the build's packages
//! (`$PSINODE_CPP_BUILD/share/psibase/packages`); without them the test
//! prints SKIPPED, and under `PSINODE_REQUIRE=1` it fails.

#[path = "common/spawn.rs"]
mod spawn;

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const LOGGER: &str = "[logger.stderr]\ntype   = console\nfilter = Severity >= info\nformat = [{Severity}]: {Message}\n";
const VARIABLE: &str = "PSIBASE_ADMIN_ENROLL_PASSWORD";
/// A one-time password for the test nodes (16 characters or more).
const PASSWORD: &str = "rust-node-test-enrol-password";
const ADMIN_HOST: &str = "x-admin.psibase.localhost";
const ABORTED: &str = "[error]: startSession failed: ";

/// An installation in a new directory: the binary in `bin`, the packages
/// of the C++ build (a link) and a config template with a console logger
/// in `share/psibase`. `None`: no packages on this machine.
fn install() -> Option<(tempfile::TempDir, PathBuf)> {
    let packages = std::env::var_os("PSINODE_CPP_BUILD")
        .map(|b| PathBuf::from(b).join("share/psibase/packages"))
        .filter(|p| p.join("index.json").exists());
    let Some(packages) = packages else {
        let what = "admin-start: no share/psibase/packages/index.json; PSINODE_CPP_BUILD must name the C++ build directory";
        if std::env::var_os("PSINODE_REQUIRE").is_some_and(|v| v == "1") {
            panic!("PSINODE_REQUIRE=1: {what}");
        }
        eprintln!("SKIPPED: {what}");
        return None;
    };
    let dir = tempfile::Builder::new()
        .prefix("psinode-rs-adm")
        .tempdir_in("/tmp")
        .unwrap();
    let prefix = dir.path().join("prefix");
    std::fs::create_dir_all(prefix.join("bin")).unwrap();
    std::fs::create_dir_all(prefix.join("share/psibase")).unwrap();
    std::fs::write(prefix.join("share/psibase/config.in"), LOGGER).unwrap();
    std::os::unix::fs::symlink(&packages, prefix.join("share/psibase/packages")).unwrap();
    let binary = prefix.join("bin/psinode-rs");
    std::fs::copy(env!("CARGO_BIN_EXE_psinode-rs"), &binary).unwrap();
    Some((dir, binary))
}

/// A node that was started: its log is read on a thread.
struct Running {
    child: Child,
    lines: std::sync::mpsc::Receiver<String>,
    log: String,
}

/// Starts a node on the database `db` (each case has its own) with these
/// listeners, this password (`None`: the variable is not set) and these
/// further arguments.
fn start(
    dir: &Path,
    binary: &Path,
    db: &str,
    listen: &[&str],
    password: Option<&str>,
    args: &[&str],
) -> Running {
    let mut command = Command::new(binary);
    command
        .current_dir(dir)
        .arg(db)
        .args(["--host", "psibase.localhost"])
        .arg("--tls-cert")
        .arg(fixture("cert.pem"))
        .arg("--tls-key")
        .arg(fixture("key.pem"));
    for l in listen {
        command.args(["-l", l]);
    }
    command
        .args(args)
        .env_remove("PSINODE_RS_PRINT_CONFIG")
        // (the installation is the one this test made, whatever the
        // environment of the run names)
        .env_remove("PSINODE_RS_PREFIX")
        .env_remove(VARIABLE);
    if let Some(password) = password {
        command.env(VARIABLE, password);
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = spawn::spawn(&mut command);
    let stderr = child.stderr.take().unwrap();
    let (tx, lines) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    Running {
        child,
        lines,
        log: String::new(),
    }
}

impl Running {
    /// Reads the log until the node has opened `listeners` listeners
    /// (`Some` of their addresses, in the log's order) or has ended
    /// (`None`).
    fn listening(&mut self, listeners: usize) -> Option<Vec<String>> {
        let mut found = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(300);
        while found.len() < listeners {
            match self
                .lines
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            {
                Ok(line) => {
                    if let Some(addr) = line.split("Listening on ").nth(1) {
                        found.push(addr.to_string());
                    }
                    self.log.push_str(&line);
                    self.log.push('\n');
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return None,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    let _ = self.child.kill();
                    panic!("the node neither listened nor ended:\n{}", self.log);
                }
            }
        }
        Some(found)
    }

    /// The node's exit status and its whole log. A node that still runs is
    /// asked to stop (SIGTERM, by its PID).
    fn end(mut self, stop: bool) -> (Option<i32>, String) {
        if stop {
            let _ = Command::new("kill")
                .arg("-TERM")
                .arg(self.child.id().to_string())
                .status();
        }
        let started = Instant::now();
        let code = loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                break status.code();
            }
            if started.elapsed() > Duration::from_secs(120) {
                let _ = self.child.kill();
                let _ = self.child.wait();
                break None;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        while let Ok(line) = self.lines.recv_timeout(Duration::from_secs(5)) {
            self.log.push_str(&line);
            self.log.push('\n');
        }
        (code, self.log)
    }
}

/// `GET target` on the admin host over a connection: the status code and
/// the body.
fn get(mut stream: impl Read + Write, target: &str) -> (u16, String) {
    write!(
        stream,
        "GET {target} HTTP/1.1\r\nHost: {ADMIN_HOST}\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut answer = String::new();
    let _ = stream.read_to_string(&mut answer);
    let status = answer
        .strip_prefix("HTTP/1.1 ")
        .and_then(|rest| rest.get(..3))
        .and_then(|code| code.parse().ok())
        .unwrap_or_else(|| panic!("not an HTTP answer: {answer:?}"));
    let body = answer
        .split_once("\r\n\r\n")
        .map(|(_, body)| body.to_string())
        .unwrap_or_default();
    (status, body)
}

fn over_socket(path: &Path, target: &str) -> (u16, String) {
    let stream = std::os::unix::net::UnixStream::connect(path).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    get(stream, target)
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../psinode-http/tests/data/tls")
        .join(name)
}

/// Over the node's TCP listener, which is HTTPS (nothing is served over
/// plain HTTP on a port).
fn over_tcp(addr: &str, target: &str) -> (u16, String) {
    use psinode_http::tls::rustls;
    use rustls::pki_types::pem::PemObject;
    let mut roots = rustls::RootCertStore::empty();
    for cert in rustls::pki_types::CertificateDer::pem_file_iter(fixture("ca.pem")).unwrap() {
        roots.add(cert.unwrap()).unwrap();
    }
    let config = rustls::ClientConfig::builder_with_provider(std::sync::Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_protocol_versions(&[&rustls::version::TLS13])
    .unwrap()
    .with_root_certificates(roots)
    .with_no_client_auth();
    let name = rustls::pki_types::ServerName::try_from(ADMIN_HOST).unwrap();
    let conn = rustls::ClientConnection::new(std::sync::Arc::new(config), name).unwrap();
    let sock = std::net::TcpStream::connect(addr).unwrap();
    sock.set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    get(rustls::StreamOwned::new(conn, sock), target)
}

/// `Tcp(127.0.0.1:1234)` of the log: the address.
fn tcp_of(listeners: &[String]) -> String {
    listeners
        .iter()
        .find_map(|l| {
            l.strip_prefix("Tcp(")
                .map(|a| a.trim_end_matches(')').to_string())
        })
        .unwrap_or_else(|| panic!("no TCP listener in {listeners:?}"))
}

/// The cases, one node at a time. Each has its own database: a passkey or
/// a spent password of one case is nothing to the next.
#[test]
fn the_admin_rules_of_x_admin_decide_how_the_node_starts() {
    let Some((dir, binary)) = install() else {
        return;
    };
    let dir = std::fs::canonicalize(dir.path()).unwrap();
    let tcp = "https://127.0.0.1:0";
    const TEST: &str = "--insecure-test-mode";

    // A test node that listens only on a UNIX socket needs neither a
    // passkey nor a password, and the socket is its administrator.
    let mut node = start(&dir, &binary, "a", &["a/sock"], None, &[TEST]);
    assert!(node.listening(1).is_some(), "{}", node.log);
    let sock = dir.join("a/sock");
    let (state, _) = over_socket(&sock, "/admin-login/state");
    let (status, _) = over_socket(&sock, "/native/admin/status");
    let (code, log) = node.end(true);
    assert_eq!(state, 200, "{log}");
    assert_eq!(status, 200, "{log}");
    assert_eq!(code, Some(0), "{log}");

    // --admin-reset-passkey is x-admin's option. The node hands it over
    // and the service takes it: the node had opened its database and run
    // the services when the answer came (its own refusal of an unknown
    // option comes before both).
    let mut node = start(
        &dir,
        &binary,
        "b",
        &["b/sock"],
        None,
        &[TEST, "--admin-reset-passkey"],
    );
    let listening = node.listening(1);
    let (code, log) = node.end(listening.is_some());
    assert!(listening.is_some(), "{log}");
    assert_eq!(code, Some(0), "{log}");
    assert!(
        log.contains(
            "The admin passkey and every admin session were forgotten (--admin-reset-passkey)"
        ),
        "{log}"
    );
    // An option nobody knows: the node's own check, before the database
    let mut node = start(
        &dir,
        &binary,
        "b2",
        &["b2/sock"],
        None,
        &["--admin-reset-passkeys"],
    );
    assert!(node.listening(1).is_none(), "{}", node.log);
    let (code, log) = node.end(false);
    assert_eq!(code, Some(1), "{log}");
    assert_eq!(
        log.lines().last().unwrap(),
        format!("{ABORTED}Unknown option: --admin-reset-passkeys"),
        "{log}"
    );
    assert!(
        !log.contains("Loading XAdmin") && !dir.join("b2/state").exists(),
        "{log}"
    );

    // No passkey, no password: the node ends with x-admin's help and
    // status 1 and has not listened, on a UNIX socket alone as with a TCP
    // listener.
    for (db, with_tcp, password, why) in [
        ("c", true, None, format!("{VARIABLE} is not set.")),
        ("c2", false, None, format!("{VARIABLE} is not set.")),
        (
            "d",
            true,
            Some("short"),
            format!("{VARIABLE} is too short: it is shorter than 16 characters."),
        ),
    ] {
        let sock = format!("{db}/sock");
        let listen: &[&str] = if with_tcp { &[tcp, &sock] } else { &[&sock] };
        let mut node = start(&dir, &binary, db, listen, password, &[]);
        let listening = node.listening(listen.len());
        let (code, log) = node.end(listening.is_some());
        assert!(listening.is_none(), "{log}");
        assert_eq!(code, Some(1), "{log}");
        assert!(!log.contains("Listening on"), "{log}");
        assert!(!dir.join(db).join("sock").exists(), "{log}");
        // The help is one message; the console logger writes it on one
        // line (a line break of a message is a space there)
        let last = log.lines().last().unwrap();
        let help = last
            .strip_prefix(ABORTED)
            .unwrap_or_else(|| panic!("{log}"));
        assert!(
            help.starts_with(&format!(
                "This node has no admin passkey and cannot enrol one: {why} "
            )),
            "{log}"
        );
        for part in [
            "A node is administered with a passkey, so it does not start without a way to get one.",
            "  1. Set PSIBASE_ADMIN_ENROLL_PASSWORD to a one-time password of at least 16 characters.",
            "start the node once with --admin-reset-passkey and a new one-time password.",
            "A test node (--insecure-test-mode, on this machine only) needs neither: its UNIX socket is its administrator.",
        ] {
            assert!(help.contains(part), "{part}\n{log}");
        }
        assert!(
            help.ends_with("On no other node is a connection an admin's by where it comes from."),
            "{log}"
        );
    }

    // With a password the node starts and enrolment is armed; from then on
    // it is administered by passkey: a request from the loopback address
    // is not an administrator's, and neither is the same request over the
    // socket. The reset is accepted with a password as well.
    for (db, args) in [("e", &[][..]), ("f", &["--admin-reset-passkey"][..])] {
        let mut node = start(
            &dir,
            &binary,
            db,
            &[tcp, &format!("{db}/sock")],
            Some(PASSWORD),
            args,
        );
        let Some(listeners) = node.listening(2) else {
            let (_, log) = node.end(false);
            panic!("the node did not start:\n{log}");
        };
        let addr = tcp_of(&listeners);
        let sock = dir.join(db).join("sock");
        let state = over_socket(&sock, "/admin-login/state");
        let by_tcp = over_tcp(&addr, "/native/admin/status");
        let by_socket = over_socket(&sock, "/native/admin/status");
        let (code, log) = node.end(true);
        assert_eq!(code, Some(0), "{log}");
        assert_eq!(state.0, 200, "{log}");
        assert!(
            state.1.contains(r#""enrolled":false,"armed":true"#),
            "{}\n{log}",
            state.1
        );
        assert_eq!(by_tcp, (401, "Not authorized".to_string()), "{log}");
        assert_eq!(by_socket, (401, "Not authorized".to_string()), "{log}");
        assert!(
            log.contains("Admin passkey enrolment is armed: the one-time password in"),
            "{log}"
        );
    }
}
