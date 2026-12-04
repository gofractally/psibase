//! What the node does with its options (`psinode::settings`): which it acts
//! on and which it names as not implemented. Nothing is started.

use psinode::options::{self, Environment, Outcome};
use psinode::settings::Settings;
use psinode::startup::{prepare, Startup};
use psinode_storage::Durability;
use std::path::PathBuf;

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!("psinode-rs-integ-settings-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("db")).unwrap();
        Scratch(std::fs::canonicalize(dir).unwrap())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn read(scratch: &Scratch, args: &[&str]) -> (Box<options::Options>, Startup) {
    let env = Environment {
        current_dir: scratch.0.clone(),
        prefix: scratch.0.join("no-installation"),
        passphrase: None,
    };
    let argv: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    let Outcome::Run(options) = options::parse(&argv, &env) else {
        panic!("{args:?} is not read");
    };
    let startup = prepare(&options, &env.current_dir, None, None).unwrap();
    (options, startup)
}

/// Every option of the C++ `psinode` given at once: each is acted on or
/// named, none is dropped. (A new option of the C++ that is added to the
/// table and not to `settings::IMPLEMENTED` is named too: that is the
/// default.)
#[test]
fn every_option_is_acted_on_or_named() {
    let scratch = Scratch::new("all");
    for file in ["pass.txt", "ca.pem", "cert.pem", "key.pem"] {
        std::fs::write(scratch.0.join(file), "x\n").unwrap();
    }
    let (options, startup) = read(
        &scratch,
        &[
            "db",
            "--proof-timeout-ms", "100",
            "-p", "prod",
            "-k", "Kyub4biUBYJewCxHNQm6TZT2WPPHRwaCheSCxrKtbZGRrGqTiuZW",
            "--passphrase-file", "pass.txt",
            "-l", "db/sock",
            "-l", "127.0.0.1:8080",
            "-l", "https://[::1]:8443",
            "--mount", "files:/mnt",
            "--database-template", "XDefault",
            "--database-cache-policy", "disabled",
            "--database-sync", "flush",
            "--database-max-size", "2 GiB",
            "--database-min-free-space", "500MB",
            "--tls-trustfile", "ca.pem",
            "--tls-cert", "cert.pem",
            "--tls-key", "key.pem",
            "--pkcs11-module", "/usr/lib/softhsm.so",
            "--http-timeout", "9",
            "--service-threads", "2",
            "--max-websockets", "5",
            "--socket-lag-budget", "7",
            "--ui-events", "off",
            "--transaction-traces", "off",
            "--usage-metering", "off",
            "--usage-trusted-proxy", "10.0.0.0/8",
            "--usage-max-records", "10",
            "--usage-retention-base", "11",
            "--usage-retention-per-unit", "12",
            "--usage-retention-max", "13",
            "--usage-window", "14",
            "--usage-flush-interval", "15",
            "--vm-engine", "wasmtime",
            "--debug-services",
            "--host", "h.localhost",
            "--p2p",
            "--peer", "/tmp/a/socket",
            "--peer=localhost:8080",
            "--status-interval", "2",
            "--reconnect-seconds", "3",
            "--stop-at-block", "9",
            "--artifacts", "none",
        ],
    );
    let settings = Settings::new(&options, &startup, None).unwrap();

    // Acted on
    assert_eq!(settings.database, scratch.0.join("db"));
    assert_eq!(settings.db.sync, Durability::Flush);
    assert_eq!(settings.sync_name, "flush");
    assert_eq!(settings.db.max_bytes, 2 << 30);
    assert_eq!(settings.db.min_free_bytes, 500_000_000);
    // The C++ sizing hints
    assert_eq!(settings.db.hot_bytes, 32 << 20);
    assert_eq!(settings.local_sockets, [scratch.0.join("db/sock")]);
    assert_eq!(settings.peers, ["/tmp/a/socket", "localhost:8080"]);
    assert_eq!((settings.status_interval, settings.reconnect_seconds, settings.stop_at_block), (2, 3, Some(9)));
    assert_eq!(settings.artifacts, None);
    // The key proves its own claim
    assert_eq!(psinode::run::check_keys(&options), Ok(1));

    // Named: everything else, each once
    let named: Vec<&str> = settings
        .not_implemented
        .iter()
        .map(|text| text.split([' ', '=']).next().unwrap())
        .collect();
    let mut sorted: Vec<&str> = named;
    sorted.sort_unstable();
    assert_eq!(
        sorted,
        [
            "database-template",
            "debug-services",
            "host",
            "http-timeout",
            "listen",
            "listen",
            "max-websockets",
            "mount",
            "p2p",
            "passphrase-file",
            "pkcs11-module",
            "service-threads",
            "socket-lag-budget",
            "tls-cert",
            "tls-key",
            "tls-trustfile",
            "transaction-traces",
            "ui-events",
        ]
    );
    // Usage metering runs with or without an HTTP server (posted runs are
    // charged): the `usage-*` options are acted on, none is named.
    assert!(!settings.not_implemented.iter().any(|text| text.starts_with("usage-")));
    assert!(settings.not_implemented.contains(&"listen = 127.0.0.1:8080 (no HTTP server: the installation has no share/psibase/packages; a unix socket serves GET /native/admin/status)".to_string()));
    // T23: the node produces as `producer`, signs with `key`, and bounds
    // the proofs of queued transactions by `proof-timeout-ms`.
    assert_eq!(settings.producer, "prod".parse().unwrap());
    assert_eq!(settings.proof_timeout_ms, 100);
    assert!(!settings.not_implemented.iter().any(|text| text.starts_with("producer") || text.starts_with("key")));
}

#[test]
fn defaults_and_empty_values_are_not_named() {
    let scratch = Scratch::new("defaults");
    let (options, startup) = read(&scratch, &["db"]);
    let settings = Settings::new(&options, &startup, None).unwrap();
    assert!(settings.not_implemented.is_empty(), "{:?}", settings.not_implemented);
    assert_eq!(settings.db.sync, Durability::None);
    assert_eq!(settings.db.min_free_bytes, 1 << 30);
    assert_eq!(settings.artifacts, Some(scratch.0.join("db/native-aot-rs")));
    assert!(settings.peers.is_empty() && settings.local_sockets.is_empty());
    assert_eq!(psinode::run::check_keys(&options), Ok(0));

    // With the value that means "none", the C++ node does what this node
    // does: nothing to name. A producer name that is no account name is no
    // producer.
    let (options, startup) = read(&scratch, &["db", "-p", "", "--passphrase-file", "", "--database-template", "", "--p2p=off"]);
    let settings = Settings::new(&options, &startup, None).unwrap();
    assert!(settings.not_implemented.is_empty(), "{:?}", settings.not_implemented);
    let (options, startup) = read(&scratch, &["db", "-p", "Not An Account"]);
    assert!(Settings::new(&options, &startup, None).unwrap().not_implemented.is_empty());

    // The config file's peers, unless the command line has its own
    std::fs::write(scratch.0.join("db/config"), "peer = /tmp/p/socket\npeer = example.org:8080\np2p = on\n").unwrap();
    let (options, startup) = read(&scratch, &["db"]);
    let settings = Settings::new(&options, &startup, None).unwrap();
    assert_eq!(settings.peers, ["/tmp/p/socket", "example.org:8080"]);
    // `p2p` is x-peers' option: nobody takes incoming peers in a node
    // without the node-local services; with them nothing is left to name.
    assert_eq!(settings.not_implemented, ["p2p = on (no HTTP server: no incoming peer connections)"]);
    let with_services = Settings::new(&options, &startup, Some(scratch.0.join("packages"))).unwrap();
    assert!(with_services.not_implemented.is_empty(), "{:?}", with_services.not_implemented);
    assert_eq!(with_services.peers, ["/tmp/p/socket", "example.org:8080"]);
    let (options, startup) = read(&scratch, &["db", "--peer", "/tmp/q/socket"]);
    assert_eq!(Settings::new(&options, &startup, None).unwrap().peers, ["/tmp/q/socket"]);

    // What x-admin does not know stops the node
    let (options, startup) = read(&scratch, &["db", "--stat", "1"]);
    assert_eq!(Settings::new(&options, &startup, None).err().unwrap(), "Unknown option: --stat");
    // (with services, in the words of the C++ node's log when x-admin aborts)
    assert_eq!(
        Settings::new(&options, &startup, Some(scratch.0.join("packages"))).err().unwrap(),
        "service 'x-admin' aborted with message: Unknown option: --stat"
    );
    // --admin-reset-passkey is x-admin's own: it passes
    let (options, startup) = read(&scratch, &["db", "--admin-reset-passkey"]);
    assert!(Settings::new(&options, &startup, None).is_ok());
    assert_eq!(options.service.argv.as_deref().unwrap(), ["--admin-reset-passkey"]);
}

/// With the node-local services of an installation the node serves HTTP:
/// plain listeners, `host`, `http-timeout` and `database-template` are
/// acted on, and so are `service-threads` and the thread options of
/// `psinode-rs` (plan T32); a TLS listener is one of the HTTP server's,
/// with `tls-cert` and `tls-key`, and the node does not start with a TLS
/// listener and no certificate. `tls-trustfile` (outgoing TLS) is still
/// named.
#[test]
fn with_local_services_the_http_options_are_acted_on() {
    let scratch = Scratch::new("http");
    let (options, startup) = read(
        &scratch,
        &[
            "db", "-l", "db/sock", "-l", "127.0.0.1:8080", "-l", "https://[::1]:8443", "--host", "h.localhost",
            "--tls-cert", "cert.pem", "--tls-key", "keys/key.pem", "--tls-trustfile", "ca.pem",
            "--http-timeout", "9", "--service-threads", "2", "--database-template", "XDefault", "--mount", "files:/mnt",
            "--query-threads", "3", "--query-inline-budget", "1500", "--query-queue-size", "8", "--node-queue-size", "16",
            "--connection-idle-buffer", "512", "--connection-send-buffer", "32768", "--connection-recv-buffer", "8192",
        ],
    );
    let settings = Settings::new(&options, &startup, Some(scratch.0.join("packages"))).unwrap();
    assert_eq!(
        settings.not_implemented,
        ["mount", "tls-trustfile"]
    );
    assert_eq!(
        settings.http_listen,
        [
            psinode_http::server::ListenSpec::Local(scratch.0.join("db/sock")),
            psinode_http::server::ListenSpec::Tcp("127.0.0.1:8080".parse().unwrap()),
            psinode_http::server::ListenSpec::Tls("[::1]:8443".parse().unwrap()),
        ]
    );
    assert_eq!(
        settings.tls,
        Some(psinode::settings::TlsFiles {
            certificate: scratch.0.join("cert.pem"),
            key: scratch.0.join("keys/key.pem"),
        })
    );
    // Without a certificate a TLS listener cannot answer: no start.
    let (bare, bare_startup) = read(&scratch, &["db", "-l", "https://[::1]:8443"]);
    assert_eq!(
        Settings::new(&bare, &bare_startup, Some(scratch.0.join("packages"))).err().as_deref(),
        Some("listen = https://[::1]:8443 needs a certificate: set tls-cert and tls-key")
    );
    assert_eq!(settings.service_threads, 2);
    assert_eq!(
        settings.threads,
        psinode_options::options::ThreadOptions {
            query_threads: 3,
            query_inline_budget_us: 1500,
            query_queue_size: 8,
            node_queue_size: 16,
            connection_idle_buffer: 512,
            connection_send_buffer: 32768,
            connection_recv_buffer: 8192,
        }
    );
}
