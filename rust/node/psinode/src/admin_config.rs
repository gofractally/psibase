//! Configuration changes, restart and shutdown asked for through x-admin
//! (`programs/psinode/main.cpp`: `onValidateHostConfig`,
//! `onChangeHostConfig`, `onChangeShutdown`, and the restart loop at the
//! end of `main`). The contract is written down in `../ADMIN-CONFIG.md`.
//!
//! x-admin does not call the node: it writes two rows of the node-local
//! (subjective) database and the node reacts to the write.
//!
//! | Row | Written for | The node |
//! |---|---|---|
//! | `HostConfigRow` | `PUT /config` on x-admin | checks it before it is stored ([`validate`]); then [`AdminConfig::apply`]: the loggers are replaced, the producer name is changed, `<database>/config` is rewritten |
//! | `PendingShutdownRow` | `POST /shutdown` on x-admin | stops; with `restart`, [`restart_arguments`] and [`exec_restart`] start it again |
//!
//! What is here is free of the HTTP server's threads: the hooks hold paths
//! and plain values, and what they have to tell the rest of the node goes
//! through the process-wide state at the end of this file (the node thread
//! reads it in `run.rs`, `main` reads it after the node has stopped). They
//! may therefore be called on whichever thread handles the rows.
//!
//! **Listeners.** A change of `listen` (and of `tls-cert`, `tls-key`,
//! `tls-trustfile`, `service-threads`, `pkcs11-module`) is written to the
//! config file and applies at the next start, which is what the C++ node
//! does for `listen` too (it stores the new list and never opens or closes
//! a listener while it runs). [`reload_listeners`] is the one place a live
//! reload would go.

use psinode_config::atomic::replace_file;
use psinode_config::log::config::Config as LoggersConfig;
use psinode_options::config::{CombinedConfig, PsinodeConfig};
use psinode_options::options::{Options, CONFIG_OPTIONS};
use psinode_options::program_options::ParsedOption;
use psinode_options::startup::Startup;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// The options of the command line that the host configuration document
/// holds: a rewrite of the config file writes their values, so a restart
/// after a change leaves them off the command line (there they would hide
/// the file's).
pub const DOCUMENT_OPTIONS: [&str; 8] = [
    "producer",
    "pkcs11-module",
    "listen",
    "tls-cert",
    "tls-key",
    "tls-trustfile",
    "http-timeout",
    "service-threads",
];

/// Reads and checks a configuration document before it is stored (C++
/// `onValidateHostConfig`: `parseCombinedConfig`). `Err` is the reason; the
/// service's write fails with it and nothing changes.
///
/// Beyond the C++ (which takes these and then fails): a negative
/// `http_timeout`, and more `service_threads` than the store has sessions
/// for with `query_threads` query threads.
pub fn validate(document: &str, root: &Path, query_threads: usize) -> Result<CombinedConfig, String> {
    let config = CombinedConfig::parse(document, root)?;
    if let Some(us) = config.host.http_timeout.micros() {
        if us < 0 {
            return Err(format!(
                "host config: http_timeout is {us}: it is a number of microseconds, 0 or more, or null for no timeout"
            ));
        }
    }
    let threads = usize::try_from(config.host.service_threads).unwrap_or(usize::MAX).clamp(1, 1 << 20);
    psinode_http::threads::check_slots(threads, query_threads).map_err(|e| format!("host config: {e}"))?;
    Ok(config)
}

/// The loggers of a new configuration replace the running ones.
///
/// The one call into the logging module (its `reload(loggers config) ->
/// result`): today `logging::configure`, which builds the new loggers
/// first and swaps them in, so a configuration that cannot be started
/// (a log file that cannot be opened) leaves the old loggers running.
pub fn reload_loggers(loggers: &LoggersConfig, root: &Path) -> Result<(), String> {
    // The logging module's own reload (psinode/LOGGING.md): the set is
    // replaced at once, a logger that keeps its name and what it writes to
    // keeps it open, and on an error nothing has changed. It resolves
    // relative paths against the root the node was started with.
    let _ = root;
    crate::logging::reload(loggers).map_err(|e| e.0)
}

