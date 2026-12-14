//! The node inside the browser: `psinode::run` on a thread of its own.
//!
//! The window needs the main thread (macOS), and the node's loop owns the
//! thread it runs on, so the node gets its own. Everything the node is
//! made of is created on that thread and never leaves it; the window
//! reaches it only through the [`NodeHandle`] the node hands out once it
//! runs, and stops it the way an operator stops `psinode`: with SIGTERM,
//! which the node's loop takes as its orderly end.

use psinode::options::{self, Environment, Outcome};
use psinode::run::{NodeHandle, Running, Subsystem};
use psinode::settings::Settings;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};

include!(concat!(env!("OUT_DIR"), "/embedded.rs"));

/// What the node of a browser is started with.
#[derive(Debug, Clone)]
pub struct NodeConfig {
    /// The database directory
    pub database: PathBuf,
    /// The installation (`share/psibase/packages` under it has the
    /// node-local services). `None`: what the executable embeds, written
    /// under the data directory; failing that, where the executable is.
    pub prefix: Option<PathBuf>,
    /// The name the node serves the network under: apps are at
    /// `<app>.<host>`
    pub host: String,
    /// The name the window shows the network under (its own domain),
    /// through the proxy of this program; the node answers to it as well
    /// as to `host`. `None`: the window uses `host`.
    pub name: Option<String>,
    /// The loopback port the node serves on, over plain HTTP
    pub port: u16,
    /// The loopback port it serves on over TLS, with the certificate of
    /// the data directory (tls.rs); `None`: not at all
    pub tls_port: Option<u16>,
    /// The peers to sync from
    pub peers: Vec<String>,
    /// Light: the node takes the producers' word for the proofs of the
    /// transactions in the blocks it receives. It still requires the
    /// producers' signature on every block and still executes every block.
    pub light: bool,
    /// More options of `psinode`, as they would be on its command line
    pub extra: Vec<String>,
    /// An experiment's settings of the storage engine
    pub engine: EngineSettings,
}

/// Settings of the storage engine that are not the node's: for a recording
/// of the store's segments (trace.rs) under conditions of one's choosing.
/// They are put on the open store when the node has started and hold
/// until it stops; the node's next open of the store sets its own again.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EngineSettings {
    /// The freed space (MiB) at which the compactor takes a segment,
    /// pinned or not. 32, the size of a segment: only wholly freed ones.
    pub compact_mb: Option<u32>,
    /// The read cache on, with a pinned cache of this size (MiB). The node
    /// runs with it off.
    pub read_cache_mb: Option<u64>,
}

/// A segment of the store, in MiB (`sal::SEGMENT_SIZE`).
const SEGMENT_MB: u64 = 32;
/// The largest pinned cache: every segment a store can have
/// (`sal::config::MAX_SEGMENT_COUNT`).
const MOST_READ_CACHE_MB: u64 = SEGMENT_MB << 20;

/// An experiment's settings did not get onto the store: the program's exit
/// code says so ([`engine_settings_failed`]).
static ENGINE_SETTINGS_FAILED: AtomicBool = AtomicBool::new(false);

/// Whether the settings that were asked for could not be put on the store
/// (the node was then asked to stop: what would be recorded is not what was
/// asked for).
pub fn engine_settings_failed() -> bool {
    ENGINE_SETTINGS_FAILED.load(Ordering::Relaxed)
}

impl EngineSettings {
    /// Whether they are settings the engine has, said before a node is
    /// started. The engine would take some of what is refused here and do
    /// something else with it: a pinned cache is whole segments, so one of
    /// less than a segment pins nothing, and one of 0 samples reads with
    /// nowhere to put what they find.
    pub fn check(&self) -> Result<(), String> {
        if self.compact_mb.is_some_and(|mb| u64::from(mb) > SEGMENT_MB) {
            return Err(format!(
                "--engine-compact-mb: 0 to {SEGMENT_MB} (the size of a segment)"
            ));
        }
        if self
            .read_cache_mb
            .is_some_and(|mb| mb == 0 || mb % SEGMENT_MB != 0 || mb > MOST_READ_CACHE_MB)
        {
            return Err(format!(
                "--engine-read-cache-mb: a multiple of {SEGMENT_MB} (the pinned cache is whole \
                 segments), from {SEGMENT_MB} to {MOST_READ_CACHE_MB}"
            ));
        }
        Ok(())
    }

