//! What the node does with its options: the part of `main` and `run`
//! (`programs/psinode/main.cpp:1588-1760`, `:2740-2760`) between reading
//! the options (`psinode-options`) and running.
//!
//! Every option of the C++ `psinode` is read as the C++ reads it. Those
//! whose subsystem `psinode-rs` does not have yet are listed by
//! [`Settings::not_implemented`] and reported in the log when the node
//! starts ("not implemented in psinode-rs yet: <option>"); none is ignored
//! silently. The table of which is which is in `NOTES.md`, "The options".

use psinode_options::listen::ListenSpec;
use psinode_options::options::{AdminOptions, Options};
use psinode_options::startup::Startup;
use psinode_storage::{DatabaseConfig, Durability};
use std::path::PathBuf;

/// The phrase the log uses for an option that is read and not acted on.
pub const NOT_IMPLEMENTED: &str = "not implemented in psinode-rs yet";

/// The options of the C++ `psinode` that `psinode-rs` acts on. Everything
/// else that is given is reported.
pub const IMPLEMENTED: [&str; 24] = [
    // The node's light records (`psinode_native::fork_db`,
    // `LIGHT-RECORDS.md`): how long a BlockConfirm is kept.
    "confirm-retention",
    // Usage metering (`run.rs`, `psinode_native::usage_meter`).
    "usage-metering",
    "usage-trusted-proxy",
    "usage-max-records",
    "usage-retention-base",
    "usage-retention-per-unit",
    "usage-retention-max",
    "usage-window",
    "usage-flush-interval",
    // T23: the node produces blocks as `producer`, signs with the keys of
    // `key`, and bounds the proofs of queued transactions.
    "producer",
    "key",
    "proof-timeout-ms",
    "database-cache-policy",
    "database-max-size",
    "database-min-free-space",
    "database-sync",
    "help",
    "version",
    // One engine exists (`options::ENGINES`); naming it is all one can do.
    "vm-engine",
    // Per value: see `Settings::new`.
    "listen",
    // The consensus record (`consensus_record.rs`): the wait of a producer
    // that has none, and the operator's word that ends it.
    "skip-consensus-record-wait",
    "consensus-record-wait-min",
    "consensus-record-wait-max",
    // A test node's vault (`run.rs`, `attach_vault`).
    "insecure-test-mode",
];

/// The options of `psinode-rs` only (`options::rust_only_options`).
const RUST_ONLY: [&str; 14] = [
    "artifacts",
    "block-compression",
    "block-log-compression",
    "block-proofs",
    // A node that joins by state deltas itself (`delta_join.rs`).
    "delta-sync-from",
    "delta-sync-host",
    "delta-sync-threshold",
    "trusted-head",
    "trusted-genesis",
    "dump-dbs",
    "dump-state",
    "reconnect-seconds",
    "status-interval",
    "stop-at-block",
];

/// What a node runs with.
#[derive(Debug, Clone)]
pub struct Settings {
    /// The database directory (C++ `db_path`), absolute. The store is in
    /// `state` under it, the config file is `config`.
    pub database: PathBuf,
    /// C++ `DbConfig`
    pub db: DatabaseConfig,
    /// `database-sync` as it was written, for the log
    pub sync_name: String,
    /// Where compiled services are kept; `None`: not kept
    pub artifacts: Option<PathBuf>,
    /// The peers the node stays connected to: x-admin's `peers`
    pub peers: Vec<String>,
    /// The unix sockets of `listen`
    pub local_sockets: Vec<PathBuf>,
    /// `<prefix>/share/psibase/packages`, if the installation has it: the
    /// node-local services. With it the node serves HTTP on every plain
    /// `listen` endpoint; without it (a binary run from a build directory)
    /// there is no HTTP server and the unix sockets serve the status
    /// endpoint only.
    pub packages: Option<PathBuf>,
    /// The listeners of the HTTP server: the TCP and unix socket endpoints
    /// of `listen`, TLS or not
    pub http_listen: Vec<psinode_http::server::ListenSpec>,
    /// `tls-cert` and `tls-key`, when `tls-cert` is set and the node
    /// serves HTTP: the files the TLS listeners answer with. Read when the
    /// node starts (`http::Http::prepare`), as the C++ reads them: with or
    /// without a TLS listener, a file that cannot be used stops the node.
    pub tls: Option<TlsFiles>,
    /// `tls-trustfile`, when the node serves HTTP: the certificates the
    /// node trusts when it connects with TLS for a node-local service
    /// (`psinode_http::tls::Connector`), in place of the system's store.
    /// Read when the node starts, as the C++ reads them: a file that
    /// cannot be used stops the node.
    pub tls_trustfiles: Vec<PathBuf>,
    /// `service-threads`: the threads that hold the HTTP connections and
    /// run queries (plan T32). At least 1. The run queue has as many
    /// workers, at most `psinode_http::run_pool::MAX_RUN_WORKERS`.
    pub service_threads: usize,
    /// `options::thread_options`
    pub threads: psinode_options::options::ThreadOptions,
    pub status_interval: u64,
    pub reconnect_seconds: u64,
    pub stop_at_block: Option<u32>,
    /// `--block-proofs none`: the node asks for blocks without their
    /// proofs sections and only follows.
    pub without_proofs: bool,
    /// `block-log-compression = off`
    pub block_log_plain: bool,
    /// `block-compression = off`
    pub blocks_uncompressed: bool,
    /// T23: `producer` (a name that is no account name is no producer, as
    /// in the C++: the null account)
    pub producer: psibase::AccountNumber,
    /// T23: `proof-timeout-ms`
    pub proof_timeout_ms: u64,
    /// `confirm-retention`: how long a `BlockConfirm` that no producer
    /// change rests on is kept; `None`: for good
    pub confirm_retention: Option<std::time::Duration>,
    /// The options that were given and are not acted on, each as the text
    /// that follows [`NOT_IMPLEMENTED`] in the log
    pub not_implemented: Vec<String>,
}

