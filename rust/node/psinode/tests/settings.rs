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
        let dir = std::env::temp_dir().join(format!(
            "psinode-rs-integ-settings-{}-{}",
            name,
            std::process::id()
        ));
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
            "--proof-timeout-ms",
            "100",
            "-p",
            "prod",
            "-k",
            "Kyub4biUBYJewCxHNQm6TZT2WPPHRwaCheSCxrKtbZGRrGqTiuZW",
            "--passphrase-file",
            "pass.txt",
            "-l",
            "db/sock",
            "-l",
            "127.0.0.1:8080",
            "-l",
            "https://[::1]:8443",
            "--mount",
            "files:/mnt",
            "--database-template",
            "XDefault",
            "--database-cache-policy",
            "disabled",
            "--database-sync",
            "flush",
            "--database-max-size",
            "2 GiB",
            "--database-min-free-space",
            "500MB",
            "--tls-trustfile",
            "ca.pem",
            "--tls-cert",
            "cert.pem",
            "--tls-key",
            "key.pem",
            "--pkcs11-module",
            "/usr/lib/softhsm.so",
            "--http-timeout",
            "9",
            "--service-threads",
            "2",
            "--max-websockets",
            "5",
            "--socket-lag-budget",
            "7",
            "--ui-events",
            "off",
            "--transaction-traces",
            "off",
            "--usage-metering",
            "off",
            "--usage-trusted-proxy",
            "10.0.0.0/8",
            "--usage-max-records",
            "10",
            "--usage-retention-base",
            "11",
            "--usage-retention-per-unit",
            "12",
            "--usage-retention-max",
            "13",
            "--usage-window",
            "14",
            "--usage-flush-interval",
            "15",
            "--vm-engine",
            "wasmtime",
            "--debug-services",
            "--host",
            "h.localhost",
            "--p2p",
            "--peer",
            "/tmp/a/socket",
            "--peer=localhost:8080",
            "--status-interval",
            "2",
            "--reconnect-seconds",
            "3",
            "--stop-at-block",
            "9",
            "--artifacts",
            "none",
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
    assert_eq!(
        (
            settings.status_interval,
            settings.reconnect_seconds,
            settings.stop_at_block
        ),
        (2, 3, Some(9))
    );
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
    assert!(!settings
        .not_implemented
        .iter()
        .any(|text| text.starts_with("usage-")));
    assert!(settings.not_implemented.contains(&"listen = 127.0.0.1:8080 (no HTTP server: the installation has no share/psibase/packages; a unix socket serves GET /native/admin/status)".to_string()));
    // T23: the node produces as `producer`, signs with `key`, and bounds
    // the proofs of queued transactions by `proof-timeout-ms`.
    assert_eq!(settings.producer, "prod".parse().unwrap());
    assert_eq!(settings.proof_timeout_ms, 100);
    assert!(!settings
        .not_implemented
        .iter()
        .any(|text| text.starts_with("producer") || text.starts_with("key")));
}

#[test]
fn the_consensus_record_options_are_not_named() {
    let scratch = Scratch::new("consensus-record-options");
    let (options, startup) = read(
        &scratch,
        &[
            "db",
            "--skip-consensus-record-wait",
            "--consensus-record-wait-min",
            "5",
            "--consensus-record-wait-max",
            "10",
        ],
    );
    let settings = Settings::new(&options, &startup, None).unwrap();
    assert!(
        !settings
            .not_implemented
            .iter()
            .any(|text| text.contains("consensus-record")),
        "{:?}",
        settings.not_implemented
    );
}