    /// Puts them on the node's store and says what was done; or why not,
    /// at the first that the engine refuses.
    fn apply(self, node: &psinode::node::Node) -> Result<Vec<String>, String> {
        let store = &node.chain.system_context().shared_database;
        let mut said = Vec::new();
        if let Some(mb) = self.compact_mb {
            store
                .set_engine_compact_thresholds(mb, mb)
                .map_err(|e| format!("--engine-compact-mb {mb}: {e}"))?;
            said.push(format!(
                "the store's compactor takes a segment at {mb} MiB freed"
            ));
        }
        if let Some(mb) = self.read_cache_mb {
            store
                .set_engine_read_cache(true, mb)
                .map_err(|e| format!("--engine-read-cache-mb {mb}: {e}"))?;
            said.push(format!(
                "the store's read cache is on, with a pinned cache of {mb} MiB ({} segments)",
                mb / SEGMENT_MB
            ));
        }
        Ok(said)
    }
}

/// What the node thread tells whoever started it.
pub enum NodeEvent {
    /// The node runs: the way to it.
    Started(NodeHandle),
    /// The node's thread has ended: its exit code, or why it did not run.
    Ended(Result<i32, String>),
}

/// What the window shows of the node.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Progress {
    pub head: u32,
    pub irreversible: u32,
    pub peers: usize,
    /// The head block's time, in seconds since the Unix epoch; 0 with no chain
    pub head_time: i64,
}

/// The passive reader of the node's store (monitor.rs).
pub fn health_reader(node: &psinode::node::Node) -> Option<psinode_storage::HealthReader> {
    node.chain.system_context().shared_database.health_reader()
}

impl Progress {
    pub fn of(node: &psinode::node::Node) -> Progress {
        let head = node.chain.get_head();
        let status = psinode::status::Status::of(node);
        Progress {
            head: status.head_num,
            irreversible: status.irreversible_num,
            peers: status.ready_peers,
            head_time: if status.head_num == 0 {
                0
            } else {
                head.time.ticks() / 1_000_000
            },
        }
    }

    /// Whether the head is recent enough to be the network's: the pages of
    /// a chain that is still being replayed are pages of the past.
    pub fn caught_up(&self, now: i64, within: i64) -> bool {
        self.head > 1 && now - self.head_time <= within
    }
}

/// The subsystem through which the node hands out its handle (and, for an
/// experiment, takes its store's settings).
struct Link(Box<dyn Fn(NodeEvent) + Send>, EngineSettings);

struct Linked;

impl Subsystem for Link {
    fn name(&self) -> &'static str {
        "browser"
    }
    fn start(self: Box<Self>, node: NodeHandle) -> Result<Box<dyn Running>, String> {
        let Link(tell, engine) = *self;
        if engine == EngineSettings::default() {
            tell(NodeEvent::Started(node));
            return Ok(Box::new(Linked));
        }
        // From a thread of its own: the call waits for the node's thread,
        // which is this one. Whoever started the node hears that it runs
        // once the settings are on its store, so that a recording begins
        // under them (a pass the compactor had already begun still ends
        // under the thresholds it began with).
        std::thread::spawn(move || {
            match node.blocking_call(move |node| engine.apply(node)) {
                Some(Ok(said)) => {
                    for line in said {
                        eprintln!("psibrowser: {line}");
                    }
                    tell(NodeEvent::Started(node));
                }
                // Not the store that was asked for: nothing is to be
                // learned from this run, and it must not look as if it had
                // gone well.
                Some(Err(why)) => {
                    ENGINE_SETTINGS_FAILED.store(true, Ordering::Relaxed);
                    eprintln!("psibrowser: {why}; stopping: the store is not as was asked");
                    request_stop();
                }
                None => {
                    ENGINE_SETTINGS_FAILED.store(true, Ordering::Relaxed);
                    eprintln!(
                        "psibrowser: the node stopped before the engine's settings were put on \
                         its store"
                    );
                }
            }
        });
        Ok(Box::new(Linked))
    }
}

impl Running for Linked {
    fn stop(self: Box<Self>) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        Box::pin(std::future::ready(()))
    }
}

/// Whether the executable carries the node-local services.
pub fn has_embedded_installation() -> bool {
    !FILES.is_empty()
}