/// LISTENERS ARE NOT RELOADED LIVE. This is the one function a live reload
/// goes into: it is called with the new list every time the host
/// configuration changes, after the config file was written.
///
/// Today it only says what a restart will do. The sockets, sessions and
/// timers of the HTTP server are being moved off the block thread
/// (gofractally/psibase#2277, branch `claude/http-off-main-2277`); opening
/// and closing listeners while the node runs belongs on top of that, not
/// beside it. The C++ node does not do it either (`http_config->listen` is
/// assigned and never read again; x-admin's page says "Changing ports
/// requires a restart").
pub fn reload_listeners(running: &PsinodeConfig, new: &PsinodeConfig) {
    if strings(&running.listen) != strings(&new.listen) {
        log::info!(target: "psinode",
            "listen changed ({}): written to the config file; the listeners change when the node restarts",
            strings(&new.listen).join(", "));
    }
}

fn strings<T: ToString>(values: &[T]) -> Vec<String> {
    values.iter().map(ToString::to_string).collect()
}

/// What [`AdminConfig::apply`] did, for the log and for tests.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Applied {
    /// The loggers were replaced (`Err`: the reason they were not; the old
    /// ones run on)
    pub loggers: Option<Result<(), String>>,
    /// `<database>/config` was rewritten (`Err`: the reason it was not; the
    /// file is as it was)
    pub file: Option<Result<(), String>>,
    /// The options whose new value applies at the next start
    pub at_restart: Vec<&'static str>,
}

/// The node's side of a host configuration change.
pub struct AdminConfig {
    /// The database directory: logger file names are relative to it
    root: PathBuf,
    /// `<database>/config`
    config_path: PathBuf,
    /// `query-threads`, for [`validate`]
    query_threads: usize,
    /// The host configuration the node runs with: what it started with,
    /// then every one that was applied
    running: Mutex<PsinodeConfig>,
}

impl AdminConfig {
    pub fn new(options: &Options, startup: &Startup) -> AdminConfig {
        let config_path = startup.root.join("config");
        *lock(&KEYS_AT_START) = Some(file_keys(&config_path));
        AdminConfig {
            root: startup.root.clone(),
            config_path,
            query_threads: options.rust.threads.query_threads as usize,
            running: Mutex::new(startup.config.host.clone()),
        }
    }

    /// For tests: a node directory and the configuration it runs with.
    pub fn for_directory(root: &Path, running: PsinodeConfig, query_threads: usize) -> AdminConfig {
        AdminConfig {
            root: root.to_path_buf(),
            config_path: root.join("config"),
            query_threads,
            running: Mutex::new(running),
        }
    }

    /// [`validate`] for the bytes of a `HostConfigRow` (the database's
    /// `validate_host_config` callback).
    pub fn validate_row(&self, row: &[u8]) -> Result<(), String> {
        let row = psio::from_pssz::<psibase::HostConfigRow>(row)
            .map_err(|_| "HostConfigRow has invalid format".to_string())?;
        validate(&row.config, &self.root, self.query_threads).map(|_| ())
    }

    /// A service changed the host configuration (C++ `onChangeHostConfig`).
    ///
    /// In this order: the config file is rewritten (whole or not at all:
    /// `psinode_config::atomic`), the loggers are replaced, the producer
    /// name is handed to the node thread, and what waits for a restart is
    /// said. `http-timeout` is applied by the HTTP crate itself before
    /// this is called. A step that fails is logged and does not stop the
    /// others; the node runs on.
    pub fn apply(&self, document: &str) -> Applied {
        let mut applied = Applied::default();
        let config = match validate(document, &self.root, self.query_threads) {
            Ok(config) => config,
            Err(e) => {
                // Not reachable through a service's write (the row was
                // checked before it was stored): a row of an older node.
                log::error!(target: "psinode", "The host configuration was not applied: {e}");
                return applied;
            }
        };
        let file = self.rewrite_file(&config);
        match &file {
            Ok(()) => {
                CONFIG_CHANGED.store(true, Ordering::Relaxed);
                log::info!(target: "psinode", "Configuration changed through x-admin: {} rewritten", self.config_path.display());
            }
            Err(e) => {
                log::error!(target: "psinode", "Configuration changed through x-admin, but {} was not rewritten (it is as it was; the change is lost at the next start): {e}", self.config_path.display())
            }
        }
        applied.file = Some(file);

        let mut running = lock(&self.running);
        if running.loggers.to_json() != config.host.loggers.to_json() {
            let loggers = reload_loggers(&config.host.loggers, &self.root);
            match &loggers {
                Ok(()) => log::info!(target: "psinode", "Loggers reloaded: {}",
                    config.host.loggers.sinks.keys().cloned().collect::<Vec<_>>().join(", ")),
                Err(e) => log::error!(target: "psinode", "The loggers were not changed: {e}"),
            }
            applied.loggers = Some(loggers);
        }
        if running.producer != config.host.producer {
            *lock(&PRODUCER) = Some(config.host.producer);
            PRODUCER_CHANGED.store(true, Ordering::Release);
        }
        reload_listeners(&running, &config.host);
        if strings(&running.listen) != strings(&config.host.listen) {
            applied.at_restart.push("listen");
        }
        if running.tls != config.host.tls {
            applied.at_restart.push("tls");
        }
        if running.service_threads != config.host.service_threads {
            applied.at_restart.push("service-threads");
        }
        if running.pkcs11_modules != config.host.pkcs11_modules {
            applied.at_restart.push("pkcs11-module");
        }
        for name in applied.at_restart.iter().filter(|name| **name != "listen") {
            log::info!(target: "psinode", "{name} changed: written to the config file; it applies when the node restarts");
        }
        *running = config.host;
        applied
    }