#[test]
fn defaults_and_empty_values_are_not_named() {
    let scratch = Scratch::new("defaults");
    let (options, startup) = read(&scratch, &["db"]);
    let settings = Settings::new(&options, &startup, None).unwrap();
    assert!(
        settings.not_implemented.is_empty(),
        "{:?}",
        settings.not_implemented
    );
    assert_eq!(settings.db.sync, Durability::None);
    assert_eq!(settings.db.min_free_bytes, 1 << 30);
    assert_eq!(settings.artifacts, Some(scratch.0.join("db/native-aot-rs")));
    assert!(settings.peers.is_empty() && settings.local_sockets.is_empty());
    assert_eq!(psinode::run::check_keys(&options), Ok(0));

    // With the value that means "none", the C++ node does what this node
    // does: nothing to name. A producer name that is no account name is no
    // producer.
    let (options, startup) = read(
        &scratch,
        &[
            "db",
            "-p",
            "",
            "--passphrase-file",
            "",
            "--database-template",
            "",
            "--p2p=off",
        ],
    );
    let settings = Settings::new(&options, &startup, None).unwrap();
    assert!(
        settings.not_implemented.is_empty(),
        "{:?}",
        settings.not_implemented
    );
    let (options, startup) = read(&scratch, &["db", "-p", "Not An Account"]);
    assert!(Settings::new(&options, &startup, None)
        .unwrap()
        .not_implemented
        .is_empty());

    // The config file's peers, unless the command line has its own
    std::fs::write(
        scratch.0.join("db/config"),
        "peer = /tmp/p/socket\npeer = example.org:8080\np2p = on\n",
    )
    .unwrap();
    let (options, startup) = read(&scratch, &["db"]);
    let settings = Settings::new(&options, &startup, None).unwrap();
    assert_eq!(settings.peers, ["/tmp/p/socket", "example.org:8080"]);
    // `p2p` is x-peers' option: nobody takes incoming peers in a node
    // without the node-local services; with them nothing is left to name.
    assert_eq!(
        settings.not_implemented,
        ["p2p = on (no HTTP server: no incoming peer connections)"]
    );
    let with_services =
        Settings::new(&options, &startup, Some(scratch.0.join("packages"))).unwrap();
    assert!(
        with_services.not_implemented.is_empty(),
        "{:?}",
        with_services.not_implemented
    );
    assert_eq!(with_services.peers, ["/tmp/p/socket", "example.org:8080"]);
    let (options, startup) = read(&scratch, &["db", "--peer", "/tmp/q/socket"]);
    assert_eq!(
        Settings::new(&options, &startup, None).unwrap().peers,
        ["/tmp/q/socket"]
    );

    // What x-admin does not know stops the node
    let (options, startup) = read(&scratch, &["db", "--stat", "1"]);
    assert_eq!(
        Settings::new(&options, &startup, None).err().unwrap(),
        "Unknown option: --stat"
    );
    // (with services, in the words of the C++ node's log when x-admin aborts)
    assert_eq!(
        Settings::new(&options, &startup, Some(scratch.0.join("packages")))
            .err()
            .unwrap(),
        "startSession failed: Unknown option: --stat"
    );
    // --admin-reset-passkey is x-admin's own: it passes
    let (options, startup) = read(&scratch, &["db", "--admin-reset-passkey"]);
    assert!(Settings::new(&options, &startup, None).is_ok());
    assert_eq!(
        options.service.argv.as_deref().unwrap(),
        ["--admin-reset-passkey"]
    );
}

