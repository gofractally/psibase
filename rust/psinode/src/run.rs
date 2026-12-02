//! The event loop of the binary (the subset of `programs/psinode/main.cpp`
//! a node without services needs): open or create the database, build the
//! fork database and the node, connect to the peers, and run until a
//! signal.
//!
//! One thread for the node: the event loop below runs on the main thread,
//! and the node, so every block's execution, runs inside it between two
//! awaits. The peer link (the reads, writes and reconnects of
//! `psinode-net`) runs on two worker threads of the same tokio runtime and
//! talks to the loop through queues, so a block being executed does not
//! hold up reads and writes; it does hold up everything the node decides.
//! See NOTES.md, "Threads".

use crate::node::{Action, Node};
use crate::options::Options;
use crate::status::{dump_state, state_checksum_json, Status};
use psinode_native::db::SharedDatabase;
use psinode_native::fork_db::{ForkDb, ForkError};
use psinode_native::system_context::SystemContext;
use psinode_native::vm_engine::WasmCache;
use psinode_net::{
    CloseCode, ConnectorConfig, LinkConfig, NetEvent, PeerId, PeerManager, PeerManagerConfig,
    ReconnectConfig, RoutingBase, SendError,
};
use psinode_storage::{DatabaseConfig, OpenMode};
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot};

/// How many framed messages may wait for one peer. The C++ queue has no
/// bound; a peer that falls this far behind is disconnected instead.
pub const OUTBOX_CAPACITY: usize = 4096;

/// The threads of the peer link. The node itself has one: the main thread.
pub const LINK_THREADS: usize = 2;

/// How long the node waits for its connections to close when it stops.
pub const SHUTDOWN_LIMIT: Duration = Duration::from_secs(2);

/// Why the loop ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Exit {
    Signal,
    StopAtBlock,
    ConsensusFailure,
    LinkGone,
}

pub fn open_database(options: &Options) -> Result<(Rc<SystemContext>, SharedDatabase), String> {
    let mut config = DatabaseConfig::with_sizes(1 << 30);
    config.sync = options.database_sync;
    config.max_bytes = options.database_max_size;
    config.min_free_bytes = options.database_min_free_space;
    std::fs::create_dir_all(&options.database)
        .map_err(|e| format!("{}: {e}", options.database.display()))?;
    let shared = SharedDatabase::open(&options.database, &config, OpenMode::Create)
        .map_err(|e| format!("{}: {e}", options.database.display()))?;
    let artifacts = options
        .artifacts
        .as_ref()
        .map(psinode_vm::ArtifactCache::in_directory);
    let wasm_cache = WasmCache::new(128, artifacts).map_err(|e| e.to_string())?;
    let system_context = Rc::new(SystemContext::new(shared.clone(), wasm_cache));
    Ok((system_context, shared))
}

