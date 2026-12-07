//! Truncating the block log of a stopped node (gap 12;
//! `SNAPSHOT-AND-BLOCKLOG.md`, "Truncating the block log").
//!
//! **The C++ node has no such command.** There a block log is truncated in
//! one way only: by starting from a snapshot (`psibase load-snapshot`, or a
//! snapshot received from a peer), after which the node has the headers of
//! the consensus changes, the blocks since the snapshot, and a
//! `LogTruncateRow` that says where its log starts. This module brings a
//! node that has its whole log to that same state without loading
//! anything, so both nodes already read what it leaves:
//!
//! * `LogTruncateRow.start = START`;
//! * in the block log of every stored state, the blocks below `START` are
//!   removed, except the ones `create-snapshot` copies (those that start,
//!   commit and end a consensus change, and every block of a change that
//!   was still pending at a stored state): these stay as headers without
//!   transactions, as a snapshot file holds them;
//! * the block proofs below `START` are removed, except those a snapshot
//!   file holds (of the blocks that end a change);
//! * the state (`service`, `native`), the events, and every node-local row
//!   other than `LogTruncateRow` are not touched.
//!
//! The guarantees, each checked before anything is written:
//!
//! 1. `START` is at most the block of the newest snapshot the node can
//!    send (the newest `SnapshotRow` with enough signatures, as
//!    `ForkDb::get_last_snapshot_id` chooses it). A peer that is behind
//!    `START` is sent that snapshot and then the blocks after it, all of
//!    which are still in the log. Without such a snapshot nothing is
//!    truncated: the node could not serve a peer that is behind it.
//! 2. `psibase create-snapshot` (without `--blocks`) of the directory
//!    writes the same bytes before and after.
//! 3. The log only ever gets shorter: a `START` at or below the present
//!    start changes nothing.
//!
//! What is lost: the transactions of the blocks below `START`. Queries
//! that read old blocks from the block log (the explorer) find no row.
//!
//! The order of the writes makes a stop at any point harmless: the row
//! first (a node that says its log starts at `START` and still has older
//! blocks serves a snapshot where it could have served blocks), then one
//! stored state at a time, the head last.

use crate::create_snapshot::{
    consensus_change_steps, consensus_changes, create_threshold, header_only, subjective_rows, ChangeStep,
};
use psibase as nt;
use psibase::{BlockNum, Checksum256, DbId, LogTruncateRow, SnapshotRow, StatusRow};
use psinode_native::db::{ConstRevisionPtr, Database, SharedDatabase, WriterPtr};
use std::collections::BTreeSet;
use std::path::Path;

/// Why nothing was truncated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused(pub String);

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Refused {}

type Result<T> = std::result::Result<T, Refused>;

fn refuse<T>(text: impl Into<String>) -> Result<T> {
    Err(Refused(text.into()))
}

fn native<T, E: std::fmt::Display>(result: std::result::Result<T, E>) -> Result<T> {
    result.map_err(|e| Refused(e.to_string()))
}

/// What was asked.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Options {
    /// The first block to keep whole. `None`: the block of the newest
    /// snapshot the node can send (the most that may be truncated).
    pub start: Option<BlockNum>,
    /// Only say what would be done.
    pub dry_run: bool,
}

/// What was done (or, for a dry run, would be).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Truncated {
    pub head: BlockNum,
    /// The block of the newest snapshot the node can send.
    pub snapshot: BlockNum,
    /// Where the log started: the `LogTruncateRow`, or the first block of
    /// the head's log when there is no row.
    pub old_start: BlockNum,
    pub new_start: BlockNum,
    /// The blocks below `new_start` that stay as headers.
    pub headers_kept: Vec<BlockNum>,
    /// Stored states whose log was rewritten.
    pub states: usize,
    /// Of the head's log.
    pub blocks_removed: u64,
    pub blocks_reduced: u64,
    pub proofs_removed: u64,
    pub bytes_removed: u64,
    pub dry_run: bool,
}

