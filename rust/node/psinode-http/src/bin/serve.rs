//! `psinode-http-serve`: a node that serves HTTP and produces nothing.
//!
//! The test binary of this crate (the node binary is another task's). It
//! takes the command line of the C++ `psinodec` (`psinode-http-serve
//! <database> -l <socket> --host <name> ...`), so that the host
//! configuration the services read is the one a C++ node started the same
//! way publishes, and these environment variables of its own:
//!
//! * `PSINODE_HTTP_PREFIX`: the installation prefix, for
//!   `share/psibase/packages` (the node-local services). Required.
//! * `PSINODE_HTTP_REPLAY`: fixture files of a chain a C++ node produced
//!   (a snapshot file made with `--blocks`, peer recordings), separated by
//!   `:`. The database directory must not exist: it is made, the local
//!   services are installed, and the chain's blocks are applied as a
//!   validating node applies them, before the listeners open. Without it
//!   the database is opened as it is.
//! * `PSINODE_HTTP_UNTIL`: stop the replay after this block.
//! * `PSINODE_HTTP_ARTIFACTS`: a directory for compiled modules.
//! * `PSINODE_HTTP_DUMP`: after the replay, write every row of the
//!   node-local and `writeOnly` databases to this file (one line per row:
//!   database number, key and value in hex) and go on.
//!
//! It prints `listening` on standard output when it serves, and exits when
//! a service asks for a shutdown (`POST /shutdown` on `x-admin`), on
//! SIGTERM / SIGINT, or when standard input is closed.

use psinode_http::handle_request::HttpConfig;
use psinode_http::node::Level;
use psinode_http::server::ListenSpec;
use psinode_native::db::SharedDatabase;
use psinode_native::system_context::SystemContext;
use psinode_native::vm_engine::WasmCache;
use psinode_replay::{Chain, Replayer};
use std::io::Write;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

static TERMINATE: AtomicBool = AtomicBool::new(false);

extern "C" fn on_signal(_: libc_int) {
    TERMINATE.store(true, Ordering::SeqCst);
}
#[allow(non_camel_case_types)]
type libc_int = i32;
extern "C" {
    fn signal(signum: libc_int, handler: extern "C" fn(libc_int)) -> usize;
}

fn log(level: Level, message: &str) {
    let quiet = std::env::var_os("PSINODE_HTTP_QUIET").is_some();
    if quiet && level < Level::Warning {
        return;
    }
    eprintln!("[{level:?}] {message}");
}

fn listen_specs(options: &psinode_options::options::Options) -> Vec<ListenSpec> {
    use psinode_options::listen::{Address, ListenSpec as L};
    let addr = |a: &Address, port: u16| -> std::net::SocketAddr {
        match a {
            Address::V4(b) => (std::net::Ipv4Addr::from(*b), port).into(),
            Address::V6(b, scope) => std::net::SocketAddr::V6(std::net::SocketAddrV6::new(
                std::net::Ipv6Addr::from(*b),
                port,
                0,
                *scope,
            )),
        }
    };
    options
        .listen
        .iter()
        .map(|spec| match spec {
            L::Http(a, port) => ListenSpec::Tcp(addr(a, *port)),
            L::Https(a, port) => ListenSpec::Tls(addr(a, *port)),
            L::Local(path) => ListenSpec::Local(PathBuf::from(path)),
        })
        .collect()
}

fn dump(
    system: &SystemContext,
    writer: &psinode_native::db::WriterPtr,
    path: &str,
) -> Result<(), String> {
    use psibase::DbId;
    let mut out = std::fs::File::create(path).map_err(|e| format!("{path}: {e}"))?;
    let shared = &system.shared_database;
    let db = psinode_native::db::Database::new(shared.clone(), shared.get_head());
    let _session = db.start_write(writer.clone()).map_err(|e| e.to_string())?;
    for id in [DbId::WriteOnly, DbId::Subjective, DbId::NativeSubjective] {
        let mut key = Vec::new();
        while let Some(kv) = db
            .kv_greater_equal_raw(id, &key, 0)
            .map_err(|e| e.to_string())?
        {
            writeln!(
                out,
                "{} {} {}",
                id as u32,
                psinode_replay::hex(&kv.key),
                psinode_replay::hex(&kv.value)
            )
            .map_err(|e| e.to_string())?;
            key = kv.key;
            key.push(0);
        }
    }
    Ok(())
}

