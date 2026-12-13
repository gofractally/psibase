//! The binary `psinode-rs` under x-admin's start rules
//! (gofractally/psibase#2395). The rules are the service's, not the node's:
//! a node that listens on a TCP address starts only with an admin passkey
//! or with a one-time password to enrol one in
//! `PSIBASE_ADMIN_ENROLL_PASSWORD`; on a node administered by passkey only
//! the UNIX socket is an administrator by itself; `--admin-reset-passkey`
//! forgets the passkey. What the node must do is let them work: hand the
//! option and the environment to the service, run its start-of-session code
//! before any listener opens, and end with its message and status 1 when it
//! refuses.
//!
//! The node-local services are the C++ build's packages
//! (`$PSINODE_CPP_BUILD/share/psibase/packages`); without them the test
//! prints SKIPPED, and under `PSINODE_REQUIRE=1` it fails. A package may be
//! older than the rules: the test asks the node which it has (`GET
//! /admin-login/state` on the admin host over the UNIX socket: 404 from an
//! x-admin without them) and asserts what that x-admin does. Under
//! `PSINODE_REQUIRE_ADMIN_RULES=1` an old package fails the test.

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

    // A node that listens only on a UNIX socket needs neither a passkey
    // nor a password, and the socket is its administrator. It also says
    // which x-admin the packages have.
    let mut node = start(&dir, &binary, "a", &["a/sock"], None, &[]);
    assert!(node.listening(1).is_some(), "{}", node.log);
    let sock = dir.join("a/sock");
    let (state, _) = over_socket(&sock, "/admin-login/state");
    let (status, _) = over_socket(&sock, "/native/admin/status");
    let (code, log) = node.end(true);
    assert_eq!(status, 200, "{log}");
    assert_eq!(code, Some(0), "{log}");
    let rules = match state {
        200 => true,
        404 => false,
        other => panic!("GET /admin-login/state: {other}\n{log}"),
    };
    if !rules {
        let what = "the packages' x-admin is older than the admin passkey rules";
        if std::env::var_os("PSINODE_REQUIRE_ADMIN_RULES").is_some_and(|v| v == "1") {
            panic!("PSINODE_REQUIRE_ADMIN_RULES=1: {what}");
        }
        eprintln!("NOTE: {what}: asserting what that x-admin does");
    }

    // --admin-reset-passkey is x-admin's option. The node hands it over:
    // a new x-admin takes it, an old one stops the node on it as on any
    // option it does not know. Either way the answer is the service's:
    // the node had opened its database and run the services when it came
    // (its own refusal of an unknown option comes before both).
    let mut node = start(
        &dir,
        &binary,
        "b",
        &["b/sock"],
        None,
        &["--admin-reset-passkey"],
    );
    let listening = node.listening(1);
    let (code, log) = node.end(listening.is_some());
    if rules {
        assert!(listening.is_some(), "{log}");
        assert_eq!(code, Some(0), "{log}");
        assert!(
            log.contains(
                "The admin passkey and every admin session were forgotten (--admin-reset-passkey)"
            ),
            "{log}"
        );
    } else {
        assert!(listening.is_none(), "{log}");
        assert_eq!(code, Some(1), "{log}");
        let last = log.lines().last().unwrap();
        assert_eq!(
            last,
            format!("{ABORTED}Unknown option: --admin-reset-passkey"),
            "{log}"
        );
        assert!(log.contains("[info]: Loading XAdmin\n"), "{log}");
    }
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

    // A TCP listener, no passkey, no password: the node ends with
    // x-admin's help and status 1 and has not listened. (An old x-admin
    // has no such rule: the node starts.)
    for (db, password, why) in [
        ("c", None, format!("{VARIABLE} is not set.")),
        (
            "d",
            Some("short"),
            format!("{VARIABLE} is too short: it is shorter than 16 characters."),
        ),
    ] {
        let mut node = start(
            &dir,
            &binary,
            db,
            &[tcp, &format!("{db}/sock")],
            password,
            &[],
        );
        let listening = node.listening(2);
        let (code, log) = node.end(listening.is_some());
        if !rules {
            assert!(listening.is_some(), "{log}");
            assert_eq!(code, Some(0), "{log}");
            continue;
        }
        assert!(listening.is_none(), "{log}");
        assert_eq!(code, Some(1), "{log}");
        assert!(!log.contains("Listening on"), "{log}");
        assert!(!dir.join(db).join("sock").exists(), "{log}");
        // The help is one message; the console logger writes it on one
        // line (a line break of a message is a space there, in both nodes)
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
            "A node that listens on a TCP address is administered with a passkey, so it does not start without a way to get one.",
            "  1. Set PSIBASE_ADMIN_ENROLL_PASSWORD to a one-time password of at least 16 characters.",
            "start the node once with --admin-reset-passkey and a new one-time password.",
        ] {
            assert!(help.contains(part), "{part}\n{log}");
        }
        assert!(
            help.ends_with("A node that listens only on a UNIX socket needs neither: the socket is its administrator."),
            "{log}"
        );
    }

    // With a password the node starts and enrolment is armed; from then on
    // it is administered by passkey: a request from the loopback address
    // is not an administrator's, the same request over the socket is. (On
    // an old x-admin the variable means nothing and loopback is an
    // administrator.) The reset is accepted with a password as well.
    for (db, args) in [("e", &[][..]), ("f", &["--admin-reset-passkey"][..])] {
        if !rules && !args.is_empty() {
            continue;
        }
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
        assert_eq!(by_socket.0, 200, "{log}");
        if rules {
            assert_eq!(state.0, 200, "{log}");
            assert!(
                state.1.contains(r#""enrolled":false,"armed":true"#),
                "{}\n{log}",
                state.1
            );
            assert_eq!(by_tcp, (401, "Not authorized".to_string()), "{log}");
            assert!(
                log.contains("Admin passkey enrolment is armed: the one-time password in"),
                "{log}"
            );
        } else {
            assert_eq!(by_tcp.0, 200, "{log}");
        }
    }
}
