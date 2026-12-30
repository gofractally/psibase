//! The run loop of the binary (`programs/psinode/main.cpp:1588`, `run`, as
//! far as a node without services goes): open or create the database
//! (recovering it if its last writer was killed), build the fork database
//! and the node, start the subsystems, connect to the peers, and run until
//! a signal.
//!
//! # Threads, and how a subsystem joins the loop
//!
//! **One thread owns the chain.** The loop below runs on the main thread
//! inside `block_on`; the [`Node`], and with it every block's execution,
//! runs inside it between two awaits. Everything else is a *subsystem*: it
//! runs on other threads (tasks of the runtime's workers, or threads of
//! its own) and reaches the node only through queues.
//!
//! * The **peer link**. Subsystems can hand connections to [`Node::add_peer`].
//!   With node-local services, `x-peers` also hands over WebSockets from
//!   the HTTP server. [`crate::peer_manager`] reads
//!   and writes it for the node (C++ `peer_manager.hpp`). Without them (a
//!   binary with no `share/psibase/packages`) the node dials its `--peer`s
//!   itself with `psinode-net`'s connector, whose connections run on the
//!   runtime's workers. Either way the loop takes the link's events and
//!   gives it frames (`Node::actions`).
//! * A [`Subsystem`] is started once the node exists and is given a
//!   [`NodeHandle`]: a `Send + Clone` handle whose [`NodeHandle::call`]
//!   runs a closure on the node thread between two events and returns its
//!   result. The status endpoint (`status::StatusEndpoint`) is one. An HTTP
//!   server with service threads is the next: its listener and its
//!   connections are tasks or threads of its own; a request that needs the
//!   node's state as the node thread sees it (head, peers, a transaction to
//!   queue) goes through `call`; a query that only reads the chain's state
//!   should not (see `NOTES.md`, "Threads", for what that needs from
//!   `psinode-native`). Adding it is one more entry in the list `main`
//!   passes to [`run`]; the loop does not change.
//! * When the loop ends, each subsystem is stopped (`Running::stop`) while
//!   the peer connections close, and all of it is bounded by
//!   [`SHUTDOWN_LIMIT`].

use crate::node::{Action, Node};
use crate::settings::{Settings, NOT_IMPLEMENTED};
use crate::status::{dump_state, Status};
use psinode_native::db::SharedDatabase;
use psinode_native::fork_db::{ForkDb, ForkError};
use psinode_native::system_context::SystemContext;
use psinode_native::vm_engine::WasmCache;
use psinode_net::{
    CloseCode, ConnectorConfig, LinkConfig, NetEvent, PeerId, PeerManager, PeerManagerConfig,
    ReconnectConfig, RoutingBase, SendError,
};
use psinode_options::options::Options;
use psinode_prover::{ProofVerifier, Prover};
use psinode_storage::OpenMode;
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::rc::Rc;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};

/// How many framed messages may wait for one peer. The C++ queue has no
/// bound; a peer that falls this far behind is disconnected instead.
pub const OUTBOX_CAPACITY: usize = 4096;

/// The worker threads of the runtime: the peer link and the tasks of the
/// subsystems. The node itself has one thread: the main thread.
pub const LINK_THREADS: usize = 2;

/// How long the node waits for its connections to close and its subsystems
/// to stop when it stops.
pub const SHUTDOWN_LIMIT: Duration = Duration::from_secs(2);

/// How long a clean stop keeps its links open for the block it finished to
/// be written to every ready peer.
pub const LAST_BLOCK_LIMIT: Duration = Duration::from_secs(2);

/// How many calls of subsystems may wait for the node thread.
pub const NODE_CALLS: usize = 64;

/// Why the loop ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Exit {
    Signal,
    StopAtBlock,
    ConsensusFailure,
    LinkGone,
    /// A write was refused because the store is full (`storage_full.rs`).
    StorageFull,
    /// The store failed under a block the node was executing, and not for
    /// lack of room (`ForkDb::store_failed`): a node with a bad disk
    /// stops.
    StoreFailed,
    /// The merge thread ended by itself: without it the node makes no
    /// delta set, commits to none and removes no file.
    MergeThreadStopped,
    /// A flush of the store failed (`psinode_storage::flush_failure`,
    /// gofractally/psitri#64): what the disk holds is unknown, so the node
    /// stops and the process ends with the engine's exit code for it.
    FlushFailed,
}

/// Something the node thread runs between two events.
pub type NodeTask = Box<dyn FnOnce(&mut Node) + Send>;

/// How a subsystem on another thread reaches the node. `Send` and `Clone`.
#[derive(Clone)]
pub struct NodeHandle {
    tasks: mpsc::Sender<NodeTask>,
}

impl NodeHandle {
    /// Runs `f` on the node thread between two events (so never while a
    /// block executes) and returns what it returns. `None`: the node has
    /// stopped. The closure must be short: the node handles nothing else
    /// while it runs.
    pub async fn call<R, F>(&self, f: F) -> Option<R>
    where
        R: Send + 'static,
        F: FnOnce(&mut Node) -> R + Send + 'static,
    {
        let (reply, answer) = oneshot::channel();
        let task: NodeTask = Box::new(move |node| {
            let _ = reply.send(f(node));
        });
        self.tasks.send(task).await.ok()?;
        answer.await.ok()
    }

    /// [`call`](Self::call) for a thread that is not a task of the runtime
    /// (a service thread).
    pub fn blocking_call<R, F>(&self, f: F) -> Option<R>
    where
        R: Send + 'static,
        F: FnOnce(&mut Node) -> R + Send + 'static,
    {
        let (reply, answer) = oneshot::channel();
        let task: NodeTask = Box::new(move |node| {
            let _ = reply.send(f(node));
        });
        self.tasks.blocking_send(task).ok()?;
        answer.blocking_recv().ok()
    }
}

/// A part of the node that runs beside the loop: see the module text.
pub trait Subsystem {
    fn name(&self) -> &'static str;
    /// Called on the node thread, inside the runtime (so `tokio::spawn`
    /// works), after the database is open and before the first event. An
    /// `Err` stops the node before it starts.
    fn start(self: Box<Self>, node: NodeHandle) -> Result<Box<dyn Running>, String>;
}

/// A started [`Subsystem`].
pub trait Running {
    /// Stops it: no new work is accepted, what is in progress ends. The
    /// loop waits for the future for at most [`SHUTDOWN_LIMIT`], while it
    /// still answers [`NodeHandle::call`].
    fn stop(self: Box<Self>) -> Pin<Box<dyn Future<Output = ()> + Send>>;
}

/// How long a starting node waits for a store that is locked before it tries
/// to open it all the same.
const STORE_LOCK_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

/// Opens (or creates) the database of the node as the C++ does
/// (`SharedDatabase database{db_path, {...}, open_mode::resize}`), and says
/// what the C++ says about it. A store whose last writer did not close it
/// is recovered by this open.
/// The system context of a node on `shared`: with the store of state
/// deltas (doc/consensus/state-deltas.md). Every block the node builds or
/// runs has its delta made, on a thread of its own, and kept in a file
/// beside the database's; what names a block's delta is in the header of
/// the next block and in the state checksum producers sign. The node is
/// made with this, and so are the nodes of the tests (`tests/common`):
/// a context without the store computes other checksums.
pub fn node_system_context(
    shared: &SharedDatabase,
    wasm_cache: WasmCache,
) -> Result<Rc<SystemContext>, String> {
    let system_context = Rc::new(SystemContext::new(shared.clone(), wasm_cache));
    *system_context.state_deltas.borrow_mut() = Some(Rc::new(
        psinode_native::state_deltas::StateDeltas::new(
            shared.share(),
            Some(psinode_native::state_deltas::directory_of(
                &shared.directory(),
            )),
        )
        .map_err(|e| e.to_string())?,
    ));
    Ok(system_context)
}

/// A database of a node from before a change of the status row's form is
/// not read and not converted: said when the store is opened, in the words
/// `BlockContext::status` has for it, before any thread reads a row. A store
/// with no status row (a new one) passes.
pub fn check_status_row(shared: &SharedDatabase) -> Result<(), String> {
    let reading = psinode_native::db::Database::new(shared.clone(), shared.get_head());
    let _session = reading.start_read().map_err(|e| e.to_string())?;
    if let Some(bytes) = reading
        .kv_get_raw(
            psibase::StatusRow::DB,
            &psio::to_key(&psibase::status_key()),
        )
        .map_err(|e| e.to_string())?
    {
        psio::from_pssz::<psibase::StatusRow>(&bytes).map_err(|e| {
            format!("the status row of this database cannot be read ({e}): it was not written by a node of this version")
        })?;
    }
    Ok(())
}