/// With the node-local services of an installation the node serves HTTP:
/// plain listeners, `host`, `http-timeout` and `database-template` are
/// acted on, and so are `service-threads` and the thread options of
/// `psinode-rs` (plan T32); a TLS listener is one of the HTTP server's,
/// with `tls-cert` and `tls-key`, and the node does not start with a TLS
/// listener and no certificate. `tls-trustfile` is whom the node trusts
/// when it connects with TLS.
#[test]
fn with_local_services_the_http_options_are_acted_on() {
    let scratch = Scratch::new("http");
    let (options, startup) = read(
        &scratch,
        &[
            "db",
            "-l",
            "db/sock",
            "-l",
            "127.0.0.1:8080",
            "-l",
            "https://[::1]:8443",
            "--host",
            "h.localhost",
            "--tls-cert",
            "cert.pem",
            "--tls-key",
            "keys/key.pem",
            "--tls-trustfile",
            "ca.pem",
            "--http-timeout",
            "9",
            "--service-threads",
            "2",
            "--database-template",
            "XDefault",
            "--mount",
            "files:/mnt",
            "--query-threads",
            "3",
            "--query-inline-budget",
            "1500",
            "--query-queue-size",
            "8",
            "--node-queue-size",
            "16",
            "--connection-idle-buffer",
            "512",
            "--connection-send-buffer",
            "32768",
            "--connection-recv-buffer",
            "8192",
        ],
    );
    let settings = Settings::new(&options, &startup, Some(scratch.0.join("packages"))).unwrap();
    assert_eq!(settings.not_implemented, Vec::<String>::new());
    assert_eq!(settings.tls_trustfiles, [scratch.0.join("ca.pem")]);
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
        Settings::new(&bare, &bare_startup, Some(scratch.0.join("packages")))
            .err()
            .as_deref(),
        Some("listen = https://[::1]:8443 needs a certificate: set tls-cert and tls-key")
    );
    // A node asked only to dump its state opens no listener: the same
    // listener (the template's, in a directory nobody configured) does
    // not stop it.
    let (dump, dump_startup) = read(
        &scratch,
        &["db", "-l", "https://[::1]:8443", "--dump-state", "out"],
    );
    assert!(Settings::new(&dump, &dump_startup, Some(scratch.0.join("packages"))).is_ok());
    assert_eq!(settings.service_threads, 2);
    // `service-threads`: every HTTP thread, every run thread (as many, at
    // most 2) and every query thread holds a session of the store, which
    // has 64 with 4 kept for the node and 3 for the engine itself. A number that fits starts; one that does not is
    // refused with the arithmetic, not cut down. 0 is taken as 1.
    let threads = |n: &str, queries: &str| {
        let (options, startup) = read(
            &scratch,
            &[
                "db",
                "-l",
                "db/sock",
                "--service-threads",
                n,
                "--query-threads",
                queries,
            ],
        );
        Settings::new(&options, &startup, Some(scratch.0.join("packages")))
            .map(|s| s.service_threads)
    };
    assert_eq!(threads("0", "2"), Ok(1));
    assert_eq!(threads("1", "2"), Ok(1));
    assert_eq!(threads("28", "2"), Ok(28));
    assert_eq!(threads("31", "2"), Ok(31));
    // The boundary with two query threads: 2 + 51 + 2 + 2 = 57 (the block
    // thread and the thread of the run queue and the WebSockets first), of
    // the store's 64 less 3 of the engine's own and 4 of the node's.
    assert_eq!(threads("51", "2"), Ok(51));
    assert_eq!(
        threads("52", "2").err().as_deref(),
        Some("service-threads = 52 with query-threads = 2 needs 58 database sessions (the block thread, the thread of the run queue and the WebSockets, 52 HTTP threads, 2 run threads, 2 query threads) and the store has 57 for them (64 less 3 of the engine's own and 4 of the node's): service-threads may be at most 51 with query-threads = 2")
    );
    assert_eq!(threads("53", "0"), Ok(53));
    assert!(threads("54", "0")
        .unwrap_err()
        .ends_with("service-threads may be at most 53 with query-threads = 0"));
    assert!(threads("60", "2")
        .unwrap_err()
        .starts_with("service-threads = 60 with query-threads = 2 needs 66 database sessions"));
    // One service thread has one run thread: 2 + 1 + 1 + 53 = 57.
    assert_eq!(threads("1", "53"), Ok(1));
    assert!(threads("1", "54")
        .unwrap_err()
        .ends_with("service-threads may be at most 0 with query-threads = 54"));
    // Without local services no thread but the node thread executes.
    let (options, startup) = read(&scratch, &["db", "--service-threads", "60"]);
    assert_eq!(
        Settings::new(&options, &startup, None).map(|s| s.service_threads),
        Ok(60)
    );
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

