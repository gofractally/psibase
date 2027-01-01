//! What the node says about itself: the status report (a line on stdout,
//! and JSON on the status endpoint) and the state dump.
//!
//! The dump is the file format of `psinode-difftest`'s `state-dump` tool
//! (which the C++ `psitestc` runs over a C++ node's directory): the snapshot
//! file header, then every row as `db u32, key size u32, key, value size
//! u32, value`, little-endian, the databases in the order given. Two dumps
//! of the same databases at the same block are equal byte for byte exactly
//! when the states are equal row for row.

use crate::node::{hex, Node};
use psibase::{Checksum256, DbId, StateChecksum};
use psinode_native::db::{ConstRevisionPtr, Database, SharedDatabase};
use psinode_native::fork_db::build_state_checksum;
use std::io::Write;
use std::path::Path;

pub const SNAPSHOT_MAGIC: u32 = 0x7388_cf00;

#[derive(Debug, Clone)]
pub struct Status {
    pub head_num: u32,
    pub head_id: Checksum256,
    pub irreversible_num: u32,
    pub irreversible_id: Checksum256,
    pub term: u32,
    pub algorithm: String,
    pub producers: String,
    pub peers: usize,
    pub ready_peers: usize,
    /// BFT: this producer's term is above the term the network commits
    /// in, so it signs nothing (`bft::TermAhead`).
    pub term_ahead: Option<crate::bft::TermAhead>,
    /// This node is the leader and cannot start a block
    /// (`producer::StartFailure`): the error of the last attempt, when
    /// the first one failed (seconds since 1970), how many failed.
    pub block_start_failure: Option<(String, u64, u64)>,
    /// A block this node could not execute for a cause of its own
    /// (`ForkDb::untaken`): the block's number and id, the error of the
    /// last attempt, when the first one failed (seconds since 1970), how
    /// many failed. The block is not invalid; it is tried again.
    pub block_not_executed: Option<(u32, Checksum256, String, u64, u64)>,
    pub blocks_received: u64,
    pub blocks_executed: u64,
    pub messages_received: u64,
    pub messages_sent: u64,
    pub state_checksums_received: u64,
    pub state_signatures_verified: u64,
    pub checksums_computed: u64,
    pub checksums_verified: u64,
    pub envelopes_forwarded: u64,
    /// A service's messages for the producers: received here, sent (one
    /// for each producer it went to), not sent for lack of a route, and
    /// envelopes with one that were not sent back where they came from.
    pub producer_messages: [u64; 4],
    pub peers_disconnected_for_error: u64,
    pub last_rejected: Option<(Checksum256, String)>,
    pub last_peer_error: Option<String>,
    /// T26: where the block log starts, and the snapshot counters.
    pub log_start: u32,
    pub snapshot: crate::snapshot::SnapshotStats,
    /// Rows of consensus data stored for a block that did not pass their
    /// check: replaced by data the node verified, removed.
    pub block_data: [u64; 2],
}

fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