    /// `<database>/config` with `config` applied to it
    /// (`CombinedConfig::rewrite_config_file`: comments, order and every
    /// line that is not the document's stay), replaced whole.
    fn rewrite_file(&self, config: &CombinedConfig) -> Result<(), String> {
        let existing = match std::fs::read(&self.config_path) {
            Ok(existing) => existing,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            // (not an empty file: writing what follows from one would drop
            // every line the document does not have)
            Err(e) => return Err(format!("{}: {e}", self.config_path.display())),
        };
        let rewritten = config.rewrite_config_file(&existing)?;
        if rewritten == existing {
            return Ok(());
        }
        replace_file(&self.config_path, &rewritten).map_err(|e| format!("{}: {e}", self.config_path.display()))
    }

    /// Puts the three hooks into the HTTP configuration. The one call the
    /// node makes (`http.rs`).
    pub fn install(self, http: &mut psinode_http::handle_request::HttpConfig) {
        let this = std::rc::Rc::new(self);
        http.validate_host_config = Some({
            let this = this.clone();
            std::rc::Rc::new(move |row: &[u8]| this.validate_row(row))
        });
        http.on_host_config = Some(Box::new(move |_, row| {
            this.apply(&row.config);
        }));
        http.on_shutdown = Some(Box::new(|node, _| {
            // The whole of the arguments: the HTTP crate keeps whether a
            // restart was asked for, not with which arguments.
            let row = node
                .system
                .shared_database
                .kv_get_subjective(
                    &node.writer,
                    psibase::PendingShutdownRow::DB,
                    &psio::to_key(&psibase::pending_shutdown_key()),
                )
                .ok()
                .flatten()
                .and_then(|row| psio::from_pssz::<psibase::PendingShutdownRow>(&row).ok());
            if let Some(row) = row {
                shutdown_requested(&row.args);
            }
        }));
    }
}

// ---- shutdown and restart --------------------------------------------------

/// C++ `ShutdownArgs`: the `args` of the `PendingShutdownRow` (JSON).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShutdownArgs {
    /// `Some`: start again, with these arguments after the ones that are
    /// kept of the command line (x-admin gives the arguments the node did
    /// not know: `--host`, `--peer`, `--p2p`)
    pub restart: Option<Vec<String>>,
    /// Restart without leaving the process (C++). Here a restart is always
    /// a new process image: see [`exec_restart`].
    pub soft: bool,
    /// When the node stops waiting for its connections, in microseconds of
    /// the monotonic clock. Not used here: the node gives every stop
    /// `run::SHUTDOWN_LIMIT`.
    pub deadline: Option<i64>,
}