impl Truncated {
    pub fn changed(&self) -> bool {
        self.new_start > self.old_start
    }
    pub fn summary(&self) -> String {
        if !self.changed() {
            return format!(
                "Nothing to truncate: the block log starts at block {} (head {}, newest signed snapshot {})",
                self.old_start, self.head, self.snapshot
            );
        }
        format!(
            "{} block log: it starts at block {} (was {}); head {}, newest signed snapshot {}; {} blocks and {} block proofs removed, {} blocks kept as headers ({} bytes), in {} stored states",
            if self.dry_run { "Would truncate the" } else { "Truncated the" },
            self.new_start,
            self.old_start,
            self.head,
            self.snapshot,
            self.blocks_removed,
            self.proofs_removed,
            self.headers_kept.len(),
            self.bytes_removed,
            self.states
        )
    }
}

fn status_of(shared: &SharedDatabase, revision: &ConstRevisionPtr) -> Result<Option<StatusRow>> {
    let database = Database::new(shared.clone(), revision.clone());
    let _session = native(database.start_read())?;
    native(database.kv_get(StatusRow::DB, &nt::status_key()))
}

fn block_num_of(key: &[u8]) -> Option<BlockNum> {
    Some(BlockNum::from_be_bytes(key.try_into().ok()?))
}

/// The block of the newest snapshot the node can send: C++
/// `ForkDb::get_last_snapshot_id` (`ForkDb.hpp:1496-1535`).
fn last_snapshot(shared: &SharedDatabase, writer: &WriterPtr) -> Result<Option<BlockNum>> {
    let rows = subjective_rows(shared, &psio::to_key(&nt::snapshot_prefix())).map_err(|e| Refused(e.0))?;
    for (_, value) in rows.iter().rev() {
        let row: SnapshotRow = psio::from_pssz(value).map_err(|e| Refused(format!("SnapshotRow: {e}")))?;
        let Some(state) = &row.state else {
            continue;
        };
        let Some(revision) = native(shared.get_revision(writer, &row.id))? else {
            continue;
        };
        let Some(status) = status_of(shared, &revision)? else {
            continue;
        };
        if state.signatures.len() >= create_threshold(&status.consensus.current.data) {
            return Ok(Some(psibase::get_block_num(&row.id)));
        }
    }
    Ok(None)
}

/// What stays below the new start, for every stored state.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Keep {
    pub headers: BTreeSet<BlockNum>,
    pub proofs: BTreeSet<BlockNum>,
}

impl Keep {
    /// What a snapshot of the state `status` (at block `end - 1`) reads.
    pub fn add(&mut self, steps: &[ChangeStep]) {
        for step in steps {
            match step {
                ChangeStep::Copy(num) => self.headers.insert(*num),
                ChangeStep::Proof(num) => self.proofs.insert(*num),
            };
        }
    }
}

/// The rows of one database of a state, below block `start`.
fn rows_below(database: &Database, db: DbId, start: BlockNum) -> Result<Vec<(BlockNum, Vec<u8>, Vec<u8>)>> {
    let mut rows = Vec::new();
    let mut key = Vec::new();
    while let Some(row) = native(database.kv_greater_equal_raw(db, &key, 0))? {
        // (Keys are block numbers, big-endian: in order. A key of another
        // length is not a block's and is left alone.)
        match block_num_of(&row.key) {
            Some(num) if num >= start => break,
            Some(num) => rows.push((num, row.key.clone(), row.value)),
            None => {}
        }
        key = row.key;
        key.push(0);
    }
    Ok(rows)
}

#[derive(Default)]
struct Counts {
    blocks_removed: u64,
    blocks_reduced: u64,
    proofs_removed: u64,
    bytes_removed: u64,
}