impl Status {
    pub fn of(node: &Node) -> Status {
        let head = node.chain.get_head_state();
        let irreversible_num = node.chain.commit_index();
        let irreversible_id = node
            .chain
            .get_block_id(irreversible_num)
            .unwrap_or_default();
        let (algorithm, producers) = match &node.active_producers[0] {
            Some(p) => (
                format!("{:?}", p.algorithm).to_lowercase(),
                match &node.active_producers[1] {
                    Some(next) => format!("{p}, {next}"),
                    None => format!("{p}"),
                },
            ),
            None => (String::new(), String::new()),
        };
        Status {
            head_num: head.block_num(),
            head_id: *head.block_id(),
            irreversible_num,
            irreversible_id,
            term: node.current_term,
            term_ahead: node.bft.term_ahead,
            block_start_failure: node.production.start_failure.as_ref().map(|failure| {
                let since = failure
                    .since
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                (failure.error.clone(), since, failure.attempts)
            }),
            block_not_executed: node.chain.untaken().map(|untaken| {
                let since = untaken
                    .since
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                (
                    untaken.block_num,
                    untaken.id,
                    untaken.error.clone(),
                    since,
                    untaken.attempts,
                )
            }),
            algorithm,
            producers,
            peers: node.peers.len(),
            ready_peers: node
                .peers
                .iter()
                .filter(|p| matches!(p.state, crate::blocknet::ConnectionState::Ready { .. }))
                .count(),
            blocks_received: node.stats.blocks_received,
            blocks_executed: node.chain.blocks_executed,
            messages_received: node.stats.messages_received,
            messages_sent: node.stats.messages_sent,
            state_checksums_received: node.stats.state_checksums_received,
            state_signatures_verified: node.chain.state_signatures,
            checksums_computed: node.chain.checksums_computed,
            checksums_verified: node.chain.checksums_verified,
            envelopes_forwarded: node.stats.envelopes_forwarded,
            producer_messages: [
                node.stats.producer_messages_received,
                node.stats.producer_messages_sent,
                node.stats.producer_messages_unrouted,
                node.stats.producer_messages_not_returned,
            ],
            peers_disconnected_for_error: node.stats.peers_disconnected_for_error,
            last_rejected: node.chain.last_rejected.clone(),
            last_peer_error: node.stats.last_peer_error.clone(),
            log_start: node.chain.get_log_start(),
            snapshot: node.snapshot.stats.clone(),
            block_data: [
                node.chain.block_data_replaced,
                node.chain.block_data_removed,
            ],
        }
    }

    /// The status line of stdout: `key=value` pairs, one line.
    pub fn line(&self) -> String {
        format!(
            "status head={} {} irreversible={} {} term={} peers={}/{} received={} executed={} checksums={}/{} signatures={} rejected={}",
            self.head_num,
            hex(&self.head_id),
            self.irreversible_num,
            hex(&self.irreversible_id),
            self.term,
            self.ready_peers,
            self.peers,
            self.blocks_received,
            self.blocks_executed,
            self.checksums_verified,
            self.checksums_computed,
            self.state_signatures_verified,
            self.last_rejected
                .as_ref()
                .map(|(id, _)| hex(id))
                .unwrap_or_else(|| "-".to_string()),
        )
    }

    pub fn json(&self) -> String {
        let rejected = match &self.last_rejected {
            Some((id, why)) => format!(
                "{{\"id\":\"{}\",\"blockNum\":{},\"error\":{}}}",
                hex(id),
                psibase::get_block_num(id),
                json_string(why)
            ),
            None => "null".to_string(),
        };
        format!(
            concat!(
                "{{\"implementation\":\"psinoder\",",
                "\"head\":{{\"blockNum\":{},\"id\":\"{}\"}},",
                "\"irreversible\":{{\"blockNum\":{},\"id\":\"{}\"}},",
                "\"term\":{},\"termAhead\":{},\"blockStartFailure\":{},\"blockNotExecuted\":{},\"algorithm\":{},\"producers\":{},",
                "\"peers\":{},\"readyPeers\":{},",
                "\"blocksReceived\":{},\"blocksExecuted\":{},",
                "\"messagesReceived\":{},\"messagesSent\":{},",
                "\"stateChecksumsReceived\":{},\"stateSignaturesVerified\":{},",
                "\"checksumsComputed\":{},\"checksumsVerified\":{},",
                "\"envelopesForwarded\":{},",
                "\"producerMessages\":{{\"received\":{},\"sent\":{},\"unrouted\":{},\"notReturned\":{}}},",
                "\"peersDisconnectedForError\":{},",
                "\"lastRejected\":{},\"lastPeerError\":{},",
                "\"logStart\":{},\"snapshot\":{},\"blockData\":{{\"replaced\":{},\"removed\":{}}}}}"
            ),
            self.head_num,
            hex(&self.head_id),
            self.irreversible_num,
            hex(&self.irreversible_id),
            self.term,
            match &self.term_ahead {
                Some(ahead) => format!(
                    "{{\"term\":{},\"committedTerm\":{},\"since\":{}}}",
                    ahead.term, ahead.committed_term, ahead.since
                ),
                None => "null".to_string(),
            },
            match &self.block_start_failure {
                Some((error, since, attempts)) => format!(
                    "{{\"error\":{},\"since\":{since},\"attempts\":{attempts}}}",
                    json_string(error)
                ),
                None => "null".to_string(),
            },
            match &self.block_not_executed {
                Some((num, id, error, since, attempts)) => format!(
                    "{{\"blockNum\":{num},\"id\":\"{}\",\"error\":{},\"since\":{since},\"attempts\":{attempts}}}",
                    hex(id),
                    json_string(error)
                ),
                None => "null".to_string(),
            },
            json_string(&self.algorithm),
            json_string(&self.producers),
            self.peers,
            self.ready_peers,
            self.blocks_received,
            self.blocks_executed,
            self.messages_received,
            self.messages_sent,
            self.state_checksums_received,
            self.state_signatures_verified,
            self.checksums_computed,
            self.checksums_verified,
            self.envelopes_forwarded,
            self.producer_messages[0],
            self.producer_messages[1],
            self.producer_messages[2],
            self.producer_messages[3],
            self.peers_disconnected_for_error,
            rejected,
            match &self.last_peer_error {
                Some(e) => json_string(e),
                None => "null".to_string(),
            },
            self.log_start,
            self.snapshot.json(),
            self.block_data[0],
            self.block_data[1],
        )
    }
}