pub fn open_database(settings: &Settings) -> Result<(Rc<SystemContext>, SharedDatabase), String> {
    let dir = &settings.database;
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    // A node restarted right after its last process was killed can find the
    // store locked for an instant by nobody that exists (see
    // `psinode_storage::wait_unlocked`). Wait for that, for a bounded time; a
    // store another process really holds is still refused by the open below,
    // which says so.
    let state = dir.join("state");
    if !psinode_storage::wait_unlocked(&state, STORE_LOCK_WAIT) {
        log::warn!(target: "psinode",
            "The database is still locked after {} s; another process may be using it",
            STORE_LOCK_WAIT.as_secs());
    }
    let recovering = psinode_storage::needs_recovery(&state);
    if recovering {
        // The C++ node recovers without a word; this line is the Rust node's.
        log::info!(target: "psinode", "The database was not shut down cleanly; recovering it");
    }
    let shared = SharedDatabase::open(dir, &settings.db, OpenMode::Resize)
        .map_err(|e| format!("{}: {e}", dir.display()))?;
    if recovering {
        log::info!(target: "psinode", "The database is recovered");
    }
    check_status_row(&shared)?;
    let usage = shared.storage_usage();
    log::info!(target: "psinode",
        "Storage size {} MiB, may grow to {} MiB ({})",
        usage.size_bytes >> 20,
        usage.limit_bytes >> 20,
        if usage.disk_bound { "the disk's free space less database-min-free-space" } else { "database-max-size" });
    if !usage.blocks_reserved {
        log::warn!(target: "psinode", "This filesystem does not reserve blocks for the database: a full disk can end the node abruptly instead of stopping it");
    }
    // The system refused the address space the store asked for and what it
    // gave is less than database-max-size: said once, and the node starts
    // (gofractally/psibase#2400).
    if let Some(capped) = shared
        .storage_address_space()
        .as_ref()
        .and_then(psinode_storage::capped_store_warning)
    {
        log::warn!(target: "psinode", "{capped}");
    }
    log::info!(target: "psinode",
        "Storage engine=psitri.big sync={} read-cache=false pinned-cache-MiB=0 cache-policy=disabled (performance qualification pending)",
        settings.sync_name);
    let artifacts = settings
        .artifacts
        .as_ref()
        .map(psizam::engine::ArtifactCache::in_directory);
    let wasm_cache = WasmCache::new(128, artifacts).map_err(|e| e.to_string())?;
    let system_context = node_system_context(&shared, wasm_cache.clone())?;
    // History events are indexed by the node-local service x-index
    // (`main.cpp`: `system->eventIndexer`), in a system context of its own
    // on the same database that keeps no trace. It is made at the first
    // block that has history events, by when the node has its socket set
    // and watchdog.
    {
        let node_context = Rc::downgrade(&system_context);
        let database = shared.clone();
        let wasm_cache = wasm_cache.clone();
        *system_context.event_indexer.borrow_mut() = Some(Rc::new(
            psinode_native::event_indexer::EventIndexer::new(Box::new(move || {
                let mut context = SystemContext::new(database.clone(), wasm_cache.clone());
                context.trace = false;
                if let Some(node) = node_context.upgrade() {
                    *context.watchdog_manager.borrow_mut() = node.watchdog_manager.borrow().clone();
                    *context.sockets.borrow_mut() = node.sockets.borrow().clone();
                }
                Ok(context)
            })),
        ));
    }
    // Index threads (psinode-native/INDEX-THREADS.md): the history index
    // on thread 0 and index requests on threads 1 to 3, each with a system
    // context of its own made on its thread. `PSINODE_INDEX_THREADS`:
    // `threads` (the default), `inline` (the same work on the chain
    // thread, at the join) or `off` (as before this: history indexed on
    // the chain thread when the block is complete, index requests
    // numbered and not indexed).
    {
        use psinode_native::index_threads::{IndexThreads, Spawn};
        let how = std::env::var("PSINODE_INDEX_THREADS").unwrap_or_else(|_| "threads".into());
        let watchdog = system_context
            .watchdog_manager
            .borrow_mut()
            .get_or_insert_with(|| {
                std::sync::Arc::new(psinode_native::watchdog::WatchdogManager::new())
            })
            .clone();
        let spawn = match how.as_str() {
            "off" => None,
            "inline" => {
                let database = shared.clone();
                let artifacts = settings.artifacts.clone();
                // (index requests only: the history index stays with the
                // node's own context here)
                Some(Spawn::Inline(Box::new(move |metered| {
                    let artifacts = artifacts
                        .as_ref()
                        .map(psizam::engine::ArtifactCache::in_directory);
                    // (no watchdog either way: an index event is ended
                    // by what it does, never by this node's clock)
                    let cache = if metered {
                        WasmCache::metered(128, artifacts)?
                    } else {
                        WasmCache::new(128, artifacts)?
                    };
                    let mut context = SystemContext::new(database.clone(), cache);
                    context.trace = false;
                    Ok(context)
                })))
            }
            _ => {
                let database = shared.share();
                let artifacts = settings.artifacts.clone();
                Some(Spawn::Threads(std::sync::Arc::new(move |metered| {
                    let database = database.attach()?;
                    let artifacts = artifacts
                        .as_ref()
                        .map(psizam::engine::ArtifactCache::in_directory);
                    // Index requests run under gas, counted by the
                    // engine: a cache of metered modules, and no
                    // watchdog. The history index of thread 0 is as
                    // before.
                    let cache = if metered {
                        WasmCache::metered(128, artifacts)?
                    } else {
                        WasmCache::new(128, artifacts)?
                    };
                    let mut context = SystemContext::new(database, cache);
                    context.trace = false;
                    if !metered {
                        *context.watchdog_manager.borrow_mut() = Some(watchdog.clone());
                    }
                    Ok(context)
                })))
            }
        };
        if let Some(spawn) = spawn {
            log::info!(target: "psinode", "Index threads: {how}");
            *system_context.index_threads.borrow_mut() = Some(Rc::new(IndexThreads::new(spawn)));
        }
    }
    Ok((system_context, shared))
}

/// C++ `node.set_producer_id(config.producer)`: a producer name changed
/// through x-admin (`admin_config.rs`) becomes the node's, unless the node
/// has no key yet (it is then nobody, and takes the name when its vault
/// is unlocked: `wanted`).
fn take_producer_change(node: &mut Node, wanted: &mut psibase::AccountNumber, no_key: bool) {
    let Some(producer) = crate::admin_config::take_producer_change() else {
        return;
    };
    *wanted = producer;
    if no_key {
        return;
    }
    match node.set_producer_id(producer) {
        Ok(()) => {
            log::info!(target: "psinode", "Producer name changed through x-admin: {producer}")
        }
        Err(e) => {
            log::error!(target: "psinode", "The producer name was not changed to {producer}: {e:?}")
        }
    }
}

/// "If the server's config file doesn't exist yet, create it"
/// (`main.cpp:1702-1713`): the installation's template, with the `listen`
/// and `host` lines of what this node was started with. A template names a
/// listener and a host for a node started with nothing else; a node
/// started with listeners and a host name of its operator's choosing must
/// not find the template's in its file at a later start without them.
pub fn create_config_file(
    database: &Path,
    template: &Path,
    listen: &[psinode_http::server::ListenSpec],
    hosts: &[String],
) {
    let config = database.join("config");
    if !config.exists() && template.is_file() {
        let written = std::fs::read_to_string(template).and_then(|text| {
            std::fs::write(
                &config,
                config_with_hosts(&config_with_listeners(&text, listen), hosts),
            )
        });
        if let Err(e) = written {
            log::warn!(target: "psinode", "{}: {e}", config.display());
        }
    }
}