/// `psinode` cannot be made to hand its transactions to anybody, and what
/// a program that links it may ask for is compiled only with the feature
/// `embedding`, which nothing in the node workspace turns on (this test is
/// built as the node is, and fails if that changes). It skips the proofs of
/// received blocks in one case, which it is asked for by name: started
/// with `--block-proofs none`, to take blocks without their proofs sections
/// (doc/consensus/block-sections.md; the tests below).
#[cfg(not(feature = "embedding"))]
#[test]
fn psinode_hands_its_transactions_to_nobody_and_skips_proofs_only_when_asked_by_name() {
    // The feature is off in this build of the workspace, and belongs to no
    // default set.
    let manifest = include_str!("../Cargo.toml");
    assert!(manifest.contains("\nembedding = [\"psinode-native/embedding\"]\n"));
    assert!(!manifest.contains("default = ["));
    // Everything an embedder reaches is behind it: each of these is
    // declared right under the feature's `cfg`.
    let gated = |source: &str, declaration: &str| {
        let at = source
            .find(declaration)
            .unwrap_or_else(|| panic!("{declaration} is declared"));
        assert_eq!(
            source.matches(declaration).count(),
            1,
            "{declaration}: once"
        );
        let before = source[..at].trim_end();
        let before = before
            .strip_suffix("#[derive(Clone, Default)]")
            .or(before.strip_suffix("#[derive(Clone)]"))
            .unwrap_or(before);
        assert!(
            before
                .trim_end()
                .ends_with("#[cfg(feature = \"embedding\")]"),
            "{declaration} is behind the feature"
        );
    };
    let run = include_str!("../src/run.rs");
    for declaration in [
        "pub struct Forwarder",
        "pub struct Embedding {",
        "impl Embedding {",
        "pub fn run_embedded(",
    ] {
        gated(run, declaration);
    }
    gated(
        include_str!("../src/producer.rs"),
        "pub forward_when_not_producing:",
    );
    // The node's main calls `run`, which has no embedding to give.
    let main = include_str!("../src/main.rs");
    assert!(main.contains("psinode::run::run("));
    assert!(!main.contains("run_embedded") && !main.contains("Embedding"));
    // And nothing options, the config file or an admin route reach
    // (`Settings`) names any of it.
    let settings_source = include_str!("../src/settings.rs");
    for word in [
        "verify_transaction_proofs",
        "trust_producers",
        "forward_to_producers",
        "Forwarder",
        "Embedding",
    ] {
        assert!(!settings_source.contains(word), "{word} is not a setting");
    }
    let help = format!("{}{}", options::help_text(), options::rust_only_help()).to_lowercase();
    for word in [
        "proof-verif",
        "skip-proof",
        "trust-producer",
        "light",
        "forward-to",
    ] {
        assert!(!help.contains(word), "an option named like {word}");
    }
    // The one option that is about proofs, and its two values.
    assert_eq!(help.matches("--block-proofs").count(), 1);
    assert!(!settings_source.contains("trust_producers_for_transaction_proofs"));
}

/// `--block-proofs`: `keep` unless `none` is given, and nothing else is a
/// value.
#[test]
fn block_proofs_is_keep_unless_none_is_given() {
    let scratch = Scratch::new("block-proofs");
    let settings = |args: &[&str]| {
        let (options, startup) = read(&scratch, args);
        Settings::new(&options, &startup, None).unwrap()
    };
    assert!(!settings(&["db"]).without_proofs);
    assert!(!settings(&["db", "--block-proofs", "keep"]).without_proofs);
    assert!(settings(&["db", "--block-proofs", "none"]).without_proofs);
    assert!(settings(&["db", "--block-proofs=none"]).without_proofs);
    // In the config file, as the node's other options; the command line wins.
    std::fs::create_dir_all(scratch.0.join("dbc")).unwrap();
    std::fs::write(
        scratch.0.join("dbc").join("config"),
        "block-proofs = none\n",
    )
    .unwrap();
    assert!(settings(&["dbc"]).without_proofs);
    assert!(!settings(&["dbc", "--block-proofs", "keep"]).without_proofs);
    std::fs::write(
        scratch.0.join("dbc").join("config"),
        "block-proofs = keep\n",
    )
    .unwrap();
    assert!(!settings(&["dbc"]).without_proofs);
    assert!(settings(&["dbc", "--block-proofs", "none"]).without_proofs);
    std::fs::write(
        scratch.0.join("dbc").join("config"),
        "block-proofs = some\n",
    )
    .unwrap();
    let argv = vec!["dbc".to_string()];
    let env = Environment {
        current_dir: scratch.0.clone(),
        prefix: scratch.0.join("no-installation"),
        passphrase: None,
    };
    assert!(
        !matches!(options::parse(&argv, &env), Outcome::Run(_)),
        "some is no value in the file either"
    );
    let env = Environment {
        current_dir: scratch.0.clone(),
        prefix: scratch.0.join("no-installation"),
        passphrase: None,
    };
    let argv: Vec<String> = ["db", "--block-proofs", "some"]
        .iter()
        .map(|a| a.to_string())
        .collect();
    assert!(
        !matches!(options::parse(&argv, &env), Outcome::Run(_)),
        "some is no value"
    );
}