impl ShutdownArgs {
    /// `None`: not the arguments of a shutdown (the C++ ignores the
    /// request: "Ignoring shutdown request with invalid arguments").
    pub fn parse(text: &str) -> Option<ShutdownArgs> {
        use psio::json::{IJson, JsonValue};
        let json = psio::json::decode::<IJson, JsonValue>(text).ok()?;
        json.as_object()?;
        let restart = match json.find("restart") {
            None => None,
            Some(value) if value.is_null() => None,
            Some(value) => Some(
                value
                    .as_array()?
                    .iter()
                    .map(|item| item.as_str().map(String::from))
                    .collect::<Option<Vec<_>>>()?,
            ),
        };
        Some(ShutdownArgs {
            restart,
            soft: json.find("soft").and_then(JsonValue::as_bool).unwrap_or(false),
            deadline: json
                .find("deadline")
                .and_then(|v| v.as_number().and_then(|n| n.as_i64()).or_else(|| v.as_str()?.parse().ok())),
        })
    }
}

/// A service asked the node to stop: kept for `main`, which looks when the
/// node has stopped ([`take_restart`]).
pub fn shutdown_requested(args: &str) {
    if let Some(args) = ShutdownArgs::parse(args) {
        *lock(&SHUTDOWN) = Some(args);
    }
}

/// What a restart needs, if the node stopped because one was asked for.
pub struct Restart {
    pub args: ShutdownArgs,
    /// The config file was rewritten for a host configuration change
    pub config_changed: bool,
    /// The keys in the config file are not the ones it had when the node
    /// started (a key was added through `/native/admin/keys`)
    pub keys_changed: bool,
}

/// After the node has stopped: `Some` if it stopped for a restart request.
pub fn take_restart(config_path: &Path) -> Option<Restart> {
    let args = lock(&SHUTDOWN).take()?;
    args.restart.as_ref()?;
    let keys_changed = lock(&KEYS_AT_START)
        .as_ref()
        .is_some_and(|at_start| *at_start != file_keys(config_path));
    Some(Restart {
        args,
        config_changed: CONFIG_CHANGED.load(Ordering::Relaxed),
        keys_changed,
    })
}

/// The arguments the node starts again with, after the database: the
/// command line it was started with, without what the config file now
/// says, then the arguments of the request (C++ `main`, `keep_opt`).
///
/// * `--key` is dropped if the keys in the file changed (the command
///   line's keys would hide the file's, which has every key the node held).
/// * `--skip-consensus-record-wait` is dropped: it is the operator's word
///   about one start.
/// * Arguments the node does not know (`--host`, ...) are dropped: x-admin
///   gives them back in the request, if they are still the configuration.
/// * After a host configuration change, the options the document holds
///   ([`DOCUMENT_OPTIONS`]) are dropped: the file has their new values.
///   The C++ drops every option of the command line here, also those no
///   rewrite puts into the file (`--database-sync full` is gone after a
///   restart that follows any change); here they are kept.
pub fn restart_arguments(command_line: &[ParsedOption], restart: &Restart) -> Vec<String> {
    let mut args = Vec::new();
    for option in command_line {
        let keep = match option.string_key.as_str() {
            "key" => !restart.keys_changed,
            "skip-consensus-record-wait" => false,
            _ if option.unregistered || option.string_key.is_empty() => false,
            name if DOCUMENT_OPTIONS.contains(&name) => !restart.config_changed,
            _ => true,
        };
        if keep {
            args.extend(option.original_tokens.iter().cloned());
        }
    }
    args.extend(restart.args.restart.iter().flatten().cloned());
    args
}

/// Replaces the process with a new `psinode-rs` on the same database (C++
/// `execvp(argv[0], ...)`): the same program name, the database as it was
/// given, then `args`. Call it when the node has stopped, the database is
/// closed and the loggers are shut down. Returns only if it failed.
///
/// A soft restart (`"soft": true`, which the C++ carries out by running
/// `run` again in the same process) is carried out the same way here.
#[cfg(unix)]
pub fn exec_restart(program: &std::ffi::OsStr, database: &str, args: &[String]) -> std::io::Error {
    use std::os::unix::process::CommandExt;
    std::process::Command::new(program).arg(database).args(args).exec()
}

#[cfg(not(unix))]
pub fn exec_restart(_program: &std::ffi::OsStr, _database: &str, _args: &[String]) -> std::io::Error {
    std::io::Error::other("restart is not implemented on this platform")
}

/// The values of `key` in a config file, in order.
fn file_keys(config_path: &Path) -> Vec<String> {
    let contents = std::fs::read(config_path).unwrap_or_default();
    psinode_config::config_file::parse_config_file(&contents, &["key"], &CONFIG_OPTIONS, "config")
        .map(|options| options.into_iter().filter(|o| o.key == "key").map(|o| o.value).collect())
        .unwrap_or_default()
}

