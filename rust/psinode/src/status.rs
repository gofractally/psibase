//! What the node says about itself: the status report (a line on stdout,
//! and JSON on the status endpoint) and the state dump.
//!
//! The dump is the file format of `psinode-difftest`'s `state-dump` tool
//! (which the C++ `psitest` runs over a C++ node's directory): the snapshot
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
    pub blocks_received: u64,
    pub blocks_executed: u64,
    pub messages_received: u64,
    pub messages_sent: u64,
    pub state_checksums_received: u64,
    pub state_signatures_verified: u64,
    pub checksums_computed: u64,
    pub checksums_verified: u64,
    pub envelopes_forwarded: u64,
    pub peers_disconnected_for_error: u64,
    pub last_rejected: Option<(Checksum256, String)>,
    pub last_peer_error: Option<String>,
    /// T26: where the block log starts, and the snapshot counters.
    pub log_start: u32,
    pub snapshot: crate::snapshot::SnapshotStats,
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
        let irreversible_id = node.chain.get_block_id(irreversible_num).unwrap_or_default();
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
            peers_disconnected_for_error: node.stats.peers_disconnected_for_error,
            last_rejected: node.chain.last_rejected.clone(),
            last_peer_error: node.stats.last_peer_error.clone(),
            log_start: node.chain.get_log_start(),
            snapshot: node.snapshot.stats.clone(),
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
                "{{\"implementation\":\"psinode-rs\",",
                "\"head\":{{\"blockNum\":{},\"id\":\"{}\"}},",
                "\"irreversible\":{{\"blockNum\":{},\"id\":\"{}\"}},",
                "\"term\":{},\"algorithm\":{},\"producers\":{},",
                "\"peers\":{},\"readyPeers\":{},",
                "\"blocksReceived\":{},\"blocksExecuted\":{},",
                "\"messagesReceived\":{},\"messagesSent\":{},",
                "\"stateChecksumsReceived\":{},\"stateSignaturesVerified\":{},",
                "\"checksumsComputed\":{},\"checksumsVerified\":{},",
                "\"envelopesForwarded\":{},\"peersDisconnectedForError\":{},",
                "\"lastRejected\":{},\"lastPeerError\":{},",
                "\"logStart\":{},\"snapshot\":{}}}"
            ),
            self.head_num,
            hex(&self.head_id),
            self.irreversible_num,
            hex(&self.irreversible_id),
            self.term,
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
            self.peers_disconnected_for_error,
            rejected,
            match &self.last_peer_error {
                Some(e) => json_string(e),
                None => "null".to_string(),
            },
            self.log_start,
            self.snapshot.json(),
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
        let mut key = Vec::new();
        while let Some(kv) = database
            .kv_greater_equal_raw(db_id, &key, 0)
            .map_err(|e| e.to_string())?
        {
            out.write_all(&db.to_le_bytes()).map_err(io)?;
            out.write_all(&(kv.key.len() as u32).to_le_bytes()).map_err(io)?;
            out.write_all(&kv.key).map_err(io)?;
            out.write_all(&(kv.value.len() as u32).to_le_bytes()).map_err(io)?;
            out.write_all(&kv.value).map_err(io)?;
            rows += 1;
            // The next key in order: this one with a zero byte appended.
            key = kv.key;
            key.push(0);
        }
        counts.push((*db, rows));
    }
    out.flush().map_err(io)?;
    Ok(counts)
}