/// Rewrites the log of one stored state. Returns the new revision, stored
/// under `id`.
fn truncate_state(
    shared: &SharedDatabase,
    writer: &WriterPtr,
    id: &Checksum256,
    revision: ConstRevisionPtr,
    start: BlockNum,
    keep: &Keep,
    dry_run: bool,
) -> Result<(Option<ConstRevisionPtr>, Counts)> {
    let database = Database::new(shared.clone(), revision);
    // (A dry run opens the store read-only: nothing can be written.)
    let session = native(if dry_run { database.start_read() } else { database.start_write(writer.clone()) })?;
    let mut counts = Counts::default();
    for (num, key, value) in rows_below(&database, DbId::BlockLog, start)? {
        if keep.headers.contains(&num) {
            let (header, _) = header_only(num, &value).map_err(|e| Refused(e.0))?;
            if header != value {
                counts.blocks_reduced += 1;
                counts.bytes_removed += (value.len() - header.len().min(value.len())) as u64;
                if !dry_run {
                    native(database.kv_put_raw(DbId::BlockLog, &key, &header))?;
                }
            }
        } else {
            counts.blocks_removed += 1;
            counts.bytes_removed += (key.len() + value.len()) as u64;
            if !dry_run {
                native(database.kv_remove_raw(DbId::BlockLog, &key))?;
            }
        }
    }
    for (num, key, value) in rows_below(&database, DbId::BlockProof, start)? {
        if !keep.proofs.contains(&num) {
            counts.proofs_removed += 1;
            counts.bytes_removed += (key.len() + value.len()) as u64;
            if !dry_run {
                native(database.kv_remove_raw(DbId::BlockProof, &key))?;
            }
        }
    }
    if dry_run {
        return Ok((None, counts));
    }
    Ok((Some(native(session.write_revision(id))?), counts))
}

/// Truncates the block log of the open store. See the module.
pub fn truncate_block_log(shared: &SharedDatabase, options: Options) -> Result<Truncated> {
    let writer = shared.create_writer();
    let head_revision = shared.get_head();
    let Some(head) = status_of(shared, &head_revision)?.and_then(|status| status.head) else {
        return refuse("No chain");
    };
    let head_num = head.header.blockNum;
    let truncate_key = psio::to_key(&nt::log_truncate_key());
    let old_start = match native(shared.kv_get_subjective(&writer, LogTruncateRow::DB, &truncate_key))? {
        Some(row) => {
            psio::from_pssz::<LogTruncateRow>(&row)
                .map_err(|e| Refused(format!("LogTruncateRow: {e}")))?
                .start
        }
        None => {
            // The first block of the log.
            let database = Database::new(shared.clone(), head_revision.clone());
            let _session = native(database.start_read())?;
            native(database.kv_greater_equal_raw(DbId::BlockLog, &[], 0))?
                .and_then(|row| block_num_of(&row.key))
                .unwrap_or(head_num)
        }
    };
    let Some(snapshot) = last_snapshot(shared, &writer)? else {
        return refuse(
            "No verified snapshot available: a node with a truncated block log sends a peer that is behind it \
             a snapshot signed by the producers, and this node has none to send. Nothing was truncated. \
             (The producers sign snapshots when transact::setSnapTime is set.)",
        );
    };
    let new_start = options.start.unwrap_or(snapshot);
    if new_start > snapshot {
        return refuse(format!(
            "Block {new_start} is above the newest signed snapshot (block {snapshot}): a peer that is behind block \
             {new_start} is sent that snapshot and then needs every block after it. Nothing was truncated. \
             The log can be truncated up to block {snapshot}."
        ));
    }
    let mut result = Truncated {
        head: head_num,
        snapshot,
        old_start,
        new_start: new_start.max(old_start),
        dry_run: options.dry_run,
        ..Truncated::default()
    };
    if !result.changed() {
        return Ok(result);
    }

    // Every stored state, and what a snapshot of each reads from the log.
    let ids = native(shared.stored_revision_ids(&writer))?;
    if !ids.contains(&head.blockId) {
        return refuse(format!(
            "The head block {head_num} has no stored state under its id: this store is not laid out as a stopped node leaves it. Nothing was truncated."
        ));
    }
    let changes = consensus_changes(shared).map_err(|e| Refused(e.0))?;
    let mut keep = Keep::default();
    let mut states = Vec::new();
    for id in &ids {
        let Some(revision) = native(shared.get_revision(&writer, id))? else {
            continue;
        };
        let Some(status) = status_of(shared, &revision)? else {
            return refuse(format!("The stored state of block {} has no status row", psibase::get_block_num(id)));
        };
        let Some(state_head) = &status.head else {
            return refuse(format!("The stored state of block {} has no head", psibase::get_block_num(id)));
        };
        keep.add(&consensus_change_steps(&changes, &status, state_head.header.blockNum + 1));
        states.push((*id, revision));
    }
    result.headers_kept = keep.headers.iter().copied().filter(|num| *num < new_start).collect();
    result.states = states.len();

    if !options.dry_run {
        // The row first: see the module.
        native(shared.kv_put_subjective(
            &writer,
            LogTruncateRow::DB,
            &truncate_key,
            &psio::to_pssz(&LogTruncateRow { start: new_start }),
        ))?;
    }
    // The head last.
    states.sort_by_key(|(id, _)| *id == head.blockId);
    for (id, revision) in states {
        let is_head = id == head.blockId;
        let (revision, counts) = truncate_state(shared, &writer, &id, revision, new_start, &keep, options.dry_run)?;
        if is_head {
            result.blocks_removed = counts.blocks_removed;
            result.blocks_reduced = counts.blocks_reduced;
            result.proofs_removed = counts.proofs_removed;
            result.bytes_removed = counts.bytes_removed;
            if let Some(revision) = revision {
                native(shared.set_head(&writer, revision))?;
            }
        }
    }
    Ok(result)
}