/// A producer name that a host configuration change gave the node, once
/// (C++ `node.set_producer_id(config.producer)`). The node thread asks
/// after every turn of its loop: one load of a flag that is written only
/// when the configuration changes.
pub fn take_producer_change() -> Option<psibase::AccountNumber> {
    if !PRODUCER_CHANGED.load(Ordering::Acquire) {
        return None;
    }
    PRODUCER_CHANGED.store(false, Ordering::Release);
    lock(&PRODUCER).take()
}

// ---- the process-wide state -------------------------------------------------
//
// A process is one node. These are written when an administrator changes
// the configuration or asks for a stop, and read by the node thread
// (`PRODUCER_CHANGED`, one relaxed load a turn) and by `main` after the
// node has stopped.

static CONFIG_CHANGED: AtomicBool = AtomicBool::new(false);
static PRODUCER_CHANGED: AtomicBool = AtomicBool::new(false);
static PRODUCER: Mutex<Option<psibase::AccountNumber>> = Mutex::new(None);
static SHUTDOWN: Mutex<Option<ShutdownArgs>> = Mutex::new(None);
static KEYS_AT_START: Mutex<Option<Vec<String>>> = Mutex::new(None);

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use psinode_options::options::{ExtraConfigField, ServiceConfig, Timeout};

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("psinode-rs-admin-config-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn host(root: &Path, loggers: &[(&str, &str)]) -> PsinodeConfig {
        PsinodeConfig {
            producer: "prod".parse().unwrap(),
            pkcs11_modules: Vec::new(),
            listen: vec![psinode_options::listen::ListenSpec::parse("8080").unwrap()],
            tls: Default::default(),
            http_timeout: Timeout(4_000_000),
            service_threads: 4,
            loggers: LoggersConfig::from_options(loggers.iter().copied(), root).unwrap(),
        }
    }

    fn document(host: &PsinodeConfig, service: &[(&str, &[&str])]) -> String {
        CombinedConfig {
            host: host.clone(),
            service: ServiceConfig {
                argv: None,
                config: service
                    .iter()
                    .map(|(k, v)| {
                        // x-admin writes `p2p` as one string, the others
                        // as lists
                        let field = match *k {
                            "p2p" => ExtraConfigField::String(v[0].to_string()),
                            _ => ExtraConfigField::List(v.iter().map(|s| s.to_string()).collect()),
                        };
                        (k.to_string(), field)
                    })
                    .collect(),
            },
        }
        .to_json_text()
    }

    const FILE: &str = "# my node\n\
        p2p      = off\n\
        producer = prod\n\
        host     = psibase.localhost\n\
        listen   = 0.0.0.0:8080\n\
        # usage: an hour is too long here\n\
        usage-window = 1800\n\
        ui-events = off\n\
        query-threads = 3\n\
        no-such-option = kept # with its comment\n\
        service-threads = 4\n\
        http-timeout = 4s\n\
        \n\
        [logger.stderr]\n\
        type   = console\n\
        filter = Severity >= info\n\
        format = {Message}\n";

    const STDERR: [(&str, &str); 3] = [
        ("logger.stderr.type", "console"),
        ("logger.stderr.filter", "Severity >= info"),
        ("logger.stderr.format", "{Message}"),
    ];

    /// A change through x-admin: the document x-admin writes for a PUT of
    /// its page (host options, and `p2p`, `host`, `peer` as the service's).
    /// The file keeps its comments, its order, the options the document
    /// does not hold and the key nobody knows.
    #[test]
    fn a_change_rewrites_the_file_and_keeps_what_is_not_the_documents() {
        let root = scratch("rewrite");
        std::fs::write(root.join("config"), FILE).unwrap();
        let admin = AdminConfig::for_directory(&root, host(&root, &STDERR), 2);
        let mut new = host(&root, &STDERR);
        new.service_threads = 6;
        new.http_timeout = Timeout(9_000_000);
        new.listen = vec![
            psinode_options::listen::ListenSpec::parse("8080").unwrap(),
            psinode_options::listen::ListenSpec::parse("8090").unwrap(),
        ];
        let applied = admin.apply(&document(
            &new,
            &[("p2p", &["on"]), ("host", &["psibase.localhost"]), ("peer", &[])],
        ));
        assert_eq!(applied.file, Some(Ok(())));
        // (the loggers are the same: not touched)
        assert_eq!(applied.loggers, None);
        assert_eq!(applied.at_restart, ["listen", "service-threads"]);
        assert_eq!(
            std::fs::read_to_string(root.join("config")).unwrap(),
            "# my node\n\
             p2p = on\n\
             producer = prod\n\
             host     = psibase.localhost\n\
             listen   = 0.0.0.0:8080\n\
             listen = 0.0.0.0:8090\n\
             # usage: an hour is too long here\n\
             usage-window = 1800\n\
             ui-events = off\n\
             query-threads = 3\n\
             no-such-option = kept # with its comment\n\
             service-threads = 6\n\
             http-timeout = 9 s\n\
             \n\
             [logger.stderr]\n\
             type   = console\n\
             filter = Severity >= info\n\
             format = {Message}\n"
        );
        // Nothing else in the directory (the temporary file is gone).
        let names: Vec<_> = std::fs::read_dir(&root).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, ["config"]);

        // The same document again: the file is not written at all.
        let before = std::fs::metadata(root.join("config")).unwrap().modified().unwrap();
        let again = admin.apply(&document(
            &new,
            &[("p2p", &["on"]), ("host", &["psibase.localhost"]), ("peer", &[])],
        ));
        assert_eq!((again.file, again.at_restart), (Some(Ok(())), vec![]));
        assert_eq!(std::fs::metadata(root.join("config")).unwrap().modified().unwrap(), before);
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// What the document owns and no longer has is commented out, as
    /// before: the producer name, a logger.
    #[test]
    fn what_the_document_dropped_is_commented_out() {
        let root = scratch("dropped");
        std::fs::write(root.join("config"), FILE).unwrap();
        let admin = AdminConfig::for_directory(&root, host(&root, &STDERR), 2);
        let mut new = host(&root, &[]);
        new.producer = psibase::AccountNumber::new(0);
        admin.apply(&document(&new, &[("p2p", &["off"]), ("host", &["psibase.localhost"]), ("peer", &[])]));
        let written = std::fs::read_to_string(root.join("config")).unwrap();
        assert!(written.contains("\n# producer = prod\n"), "{written}");
        assert!(!written.contains("[logger.stderr]"), "{written}");
        assert!(written.contains("\nusage-window = 1800\n") && written.contains("\nno-such-option = kept # with its comment\n"), "{written}");
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// A config file that cannot be replaced: the change is reported as
    /// not written, the file is as it was, and a restart keeps the command
    /// line (the flag that drops the document's options is not set by it).
    #[cfg(unix)]
    #[test]
    fn a_file_that_cannot_be_replaced_is_left_as_it_was() {
        use std::os::unix::fs::PermissionsExt;
        let root = scratch("readonly");
        std::fs::write(root.join("config"), FILE).unwrap();
        let admin = AdminConfig::for_directory(&root, host(&root, &STDERR), 2);
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o500)).unwrap();
        let mut new = host(&root, &STDERR);
        new.service_threads = 7;
        let applied = admin.apply(&document(&new, &[]));
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).unwrap();
        // (root may write anywhere: then the file was replaced, which is
        // not what this test is about)
        if !matches!(applied.file, Some(Ok(()))) {
            assert!(matches!(applied.file, Some(Err(_))), "{applied:?}");
            assert_eq!(std::fs::read_to_string(root.join("config")).unwrap(), FILE);
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn documents_that_are_refused() {
        let root = scratch("validate");
        let good = host(&root, &STDERR);
        assert!(validate(&document(&good, &[]), &root, 2).is_ok());
        // The C++ reading: not a document, a member missing, a logger that
        // is not one.
        for text in ["", "[]", "{}", "{\"host\":{}}", "{\"host\":{},\"service\":{\"config\":{}}}"] {
            assert!(validate(text, &root, 2).is_err(), "{text}");
        }
        let bad_logger = document(&good, &[]).replace("Severity >= info", "Severity >= loud");
        assert!(bad_logger.contains("Severity >= loud"));
        assert!(validate(&bad_logger, &root, 2).is_err(), "{bad_logger}");
        // (a logger of a type nobody knows is taken, here as in the C++:
        // it writes nowhere)
        let odd_logger = document(&good, &[]).replace("\"console\"", "\"no-such-type\"");
        assert!(validate(&odd_logger, &root, 2).is_ok());
        // Here only: values that the C++ node takes and then fails on.
        let mut negative = good.clone();
        negative.http_timeout = Timeout(-1);
        let e = validate(&document(&negative, &[]), &root, 2).unwrap_err();
        assert!(e.starts_with("host config: http_timeout is -1"), "{e}");
        let mut many = good.clone();
        many.service_threads = 1 << 40;
        let e = validate(&document(&many, &[]), &root, 2).unwrap_err();
        assert!(e.starts_with("host config: service-threads = "), "{e}");
        // No timeout is null, and is taken.
        let mut none = good;
        none.http_timeout = Timeout::NONE;
        assert!(validate(&document(&none, &[]), &root, 2).is_ok());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn shutdown_arguments() {
        assert_eq!(ShutdownArgs::parse("{}"), Some(ShutdownArgs::default()));
        assert_eq!(
            ShutdownArgs::parse("{\"restart\":null,\"soft\":false,\"deadline\":12}"),
            Some(ShutdownArgs { restart: None, soft: false, deadline: Some(12) })
        );
        assert_eq!(
            ShutdownArgs::parse("{\"restart\":[\"--host\",\"h\"],\"soft\":true,\"deadline\":\"9007199254740993\"}"),
            Some(ShutdownArgs {
                restart: Some(vec!["--host".into(), "h".into()]),
                soft: true,
                deadline: Some(9007199254740993)
            })
        );
        assert_eq!(ShutdownArgs::parse("{\"restart\":[]}").unwrap().restart, Some(vec![]));
        for text in ["", "[]", "1", "{\"restart\":true}", "{\"restart\":[1]}"] {
            assert_eq!(ShutdownArgs::parse(text), None, "{text}");
        }
    }

    fn option(key: &str, tokens: &[&str], unregistered: bool) -> ParsedOption {
        let mut option = ParsedOption::new(key, tokens.last().copied().unwrap_or(""), unregistered);
        option.original_tokens = tokens.iter().map(|t| t.to_string()).collect();
        option
    }

    #[test]
    fn the_command_line_of_a_restart() {
        let command_line = [
            option("producer", &["-p", "prod"], false),
            option("key", &["-k", "5K..."], false),
            option("listen", &["--listen=8080"], false),
            option("database-sync", &["--database-sync", "full"], false),
            option("skip-consensus-record-wait", &["--skip-consensus-record-wait"], false),
            option("host", &["--host", "psibase.localhost"], true),
            option("admin-reset-passkey", &["--admin-reset-passkey"], true),
            option("status-interval", &["--status-interval=5"], false),
            option("", &["stray"], true),
        ];
        let restart = |config_changed, keys_changed, argv: &[&str]| Restart {
            args: ShutdownArgs {
                restart: Some(argv.iter().map(|a| a.to_string()).collect()),
                ..Default::default()
            },
            config_changed,
            keys_changed,
        };
        // Nothing changed: the command line without the one-start flag and
        // the service's arguments, then the service's arguments as x-admin
        // gave them back (it leaves the passkey reset out).
        assert_eq!(
            restart_arguments(&command_line, &restart(false, false, &["--host", "psibase.localhost"])),
            ["-p", "prod", "-k", "5K...", "--listen=8080", "--database-sync", "full", "--status-interval=5", "--host", "psibase.localhost"]
        );
        // A key was added: the file has every key.
        assert_eq!(
            restart_arguments(&command_line, &restart(false, true, &[])),
            ["-p", "prod", "--listen=8080", "--database-sync", "full", "--status-interval=5"]
        );
        // The configuration was changed: the file has the document's
        // options; the others stay on the command line.
        assert_eq!(
            restart_arguments(&command_line, &restart(true, false, &[])),
            ["-k", "5K...", "--database-sync", "full", "--status-interval=5"]
        );
    }

    #[test]
    fn the_keys_of_a_config_file() {
        let root = scratch("keys");
        let path = root.join("config");
        assert_eq!(file_keys(&path), Vec::<String>::new());
        std::fs::write(&path, "key = a\n# key = b\nproducer = p\nkey = \"c d\"\n[logger.x]\nkey = no\n").unwrap();
        assert_eq!(file_keys(&path), ["a", "c d"]);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