fn run() -> Result<(), String> {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let prefix = PathBuf::from(
        std::env::var("PSINODE_HTTP_PREFIX").map_err(|_| "PSINODE_HTTP_PREFIX is not set")?,
    );
    let env = psinode_options::options::Environment {
        current_dir: std::env::current_dir().map_err(|e| e.to_string())?,
        prefix,
        passphrase: std::env::var("PSIBASE_PASSPHRASE").ok(),
    };
    let options = match psinode_options::options::parse(&argv, &env) {
        psinode_options::options::Outcome::Run(options) => options,
        psinode_options::options::Outcome::Error(message) => return Err(message),
        _ => return Err("usage: psinode-http-serve database [OPTIONS]".into()),
    };
    let startup = psinode_options::startup::prepare(&options, &env.current_dir, None, None)?;
    // The names this node answers to (`handle_request::NODE_HOSTS`).
    psinode_http::handle_request::set_node_hosts(
        &psinode_options::options::AdminOptions::of(&options.service)?.hosts,
    );
    let host_config = psibase::HostConfigRow {
        hostVersion: psinode_options::config::host_version(),
        config: startup.config.to_json_text(),
    };
    let database = env.current_dir.join(&options.database);
    let artifacts = std::env::var_os("PSINODE_HTTP_ARTIFACTS").map(PathBuf::from);
    let replay = std::env::var("PSINODE_HTTP_REPLAY").ok();

    // The database, and the chain to apply if one was given.
    let mut replayer = None;
    let (system, writer) = match &replay {
        Some(_) => {
            let r = Replayer::new(&psinode_replay::Options {
                database: database.clone(),
                until: None,
                artifacts: artifacts.clone(),
                keep_traces: false,
                keep_events: false,
                progress: false,
                recorded: Vec::new(),
            })?;
            let pair = (r.system_context().clone(), r.writer().clone());
            replayer = Some(r);
            pair
        }
        None => {
            let config = psinode_storage::DatabaseConfig::with_sizes(1 << 30);
            let shared =
                SharedDatabase::open(&database, &config, psinode_storage::OpenMode::ReadWrite)
                    .map_err(|e| format!("{}: {e}", database.display()))?;
            let artifacts = artifacts
                .as_ref()
                .map(psizam::engine::ArtifactCache::in_directory);
            let wasm_cache = WasmCache::new(128, artifacts).map_err(|e| e.to_string())?;
            let writer = shared.create_writer();
            (Rc::new(SystemContext::new(shared, wasm_cache)), writer)
        }
    };

    let threads = psinode_http::threads::ThreadsConfig::of(
        &options,
        Some(psinode_http::threads::LocalConfig {
            database: system.shared_database.share(),
            artifacts: artifacts.clone(),
            cache_size: 128,
            logger: std::sync::Arc::new(log),
            validate_host_config: None,
            trial_indexing: None,
        }),
    );
    let http = HttpConfig::new(options.http_timeout.0, system.shared_database.is_slow())
        .with_native_defaults();
    let node = psinode_http::prepare(
        system.clone(),
        writer.clone(),
        psinode_http::Options {
            http,
            host_config,
            local_packages: Some((env.package_path(), options.database_template.clone())),
            logger: Box::new(log),
        },
    )?;

    if let (Some(mut replayer), Some(files)) = (replayer, replay) {
        let mut chain = Chain::default();
        let files: Vec<PathBuf> = files
            .split(':')
            .filter(|f| !f.is_empty())
            .map(PathBuf::from)
            .collect();
        chain.add_files(&files)?;
        let until: Option<u32> = std::env::var("PSINODE_HTTP_UNTIL")
            .ok()
            .and_then(|v| v.parse().ok());
        let mut num = 2;
        while let Some(block) = chain.blocks.get(&num) {
            if until.is_some_and(|until| num > until) {
                break;
            }
            let executed = replayer
                .execute(block)
                .map_err(|failure| format!("block {num} was not accepted: {}", failure.error))?;
            replayer.accept(executed.state)?;
            // What the block's callbacks posted runs on the new head, as on
            // a node that follows the chain.
            node.settle();
            num += 1;
        }
        log(Level::Notice, &format!("replayed to block {}", num - 1));
        if let Ok(path) = std::env::var("PSINODE_HTTP_DUMP") {
            dump(&system, &writer, &path)?;
        }
    }

    // C++ `main.cpp`: the context is given the certificate when `tls-cert`
    // is set, whether or not anything listens with it.
    let tls: Option<std::sync::Arc<dyn psinode_http::server::TlsAcceptor>> =
        if options.tls_cert.is_empty() {
            None
        } else {
            Some(psinode_http::tls::Acceptor::from_pem_files(
                &env.current_dir.join(&options.tls_cert),
                &env.current_dir.join(&options.tls_key),
            )?)
        };
    let serving = psinode_http::start(node, listen_specs(&options), tls, threads)?;
    // SAFETY: the handler only stores to an atomic.
    unsafe {
        signal(15, on_signal);
        signal(2, on_signal);
    }
    println!("listening");
    std::io::stdout().flush().ok();

    // Whoever started this process holds its standard input; when that
    // ends (the parent died), so does this.
    let executor = serving.executor.clone();
    std::thread::spawn(move || {
        use psinode_http::node::Executor;
        let stdin_watch = std::env::var_os("PSINODE_HTTP_NO_STDIN").is_none();
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        if stdin_watch {
            std::thread::spawn(move || {
                use std::io::Read;
                let mut buf = [0u8; 256];
                while matches!(std::io::stdin().read(&mut buf), Ok(n) if n > 0) {}
                let _ = tx.send(());
            });
        } else {
            std::mem::forget(tx);
        }
        loop {
            if TERMINATE.load(Ordering::SeqCst) || rx.try_recv().is_ok() {
                executor.post(Box::new(|node| node.stop()));
                return;
            }
            // Also lets the node look at a shutdown a service asked for.
            if !executor.post(Box::new(|node| {
                if node.shutdown.borrow().is_some() {
                    node.stop();
                }
            })) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    });

    let Serving_ {
        node,
        queue,
        mut server,
    } = Serving_::from(serving);
    node.run(queue);
    if let Ok(path) = std::env::var("PSINODE_HTTP_DUMP") {
        // Again, with what serving left: `<path>.end`.
        dump(&system, &writer, &format!("{path}.end"))?;
    }
    server.close_listeners();
    server.stop();
    node.shutdown_sockets();
    log(Level::Info, "Shutdown");
    Ok(())
}

struct Serving_ {
    node: Rc<psinode_http::node::Node>,
    queue: psinode_http::node::JobQueue,
    server: psinode_http::server::Server,
}
impl From<psinode_http::Serving> for Serving_ {
    fn from(s: psinode_http::Serving) -> Self {
        Serving_ {
            node: s.node,
            queue: s.queue,
            server: s.server,
        }
    }
}

fn main() {
    if let Err(e) = run() {
        eprintln!("psinode-http-serve: {e}");
        std::process::exit(1);
    }
}