/// A node that may sign is not run without the proofs sections of blocks:
/// refused before anything is opened, with a producer's name or with a
/// key. A node that only follows is taken.
#[test]
fn a_node_that_may_sign_is_not_run_without_the_proofs_of_blocks() {
    use psinode::run::{refuse_signing_without_proofs, WITHOUT_PROOFS_MAY_NOT_SIGN};
    let scratch = Scratch::new("without-proofs");
    let settings = |(options, startup): &(Box<options::Options>, Startup)| {
        Settings::new(options, startup, None).unwrap()
    };
    let follower = read(&scratch, &["db", "--block-proofs", "none"]);
    assert!(refuse_signing_without_proofs(&follower.0, &settings(&follower)).is_ok());
    // With the proofs: anybody.
    let producer = read(&scratch, &["db", "--producer", "prod"]);
    assert!(refuse_signing_without_proofs(&producer.0, &settings(&producer)).is_ok());
    // Without: not a node with a producer's name,
    let producer = read(
        &scratch,
        &["db", "--producer", "prod", "--block-proofs", "none"],
    );
    assert_eq!(
        refuse_signing_without_proofs(&producer.0, &settings(&producer)),
        Err(WITHOUT_PROOFS_MAY_NOT_SIGN.to_string())
    );
    // whichever way it was said: in the config file with the name on the
    // command line, or both in the file,
    std::fs::create_dir_all(scratch.0.join("dbc")).unwrap();
    std::fs::write(
        scratch.0.join("dbc").join("config"),
        "block-proofs = none\n",
    )
    .unwrap();
    let in_file = read(&scratch, &["dbc", "--producer", "prod"]);
    assert_eq!(
        refuse_signing_without_proofs(&in_file.0, &settings(&in_file)),
        Err(WITHOUT_PROOFS_MAY_NOT_SIGN.to_string())
    );
    std::fs::write(
        scratch.0.join("dbc").join("config"),
        "producer = prod\nblock-proofs = none\n",
    )
    .unwrap();
    let in_file = read(&scratch, &["dbc"]);
    assert_eq!(
        refuse_signing_without_proofs(&in_file.0, &settings(&in_file)),
        Err(WITHOUT_PROOFS_MAY_NOT_SIGN.to_string())
    );
    // (and the command line can take it back)
    let in_file = read(&scratch, &["dbc", "--block-proofs", "keep"]);
    assert!(refuse_signing_without_proofs(&in_file.0, &settings(&in_file)).is_ok());
    // and `run` says so before it opens anything.
    let run = psinode::run::run(
        &producer.0,
        &producer.1,
        &settings(&producer),
        &scratch.0.join("no-template"),
        Vec::new(),
    );
    assert_eq!(run, Err(WITHOUT_PROOFS_MAY_NOT_SIGN.to_string()));
    assert!(
        !scratch.0.join("db").join("state").exists(),
        "nothing was opened"
    );
    assert!(
        !scratch
            .0
            .join("db")
            .join(psinode::run::UNVERIFIED_MARKER)
            .exists(),
        "nor marked"
    );
}