/// C++ `TLSConfig`, without the trust files (outgoing TLS: not there yet).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TlsFiles {
    /// `tls-cert`: the server's certificate and its chain, PEM
    pub certificate: PathBuf,
    /// `tls-key`: the certificate's private key, PEM
    pub key: PathBuf,
}

/// C++ `parseSync`. The option reader has refused anything else.
pub fn parse_sync(name: &str) -> Result<Durability, String> {
    match name {
        "none" => Ok(Durability::None),
        "flush" => Ok(Durability::Flush),
        "full" => Ok(Durability::Full),
        _ => Err("Unsupported database-sync; expected none, flush, or full".to_string()),
    }
}

impl Settings {
    /// `Err` is a message the node logs as an error before it exits with
    /// status 1.
    pub fn new(
        options: &Options,
        startup: &Startup,
        packages: Option<PathBuf>,
    ) -> Result<Settings, String> {
        let http = packages.is_some();
        let mut http_listen = Vec::new();
        // x-admin reads these when the C++ node starts and stops the node on
        // one it does not know; so does this.
        // With services the words are the ones the node logs when
        // x-admin's `startSession` aborts.
        let admin = AdminOptions::of(&options.service).map_err(|e| match http {
            true => format!("startSession failed: {e}"),
            false => e,
        })?;
        // A key of the config file that nobody knows does not stop the
        // node (gofractally/psibase#2389). With services x-admin says so
        // when it starts; without them the node does.
        if !http {
            for key in AdminOptions::unknown_keys(&options.service) {
                log::warn!(target: "psinode", "{}", AdminOptions::unknown_key_warning(key));
            }
        }

        // C++ `DbConfig`: the sizing hints "do not reserve RAM or configure
        // independent psitri storage tiers".
        let mut db = DatabaseConfig::with_sizes(32 * 1024 * 1024);
        db.sync = parse_sync(&options.database_sync)?;
        db.max_bytes = options.database_max_size;
        db.min_free_bytes = options.database_min_free_space;

        let mut not_implemented = Vec::new();
        let mut local_sockets = Vec::new();
        for name in &options.given {
            let name = name.as_str();
            match name {
                // The HTTP server's
                // (`service-threads`: the threads that hold connections and
                // run queries, plan T32.)
                "http-timeout" | "database-template" | "service-threads" if http => {}
                // UI events (`run.rs`, `psinode_native::ui_events`): the hub
                // and its limits. Sockets subscribe through the HTTP
                // server.
                "ui-events" | "max-websockets" | "socket-lag-budget" if http => {}
                // The host files node-local services read (`mounts.rs`,
                // `MOUNTS.md`). Without those services nothing can call
                // `readFile`, and the mounts are not made.
                "mount" if http => {}
                // The health record (`http.rs`, `psinode_http::health`):
                // its length and whether it is kept.
                "health-span" | "health-recorder" if http => {}
                // The HTTP server's TLS context (`tls` below), and whom
                // the node trusts when it connects (`tls_trustfiles`).
                "tls-cert" | "tls-key" | "tls-trustfile" if http => {}
                "confirm-retention" => {}
                _ if http && psinode_options::options::THREAD_OPTIONS.contains(&name) => {}
                "listen" => {
                    for spec in &options.listen {
                        use psinode_http::server::ListenSpec as L;
                        use psinode_options::listen::Address;
                        let addr = |a: &Address, port: u16| -> std::net::SocketAddr {
                            match a {
                                Address::V4(b) => (std::net::Ipv4Addr::from(*b), port).into(),
                                Address::V6(b, scope) => {
                                    std::net::SocketAddr::V6(std::net::SocketAddrV6::new(
                                        std::net::Ipv6Addr::from(*b),
                                        port,
                                        0,
                                        *scope,
                                    ))
                                }
                            }
                        };
                        match spec {
                            ListenSpec::Local(path) => {
                                local_sockets.push(startup.current_dir_join(path));
                                http_listen.push(L::Local(startup.current_dir_join(path)));
                            }
                            ListenSpec::Http(a, port) if http => http_listen.push(L::Tcp(addr(a, *port))),
                            ListenSpec::Https(a, port) if http => http_listen.push(L::Tls(addr(a, *port))),
                            other => not_implemented.push(format!(
                                "listen = {other} (no HTTP server: the installation has no share/psibase/packages; a unix socket serves GET /native/admin/status)"
                            )),
                        }
                    }
                }
                "passphrase-file" | "database-template" => {
                    let value = if name == "passphrase-file" {
                        &options.passphrase_file
                    } else {
                        &options.database_template
                    };
                    if !value.is_empty() {
                        not_implemented.push(name.to_string());
                    }
                }
                "debug-services" => {}
                _ if IMPLEMENTED.contains(&name) || RUST_ONLY.contains(&name) => {}
                _ => not_implemented.push(name.to_string()),
            }
        }
        if startup.debug_services {
            not_implemented.push("debug-services".to_string());
        }
        // The service options x-admin knows.
        if !admin.hosts.is_empty() && !http {
            not_implemented.push(format!(
                "host = {} (no HTTP server: no virtual hosts)",
                admin.hosts.join(", ")
            ));
        }
        // `p2p` is x-peers': with it a peer may connect on `/p2p` without
        // being a named user. Without node-local services nobody listens.
        if admin.p2p && !http {
            not_implemented
                .push("p2p = on (no HTTP server: no incoming peer connections)".to_string());
        }

        // C++ `if (!tls_cert.empty()) { use_certificate_chain_file(tls_cert);
        // use_private_key_file(tls_key, pem); }`. The paths are the
        // process's to resolve, as given.
        let tls = (http && !options.tls_cert.is_empty()).then(|| TlsFiles {
            certificate: startup.current_dir_join(&options.tls_cert),
            key: startup.current_dir_join(&options.tls_key),
        });
        // C++ `for (ca : root_ca) sslContext.load_verify_file(ca);`
        let tls_trustfiles: Vec<PathBuf> = if http {
            options
                .tls_trustfile
                .iter()
                .map(|file| startup.current_dir_join(file))
                .collect()
        } else {
            Vec::new()
        };
        // The C++ node opens a TLS listener without a certificate and
        // fails every handshake on it. Here the node does not start: a
        // listener nobody can connect to is a configuration error. (A node
        // asked only to dump its state opens no listener, and the listener
        // it reads may be the template's, which nobody chose.)
        if tls.is_none() && options.rust.dump_state.is_none() {
            if let Some(psinode_http::server::ListenSpec::Tls(addr)) = http_listen
                .iter()
                .find(|l| matches!(l, psinode_http::server::ListenSpec::Tls(_)))
            {
                return Err(format!(
                    "listen = https://{addr} needs a certificate: set tls-cert and tls-key"
                ));
            }
        }

        let database = startup.root.clone();
        let artifacts = match options.rust.artifacts.as_deref() {
            Some("none") => None,
            Some(dir) => Some(startup.current_dir_join(dir)),
            None => Some(database.join("native-aot-rs")),
        };
        Ok(Settings {
            database,
            db,
            sync_name: options.database_sync.clone(),
            artifacts,
            peers: admin.peers,
            local_sockets,
            packages,
            http_listen,
            tls,
            tls_trustfiles,
            service_threads: {
                // 0 is taken as 1 (`http.rs` says so in the log). Too many
                // for the store's sessions is refused, not cut down and
                // not left to whichever thread starts last.
                let threads = usize::try_from(options.service_threads)
                    .unwrap_or(usize::MAX)
                    .max(1);
                if http {
                    psinode_http::threads::check_slots(
                        threads.min(1 << 20),
                        options.rust.threads.query_threads as usize,
                    )?;
                }
                threads.min(1 << 20)
            },
            threads: options.rust.threads.clone(),
            status_interval: options.rust.status_interval,
            reconnect_seconds: options.rust.reconnect_seconds,
            stop_at_block: options.rust.stop_at_block,
            without_proofs: options.rust.without_proofs,
            block_log_plain: options.rust.block_log_plain,
            blocks_uncompressed: options.rust.blocks_uncompressed,
            producer: startup.config.host.producer,
            proof_timeout_ms: options.proof_timeout_ms,
            confirm_retention: (options.rust.confirm_retention != 0)
                .then(|| std::time::Duration::from_secs(options.rust.confirm_retention)),
            not_implemented,
        })
    }
}