/// The `KvMerkle` roots of `service` and `native` at the head, as JSON.
pub fn state_checksum_json(node: &Node) -> Result<String, String> {
    let head = node.chain.get_head_state();
    let checksum: StateChecksum =
        build_state_checksum(node.chain.system_context(), &node.chain.get_head_revision())
            .map_err(|e| e.to_string())?;
    Ok(format!(
        "{{\"blockNum\":{},\"id\":\"{}\",\"serviceRoot\":\"{}\",\"nativeRoot\":\"{}\"}}",
        head.block_num(),
        hex(head.block_id()),
        hex(&checksum.serviceRoot),
        hex(&checksum.nativeRoot)
    ))
}

/// Writes every row of `dbs` at `revision` to `path`. Returns the number
/// of rows per database.
pub fn dump_state(
    shared: &SharedDatabase,
    revision: &ConstRevisionPtr,
    dbs: &[u32],
    path: &Path,
) -> Result<Vec<(u32, u64)>, String> {
    let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = std::io::BufWriter::new(file);
    let io = |e: std::io::Error| format!("{}: {e}", path.display());
    out.write_all(&SNAPSHOT_MAGIC.to_le_bytes()).map_err(io)?;
    out.write_all(&0u32.to_le_bytes()).map_err(io)?;
    let database = Database::new(shared.clone(), revision.clone());
    let _session = database.start_read().map_err(|e| e.to_string())?;
    let mut counts = Vec::new();
    for db in dbs {
        let Some(db_id) = DbId::from_u32(*db) else {
            return Err(format!("{db}: no such database"));
        };
        let mut rows = 0u64;
        // The block log: rows, rows with a compressed part, the bytes of
        // the rows and of the blocks in them.
        let mut log_rows = (0u64, 0u64, 0u64, 0u64);
        let mut rows_hash = [0u8; 32];
        let mut key = Vec::new();
        while let Some(kv) = database
            .kv_greater_equal_raw(db_id, &key, 0)
            .map_err(|e| e.to_string())?
        {
            out.write_all(&db.to_le_bytes()).map_err(io)?;
            out.write_all(&(kv.key.len() as u32).to_le_bytes())
                .map_err(io)?;
            out.write_all(&kv.key).map_err(io)?;
            // A dump is compared with another node's: a block is written
            // as its PSSZ, not as this node stored it (two rows of one
            // block need not be the same bytes: block-sections.md,
            // section 11, S4). The state-dump program
            // (psinode-difftest/state-dump) writes the same, by the same
            // function.
            let value = if db_id == DbId::BlockLog {
                let block =
                    psio::to_pssz(&psibase::from_stored(&kv.value).map_err(|e| e.to_string())?);
                let parts = psibase::stored_parts(&kv.value).map_err(|e| e.to_string())?;
                log_rows.0 += 1;
                log_rows.1 += u64::from(parts[..2].iter().any(|p| p.0 == psibase::PART_DEFLATE));
                log_rows.2 += kv.value.len() as u64;
                rows_hash =
                    psibase::sha256(&[&rows_hash[..], &psibase::sha256(&kv.value)[..]].concat())
                        .into();
                log_rows.3 += block.len() as u64;
                block
            } else {
                kv.value
            };
            out.write_all(&(value.len() as u32).to_le_bytes())
                .map_err(io)?;
            out.write_all(&value).map_err(io)?;
            rows += 1;
            // The next key in order: this one with a zero byte appended.
            key = kv.key;
            key.push(0);
        }
        if db_id == DbId::BlockLog {
            eprintln!(
                "block-log rows={} compressed={} row-bytes={} block-bytes={} rows-sha256={}",
                log_rows.0,
                log_rows.1,
                log_rows.2,
                log_rows.3,
                rows_hash
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>()
            );
        }
        counts.push((*db, rows));
    }
    out.flush().map_err(io)?;
    Ok(counts)
}