/// A database that was followed without verifying transaction proofs is
/// marked, and a node that may sign does not run on it.
#[test]
fn a_node_that_may_sign_does_not_open_a_database_that_was_followed_without_proofs() {
    use psinode::run::{refuse_unverified_database, UNVERIFIED_MARKER};
    let scratch = Scratch::new("marker");
    let follower = read(&scratch, &["db"]);
    let producer = read(&scratch, &["db", "--producer", "prod"]);
    let settings = |(options, startup): &(Box<options::Options>, Startup)| {
        Settings::new(options, startup, None).unwrap()
    };
    // Not marked: anybody.
    assert!(refuse_unverified_database(&follower.0, &settings(&follower)).is_ok());
    assert!(refuse_unverified_database(&producer.0, &settings(&producer)).is_ok());
    // Marked: a follower still, a node with a producer's name not, and
    // `run` says so before it opens anything.
    std::fs::write(scratch.0.join("db").join(UNVERIFIED_MARKER), "").unwrap();
    assert!(refuse_unverified_database(&follower.0, &settings(&follower)).is_ok());
    let refused = refuse_unverified_database(&producer.0, &settings(&producer)).unwrap_err();
    assert!(
        refused.contains(UNVERIFIED_MARKER) && refused.contains("without verifying"),
        "{refused}"
    );
    let run = psinode::run::run(
        &producer.0,
        &producer.1,
        &settings(&producer),
        &scratch.0.join("no-template"),
        Vec::new(),
    );
    assert!(run.is_err_and(|e| e.contains(UNVERIFIED_MARKER)));
    assert!(
        !scratch.0.join("db").join("state").exists(),
        "nothing was opened"
    );
}

/// An embedded follower gets no endpoint that adds a key or boots a chain.
#[test]
fn an_embedded_follower_has_no_endpoint_that_makes_a_producer_of_it() {
    use psinode::producer::{install_native_endpoints, HubHooks, EMBEDDED_FOLLOWER};
    let (events, _loop_side) = tokio::sync::mpsc::unbounded_channel();
    let hooks = |follower_only| HubHooks {
        prover: Default::default(),
        config_path: PathBuf::from("/nonexistent/config"),
        follower_only,
        events: events.clone(),
        vault: None,
    };
    // A node: both are installed.
    let mut http = psinode_http::handle_request::HttpConfig::new(0, None);
    install_native_endpoints(&mut http, &hooks(false));
    assert!(http.new_key.is_some() && http.push_boot.is_some() && http.get_keys.is_some());
    // An embedded follower: neither (the server answers 404), whatever was
    // there before; the key list can still be read.
    install_native_endpoints(&mut http, &hooks(true));
    assert!(http.new_key.is_none(), "no endpoint adds a key");
    assert!(http.push_boot.is_none(), "no endpoint boots a chain");
    assert!(http.get_keys.is_some());
    assert!(EMBEDDED_FOLLOWER.contains("no producer's name, key or state"));
}

/// What an embedding program may ask of the node is refused to a node that
/// may sign. (Built with `--features embedding`, as an embedder builds.)
#[cfg(feature = "embedding")]
#[test]
fn an_embedding_is_refused_to_a_node_that_may_sign() {
    use psinode::run::{Embedding, Forwarder};
    let default = Embedding::default();
    assert!(default.is_default());
    let light = Embedding {
        trust_producers_for_transaction_proofs: true,
        forward_to_producers: None,
    };
    let forwarding = Embedding {
        trust_producers_for_transaction_proofs: false,
        forward_to_producers: Some(Forwarder(std::sync::Arc::new(|_| {}))),
    };
    let scratch = Scratch::new("embedding");
    let (options, startup) = read(&scratch, &["db"]);
    let settings = Settings::new(&options, &startup, None).unwrap();
    assert!(light.check(&options, &settings).is_ok());
    assert!(forwarding.check(&options, &settings).is_ok());
    let (options, startup) = read(&scratch, &["db", "--producer", "prod"]);
    let settings = Settings::new(&options, &startup, None).unwrap();
    assert!(default.check(&options, &settings).is_ok());
    for embedding in [&light, &forwarding] {
        assert!(embedding.check(&options, &settings).is_err());
        let refused = psinode::run::run_embedded(
            &options,
            &startup,
            &settings,
            &scratch.0.join("no-template"),
            Vec::new(),
            embedding.clone(),
        );
        assert!(refused.is_err_and(|e| e.contains("cannot be run as an embedded follower")));
        assert!(
            !scratch.0.join("db").join("state").exists(),
            "nothing was opened"
        );
        assert!(
            !scratch
                .0
                .join("db")
                .join(psinode::run::UNVERIFIED_MARKER)
                .exists(),
            "nothing was marked"
        );
    }
}