/// The program: opens the database directory of a stopped node and
/// truncates its block log.
pub fn truncate_block_log_dir(database: &Path, options: Options) -> Result<Truncated> {
    use psinode_storage::{DatabaseConfig, OpenMode};
    if psinode_storage::needs_recovery(&database.join("state")) {
        return refuse(format!(
            "{}: the database was not shut down cleanly; start the node on it once (it recovers) and stop it, then truncate",
            database.display()
        ));
    }
    let config = DatabaseConfig::with_sizes(32 * 1024 * 1024);
    let mode = if options.dry_run { OpenMode::ReadOnly } else { OpenMode::ReadWrite };
    let shared =
        SharedDatabase::open(database, &config, mode).map_err(|e| Refused(format!("{}: {e}", database.display())))?;
    truncate_block_log(&shared, options)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_kept_is_what_a_snapshot_reads() {
        let mut keep = Keep::default();
        keep.add(&[ChangeStep::Copy(2), ChangeStep::Copy(3), ChangeStep::Copy(4), ChangeStep::Proof(4)]);
        // another stored state, with a change that was pending there
        keep.add(&[ChangeStep::Copy(2), ChangeStep::Copy(9), ChangeStep::Proof(9)]);
        assert_eq!(keep.headers.iter().copied().collect::<Vec<_>>(), [2, 3, 4, 9]);
        assert_eq!(keep.proofs.iter().copied().collect::<Vec<_>>(), [4, 9]);
    }

    #[test]
    fn summaries() {
        let mut t = Truncated {
            head: 90,
            snapshot: 80,
            old_start: 80,
            new_start: 80,
            ..Truncated::default()
        };
        assert!(!t.changed());
        assert_eq!(
            t.summary(),
            "Nothing to truncate: the block log starts at block 80 (head 90, newest signed snapshot 80)"
        );
        t.old_start = 2;
        t.blocks_removed = 70;
        t.proofs_removed = 75;
        t.headers_kept = vec![2, 3, 4];
        t.bytes_removed = 1000;
        t.states = 2;
        assert!(t.changed());
        assert!(t.summary().starts_with("Truncated the block log: it starts at block 80 (was 2); head 90, newest signed snapshot 80; 70 blocks and 75 block proofs removed, 3 blocks kept as headers"));
        t.dry_run = true;
        assert!(t.summary().starts_with("Would truncate the block log"));
    }

    #[test]
    fn block_log_keys() {
        assert_eq!(block_num_of(&[0, 0, 1, 2]), Some(258));
        assert_eq!(block_num_of(&[0, 0, 1]), None);
        assert_eq!(block_num_of(&[0, 0, 1, 2, 3]), None);
    }
}