/// `template` with its lines of `key` (those that are not comments)
/// replaced, where the first of them stands, by `lines`. With no `lines`
/// the file is the template.
fn config_with_lines(template: &str, key: &str, lines: &[String]) -> String {
    let is_of_key = |line: &str| {
        line.trim_start()
            .strip_prefix(key)
            .is_some_and(|rest| rest.trim_start().starts_with('='))
    };
    if lines.is_empty() {
        return template.to_string();
    }
    let mut out = String::new();
    let mut placed = false;
    for line in template.split_inclusive('\n') {
        if !is_of_key(line) {
            out.push_str(line);
            continue;
        }
        if placed {
            continue;
        }
        placed = true;
        for line in lines {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// `template` with its `listen` lines replaced by one line for each of
/// `listen`. A node that listens on nothing chose nothing: the file is
/// the template (a node with no HTTP server acts on no listener, and the
/// same directory may be started later by an installation that has one).
pub fn config_with_listeners(
    template: &str,
    listen: &[psinode_http::server::ListenSpec],
) -> String {
    use psinode_http::server::ListenSpec;
    let lines: Vec<String> = listen
        .iter()
        .map(|spec| match spec {
            ListenSpec::Tls(address) => format!("listen   = https://{address}"),
            ListenSpec::Tcp(address) => format!("listen   = http://{address}"),
            ListenSpec::Local(path) => format!("listen   = {}", path.display()),
        })
        .collect();
    config_with_lines(template, "listen", &lines)
}

/// `template` with its `host` lines replaced by one line for each of the
/// host names the node answers to.
pub fn config_with_hosts(template: &str, hosts: &[String]) -> String {
    let lines: Vec<String> = hosts
        .iter()
        .map(|host| format!("host     = {host}"))
        .collect();
    config_with_lines(template, "host", &lines)
}

/// The node's vault (`VAULT.md`): its block-signing key is one of the
/// node's keys from here on, holding a claim while the vault is unlocked
/// and none while it is locked or not made.
///
/// What a node asked to serve over plain HTTP on a port is told.
pub const PLAIN_HTTP_REFUSED: &str = "nothing is served over plain HTTP on a port";

/// The owner, 2026-12-13: "we shouldn't serve anything over plain http",
/// "even localhost should refuse http", "a proxy on unix sockets where
/// the proxy serves https is acceptable", and of a port that only
/// redirects to https: "redirect is ok". So a TCP listener is HTTPS, on
/// loopback too (any page in a browser of this machine reaches a loopback
/// port). A plain HTTP one answers every request with a redirect to the
/// node's HTTPS listener and serves nothing; with no HTTPS listener to
/// redirect to it is refused. What is not HTTPS and is served is a UNIX
/// socket, which is no port: the tests, the tools of this machine, a
/// proxy that serves HTTPS.
fn plain_http_only_redirects(options: &Options) -> Result<(), String> {
    use psinode_options::listen::{Address, ListenSpec};
    let https = options.listen.iter().find_map(|spec| match spec {
        ListenSpec::Https(_, port) => Some(*port),
        _ => None,
    });
    for spec in &options.listen {
        if let ListenSpec::Http(address, port) = spec {
            let text = match address {
                Address::V4(a) => std::net::Ipv4Addr::from(*a).to_string(),
                Address::V6(a, _) => format!("[{}]", std::net::Ipv6Addr::from(*a)),
            };
            if https.is_none() {
                return Err(format!(
                    "listen = {text}:{port}: {PLAIN_HTTP_REFUSED}. Listen with https (https://{text}:{port}, with tls-cert and tls-key), or on a UNIX socket; beside an https listener such a port redirects to it"
                ));
            }
            log::info!(target: "psinode", "listen = {text}:{port}: plain HTTP, every request is redirected to https");
        }
    }
    // From here every thread redirects what comes over plain HTTP on TCP.
    psinode_http::handle_request::PLAIN_HTTP_REDIRECTS_TO.store(
        u32::from(https.unwrap_or(443)) + 1,
        std::sync::atomic::Ordering::Relaxed,
    );
    Ok(())
}

/// The variable that unlocked a development node's vault before
/// `--insecure-test-mode`: refused by name, so that a script that still
/// sets it is told, and its node does not sit closed without a word.
const OLD_DEV_SECRET: &str = "PSINODE_DEV_VAULT_SECRET";

/// `--insecure-test-mode` (the owner, 2026-12-13: "a command line arg
/// --insecure-test-mode that allows tests to continue to function over
/// unix sockets"): the vault is made or unlocked at start from
/// [`psinode_vault::INSECURE_TEST_SECRET`], with no passkey, and no
/// admin's touch is asked for. Said in the log every time; a vault that a
/// passkey made is not unlocked by it, and the node stops.
fn attach_vault(options: &Options, system_context: &SystemContext) -> Result<(), String> {
    let Some(vault) = system_context.vault.borrow().clone() else {
        return Ok(());
    };
    if std::env::var_os(OLD_DEV_SECRET).is_some() {
        return Err(format!(
            "{OLD_DEV_SECRET} is not read any more: a test node is started with --insecure-test-mode"
        ));
    }
    // What a locked node sends to x-admin's page: its own front page, by
    // these names (psinode-http, `locked_redirect`).
    let _ = psinode_http::handle_request::NODE_HOSTS.set(
        psinode_options::options::AdminOptions::of(&options.service)?
            .hosts
            .iter()
            .map(|host| host.trim_end_matches('.').to_ascii_lowercase())
            .collect(),
    );
    if options.insecure_test_mode {
        // Never on a node that others can reach: its keys are behind a
        // value every build has. Only a node that listens on this machine
        // alone.
        //
        // x-admin relies on the two refusals below: on a node whose
        // vault says `development`, it starts on a TCP listener with no
        // admin passkey and no enrolment password (AdminLogin.cpp,
        // startRefusal). That is safe only while this option cannot be
        // given to a node that others reach. test_vault.py holds both
        // refusals.
        // (The same is judged again when a configuration is written
        // while the node runs: `AdminConfig::check`.)
        let hosts = psinode_options::options::AdminOptions::of(&options.service)?.hosts;
        if let Some(refusal) = crate::admin_config::test_mode_refusal(&hosts, &options.listen) {
            return Err(refusal);
        }
        let mut vault = vault.lock().unwrap_or_else(|e| e.into_inner());
        match vault.unlock_for_development(&psinode_vault::INSECURE_TEST_SECRET)? {
            psinode_vault::Unlock::Waiting => {
                return Err("--insecure-test-mode: this node's vault was made with a passkey, it is not a test node's. Start the node without the option and unlock the vault with the admin passkey".into())
            }
            _ => log::warn!(target: "psinode",
                "INSECURE TEST MODE: the node's vault is unlocked without a passkey, from a value that is not secret, and no admin's touch is asked for. Its keys protect nothing"),
        }
    }
    // From here the node does nothing but answer x-admin's host until its
    // vault is unlocked (VAULT.md, section 8).
    system_context.vault_gate.enforce();
    if system_context.vault_gate.closed() {
        log::warn!(target: "psinode", "{}. Until then the node answers only x-admin's host: no peers, no sync, no blocks", psinode_vault::Gate::CLOSED);
    }
    options
        .keys
        .add(std::sync::Arc::new(psinode_prover::VaultProver::new(
            vault,
            psinode_prover::vault::BLOCK_SIGNING,
        )));
    Ok(())
}

/// The keys of `--key`: each must sign what its own public half accepts.
/// The node does not sign yet, so this is all it does with them; a key
/// whose signature its own public half does not accept would never produce
/// a valid block.
///
/// IT CHECKS A KEY AND RUNS NO CLAIM'S CODE (doc/consensus/claims-build.md,
/// 5.5): the key's type is asked of the key's own bytes, and the signature
/// is checked natively. The claim each prover is asked by names code that
/// is no chain's: a prover answers for its key under any code.
pub fn check_keys(options: &Options) -> Result<usize, String> {
    let data = b"psinode-rs key check";
    let keys = options.held_keys();
    for key in &keys {
        let claim = psibase::Claim {
            verifier: psibase::sha256(b"psinode-rs key check: no chain, any code"),
            rawData: key.rawData.clone(),
        };
        let proof = options
            .keys
            .prove(data, &claim)
            .map_err(|e| e.to_string())?;
        psinode_prover::NativeEcdsaVerifier
            .exec_verify_proof(&psibase::sha256(data), &claim, &proof)
            .map_err(|e| {
                format!(
                    "key {}: {e}",
                    psio::hex::to_hex(psinode_prover::fingerprint(&key.rawData))
                )
            })?;
    }
    Ok(keys.len())
}

/// `--dump-state`: the state at the stored head, then exit.
pub fn run_dump(settings: &Settings, path: &Path, dbs: &[u32]) -> Result<(), String> {
    let (system_context, shared) = open_database(settings)?;
    let chain = ForkDb::new(system_context).map_err(|e| e.to_string())?;
    let head = chain.get_head_state();
    let counts = dump_state(&shared, &chain.get_head_revision(), dbs, path)?;
    println!(
        "dump head={} {} file={} rows={}",
        head.block_num(),
        psio::hex::to_hex(head.block_id()),
        path.display(),
        counts
            .iter()
            .map(|(db, rows)| format!("{db}:{rows}"))
            .collect::<Vec<_>>()
            .join(",")
    );
    Ok(())
}

/// Does what the node queued: frames to the link, peers to close.
/// `service_peers`: connections handed to the node (`crate::peer_manager`);
/// otherwise they are the native link's.
fn drain_actions(
    node: &mut Node,
    peers: &PeerManager,
    service_peers: &mut Option<crate::peer_manager::PeerManager>,
    sent: &mpsc::UnboundedSender<(PeerId, bool)>,
) {
    while let Some(action) = node.actions.pop_front() {
        if let Some(service_peers) = service_peers {
            match action {
                Action::Send {
                    peer,
                    frame,
                    notify,
                } => service_peers.async_send(peer, frame, notify),
                Action::Disconnect { peer } => {
                    service_peers.close(peer, psinode_native::socket::CloseCode::Error);
                }
            }
            continue;
        }
        match action {
            Action::Send {
                peer,
                frame,
                notify,
            } => match peers.async_send(peer, frame) {
                Ok(ticket) => {
                    if notify {
                        let sent = sent.clone();
                        tokio::spawn(async move {
                            let ok = ticket.written().await.is_ok();
                            let _ = sent.send((peer, ok));
                        });
                    }
                }
                Err(SendError::Full) => {
                    log::warn!(target: "p2p", "[peer {peer}] the peer does not read: {OUTBOX_CAPACITY} messages are waiting; disconnecting");
                    node.disconnect_peer(peer);
                }
                Err(_) => {
                    // The peer is gone; its Disconnect event follows.
                    if notify {
                        let _ = sent.send((peer, false));
                    }
                }
            },
            Action::Disconnect { peer } => {
                peers.disconnect(peer, CloseCode::Error);
            }
        }
    }
}

/// A block the fork database did not execute because the store had no room
/// for it stops the node, whether or not the store's callback reported the
/// refusal (`storage_full.rs`, `Watch::block_refused`). One comparison per
/// turn when there is none.
fn note_block_refused_for_space(node: &Node, storage_full: &crate::storage_full::Watch) {
    if let Some((id, why)) = node.chain.refused_for_space() {
        if !storage_full.seen() {
            storage_full.block_refused(&crate::node::hex(id), why);
        }
    }
}

/// The line for a store that failed under a block (an I/O error, a
/// damaged file; not a full store). `what`: "block N ID: not executed",
/// "block N: not produced".
pub fn store_failed_message(what: &str, why: &str) -> String {
    format!("The store failed ({why}); {what}. Stopping: a node whose store fails does not go on.")
}

/// The node's last line after such a stop.
pub const STORE_FAILED: &str = "Stopped because the store failed; see the error above";

/// The line for a flush of the store that failed (gofractally/psitri#64).
/// `why` is the engine's text: the operation, the file and the system's
/// error.
pub fn flush_failed_message(why: &str) -> String {
    format!("A flush of the database failed ({why}). What the disk holds is not known; nothing after it is reported durable. Stopping with exit status {}; the database is recovered when it is next opened.", psinode_storage::flush_failure::EXIT_CODE)
}

/// Said once in a process, by whoever sees it first: the loop or the end.
static FLUSH_FAILURE_SAID: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Whether a flush of the store has failed, said once at severity
/// `critical`. One atomic read per turn of the loop; the same question is
/// asked a last time when the store has been closed ([`flush_failed_exit`]).
fn flush_failed() -> bool {
    let Some(why) = psinode_storage::flush_failure::seen() else {
        return false;
    };
    if !FLUSH_FAILURE_SAID.swap(true, std::sync::atomic::Ordering::SeqCst) {
        crate::logging::critical("psinode", &flush_failed_message(why));
    }
    true
}

/// The exit status of a process whose store's flush failed, whatever the
/// run ended with otherwise; `code` when none did. To be asked when the
/// store is closed, because the close is where a failure of the
/// compactor's flush, or of the close's own, is first seen.
pub fn flush_failed_exit(code: i32) -> i32 {
    if flush_failed() {
        psinode_storage::flush_failure::EXIT_CODE
    } else {
        code
    }
}

/// A block the fork database did not execute because the store failed
/// under it stops the node, as one it had no room for does
/// (`note_block_refused_for_space`): the loop is left at once, everything
/// is stopped in order, the store is closed, and the exit status is 1.
/// Says so once, at severity `critical`.
fn store_failed(node: &Node, said: &mut bool) -> bool {
    // A failed flush is said by `flush_failed`, with its own exit code.
    if psinode_storage::flush_failure::seen().is_some() {
        return false;
    }
    let Some((what, why)) = node.chain.store_failed() else {
        return false;
    };
    if !std::mem::replace(said, true) {
        crate::logging::critical("psinode", &store_failed_message(what, why));
    }
    true
}

async fn event_loop(
    node: &mut Node,
    settings: &Settings,
    subsystems: Vec<Box<dyn Subsystem>>,
    mut http: Option<crate::http::Http>,
    storage_full: &crate::storage_full::Watch,
    made_without_key: bool,
) -> Result<Exit, String> {
    let config = PeerManagerConfig {
        connector: ConnectorConfig {
            hosts: vec!["psinode-rs".to_string()],
            link: LinkConfig {
                outbox_capacity: OUTBOX_CAPACITY,
                ..LinkConfig::default()
            },
            ..ConnectorConfig::default()
        },
        reconnect: ReconnectConfig {
            base: Duration::from_secs(settings.reconnect_seconds.max(1)),
            delta: Duration::from_secs(settings.reconnect_seconds.max(1)),
            ..ReconnectConfig::default()
        },
        ..PeerManagerConfig::default()
    };
    let (peers, events) = PeerManager::new(config);
    let mut net = RoutingBase::new(peers.clone(), events);
    if settings.without_proofs {
        net = net.without_proofs();
    }
    if settings.blocks_uncompressed {
        net = net.uncompressed();
    }
    // With node-local services the peers are x-peers': x-admin gives it
    // the `peer` options of the configuration document, it dials them
    // (`socketOpen`) and takes the ones that dial in (`/p2p`), and hands
    // each connection to `service_peers`. Without services the node dials
    // them itself, as before.
    let standalone = http.is_none() && !settings.peers.is_empty();
    if standalone {
        for url in &settings.peers {
            peers.add_url(url).map_err(|e| format!("peer {url}: {e}"))?;
        }
    }

    // The subsystems, and the queue through which they reach the node.
    let (tasks_tx, mut tasks_rx) = mpsc::channel::<NodeTask>(NODE_CALLS);
    let handle = NodeHandle { tasks: tasks_tx };
    // The worker that compresses blocks tells the loop when a block's
    // parts are done: the peers that wait for them are sent the block
    // (one call for all that is done by the time it runs).
    if let Some(compressor) = &*node.chain.system_context().block_compressor.borrow() {
        let tasks = handle.tasks.clone();
        let told = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        compressor.set_waker(Box::new(move || {
            if told.swap(true, std::sync::atomic::Ordering::AcqRel) {
                return;
            }
            let done = told.clone();
            let task: NodeTask = Box::new(move |node: &mut Node| {
                done.store(false, std::sync::atomic::Ordering::Release);
                if let Err(e) = node.rows_ready() {
                    log::warn!(target: "p2p", "Sending compressed blocks: {e:?}");
                }
            });
            if tasks.blocking_send(task).is_err() {
                told.store(false, std::sync::atomic::Ordering::Release);
            }
        }));
    }
    let mut running: Vec<(&'static str, Box<dyn Running>)> = Vec::new();
    for subsystem in subsystems {
        let name = subsystem.name();
        running.push((
            name,
            subsystem
                .start(handle.clone())
                .map_err(|e| format!("{name}: {e}"))?,
        ));
    }
    drop(handle);
    // The HTTP server: `x-http::startSession`, then the listeners. Its
    // state lives on this thread (it executes services), so it is not a
    // `Subsystem`: the loop runs its jobs and gives it a turn after every
    // event.
    publish_health(node);
    if let Some(http) = &mut http {
        // The status report exists before the first request can ask for
        // it (plan T32: a request no longer waits for the loop's first
        // turn before it is read).
        http.set_status(Status::of(node).json());
        http.start()?;
    }
    // The activity line of the log (gofractally/psibase#2401): what the
    // node did, once a minute, in place of a line for every block and
    // request. Stopped when this function returns.
    let _activity_log = start_activity_log(http.as_ref().and_then(|http| http.thread_status()));
    let mut sigint = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt())
        .map_err(|e| e.to_string())?;
    let mut sigterm = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        .map_err(|e| e.to_string())?;
    let (sent_tx, mut sent_rx) = mpsc::unbounded_channel::<(PeerId, bool)>();
    let peer_events = crate::peer_manager::Events::new();
    let mut service_peers = (!standalone).then(|| {
        node.peer_events = Some(peer_events.clone());
        crate::peer_manager::PeerManager::new(peer_events.clone(), sent_tx.clone())
    });
    let mut ticker = tokio::time::interval(Duration::from_secs(settings.status_interval.max(1)));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut last_line = String::new();
    let vault_gate = node.chain.system_context().vault_gate.clone();
    // THE UNLOCK OF THE VAULT, AND ITS LOCK, IS AN EVENT OF THIS LOOP: the
    // gate tells it from the thread that unlocked (an admin's sign-in, on
    // the HTTP thread), and the turn that follows takes or leaves the
    // producer's name, below. The loop read the gate once per turn and
    // nothing it waited on was the unlock: an idle node acted on it at
    // its next turn for something else, up to the ten seconds of the
    // usage counters later, and what an admin did in that time met a
    // chain that had made no block since the node's start
    // (gofractally/psibase#3474).
    let vault_changed = std::sync::Arc::new(tokio::sync::Notify::new());
    {
        let changed = vault_changed.clone();
        vault_gate.on_change(move || changed.notify_one());
    }
    // THE LOOP STARTS FROM WHAT THE NODE WAS MADE AS, not from what the
    // gate says now: the node was made nobody or with its name by one
    // reading of the gate (`run_with`), and a sign-in can land between
    // that reading and this line (the HTTP server answers from
    // `http.start` above). The loop read the gate a second time here:
    // after such a sign-in it remembered "the node has its key" of a node
    // that was made nobody, no turn ever saw a difference, and the node
    // never took its name (gofractally/psibase#3474;
    // tests/unlock_before_loop.rs). A difference from what the node was
    // made as is a change like any later one, and the gate told nobody
    // of it (the listener was hung only now): the loop is told here, so
    // its first wait ends at once and the turn's end acts on it.
    let mut no_key = made_without_key;
    if vault_gate.closed() != no_key {
        vault_changed.notify_one();
    }
    let mut wanted_producer = settings.producer;
    // The node's own timers (`Node::poll_timers`).
    let mut timers = tokio::time::interval(Duration::from_millis(200));
    timers.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    // The usage counters are written to the node's storage every interval
    // and once more when the node stops (C++ `UsageFlusher`). The writing
    // is this thread's, which reads and writes the database already:
    // metering brings no session of its own to the storage engine
    // (gofractally/psibase#2273). It is given as little as possible: the
    // rows are gathered and serialized on a thread of the runtime (no
    // storage), and written here one batch of 128 per turn of the loop,
    // after whatever else is ready. One flush at a time.
    let usage = node.chain.system_context().usage_meter();
    let mut usage_ticker = tokio::time::interval(Duration::from_secs(
        usage
            .as_ref()
            .map_or(1, |meter| meter.settings().flush_seconds.max(1)),
    ));
    usage_ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut usage_prepare: Option<tokio::task::JoinHandle<usize>> = None;
    let mut usage_writing = false;
    let mut store_failure_said = false;

    let exit = loop {
        // A deadline that has passed is looked at here, against the clock,
        // and not only through a timer of the runtime: the runtime's timers
        // move when this thread waits, and while requests keep coming it
        // never does. (Under load a producer made a block every 4 to 5 s
        // instead of every second: PERF.md.)
        let due = node
            .next_deadline()
            .is_some_and(|at| at <= std::time::Instant::now());
        let step: Result<Option<Exit>, ForkError> = tokio::select! {
            biased;
            _ = sigint.recv() => Ok(Some(Exit::Signal)),
            _ = sigterm.recv() => Ok(Some(Exit::Signal)),
            // A write refused on another thread ends this wait; one refused
            // in a turn of this thread is seen at the end of that turn.
            _ = storage_full.refused() => Ok(Some(Exit::StorageFull)),
            // The vault was unlocked or locked: nothing is done here, the
            // gate is read at the end of every turn.
            _ = vault_changed.notified() => Ok(None),
            _ = std::future::ready(()), if due => node.on_deadline().map(|()| None),
            Some((peer, ok)) = sent_rx.recv() => node.on_sent(peer, ok).map(|()| None),
            Some(task) = tasks_rx.recv() => {
                task(node);
                Ok(None)
            }
            _ = timers.tick(), if node.next_timer().is_some() => {
                node.poll_timers();
                Ok(None)
            }
            _ = ticker.tick(), if settings.status_interval != 0 => {
                let line = Status::of(node).line();
                if line != last_line {
                    println!("{line}");
                    last_line = line;
                }
                Ok(None)
            }
            // T23: the node's deadlines (the block timer, the election
            // timer, the BFT timers), before the work that can wait.
            _ = async { match node.next_deadline() { Some(at) => tokio::time::sleep_until(at.into()).await, None => std::future::pending().await } } => {
                node.on_deadline().map(|()| None)
            }
            // What the HTTP thread tells the loop: a peer connection of
            // the services and its messages, flags, push_boot. Nothing of
            // a request or its reply runs here (gofractally/psibase#2277).
            Some(event) = async { match &mut http { Some(h) => h.next_event().await, None => None } } => {
                if let Some(http) = &mut http {
                    // A producer name that x-admin has just stored is
                    // the node's before what x-admin asks next is done:
                    // the admin page writes the name and boots the chain
                    // at once, and the boot was refused, "no producer
                    // name set", by a node that had the name and took it
                    // only after this turn.
                    take_producer_change(node, &mut wanted_producer, no_key);
                    http.handle(node, event);
                }
                Ok(None)
            }
            _ = peer_events.wait(), if !standalone => Ok(None),
            event = net.next_event(), if standalone => match event {
                None => Ok(Some(Exit::LinkGone)),
                Some(NetEvent::Connect { peer, info }) => {
                    log::info!(target: "p2p", "[peer {peer}] Connected: {info:?}");
                    node.connect(peer).map(|()| None)
                }
                Some(NetEvent::Message { peer, message }) => node.recv(peer, message).map(|()| None),
                Some(NetEvent::Disconnect { peer, reason }) => {
                    log::info!(target: "p2p", "[peer {peer}] Disconnected: {reason}");
                    node.disconnect(peer);
                    Ok(None)
                }
            },
            // T23: one transaction of the queue into the block being
            // built (C++ `process_transactions` posts itself after each).
            _ = std::future::ready(()), if node.transaction_loop_running() => {
                node.process_transactions().map(|()| None)
            }
            _ = usage_ticker.tick(), if usage.is_some() && usage_prepare.is_none() && !usage_writing => {
                let meter = usage.clone().expect("checked");
                usage_prepare = Some(tokio::task::spawn_blocking(move || meter.prepare_flush().0));
                Ok(None)
            }
            rows = async { match &mut usage_prepare { Some(prepared) => prepared.await, None => std::future::pending().await } } => {
                usage_prepare = None;
                usage_writing = rows.is_ok_and(|rows| rows != 0);
                Ok(None)
            }
            _ = std::future::ready(()), if usage_writing => {
                let meter = usage.as_ref().expect("a flush was prepared");
                let chain = &node.chain;
                let written = meter.write_flush(
                    &chain.system_context().shared_database,
                    chain.writer(),
                    psinode_native::usage_meter::UsageMeter::BATCH_ROWS,
                );
                usage_writing = match written {
                    Ok(result) => result.remaining != 0,
                    Err(e) => {
                        log::warn!(target: "psinode", "Usage counters not written: {e}");
                        false
                    }
                };
                Ok(None)
            }
        };
        note_block_refused_for_space(node, &storage_full);
        if storage_full.seen() {
            // Nothing more is handled: whatever it is would write too.
            break Exit::StorageFull;
        }
        // The merge thread ended by itself (an error of a file or of the
        // database): the node does not run on without it.
        let merge_failure = node
            .chain
            .system_context()
            .merge_thread_failed
            .borrow()
            .as_ref()
            .and_then(|failed| failed.lock().unwrap_or_else(|e| e.into_inner()).clone());
        if let Some(e) = merge_failure {
            log::error!(target: "psinode", "Stopping: the merge thread has stopped, and a node does not run without it: {e}");
            break Exit::MergeThreadStopped;
        }
        if flush_failed() {
            break Exit::FlushFailed;
        }
        if store_failed(node, &mut store_failure_said) {
            break Exit::StoreFailed;
        }
        publish_health(node);
        if let Some(http) = &http {
            if http.shutdown_requested() {
                log::info!(target: "psinode", "Shutdown requested by a service");
                break Exit::Signal;
            }
            // C++ `node.set_producer_id(config.producer)`: a producer name
            // changed through x-admin (`admin_config.rs`).
            take_producer_change(node, &mut wanted_producer, no_key);
        }
        // The vault was unlocked or locked (VAULT.md, sections 8 and 10):
        // with its key the node is the producer it is configured to be,
        // without it it is nobody.
        let closed = vault_gate.closed();
        if closed != no_key {
            no_key = closed;
            let (name, what) = match closed {
                true => (
                    psibase::AccountNumber::default(),
                    "locked: the node answers only x-admin's host",
                ),
                false => (
                    wanted_producer,
                    "unlocked: the node serves and connects to its peers",
                ),
            };
            log::info!(target: "psinode", "The node's vault is {what}");
            if let Err(e) = node.set_producer_id(name) {
                log::error!(target: "psinode", "The producer name was not changed to {name}: {e:?}");
            }
        }
        // What the peers of the services brought (connections, messages,
        // their ends), until there is nothing more: a message's handling
        // asks for the connection's next one.
        let mut step = step;
        if closed {
            if let Some(manager) = &mut service_peers {
                manager.disconnect_all(node, false);
            }
        } else if service_peers.is_some() {
            loop {
                // (A block that had no room is offered again by the peer's
                // next message: without this the turn would not end.)
                note_block_refused_for_space(node, &storage_full);
                if storage_full.seen() {
                    break;
                }
                drain_actions(node, &peers, &mut service_peers, &sent_tx);
                match service_peers.as_mut().expect("checked").turn(node) {
                    Ok(false) => break,
                    Ok(true) => {}
                    Err(e) => {
                        if matches!(step, Ok(None)) {
                            step = Err(e);
                        }
                    }
                }
            }
        }
        // T23: what callbacks posted to the chain thread in the C++
        // (transactions available, a key update, messages for the
        // producers on socket 0, state signatures to broadcast). After the
        // services' turn and the peers' messages, which are where most of
        // it comes from (a posted run of r-transact, a block a peer sent);
        // what it queues leaves with the actions below, to peers of either
        // link.
        // "consensus-record-wait" in /native/admin/status
        // (consensus_record.rs, "The wait is visible")
        if let Some(http) = &mut http {
            http.set_record_wait(node.record_waiting());
        }
        let step = match step {
            Ok(exit) => match node.flush_production() {
                Ok(()) if node.take_production_failure() => Err(ForkError::ConsensusFailure),
                Ok(()) => Ok(exit),
                Err(e) => Err(e),
            },
            Err(e) => Err(e),
        };
        drain_actions(node, &peers, &mut service_peers, &sent_tx);
        // The status (`/native/admin/rs/status`), at the end of the turn:
        // after the messages of the services' peers and the production
        // above, which are where a head and an irreversible block come
        // from. (Published before them, it was one turn of the loop old:
        // on a node with nothing else to do, a whole block interval.)
        if let Some(http) = &http {
            http.set_status(Status::of(node).json());
        }
        if node.embedded_follower_became_producer() {
            crate::logging::critical("psinode", crate::producer::EMBEDDED_FOLLOWER);
            break Exit::ConsensusFailure;
        }
        note_block_refused_for_space(node, &storage_full);
        match step {
            Ok(Some(exit)) => break exit,
            Ok(None) => {}
            // (a production failure for lack of room is not a consensus
            // failure: the store refused the write, the block was not made)
            Err(_) if storage_full.seen() => break Exit::StorageFull,
            Err(ForkError::ConsensusFailure) => break Exit::ConsensusFailure,
            Err(ForkError::Other(e)) => {
                // Not from a peer's message (those are handled in the node).
                log::error!(target: "chain", "{e}");
            }
        }
        if storage_full.seen() {
            break Exit::StorageFull;
        }
        // (at the end of the turn in which the block was tried: nothing
        // else is handled first)
        if flush_failed() {
            break Exit::FlushFailed;
        }
        if store_failed(node, &mut store_failure_said) {
            break Exit::StoreFailed;
        }
        if settings
            .stop_at_block
            .is_some_and(|n| node.chain.get_head().blockNum >= n)
        {
            break Exit::StopAtBlock;
        }
    };
    node.peer_events = None;
    if settings.status_interval != 0 {
        println!("{}", Status::of(node).line());
    }
    // A clean stop ends between blocks: a leader finishes the block it has
    // open if anything is in it, and the block is handed to the links
    // before they are closed (they write what is queued before they send
    // the close). A node that stops because it cannot go on (no room, a
    // consensus failure, the link gone) does not try.
    if matches!(exit, Exit::Signal | Exit::StopAtBlock) {
        let finished = node.finish_open_block_for_stop();
        // A leader says that it is leaving (doc/consensus/leaving.md). The
        // message is routed behind its head, the block just finished or an
        // earlier one, so it is handed over here and the one wait below
        // covers both.
        let leaving = match node.send_leave() {
            Ok(sent) => sent,
            Err(e) => {
                log::warn!(target: "consensus", "Stopping: the producers were not told: {e:?}");
                false
            }
        };
        match finished.map(|finished| finished || leaving) {
            Ok(true) => {
                if let Err(e) = node.flush_production() {
                    log::warn!(target: "consensus", "Stopping: after the last block: {e:?}");
                }
                drain_actions(node, &peers, &mut service_peers, &sent_tx);
                if let Some(http) = &http {
                    http.set_status(Status::of(node).json());
                }
                // A peer is sent one block at a time, the next when the
                // one before is written: the links are kept until every
                // ready peer has been sent the head, or for LAST_BLOCK_LIMIT.
                let limit = tokio::time::sleep(LAST_BLOCK_LIMIT);
                tokio::pin!(limit);
                while node.peers_owed_the_head() != 0 {
                    tokio::select! {
                        biased;
                        _ = &mut limit => {
                            log::warn!(target: "p2p", "Stopping: {} peer(s) were not sent the last block in {:?}", node.peers_owed_the_head(), LAST_BLOCK_LIMIT);
                            break;
                        }
                        Some((peer, ok)) = sent_rx.recv() => {
                            let _ = node.on_sent(peer, ok);
                        }
                        // (The last block's compressed parts are done: a
                        // peer that asked for them is sent it now.)
                        Some(task) = tasks_rx.recv() => task(node),
                    }
                    drain_actions(node, &peers, &mut service_peers, &sent_tx);
                }
            }
            Ok(false) => {}
            Err(e) => {
                log::warn!(target: "consensus", "Stopping: the open block was not finished: {e:?}")
            }
        }
    }
    // T23: C++ `node.consensus().async_shutdown()`: a pending block is
    // abandoned (after a clean stop, one with nothing in it).
    node.async_shutdown();
    // State deltas: the delta thread finishes the blocks that are closed
    // and their files are written before the node goes on stopping.
    let deltas = node.chain.system_context().state_deltas.borrow().clone();
    if let Some(deltas) = deltas {
        if let Err(e) = deltas.finish() {
            log::error!(target: "psinode", "Stopping: the state delta of a block was not written: {e}");
        }
        // What names the head's delta is in the head's entry (a block
        // this node produced gets it here if no block was started after
        // it): the next start has nothing to make again.
        let head = *node.chain.get_head_state().block_id();
        if let Err(e) = node.chain.head_delta_of(&head) {
            log::error!(target: "psinode", "Stopping: {e}");
        }
    }
    // C++ `disconnect_all(false)`: close code `shutdown`. The link's tasks
    // report their end through the event queue, so it is drained while they
    // close (a full queue would hold them until the manager's own limit);
    // the subsystems stop at the same time and may still call the node; and
    // the node waits for neither a peer nor a subsystem beyond the limit.
    if let Some(http) = &http {
        http.closing();
    }
    // What the block feed carried: the bytes of the packed blocks in the
    // block messages, as they went to and came from peers.
    log::info!(target: "p2p", "Blocks: {} sent in {} bytes, {} received in {} bytes{}",
        node.stats.blocks_sent, node.block_bytes_sent, node.stats.blocks_received, node.block_bytes_received,
        if node.keeps_proofs() { "" } else { " (without proofs)" });
    log::info!(target: "p2p", "Blocks in compressed parts: {} sent, {} received; {} sends waited for the parts, {} us each on average, {} us the longest",
        node.block_parts_sent, node.block_parts_received, node.row_waits,
        node.row_wait_time.as_micros() / u128::from(node.row_waits.max(1)), node.row_wait_longest.as_micros());
    // What putting blocks in the block log cost (their stored form is
    // made on this thread).
    if let Some(summary) = psinode_native::block_store_stats::summary() {
        log::info!(target: "block", "{summary}");
    }
    if let Some(service_peers) = &mut service_peers {
        service_peers.disconnect_all(node, false);
        log::info!(target: "p2p", "Peer connections: {} made, {} ended", service_peers.stats.connected, service_peers.stats.disconnected);
    }
    if let Some(http) = &mut http {
        http.stop(node).await;
    }
    drop(service_peers);
    // C++ `~UsageFlusher`: what was prepared and not written, then what
    // was counted since.
    if let Some(meter) = &usage {
        if let Some(prepared) = usage_prepare.take() {
            let _ = prepared.await;
        }
        let chain = &node.chain;
        let (db, writer) = (&chain.system_context().shared_database, chain.writer());
        if let Err(e) = meter
            .write_flush(db, writer, usize::MAX)
            .and_then(|_| meter.flush(db, writer))
        {
            log::warn!(target: "psinode", "Usage counters not written: {e}");
        }
    }
    {
        let stops = running
            .into_iter()
            .map(|(_, r)| r.stop())
            .collect::<Vec<_>>();
        let stopping = async move {
            for stop in stops {
                stop.await;
            }
        };
        tokio::pin!(stopping);
        let shutdown = peers.shutdown(false);
        tokio::pin!(shutdown);
        let limit = tokio::time::sleep(SHUTDOWN_LIMIT);
        tokio::pin!(limit);
        let (mut link_closed, mut subsystems_stopped) = (false, false);
        while !(link_closed && subsystems_stopped) {
            tokio::select! {
                biased;
                _ = &mut shutdown, if !link_closed => link_closed = true,
                _ = &mut stopping, if !subsystems_stopped => subsystems_stopped = true,
                _ = &mut limit => {
                    if !link_closed {
                        log::warn!(target: "p2p", "the peer connections did not close in {:?}; dropping them", SHUTDOWN_LIMIT);
                    }
                    if !subsystems_stopped {
                        log::warn!(target: "psinode", "a subsystem did not stop in {:?}; dropping it", SHUTDOWN_LIMIT);
                    }
                    break;
                }
                Some(task) = tasks_rx.recv() => task(node),
                event = net.next_event(), if !link_closed => if event.is_none() { link_closed = true },
            }
        }
    }
    Ok(exit)
}

/// The `usage-*` options as the meter's settings (`main.cpp:2623-2652`,
/// `:2772-2779`).
fn usage_settings(options: &Options) -> Result<psinode_native::usage_meter::UsageSettings, String> {
    let mut trusted_proxies = Vec::new();
    for text in &options.usage_trusted_proxy {
        trusted_proxies.push(
            psinode_native::usage::IpPrefix::parse(text)
                .ok_or_else(|| format!("usage-trusted-proxy: not an address prefix: {text}"))?,
        );
    }
    Ok(psinode_native::usage_meter::UsageSettings {
        enabled: options.usage_metering,
        max_records: usize::try_from(options.usage_max_records).unwrap_or(usize::MAX),
        window_seconds: options.usage_window,
        flush_seconds: options.usage_flush_interval,
        retention: psinode_native::usage::UsageRetention {
            base: options.usage_retention_base,
            per_unit: options.usage_retention_per_unit,
            max: options.usage_retention_max,
        },
        trusted_proxies,
    })
}

/// See [`Embedding::forward_to_producers`].
#[cfg(feature = "embedding")]
#[derive(Clone)]
pub struct Forwarder(pub std::sync::Arc<dyn Fn(Vec<u8>) + Send + Sync>);

/// What a program that links the node as a library may ask of it and
/// `psinode` cannot be asked for. All of it is compiled only with the
/// feature `embedding`, which no crate of the node workspace enables: the
/// `psinode` binary has no option, config line, admin route or code for
/// either. A node run with one of them is an *embedded follower*: it is
/// refused a producer's name and keys at the start
/// ([`Embedding::check`]), gets no endpoint that adds a key or boots a
/// chain, refuses a producer's name later, signs nothing, and is stopped
/// if it is ever found in a producer's state.
#[cfg(feature = "embedding")]
#[derive(Clone, Default)]
pub struct Embedding {
    /// The node takes the producers' word for the proofs of the
    /// transactions in the blocks it receives. It still requires the
    /// producers' signatures on every block and still executes every
    /// block. Its database is marked ([`UNVERIFIED_MARKER`]) and is not
    /// opened by a node that may sign.
    pub trust_producers_for_transaction_proofs: bool,
    /// What the node does, while it is not a producer, with each message
    /// its services send to the producers (the packed `Action` that
    /// `x-http::sendProds` was given: `recv` with a transaction to
    /// forward). `None`: dropped, as in the C++. Called on the node's
    /// thread; it must not wait.
    pub forward_to_producers: Option<Forwarder>,
}

#[cfg(feature = "embedding")]
impl Embedding {
    /// Whether this asks for anything `psinode` does not do.
    pub fn is_default(&self) -> bool {
        !self.trust_producers_for_transaction_proofs && self.forward_to_producers.is_none()
    }

    /// `Err` for a node that may sign blocks: what an [`Embedding`] can ask
    /// for is not for it.
    pub fn check(&self, options: &Options, settings: &Settings) -> Result<(), String> {
        if self.is_default() {
            return Ok(());
        }
        if may_sign(options, settings) {
            return Err("a node that has a producer's name or a signing key verifies every proof and forwards as a producer does: it cannot be run as an embedded follower".to_string());
        }
        Ok(())
    }
}

/// What [`run`] and [`run_embedded`] run with. Only the feature
/// `embedding` can make one that is not the default.
#[derive(Default)]
struct Embedded {
    follower: bool,
    #[cfg(feature = "embedding")]
    asked: Embedding,
}

/// The file in a database directory that says its chain was (at some time)
/// followed without verifying the proofs of the transactions in its
/// blocks. A node that may sign does not open such a database: what it
/// would build on, nobody proof-checked.
pub const UNVERIFIED_MARKER: &str = "TRANSACTION-PROOFS-NOT-VERIFIED";

fn may_sign(options: &Options, settings: &Settings) -> bool {
    settings.producer != psibase::AccountNumber::default() || !options.held_keys().is_empty()
}

/// `Err` if this node may sign and its database is marked
/// ([`UNVERIFIED_MARKER`]).
pub fn refuse_unverified_database(options: &Options, settings: &Settings) -> Result<(), String> {
    let marker = settings.database.join(UNVERIFIED_MARKER);
    if may_sign(options, settings) && marker.exists() {
        return Err(format!(
            "{} exists: this database followed its chain without verifying the proofs of the transactions in its blocks. A node with a producer's name or a signing key does not run on it; sync a database of its own",
            marker.display()
        ));
    }
    Ok(())
}

/// Runs the node until a signal. The process exit code: 0 after a signal,
/// 1 after a consensus failure (as the C++).
pub fn run(
    options: &Options,
    startup: &psinode_options::startup::Startup,
    settings: &Settings,
    config_template: &Path,
    subsystems: Vec<Box<dyn Subsystem>>,
) -> Result<i32, String> {
    run_with(
        options,
        startup,
        settings,
        config_template,
        subsystems,
        Embedded::default(),
    )
}

/// [`run`] for a program that links the node, with what only such a
/// program may ask for ([`Embedding`]).
#[cfg(feature = "embedding")]
pub fn run_embedded(
    options: &Options,
    startup: &psinode_options::startup::Startup,
    settings: &Settings,
    config_template: &Path,
    subsystems: Vec<Box<dyn Subsystem>>,
    embedding: Embedding,
) -> Result<i32, String> {
    embedding.check(options, settings)?;
    let embedded = Embedded {
        follower: !embedding.is_default(),
        asked: embedding,
    };
    run_with(
        options,
        startup,
        settings,
        config_template,
        subsystems,
        embedded,
    )
}

/// What a node that may sign is told when it is asked to run without the
/// proofs sections of blocks.
pub const WITHOUT_PROOFS_MAY_NOT_SIGN: &str = "block-proofs = none is for a node that only follows: a node with a producer's name or a signing key verifies every proof (a producer, or a node that votes for a block's finality, signs for what it has verified)";

/// `Err` for a node that may sign blocks and was asked to take blocks
/// without their proofs sections (`--block-proofs none`).
pub fn refuse_signing_without_proofs(options: &Options, settings: &Settings) -> Result<(), String> {
    if settings.without_proofs && may_sign(options, settings) {
        return Err(WITHOUT_PROOFS_MAY_NOT_SIGN.to_string());
    }
    Ok(())
}

fn run_with(
    options: &Options,
    startup: &psinode_options::startup::Startup,
    settings: &Settings,
    config_template: &Path,
    subsystems: Vec<Box<dyn Subsystem>>,
    mut embedded: Embedded,
) -> Result<i32, String> {
    refuse_signing_without_proofs(options, settings)?;
    // Such a node is a follower in every respect an embedded one is: no
    // endpoint that adds a key or boots a chain, no producer's name later.
    embedded.follower |= settings.without_proofs;
    refuse_unverified_database(options, settings)?;
    for option in &settings.not_implemented {
        log::warn!(target: "psinode", "{NOT_IMPLEMENTED}: {option}");
    }
    let keys = check_keys(options)?;
    if keys != 0 {
        log::info!(target: "psinode", "Checked {keys} keys");
    }
    // A node that joins by state deltas itself (`delta_join.rs`): its
    // database is brought to the block before the trusted one before
    // anything of the node is on it. The join has the store to itself and
    // closes it again.
    crate::delta_join::join(settings, &options.rust.delta_sync)?;
    // A database a join by deltas did not finish on is not one a node
    // starts on (`state_deltas::join_mark`). (A join that was asked for
    // and is within the threshold of its block leaves no mark.)
    psinode_native::state_deltas::refuse_unfinished_join(&settings.database)
        .map_err(|e| e.to_string())?;
    let (system_context, shared) = open_database(settings)?;
    attach_vault(options, &system_context)?;
    plain_http_only_redirects(options)?;
    // The merge thread (doc/consensus/state-deltas.md, section 12): it
    // merges block deltas as their blocks become irreversible and writes
    // the delta set of each checkpoint. Nothing of the node waits for it.
    // PROVISIONAL: the three parameters are the node's (the design has
    // them in chain state), and the rate's default is not approved.
    // `PSINODE_RS_STATE_DELTA_MERGE=F,L,R` gives others (tests: small
    // ranges, so that levels and a move of the base come within minutes).
    let merge_thread = {
        let mut params = psinode_native::state_delta_set::Params::default();
        if let Ok(text) = std::env::var("PSINODE_RS_STATE_DELTA_MERGE") {
            let numbers: Vec<u64> = text
                .split(',')
                .filter_map(|n| n.trim().parse().ok())
                .collect();
            let [fan_out, lowest_level, rate] = numbers[..] else {
                return Err(format!(
                    "PSINODE_RS_STATE_DELTA_MERGE={text}: not FAN-OUT,LOWEST-LEVEL,RATE"
                ));
            };
            params = psinode_native::state_delta_set::Params {
                fan_out: fan_out as u32,
                lowest_level: lowest_level as u32,
                rate,
            };
        }
        // PROVISIONAL: the slowest supported rate, bits a second, is the
        // node's until the chain has the parameter (PB-N-O22). A file an
        // attested set has replaced is kept for the size of that set at
        // this rate, so that a joiner that began to fetch it can finish.
        // 0: no wait.
        let slowest_rate = match std::env::var("PSINODE_RS_STATE_DELTA_SLOWEST_RATE") {
            Ok(text) => text.trim().parse::<u64>().map_err(|_| {
                format!("PSINODE_RS_STATE_DELTA_SLOWEST_RATE={text}: not bits a second")
            })?,
            Err(_) => psinode_native::state_delta_prune::DEFAULT_RATE,
        };
        psinode_native::state_delta_merger::MergeThread::start(
            shared.share(),
            psinode_native::state_deltas::directory_of(&shared.directory()),
            params,
            slowest_rate,
        )?
    };
    // What it finished last is read by the node after each block: a
    // producer commits to it (doc/consensus/delta-set-attestation.md).
    *system_context.delta_set_slot.borrow_mut() = Some(merge_thread.slot.clone());
    *system_context.merge_thread_failed.borrow_mut() = Some(merge_thread.failed());
    let _merge_thread = merge_thread;
    // From here a write the store has no room for stops the node
    // (`storage_full.rs`).
    let storage_full = crate::storage_full::Watch::install(&shared);
    let result = run_node(
        options,
        startup,
        settings,
        config_template,
        subsystems,
        embedded,
        system_context,
        &shared,
        &storage_full,
    );
    storage_full.finish(&shared, result)
}

/// [`run_with`] from the open database on.
#[allow(clippy::too_many_arguments)]
fn run_node(
    options: &Options,
    startup: &psinode_options::startup::Startup,
    settings: &Settings,
    config_template: &Path,
    subsystems: Vec<Box<dyn Subsystem>>,
    embedded: Embedded,
    system_context: Rc<SystemContext>,
    shared: &SharedDatabase,
    storage_full: &crate::storage_full::Watch,
) -> Result<i32, String> {
    #[cfg(feature = "embedding")]
    let trusts = embedded.asked.trust_producers_for_transaction_proofs || settings.without_proofs;
    #[cfg(not(feature = "embedding"))]
    let trusts = settings.without_proofs;
    if trusts {
        // The mark first: a database that may hold a block whose proofs
        // nobody here checked says so before the first such block.
        let marker = settings.database.join(UNVERIFIED_MARKER);
        std::fs::write(&marker, "This database followed its chain without verifying the proofs of the transactions in its blocks.\n")
            .map_err(|e| format!("{}: {e}", marker.display()))?;
        system_context.trust_producers_for_transaction_proofs();
        log::warn!(target: "psinode", "Light mode: the proofs of the transactions in received blocks are not verified; the producers' signatures on the blocks are");
    }
    create_config_file(
        &settings.database,
        config_template,
        &settings.http_listen,
        &psinode_options::options::AdminOptions::of(&options.service)
            .map(|admin| admin.hosts)
            .unwrap_or_default(),
    );
    // UI events (`ui-events`, on by default): the hub the fork database
    // hands each block's events to, and its dispatch thread. Off, the node
    // keeps none and nobody can subscribe (`socketSubscribe`: ENOSYS).
    // Sockets may subscribe when the node serves HTTP.
    let ui_events = options.ui_events.then(|| {
        let limits = psinode_native::ui_events::EventLimits::default();
        limits
            .max_subscribers
            .store(options.max_websockets, std::sync::atomic::Ordering::Relaxed);
        limits
            .lag_budget_ms
            .store(options.socket_lag_budget, std::sync::atomic::Ordering::Relaxed);
        let hub = psinode_native::ui_events::UiEventHub::new(limits);
        hub.serve_sockets
            .store(settings.packages.is_some(), std::sync::atomic::Ordering::Relaxed);
        // When subscribers are sent a transaction's events
        // (`psinode_native::ui_event_stream`, UI-EVENTS.md):
        // PSINODE_UI_EVENTS_DELIVERY=transaction, as it is applied, or
        // =block, the whole block when it is the head. The default is
        // `transaction`. A frame can arrive before its block is the head; a
        // page that reads state on it names the block in its request, and
        // the node answers at or after it (gofractally/psibase#2425). Until
        // that existed the default was `block`.
        let delivery = match std::env::var("PSINODE_UI_EVENTS_DELIVERY").as_deref() {
            Ok("transaction") | Err(_) => psinode_native::ui_event_stream::Delivery::PerTransaction,
            Ok("block") => psinode_native::ui_event_stream::Delivery::PerBlock,
            Ok(other) => {
                log::warn!(target: "psinode", "PSINODE_UI_EVENTS_DELIVERY={other} is neither `transaction` nor `block`: a transaction at a time");
                psinode_native::ui_event_stream::Delivery::PerTransaction
            }
        };
        hub.set_delivery(delivery);
        if delivery == psinode_native::ui_event_stream::Delivery::PerBlock {
            log::info!(target: "psinode", "UI events are delivered a block at a time (PSINODE_UI_EVENTS_DELIVERY=block)");
        }
        hub.start();
        hub
    });
    *system_context.ui_events.borrow_mut() = ui_events.clone();
    // Usage metering (`usage-*`, on by default): the one meter of the node,
    // in the system context of every thread that executes.
    let usage = std::sync::Arc::new(psinode_native::usage_meter::UsageMeter::new(
        usage_settings(options)?,
    ));
    *system_context.usage.borrow_mut() = Some(usage.clone());
    let chain = ForkDb::new(system_context).map_err(|e| e.to_string())?;
    {
        let head = chain.get_head_state();
        // C++ `PSIBASE_LOG_CONTEXT_BLOCK(logger, head->info.header, ...)`
        {
            let _block = psinode_config::log::scope::block(&head.info.header, head.block_id());
            log::info!(target: "chain", "block {} {}: Read head block",
                head.block_num(), psio::hex::to_hex(head.block_id()));
        }
        log::info!(target: "chain", "Last irreversible block: {}", chain.commit_index());
        // A subscription made before the first block of this run is told
        // where it starts.
        if let Some(hub) = &ui_events {
            hub.head_changed(head.block_num(), *head.block_id());
        }
    }
    // The HTTP server's side of the execution layer, before any block is
    // applied: sockets and the watchdog go into the system context the fork
    // database executes with, and a new database gets its local services.
    // T23: what the native endpoints of a producer reach (the loop lends
    // the node through `hooks.loan` around every HTTP job), and the flag of
    // the database's `nextTransaction` callback.
    //
    // The database callbacks have one owner, as in the C++ (`main.cpp` sets
    // each `on...` of the chain once): with node-local services it is the
    // HTTP side's `Node::new`, which installs all seven in one
    // `set_callbacks`; the two that are this crate's (`nextTransaction`,
    // `socketP2P`) are given to it in the `HttpConfig` by `Http::prepare`.
    // Without services there is nothing for the other five to do, and the
    // set is installed here.
    let hooks = crate::producer::HttpHooks {
        prover: options.keys.clone(),
        key_update: Rc::new(std::cell::Cell::new(false)),
        transactions_available: Rc::new(std::cell::Cell::new(false)),
        config_path: settings.database.join("config"),
        follower_only: embedded.follower,
    };
    let http = match &settings.packages {
        Some(_) => Some(crate::http::Http::prepare(
            chain.system_context().clone(),
            options,
            startup,
            settings,
            &hooks,
        )?),
        None => {
            log::warn!(target: "psinode", "No share/psibase/packages beside this binary: no local services, no HTTP server");
            let flag = hooks.transactions_available.clone();
            shared.set_callbacks(Some(Rc::new(psinode_native::db::DatabaseCallbacks {
                next_transaction: Some(Box::new(move || flag.set(true))),
                ..Default::default()
            })));
            None
        }
    };
    // C++ `usageMeter->load`, `publishSettings` (`main.cpp:1658-1663`):
    // the stored records, and the settings for the reporting service
    // (x-usage), after the HTTP side has written the session's rows.
    if usage.enabled() {
        usage
            .load(&shared, chain.writer())
            .and_then(|()| usage.publish_settings(&shared, chain.writer()))
            .map_err(|e| format!("usage metering: {e}"))?;
    }
    // The rows of the block log are compressed behind the block thread;
    // the last of them that a stop left as they were written are looked
    // at again.
    // The same worker compresses blocks for the peers that ask for them
    // compressed, once for both uses; with `block-log-compression = off`
    // it does only that.
    {
        let mut compressor = psinode_native::block_compressor::BlockCompressor::start()
            .map_err(|e| e.to_string())?;
        compressor.rows = !settings.block_log_plain;
        let database = psinode_native::db::Database::new(shared.clone(), chain.get_head_revision());
        let session = database.start_read().map_err(|e| e.to_string())?;
        if compressor.rows {
            compressor
                .requeue(&database, chain.get_head().blockNum)
                .map_err(|e| e.to_string())?;
        }
        drop(session);
        *chain.system_context().block_compressor.borrow_mut() = Some(compressor);
    }
    // T23: the producer's name and keys before `load_producers`
    // (`main.cpp:1949-1959`).
    // A node that has no key yet has no producer's name either: the
    // loop gives it the name when the vault is unlocked. What is read
    // here is what the loop starts from (`event_loop`, `made_without_key`).
    let no_key = chain.system_context().vault_gate.closed();
    let mut node = Node::new_producer(
        chain,
        match no_key {
            true => psibase::AccountNumber::default(),
            false => settings.producer,
        },
        options.keys.clone(),
        Duration::from_millis(settings.proof_timeout_ms.max(1)),
    )
    .map_err(|e| e.to_string())?;
    node.chain.set_confirm_retention(settings.confirm_retention);
    node.production.transactions_available = hooks.transactions_available.clone();
    node.storage_full = Some(storage_full.clone());
    if embedded.follower {
        node.follow_only();
    }
    if settings.without_proofs {
        node.without_proofs();
    }
    if settings.blocks_uncompressed {
        node.uncompressed();
    }
    #[cfg(feature = "embedding")]
    {
        node.production.forward_when_not_producing = embedded.asked.forward_to_producers.clone();
    }
    node.production.key_update = hooks.key_update.clone();
    // The loop (and with it the node and every block's execution) runs on
    // this thread, inside `block_on`. Everything that is spawned (the
    // link's connections, write completions, the tasks of the subsystems)
    // runs on the worker threads, so reads and writes go on while a block
    // executes. With a current-thread runtime they did not: a peer being
    // served a multi-megabyte block got one socket buffer of it per pass of
    // the scheduler (measured: 81 s for 2.3 MB while the node was syncing).
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(LINK_THREADS)
        .thread_name("psinode-rs-link")
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let exit = tokio::task::LocalSet::new().block_on(
        &runtime,
        event_loop(&mut node, settings, subsystems, http, storage_full, no_key),
    )?;
    // The runtime goes first (the link's tasks, the subsystems'), then the
    // node, which closes the store.
    drop(runtime);
    let code = match exit {
        Exit::ConsensusFailure => {
            crate::logging::critical("psinode", "Exiting because of consensus failure");
            1
        }
        Exit::Signal | Exit::StopAtBlock => 0,
        Exit::LinkGone => 1,
        // (the line is `Watch::finish`'s, after the store's last writes)
        Exit::StorageFull => 1,
        Exit::StoreFailed => {
            crate::logging::critical("psinode", STORE_FAILED);
            1
        }
        Exit::MergeThreadStopped => 1,
        // (said by the loop; `main` asks again when the store is closed)
        Exit::FlushFailed => psinode_storage::flush_failure::EXIT_CODE,
    };
    // C++ `reportModules`
    let stats = node.chain.system_context().wasm_cache.stats();
    drop(node);
    log::info!(target: "psinode",
        "Service modules: {} compiled, {} loaded from the cache, {} cache entries discarded",
        stats.compiled, stats.loaded, stats.discarded);
    if code == 0 {
        log::info!(target: "psinode", "Shutdown");
    }
    Ok(code)
}

/// The thread that writes the log's activity line
/// (`psinode_native::health::activity`): the node thread's counters and,
/// with an HTTP server, the sums of its threads' counters. The C++ node's
/// is `psibase::health::ActivityLog` in `programs/psinode/main.cpp`.
fn start_activity_log(
    http_threads: Option<std::sync::Arc<psinode_http::threads::ThreadsStatus>>,
) -> psinode_native::health::activity::ActivityLog {
    use psinode_native::health::activity::{interval, ActivityLog, Totals, INTERVAL_VARIABLE};
    let interval = interval(std::env::var(INTERVAL_VARIABLE).ok().as_deref());
    ActivityLog::start(
        interval,
        Box::new(move || {
            let node = psinode_native::health::counters::node().activity();
            let (requests, requests_failed) = http_threads
                .as_ref()
                .map_or((0, 0), |threads| threads.activity());
            Totals {
                blocks: node.blocks,
                transactions: node.transactions,
                transactions_failed: node.transactions_failed,
                requests,
                requests_failed,
                slowest_block_us: node.slowest_block_us,
                slowest_block_number: node.slowest_block_number,
            }
        }),
        Box::new(|line| log::info!(target: "psinode", "{line}")),
    )
}

/// The head, the irreversible block and the number of peers, for the health
/// sampler (gofractally/psibase#2396): written to the node thread's own
/// block of counters after every turn of the loop, each only if it changed.
/// Four loads of a line this thread owns when nothing did.
fn publish_health(node: &Node) {
    let head = node.chain.get_head_state();
    let counters = psinode_native::health::counters::node();
    counters.set_head(
        *head.block_id() != psibase::Checksum256::default(),
        head.block_num(),
        head.info.header.time.ticks(),
        node.chain.commit_index(),
    );
    counters.set_peers(node.peers.len());
}

#[cfg(test)]
mod config_file_tests {
    use super::config_with_listeners;
    use psinode_http::server::ListenSpec;

    /// The first config file of a database holds the listeners its node
    /// was started with, not the template's: every `listen` line that is
    /// not a comment goes, and the node's own stand where the first was.
    #[test]
    fn the_first_config_file_has_the_nodes_listeners_not_the_templates() {
        let template = "host     = psibase.localhost\n# listen = https://0.0.0.0:8443\nlisten   = https://127.0.0.1:8443\nmount    = x\n listen=/other\nhttp-timeout = 4s\n";
        let socket = ListenSpec::Local("/run/psinode/socket".into());
        let port = ListenSpec::Tls("10.1.2.3:443".parse().unwrap());
        assert_eq!(
            config_with_listeners(template, &[socket.clone()]),
            "host     = psibase.localhost\n# listen = https://0.0.0.0:8443\nlisten   = /run/psinode/socket\nmount    = x\nhttp-timeout = 4s\n"
        );
        assert_eq!(
            config_with_listeners(template, &[socket, port]),
            "host     = psibase.localhost\n# listen = https://0.0.0.0:8443\nlisten   = /run/psinode/socket\nlisten   = https://10.1.2.3:443\nmount    = x\nhttp-timeout = 4s\n"
        );
        // a node that listens on nothing chose nothing: the template
        assert_eq!(config_with_listeners(template, &[]), template);
        // the template's own listener, for a node started with nothing else
        let own = ListenSpec::Tls("127.0.0.1:8443".parse().unwrap());
        assert_eq!(
            config_with_listeners("a = 1\nlisten   = https://127.0.0.1:8443\n", &[own]),
            "a = 1\nlisten   = https://127.0.0.1:8443\n"
        );
        // the host names the node was started with, not the template's
        assert_eq!(
            super::config_with_hosts(template, &["psiber.net".to_string()]),
            "host     = psiber.net\n# listen = https://0.0.0.0:8443\nlisten   = https://127.0.0.1:8443\nmount    = x\n listen=/other\nhttp-timeout = 4s\n"
        );
        assert_eq!(
            super::config_with_hosts("hosts = a\n", &["b".to_string()]),
            "hosts = a\n"
        );
        // a key that only begins with the word is not a listener
        assert_eq!(
            config_with_listeners("listener = 1\n", &[]),
            "listener = 1\n"
        );
    }
}

#[cfg(test)]
mod flush_failure_tests {
    use super::*;

    /// The line names the engine's text and the exit status, and a process
    /// in which no flush failed keeps the status it had.
    #[test]
    fn the_line_and_the_status_of_a_process_with_no_failure() {
        assert_eq!(
            flush_failed_message("sal: fsync of /db/data/segs failed: os error 5"),
            "A flush of the database failed (sal: fsync of /db/data/segs failed: os error 5). What the disk holds is not known; nothing after it is reported durable. Stopping with exit status 74; the database is recovered when it is next opened."
        );
        assert_eq!(psinode_storage::flush_failure::seen(), None);
        assert!(!flush_failed());
        assert_eq!(flush_failed_exit(0), 0);
        assert_eq!(flush_failed_exit(1), 1);
    }
}