// ---- the status endpoint --------------------------------------------------

use crate::run::{NodeHandle, Running, Subsystem};
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// A minimal HTTP/1.1 responder on the unix sockets of `--listen`: one
/// request per connection, `GET` only, two targets. Not the node's HTTP
/// server (plan T19); it exists so that a harness can see the node. It is
/// also the model of a subsystem (`run`, module text): its listeners and
/// connections are tasks on the runtime's workers, and each request is
/// answered by a closure the node thread runs ([`NodeHandle::call`]).
pub struct StatusEndpoint {
    pub paths: Vec<PathBuf>,
    /// Whether the node is a test node (`--insecure-test-mode`). On any
    /// other node there is nobody here who could say that a request is an
    /// admin's (that is x-admin's to say, and this node has no x-admin),
    /// so every request is refused.
    pub test_node: bool,
}

struct RunningStatusEndpoint {
    paths: Vec<PathBuf>,
    listeners: Vec<tokio::task::JoinHandle<()>>,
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

async fn serve(listener: tokio::net::UnixListener, node: NodeHandle, test_node: bool) {
    loop {
        let Ok((mut stream, _)) = listener.accept().await else {
            return;
        };
        let node = node.clone();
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
            if !matches!(
                tokio::time::timeout(Duration::from_secs(5), read).await,
                Ok(true)
            ) {
                return;
            }
            let text = String::from_utf8_lossy(&buffer);
            let mut parts = text.lines().next().unwrap_or("").split(' ');
            let method = parts.next().unwrap_or("");
            let target = parts.next().unwrap_or("").to_string();
            let (status, body) = if !test_node {
                (401, "{\"error\":\"Not authorized\"}".to_string())
            } else if method != "GET" {
                (405, "{\"error\":\"only GET\"}".to_string())
            } else {
                // The node answers between two events: not while a block
                // executes.
                let call = node.call(move |node| answer(node, &target));
                match tokio::time::timeout(Duration::from_secs(120), call).await {
                    Ok(Some(answer)) => answer,
                    _ => (503, "{\"error\":\"no answer\"}".to_string()),
                }
            };
            let reason = match status {
                200 => "OK",
                401 => "Unauthorized",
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

impl Subsystem for StatusEndpoint {
    fn name(&self) -> &'static str {
        "status endpoint"
    }

    fn start(self: Box<Self>, node: NodeHandle) -> Result<Box<dyn Running>, String> {
        let mut listeners = Vec::new();
        for path in &self.paths {
            // A socket file left by a node that was killed
            let _ = std::fs::remove_file(path);
            let listener = tokio::net::UnixListener::bind(path)
                .map_err(|e| format!("listen {}: {e}", path.display()))?;
            listeners.push(tokio::spawn(serve(listener, node.clone(), self.test_node)));
        }
        Ok(Box::new(RunningStatusEndpoint {
            paths: self.paths,
            listeners,
        }))
    }
}

impl Running for RunningStatusEndpoint {
    fn stop(self: Box<Self>) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        Box::pin(async move {
            for listener in &self.listeners {
                listener.abort();
            }
            for path in &self.paths {
                let _ = std::fs::remove_file(path);
            }
        })
    }
}