/// Writes the embedded installation under `dir` (files that are already
/// there with the same bytes are left alone) and returns `dir`.
fn write_embedded(dir: &Path) -> Result<PathBuf, String> {
    for (name, bytes) in FILES {
        let path = dir.join(name);
        if std::fs::read(&path).is_ok_and(|have| have == *bytes) {
            continue;
        }
        let parent = path.parent().expect("a file under the directory");
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(dir.to_path_buf())
}

/// The installation the node uses: the one named, else the embedded one
/// (written beside the database), else where the executable is.
pub fn installation(config: &NodeConfig) -> Result<PathBuf, String> {
    if let Some(prefix) = &config.prefix {
        return Ok(prefix.clone());
    }
    if has_embedded_installation() {
        let beside = config
            .database
            .parent()
            .unwrap_or(Path::new("."))
            .join("installation");
        return write_embedded(&beside);
    }
    let env = Environment::of_process().map_err(|e| e.to_string())?;
    Ok(env.prefix)
}

/// The node's unix socket: `<data>/socket`.
pub fn admin_socket(config: &NodeConfig) -> PathBuf {
    config
        .database
        .parent()
        .unwrap_or(Path::new("."))
        .join("socket")
}

/// A node that listens on a TCP address is administered with a passkey,
/// and starts only if it has one or is given a one-time password to enrol
/// one with (`PSIBASE_ADMIN_ENROLL_PASSWORD`, gofractally/psibase#2395).
/// This gives it one, unless the environment already does: made once,
/// kept in the data directory for the user to read (it is asked for by the
/// node's admin page, Node Settings, the first time; after a passkey is
/// enrolled it is spent and means nothing).
fn admin_enrolment_password(config: &NodeConfig) -> Result<(), String> {
    const VARIABLE: &str = "PSIBASE_ADMIN_ENROLL_PASSWORD";
    if std::env::var_os(VARIABLE).is_some_and(|v| !v.is_empty()) {
        return Ok(());
    }
    let path = config
        .database
        .parent()
        .unwrap_or(Path::new("."))
        .join("admin-enroll-password");
    let password = match std::fs::read_to_string(&path) {
        Ok(kept) if kept.trim().len() >= 16 => kept.trim().to_string(),
        _ => {
            use rand_core::RngCore;
            let mut bytes = [0u8; 15];
            rand_core::OsRng.fill_bytes(&mut bytes);
            let made: String = bytes
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<Vec<_>>()
                .chunks(5)
                .map(|c| c.concat())
                .collect::<Vec<_>>()
                .join("-");
            use std::io::Write;
            use std::os::unix::fs::OpenOptionsExt;
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(&path)
                .map_err(|e| format!("{}: {e}", path.display()))?;
            writeln!(file, "{made}").map_err(|e| format!("{}: {e}", path.display()))?;
            made
        }
    };
    std::env::set_var(VARIABLE, password);
    Ok(())
}

/// The command line of the `psinode` this is.
pub fn node_arguments(config: &NodeConfig, tls: Option<&crate::tls::Identity>) -> Vec<String> {
    let mut args = vec![
        config.database.to_string_lossy().into_owned(),
        // Loopback only, both families: `<app>.localhost` resolves to
        // either, and a browser tries the first it is given.
        "--listen".to_string(),
        format!("127.0.0.1:{}", config.port),
        "--listen".to_string(),
        format!("[::1]:{}", config.port),
        "--host".to_string(),
        config.host.clone(),
        "--status-interval".to_string(),
        "0".to_string(),
    ];
    if let Some(name) = &config.name {
        args.push("--host".to_string());
        args.push(name.clone());
    }
    // The operator's way in that needs no sign-in: the node's own socket
    // in the data directory (the user's, mode 0700). Tools use it; a page
    // cannot reach it.
    args.push("--listen".to_string());
    args.push(admin_socket(config).to_string_lossy().into_owned());
    // The window's listener: TLS, with the certificate of the data
    // directory (tls.rs).
    if let (Some(port), Some(identity)) = (config.tls_port, tls) {
        for address in ["127.0.0.1", "[::1]"] {
            args.push("--listen".to_string());
            args.push(format!("https://{address}:{port}"));
        }
        args.push("--tls-cert".to_string());
        args.push(identity.certificate_file.to_string_lossy().into_owned());
        args.push("--tls-key".to_string());
        args.push(identity.key_file.to_string_lossy().into_owned());
    }
    for peer in &config.peers {
        args.push("--peer".to_string());
        args.push(peer.clone());
    }
    args.extend(config.extra.iter().cloned());
    args
}

fn run(config: &NodeConfig, tell: Box<dyn Fn(NodeEvent) + Send>) -> Result<i32, String> {
    let prefix = installation(config)?;
    let env = Environment {
        current_dir: std::env::current_dir().map_err(|e| e.to_string())?,
        prefix,
        passphrase: None,
    };
    let packages = Some(env.package_path()).filter(|p| p.is_dir()).ok_or_else(|| {
        format!(
            "no node-local services: {} is not a directory (name an installation with --prefix, or build with PSIBROWSER_EMBED_PREFIX)",
            env.package_path().display()
        )
    })?;
    // As `psinode-rs`'s main: the config file may use these.
    std::env::set_var("PREFIX", &env.prefix);
    std::env::set_var("PSIBASE_DATADIR", env.prefix.join("share").join("psibase"));
    admin_enrolment_password(config)?;
    // A socket left by a run that did not end cleanly is in the way of this one's.
    let _ = std::fs::remove_file(admin_socket(config));
    let identity = match config.tls_port {
        Some(_) => {
            let place = config.database.parent().unwrap_or(&config.database);
            Some(crate::tls::identity(
                place,
                config.name.as_deref().unwrap_or(&config.host),
            )?)
        }
        None => None,
    };
    let options = match options::parse(&node_arguments(config, identity.as_ref()), &env) {
        Outcome::Run(options) => options,
        Outcome::Error(message) => return Err(message),
        Outcome::Help | Outcome::Version => {
            return Err("--help and --version are not options of the node here".to_string())
        }
    };
    let startup = psinode::startup::prepare(&options, &env.current_dir, None, None)?;
    psinode::logging::configure(&startup.config.host.loggers, &startup.root).map_err(|e| e.0)?;
    let settings = Settings::new(&options, &startup, Some(packages))?;
    // `--mount` and the config file's `mount`: what x-admin serves the
    // packages from (psinode/MOUNTS.md).
    psinode::mounts::install(&options, &startup, &settings)?;
    // What only a program that links the node may ask of it: light mode,
    // and, since this node never produces, that what it is given to
    // forward goes to its peers (forward.rs).
    let embedding = psinode::run::Embedding {
        trust_producers_for_transaction_proofs: config.light,
        forward_to_producers: crate::forward::to_peers(&config.peers),
    };
    let subsystems: Vec<Box<dyn Subsystem>> = vec![Box::new(Link(tell, config.engine))];
    let result = psinode::run::run_embedded(
        &options,
        &startup,
        &settings,
        &env.config_template_path(),
        subsystems,
        embedding,
    );
    if let Err(message) = &result {
        log::error!(target: "psinode", "{message}");
    }
    psinode::logging::shutdown();
    result
}

/// Starts the node on its own thread. `tell` is called on that thread:
/// once with [`NodeEvent::Started`] when the node runs, and last with
/// [`NodeEvent::Ended`].
pub fn spawn<F>(config: NodeConfig, tell: F) -> std::io::Result<std::thread::JoinHandle<()>>
where
    F: Fn(NodeEvent) + Send + Clone + 'static,
{
    std::thread::Builder::new()
        .name("psibrowser-node".to_string())
        .spawn(move || {
            let result = run(&config, Box::new(tell.clone()));
            tell(NodeEvent::Ended(result));
        })
}

/// Asks the node to stop, as SIGTERM asks `psinode`. The node's loop has
/// the handler; before the loop runs there is none, and the default
/// action ends the process, which is also what was asked for.
pub fn request_stop() {
    // SAFETY: a signal to this process.
    unsafe {
        libc::kill(libc::getpid(), libc::SIGTERM);
    }
}

/// A free loopback port (a moment ago).
pub fn free_port() -> std::io::Result<u16> {
    Ok(std::net::TcpListener::bind(("127.0.0.1", 0))?
        .local_addr()?
        .port())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_experiments_settings_are_ones_the_engine_has() {
        let with = |compact_mb, read_cache_mb| EngineSettings {
            compact_mb,
            read_cache_mb,
        };
        for good in [
            with(None, None),
            with(Some(0), None),
            with(Some(32), Some(32)),
            with(Some(16), Some(256)),
            with(None, Some(MOST_READ_CACHE_MB)),
        ] {
            assert_eq!(good.check(), Ok(()), "{good:?}");
        }
        // More than a segment; a cache that would pin nothing, or part of a
        // segment, or more than a store has, or that overflows in bytes.
        for bad in [
            with(Some(33), None),
            with(Some(u32::MAX), Some(32)),
            with(None, Some(0)),
            with(None, Some(31)),
            with(Some(32), Some(48)),
            with(None, Some(MOST_READ_CACHE_MB + 32)),
            with(None, Some(1 << 44)),
            with(None, Some(u64::MAX)),
        ] {
            let why = bad.check().expect_err("refused");
            assert!(why.starts_with("--engine-"), "{bad:?}: {why}");
        }
    }
}
