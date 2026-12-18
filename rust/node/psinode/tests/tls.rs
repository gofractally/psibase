//! The binary `psinode-rs` with TLS options (`--listen https://...`,
//! `tls-cert`, `tls-key`): a node that serves over TLS, and a node that
//! does not start because it cannot.
//!
//! The certificate and the keys are the test fixtures of `psinode-http`
//! (`../psinode-http/tests/data/tls`: test keys, they protect nothing).
//! The node-local services are the C++ build's packages
//! (`$PSINODE_CPP_BUILD/share/psibase/packages`); without them the tests
//! print SKIPPED, and under `PSINODE_REQUIRE=1` they fail.

#[path = "common/spawn.rs"]
mod spawn;

use psinode_http::tls::rustls;
use psinode_http::tls::rustls::pki_types::pem::PemObject;
use psinode_http::tls::rustls::pki_types::{CertificateDer, ServerName};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

const LOGGER: &str = "[logger.stderr]\ntype   = console\nfilter = Severity >= info\nformat = [{Severity}]: {Message}\n";

/// A one-time password for the test nodes (16 characters or more).
const ENROL_PASSWORD: &str = "rust-node-test-enrol-password";

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../psinode-http/tests/data/tls")
        .join(name)
}

/// An installation in a new directory: the binary in `bin`, the packages
/// of the C++ build (a link) and a config template with a console logger
/// in `share/psibase`. `None`: no packages on this machine.
fn install(name: &str) -> Option<(tempfile::TempDir, PathBuf)> {
    let packages = std::env::var_os("PSINODE_CPP_BUILD")
        .map(|b| PathBuf::from(b).join("share/psibase/packages"))
        .filter(|p| p.join("index.json").exists());
    let Some(packages) = packages else {
        let what = format!("{name}: no share/psibase/packages/index.json; PSINODE_CPP_BUILD must name the C++ build directory");
        if std::env::var_os("PSINODE_REQUIRE").is_some_and(|v| v == "1") {
            panic!("PSINODE_REQUIRE=1: {what}");
        }
        eprintln!("SKIPPED: {what}");
        return None;
    };
    let dir = tempfile::Builder::new()
        .prefix("psinode-rs-tls-t")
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

fn node(dir: &Path, binary: &Path, args: &[&str]) -> Child {
    let mut command = Command::new(binary);
    command
        .current_dir(dir)
        .arg("db")
        .args(["--host", "psibase.localhost"])
        .args(args)
        .env_remove("PSINODE_RS_PRINT_CONFIG")
        // (the installation is the one this test made, whatever the
        // environment of the run names)
        .env_remove("PSINODE_RS_PREFIX")
        // These nodes listen on TCP: an x-admin with the admin passkey
        // rules starts them only with a passkey or a one-time password to
        // enrol one (gofractally/psibase#2395; tests/admin_start.rs).
        .env("PSIBASE_ADMIN_ENROLL_PASSWORD", ENROL_PASSWORD)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    spawn::spawn(&mut command)
}

/// The node's log to its end, killing the node after `limit`.
fn finish(mut child: Child, limit: Duration) -> (Option<i32>, String) {
    let started = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if started.elapsed() > limit {
            let _ = child.kill();
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let out = child.wait_with_output().unwrap();
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// A key file that is not there, a key that is not the certificate's, and
/// a TLS listener without a certificate: the node logs the error and ends
/// with status 1; it does not run without the listener.
#[test]
fn a_node_that_cannot_use_its_tls_files_does_not_start() {
    let Some((dir, binary)) = install("tls-refused") else {
        return;
    };
    let cert = fixture("cert.pem");
    let cert = cert.to_str().unwrap();
    let other = fixture("other-key.pem");
    let cases: [(&[&str], &str); 4] = [
        (
            &[
                "-l",
                "https://127.0.0.1:0",
                "--tls-cert",
                cert,
                "--tls-key",
                "nosuch.pem",
            ],
            "[error]: use_private_key_file: ",
        ),
        // (C++: `tls-key` not set is the file "")
        (
            &["-l", "https://127.0.0.1:0", "--tls-cert", cert],
            "[error]: use_private_key_file: ",
        ),
        (
            &[
                "-l",
                "https://127.0.0.1:0",
                "--tls-cert",
                cert,
                "--tls-key",
                other.to_str().unwrap(),
            ],
            "[error]: use_private_key_file: ",
        ),
        // As the C++: the files are loaded whether or not anything
        // listens with them.
        (
            &["--tls-cert", "nosuch.pem", "--tls-key", "nosuch.pem"],
            "[error]: use_certificate_chain_file: ",
        ),
    ];
    for (args, expected) in cases {
        let (code, log) = finish(node(dir.path(), &binary, args), Duration::from_secs(120));
        assert_eq!(code, Some(1), "{args:?}\n{log}");
        assert!(log.contains(expected), "{args:?}\n{log}");
        assert!(!log.contains("Listening on"), "{args:?}\n{log}");
        assert!(
            !log.contains("not implemented in psinode-rs yet: tls"),
            "{args:?}\n{log}"
        );
    }
    // Here the C++ node listens and fails every handshake; this one says
    // what is missing.
    let (code, log) = finish(
        node(dir.path(), &binary, &["-l", "https://127.0.0.1:0"]),
        Duration::from_secs(120),
    );
    assert_eq!(code, Some(1), "{log}");
    assert!(
        log.contains(
            "[error]: listen = https://127.0.0.1:0 needs a certificate: set tls-cert and tls-key"
        ),
        "{log}"
    );
}

/// `--listen https://...` with `tls-cert` and `tls-key`: the node serves
/// its status over TLS to a client that trusts the certificate's CA, says
/// nothing about TLS options it does not act on, and stops on SIGTERM.
#[test]
fn a_node_serves_over_tls() {
    let Some((dir, binary)) = install("tls-serve") else {
        return;
    };
    let mut child = node(
        dir.path(),
        &binary,
        &[
            "-l",
            "https://127.0.0.1:0",
            // and a port of plain HTTP, which only redirects
            "-l",
            "127.0.0.1:0",
            "--tls-cert",
            fixture("cert.pem").to_str().unwrap(),
            "--tls-key",
            fixture("key.pem").to_str().unwrap(),
        ],
    );
    // The log, read on a thread: the port is in "Listening on Tcp(...)".
    let stderr = child.stderr.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        let mut log = String::new();
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if let Some(addr) = line.split("Listening on Tcp(").nth(1) {
                let _ = tx.send(addr.trim_end_matches(')').to_string());
            }
            log.push_str(&line);
            log.push('\n');
        }
        log
    });
    let stop = |child: &mut Child| {
        let _ = Command::new("kill")
            .arg("-TERM")
            .arg(child.id().to_string())
            .status();
        let started = Instant::now();
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                return status.code();
            }
            if started.elapsed() > Duration::from_secs(30) {
                let _ = child.kill();
                return None;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    let addr = match rx.recv_timeout(Duration::from_secs(300)) {
        Ok(addr) => addr,
        Err(_) => {
            stop(&mut child);
            panic!("the node did not listen:\n{}", reader.join().unwrap());
        }
    };

    let second = match rx.recv_timeout(Duration::from_secs(60)) {
        Ok(addr) => addr,
        Err(_) => {
            stop(&mut child);
            panic!("the node did not listen twice:\n{}", reader.join().unwrap());
        }
    };
    // Nothing is served over plain HTTP on a port: whichever of the two
    // is the plain one answers a request with the redirect to https and
    // nothing of the node (the other does not speak plain HTTP at all).
    let plainly = |addr: &str| {
        let mut sock = std::net::TcpStream::connect(addr).unwrap();
        sock.set_read_timeout(Some(Duration::from_secs(30)))
            .unwrap();
        let mut answer = String::new();
        let _ = sock.write_all(b"GET /native/admin/status?x=1 HTTP/1.1\r\nHost: x-admin.psibase.localhost:1234\r\nConnection: close\r\n\r\n");
        let _ = sock.read_to_string(&mut answer);
        answer
    };
    let answers = [plainly(&addr), plainly(&second)];
    let (addr, redirect) = match answers[0].starts_with("HTTP/1.1 308") {
        true => (second, &answers[0]),
        false => (addr, &answers[1]),
    };
    if !(redirect.starts_with("HTTP/1.1 308")
        && redirect.contains(
            "\r\nLocation: https://x-admin.psibase.localhost/native/admin/status?x=1\r\n",
        ))
    {
        stop(&mut child);
        panic!("{answers:?}\n{}", reader.join().unwrap());
    }

    let mut roots = rustls::RootCertStore::empty();
    for cert in CertificateDer::pem_file_iter(fixture("ca.pem")).unwrap() {
        roots.add(cert.unwrap()).unwrap();
    }
    let config = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_protocol_versions(&[&rustls::version::TLS13])
    .unwrap()
    .with_root_certificates(roots)
    .with_no_client_auth();
    let name = ServerName::try_from("x-admin.psibase.localhost").unwrap();
    let conn = rustls::ClientConnection::new(Arc::new(config), name).unwrap();
    let sock = std::net::TcpStream::connect(&addr).unwrap();
    sock.set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    let mut stream = rustls::StreamOwned::new(conn, sock);
    let answer = stream
        .write_all(b"GET /native/admin/status HTTP/1.1\r\nHost: x-admin.psibase.localhost\r\nConnection: close\r\n\r\n")
        .and_then(|()| {
            let mut answer = String::new();
            // (The node may close without a close_notify.)
            let _ = stream.read_to_string(&mut answer);
            Ok(answer)
        });
    let code = stop(&mut child);
    let log = reader.join().unwrap();
    let answer = answer.unwrap_or_else(|e| panic!("{e}\n{log}"));
    // The status is the administrator's. With the password set, an x-admin
    // that has the passkey rules does not take a loopback address for one
    // (401, its answer); an older one does (200). Either was served by the
    // node's services over TLS.
    assert!(
        answer.starts_with("HTTP/1.1 200 OK\r\n")
            || answer.starts_with("HTTP/1.1 401 Unauthorized\r\n"),
        "{answer}\n{log}"
    );
    assert_eq!(code, Some(0), "{log}");
    assert!(
        !log.contains("not implemented in psinode-rs yet: tls"),
        "{log}"
    );
    assert!(
        !log.contains("not implemented in psinode-rs yet: listen"),
        "{log}"
    );
}