/// `--dump-state`: the state at the stored head, then exit.
pub fn run_dump(options: &Options, path: &Path) -> Result<(), String> {
    let (system_context, shared) = open_database(options)?;
    let chain = ForkDb::new(system_context).map_err(|e| e.to_string())?;
    let head = chain.get_head_state();
    let counts = dump_state(&shared, &chain.get_head_revision(), &options.dump_dbs, path)?;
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

enum StatusRequest {
    Get {
        target: String,
        reply: oneshot::Sender<(u16, String)>,
    },
}

/// A minimal HTTP/1.1 responder on a unix socket: one request per
/// connection, `GET` only. Not the node's HTTP server (plan T19); it exists
/// so that a harness can see the node.
async fn serve_status(listener: tokio::net::UnixListener, requests: mpsc::Sender<StatusRequest>) {
    loop {
        let Ok((mut stream, _)) = listener.accept().await else {
            return;
        };
        let requests = requests.clone();
        tokio::spawn(async move {
            let mut buffer = Vec::new();
            let mut chunk = [0u8; 1024];
            let read = async {
                loop {
                    match stream.read(&mut chunk).await {
                        Ok(0) | Err(_) => return false,
                        Ok(n) => buffer.extend_from_slice(&chunk[..n]),
                    }
                    if buffer.windows(4).any(|w| w == b"\r\n\r\n") {
                        return true;
                    }
                    if buffer.len() > 8192 {
                        return false;
                    }
                }
            };
            if !matches!(tokio::time::timeout(Duration::from_secs(5), read).await, Ok(true)) {
                return;
            }
            let text = String::from_utf8_lossy(&buffer);
            let mut parts = text.lines().next().unwrap_or("").split(' ');
            let method = parts.next().unwrap_or("");
            let target = parts.next().unwrap_or("").to_string();
            let (status, body) = if method != "GET" {
                (405, "{\"error\":\"only GET\"}".to_string())
            } else {
                let (reply, answer) = oneshot::channel();
                if requests.send(StatusRequest::Get { target, reply }).await.is_err() {
                    return;
                }
                match tokio::time::timeout(Duration::from_secs(120), answer).await {
                    Ok(Ok(answer)) => answer,
                    _ => (503, "{\"error\":\"no answer\"}".to_string()),
                }
            };
            let reason = match status {
                200 => "OK",
                404 => "Not Found",
                405 => "Method Not Allowed",
                _ => "Service Unavailable",
            };
            let response = format!(
                "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(response.as_bytes()).await;
            let _ = stream.shutdown().await;
        });
    }
}

fn answer(node: &Node, target: &str) -> (u16, String) {
    let path = target.split('?').next().unwrap_or("");
    match path {
        "/native/admin/status" => (200, Status::of(node).json()),
        "/native/admin/state-checksum" => match state_checksum_json(node) {
            Ok(json) => (200, json),
            Err(e) => (503, format!("{{\"error\":{e:?}}}")),
        },
        _ => (404, "{\"error\":\"not found\"}".to_string()),
    }
}

/// Does what the node queued: frames to the link, peers to close.
fn drain_actions(node: &mut Node, peers: &PeerManager, sent: &mpsc::UnboundedSender<(PeerId, bool)>) {
    while let Some(action) = node.actions.pop_front() {
        match action {
            Action::Send { peer, frame, notify } => match peers.async_send(peer, frame) {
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

async fn event_loop(node: &mut Node, options: &Options) -> Result<Exit, String> {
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
            base: Duration::from_secs(options.reconnect_seconds.max(1)),
            delta: Duration::from_secs(options.reconnect_seconds.max(1)),
            ..ReconnectConfig::default()
        },
        ..PeerManagerConfig::default()
    };
    let (peers, events) = PeerManager::new(config);
    let mut net = RoutingBase::new(peers.clone(), events);
    for url in &options.peers {
        peers.add_url(url).map_err(|e| format!("--peer {url}: {e}"))?;
    }

    let (status_tx, mut status_rx) = mpsc::channel::<StatusRequest>(8);
    if let Some(path) = &options.listen {
        let _ = std::fs::remove_file(path);
        let listener = tokio::net::UnixListener::bind(path)
            .map_err(|e| format!("--listen {}: {e}", path.display()))?;
        tokio::spawn(serve_status(listener, status_tx.clone()));
    }

    let mut sigint = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt())
        .map_err(|e| e.to_string())?;
    let mut sigterm = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        .map_err(|e| e.to_string())?;
    let (sent_tx, mut sent_rx) = mpsc::unbounded_channel::<(PeerId, bool)>();
    let mut ticker = tokio::time::interval(Duration::from_secs(options.status_interval.max(1)));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut last_line = String::new();
    // The node's own timers (`Node::poll_timers`).
    let mut timers = tokio::time::interval(Duration::from_millis(200));
    timers.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    let exit = loop {
        let step: Result<Option<Exit>, ForkError> = tokio::select! {
            biased;
            _ = sigint.recv() => Ok(Some(Exit::Signal)),
            _ = sigterm.recv() => Ok(Some(Exit::Signal)),
            Some((peer, ok)) = sent_rx.recv() => node.on_sent(peer, ok).map(|()| None),
            Some(request) = status_rx.recv() => {
                let StatusRequest::Get { target, reply } = request;
                let _ = reply.send(answer(node, &target));
                Ok(None)
            }
            _ = timers.tick(), if node.next_timer().is_some() => {
                node.poll_timers();
                Ok(None)
            }
            _ = ticker.tick(), if options.status_interval != 0 => {
                let line = Status::of(node).line();
                if line != last_line {
                    println!("{line}");
                    last_line = line;
                }
                Ok(None)
            }
            event = net.next_event() => match event {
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
        };
        drain_actions(node, &peers, &sent_tx);
        match step {
            Ok(Some(exit)) => break exit,
            Ok(None) => {}
            Err(ForkError::ConsensusFailure) => break Exit::ConsensusFailure,
            Err(ForkError::Other(e)) => {
                // Not from a peer's message (those are handled in the node).
                log::error!(target: "chain", "{e}");
            }
        }
        if options
            .stop_at_block
            .is_some_and(|n| node.chain.get_head().blockNum >= n)
        {
            break Exit::StopAtBlock;
        }
    };
    if options.status_interval != 0 {
        println!("{}", Status::of(node).line());
    }
    // C++ `disconnect_all(false)`: close code `shutdown`. The link's tasks
    // report their end through the event queue, so it is drained while they
    // close (a full queue would hold them until the manager's own limit);
    // and the node does not wait for a peer that does not answer.
    {
        let shutdown = peers.shutdown(false);
        tokio::pin!(shutdown);
        let limit = tokio::time::sleep(SHUTDOWN_LIMIT);
        tokio::pin!(limit);
        loop {
            tokio::select! {
                biased;
                _ = &mut shutdown => break,
                _ = &mut limit => {
                    log::warn!(target: "p2p", "the peer connections did not close in {:?}; dropping them", SHUTDOWN_LIMIT);
                    break;
                }
                event = net.next_event() => if event.is_none() { break },
            }
        }
    }
    if let Some(path) = &options.listen {
        let _ = std::fs::remove_file(path);
    }
    Ok(exit)
}

/// Runs the node until a signal. The process exit code: 0 after a signal,
/// 1 after a consensus failure (as the C++).
pub fn run(options: &Options) -> Result<i32, String> {
    let (system_context, _shared) = open_database(options)?;
    let chain = ForkDb::new(system_context).map_err(|e| e.to_string())?;
    {
        let head = chain.get_head_state();
        log::info!(target: "chain", "block {} {}: Read head block; irreversible {}",
            head.block_num(), psio::hex::to_hex(head.block_id()), chain.commit_index());
    }
    let mut node = Node::new(chain).map_err(|e| e.to_string())?;
    // The event loop (and with it the node and every block's execution)
    // runs on this thread, inside `block_on`. Everything that is spawned
    // (the link's connections, write completions, the status listener)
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
    let exit = runtime.block_on(event_loop(&mut node, options))?;
    // The runtime goes first (the link's tasks), then the node, which
    // closes the store.
    drop(runtime);
    let code = match exit {
        Exit::ConsensusFailure => {
            log::error!(target: "chain", "Exiting because of consensus failure");
            1
        }
        Exit::Signal | Exit::StopAtBlock => {
            log::info!(target: "chain", "Shutdown");
            0
        }
        Exit::LinkGone => 1,
    };
    drop(node);
    Ok(code)
}
