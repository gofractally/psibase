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
//!    `ForkDb::get_last_snapshot_id` chooses it), and at most the last
//!    irreversible block the head's header names, whichever is lower
//!    ([`start_for`]). A peer that is behind `START` is sent that snapshot
//!    and then the blocks after it, all of which are still in the log;
//!    and the node, which walks back from its head over the blocks that
//!    can still be reorganized when it starts, finds each in the log.
//!    Without such a snapshot nothing is truncated: the node could not
//!    serve a peer that is behind it.
//! 2. `psibase create-snapshot` (without `--blocks`) of the directory
//!    writes the same bytes before and after.
//! 3. The log only ever gets shorter: a `START` at or below the present
//!    start changes nothing.
//!
//! What is lost: the transactions of the blocks below `START`. Queries
//! that read old blocks from the block log (the explorer) find no row.
//!
//! A stop at any point is harmless, by the order of the writes: the row
//! first (a node that says its log starts at `START` and still has older
//! blocks serves a snapshot where it could have served blocks), then one
//! stored state at a time, the head last (its state under its id, then the
//! published head). The command run again finishes
//! what a stopped run left (a state with nothing below `START` to remove
//! is not written).
//!
//! That order is also the order in which the writes reach the disk. For a
//! run that writes, the store is opened so that every commit is flushed
//! before the call that made it returns, whatever `database-sync` the node
//! runs with: the row's (`DatabaseConfig::sync_local`: the node-local root
//! is otherwise published without a flush, and such a publication is not
//! made durable by a later flushed one) and each state's
//! (`Durability::Flush`). The row is therefore on the disk before the first
//! state is rewritten, and each state before the next. What a stop can
//! leave, whether the process is killed or the machine stops:
//!
//! | Stopped | The store holds | A node on it | The command again |
//! |---|---|---|---|
//! | before the row | what it held | as before | truncates |
//! | after the row, before any state | the row; every block | serves a snapshot to a peer behind `START` where it could have sent blocks | removes the blocks |
//! | after k states | the row; k states without the blocks below `START` | the same | removes them from the rest |
//! | after the head's state, before the head is published | the row; every state rewritten; the published head with every block | the same | publishes the head |
//!
//! There is no state in which a stored state lacks blocks that the row
//! says the log has. `tests/create_snapshot.rs` kills the program after the
//! row and after the first state, has a node open the store, and runs the
//! command again. A loss of power is not tried (it cannot be on a
//! developer's machine); the store is opened without commit checksums
//! (the Rust engine writes none), so after one the engine's recovery, not
//! this tool, decides which flushed commits it trusts.
//!
//! An error before the row is written changed nothing, and says so. An
//! error after it says that the truncation had begun and how to finish.

use crate::create_snapshot::{
    consensus_change_steps, consensus_changes, create_threshold, header_only, subjective_rows,
    ChangeStep,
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
    /// For the test of a kill in the middle (`tests/create_snapshot.rs`):
    /// the process aborts at this point, as if it had been killed there.
    #[doc(hidden)]
    pub abort_after: Option<AbortAfter>,
}

/// Where [`Options::abort_after`] ends the process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbortAfter {
    /// The `LogTruncateRow` is written and flushed; no state is touched.
    Row,
    /// This many stored states are rewritten and flushed.
    States(usize),
    /// Every state is rewritten and flushed, the head's under its id too;
    /// the head itself is not published yet.
    HeadState,
}

/// What was done (or, for a dry run, would be).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Truncated {
    pub head: BlockNum,
    /// The block of the newest snapshot the node can send.
    pub snapshot: BlockNum,
    /// The last irreversible block the head's header names.
    pub irreversible: BlockNum,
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
    /// Rows removed or reduced over all the stored states (what a run that
    /// was stopped in the middle had left to do shows here).
    pub rows_changed: u64,
    pub dry_run: bool,
}

impl Truncated {
    pub fn changed(&self) -> bool {
        self.new_start > self.old_start || self.rows_changed != 0
    }
    pub fn summary(&self) -> String {
        if !self.changed() {
            return format!(
                "Nothing to truncate: the block log starts at block {} (head {}, last irreversible block {}, newest signed snapshot {})",
                self.old_start, self.head, self.irreversible, self.snapshot
            );
        }
        format!(
            "{} block log: it starts at block {} (was {}); head {}, last irreversible block {}, newest signed snapshot {}; {} blocks and {} block proofs removed, {} blocks kept as headers ({} bytes), in {} stored states",
            if self.dry_run { "Would truncate the" } else { "Truncated the" },
            self.new_start,
            self.old_start,
            self.head,
            self.irreversible,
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
    let rows =
        subjective_rows(shared, &psio::to_key(&nt::snapshot_prefix())).map_err(|e| Refused(e.0))?;
    for (_, value) in rows.iter().rev() {
        let row: SnapshotRow =
            psio::from_pssz(value).map_err(|e| Refused(format!("SnapshotRow: {e}")))?;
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

/// The first block to keep whole: what was asked for, or the most that
/// may go. Two bounds, and the lower one holds:
///
/// * the block of the newest snapshot the node can send (`snapshot`): a
///   peer behind the start is sent that snapshot and needs every block
///   after it;
/// * the last irreversible block the head's header names (`irreversible`):
///   when the node starts it walks back from its head over the blocks that
///   may still be reorganized, reading each from the log, and those must
///   all be there. A snapshot's signatures can reach a node before it has
///   committed the snapshot's block, so the first bound alone is not
///   enough.
pub fn start_for(
    asked: Option<BlockNum>,
    snapshot: BlockNum,
    irreversible: BlockNum,
) -> Result<BlockNum> {
    let limit = snapshot.min(irreversible);
    match asked {
        None => Ok(limit),
        Some(start) if start <= limit => Ok(start),
        Some(start) if start > snapshot => refuse(format!(
            "Block {start} is above the newest signed snapshot (block {snapshot}): a peer that is behind block \
             {start} is sent that snapshot and then needs every block after it. Nothing was truncated. \
             The log can be truncated up to block {limit}."
        )),
        Some(start) => refuse(format!(
            "Block {start} is above the last irreversible block (block {irreversible}): the node reads the blocks \
             after that one from its log when it starts. Nothing was truncated. \
             The log can be truncated up to block {limit}."
        )),
    }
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

/// Calls `each` for the rows of one database of a state below block
/// `start`, in order, one row in memory at a time. `each` may remove or
/// replace the row it is given: the next row is looked for after its key.
fn for_rows_below(
    database: &Database,
    db: DbId,
    start: BlockNum,
    mut each: impl FnMut(BlockNum, &[u8], &[u8]) -> Result<()>,
) -> Result<()> {
    let mut key = Vec::new();
    while let Some(row) = native(database.kv_greater_equal_raw(db, &key, 0))? {
        // (Keys are block numbers, big-endian: in order. A key of another
        // length is not a block's and is left alone.)
        match block_num_of(&row.key) {
            Some(num) if num >= start => break,
            Some(num) => each(num, &row.key, &row.value)?,
            None => {}
        }
        key = row.key;
        key.push(0);
    }
    Ok(())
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
    let session = native(if dry_run {
        database.start_read()
    } else {
        database.start_write(writer.clone())
    })?;
    let mut counts = Counts::default();
    for_rows_below(&database, DbId::BlockLog, start, |num, key, value| {
        if keep.headers.contains(&num) {
            let (header, _) = header_only(num, value).map_err(|e| Refused(e.0))?;
            // (Whether it holds more than its header is asked of the
            // block, not of the row's bytes: a row's bytes are whatever
            // the node that wrote it compressed them to.)
            let whole =
                psibase::from_stored(value).map_err(|e| Refused(format!("block {num}: {e}")))?;
            let header = psibase::to_stored(&header);
            if whole != psibase::Block::header_only(whole.header.clone()) {
                counts.blocks_reduced += 1;
                counts.bytes_removed += (value.len() - header.len().min(value.len())) as u64;
                if !dry_run {
                    native(database.kv_put_raw(DbId::BlockLog, key, &header))?;
                }
            }
        } else {
            counts.blocks_removed += 1;
            counts.bytes_removed += (key.len() + value.len()) as u64;
            if !dry_run {
                native(database.kv_remove_raw(DbId::BlockLog, key))?;
            }
        }
        Ok(())
    })?;
    for_rows_below(&database, DbId::BlockProof, start, |num, key, value| {
        if !keep.proofs.contains(&num) {
            counts.proofs_removed += 1;
            counts.bytes_removed += (key.len() + value.len()) as u64;
            if !dry_run {
                native(database.kv_remove_raw(DbId::BlockProof, key))?;
            }
        }
        Ok(())
    })?;
    // (A state with nothing to change is left as it is: a run that was
    // stopped in the middle is finished by the next one.)
    if dry_run || counts.blocks_removed + counts.blocks_reduced + counts.proofs_removed == 0 {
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
    let old_start =
        match native(shared.kv_get_subjective(&writer, LogTruncateRow::DB, &truncate_key))? {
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
    // The last irreversible block as this store has it: what the head's
    // header names, and not above the oldest block the node reads when it
    // starts (it walks back from the head for as long as the state of the
    // block before is stored, and reads each of those blocks from the log).
    let mut irreversible = head.header.commitNum.min(head_num);
    {
        let mut previous = head.header.previous;
        while let Some(revision) = native(shared.get_revision(&writer, &previous))? {
            let Some(before) = status_of(shared, &revision)?.and_then(|status| status.head) else {
                break;
            };
            irreversible = irreversible.min(before.header.blockNum);
            previous = before.header.previous;
        }
    }
    let new_start = start_for(options.start, snapshot, irreversible)?;
    let mut result = Truncated {
        head: head_num,
        snapshot,
        irreversible,
        old_start,
        // The log never grows back.
        new_start: new_start.max(old_start),
        dry_run: options.dry_run,
        ..Truncated::default()
    };
    let new_start = result.new_start;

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
            return refuse(format!(
                "The stored state of block {} has no status row",
                psibase::get_block_num(id)
            ));
        };
        let Some(state_head) = &status.head else {
            return refuse(format!(
                "The stored state of block {} has no head",
                psibase::get_block_num(id)
            ));
        };
        keep.add(&consensus_change_steps(
            &changes,
            &status,
            state_head.header.blockNum + 1,
        ));
        // The head as it is published. (In the v2 store layout that is the
        // state under the head's id: the two cannot differ after a run
        // that was stopped, as they could when the head had a root of its
        // own.)
        states.push((
            *id,
            if *id == head.blockId {
                head_revision.clone()
            } else {
                revision
            },
        ));
    }
    result.headers_kept = keep
        .headers
        .iter()
        .copied()
        .filter(|num| *num < new_start)
        .collect();
    result.states = states.len();

    if !options.dry_run && new_start > old_start {
        // The row first: see the module.
        native(shared.kv_put_subjective(
            &writer,
            LogTruncateRow::DB,
            &truncate_key,
            &psio::to_pssz(&LogTruncateRow { start: new_start }),
        ))?;
    }
    if options.abort_after == Some(AbortAfter::Row) {
        std::process::abort();
    }
    // From here on the store has changed: a failure is not "nothing was
    // truncated".
    let begun = |refused: Refused| {
        if options.dry_run {
            return refused;
        }
        Refused(format!(
            "{refused}. The truncation had begun: the block log is recorded as starting at block {new_start} and \
             some stored states still hold older blocks. Nothing is wrong with the store (a node on it serves \
             a snapshot to a peer behind block {new_start}); run the command again to finish"
        ))
    };
    // The head last.
    states.sort_by_key(|(id, _)| *id == head.blockId);
    for (done, (id, revision)) in states.into_iter().enumerate() {
        if options.abort_after == Some(AbortAfter::States(done)) {
            std::process::abort();
        }
        let is_head = id == head.blockId;
        let (revision, counts) = truncate_state(
            shared,
            &writer,
            &id,
            revision,
            new_start,
            &keep,
            options.dry_run,
        )
        .map_err(begun)?;
        result.rows_changed +=
            counts.blocks_removed + counts.blocks_reduced + counts.proofs_removed;
        if is_head {
            result.blocks_removed = counts.blocks_removed;
            result.blocks_reduced = counts.blocks_reduced;
            result.proofs_removed = counts.proofs_removed;
            result.bytes_removed = counts.bytes_removed;
            if let Some(revision) = revision {
                if options.abort_after == Some(AbortAfter::HeadState) {
                    std::process::abort();
                }
                native(shared.set_head(&writer, revision)).map_err(begun)?;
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
    let mut config = DatabaseConfig::with_sizes(32 * 1024 * 1024);
    if !options.dry_run {
        // Every commit of this run is flushed before the next is made
        // (whatever `database-sync` the node runs with): the order of the
        // writes is the order in which they become durable, so a power
        // loss in the middle leaves what a stop at that point leaves.
        config.sync = psinode_storage::Durability::Flush;
        config.allow_sync_without_checksums = true;
        // (the row's commit too: it is node-local, and not flushed
        // otherwise)
        config.sync_local = true;
    }
    let mode = if options.dry_run {
        OpenMode::ReadOnly
    } else {
        OpenMode::ReadWrite
    };
    let shared = SharedDatabase::open(database, &config, mode)
        .map_err(|e| Refused(format!("{}: {e}", database.display())))?;
    truncate_block_log(&shared, options)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_kept_is_what_a_snapshot_reads() {
        let mut keep = Keep::default();
        keep.add(&[
            ChangeStep::Copy(2),
            ChangeStep::Copy(3),
            ChangeStep::Copy(4),
            ChangeStep::Proof(4),
        ]);
        // another stored state, with a change that was pending there
        keep.add(&[
            ChangeStep::Copy(2),
            ChangeStep::Copy(9),
            ChangeStep::Proof(9),
        ]);
        assert_eq!(
            keep.headers.iter().copied().collect::<Vec<_>>(),
            [2, 3, 4, 9]
        );
        assert_eq!(keep.proofs.iter().copied().collect::<Vec<_>>(), [4, 9]);
    }

    #[test]
    fn summaries() {
        let mut t = Truncated {
            head: 90,
            snapshot: 80,
            irreversible: 88,
            old_start: 80,
            new_start: 80,
            ..Truncated::default()
        };
        assert!(!t.changed());
        assert_eq!(
            t.summary(),
            "Nothing to truncate: the block log starts at block 80 (head 90, last irreversible block 88, newest signed snapshot 80)"
        );
        t.old_start = 2;
        t.blocks_removed = 70;
        t.proofs_removed = 75;
        t.headers_kept = vec![2, 3, 4];
        t.bytes_removed = 1000;
        t.states = 2;
        assert!(t.changed());
        assert!(t.summary().starts_with("Truncated the block log: it starts at block 80 (was 2); head 90, last irreversible block 88, newest signed snapshot 80; 70 blocks and 75 block proofs removed, 3 blocks kept as headers"));
        t.dry_run = true;
        assert!(t.summary().starts_with("Would truncate the block log"));
    }

    #[test]
    fn the_start_is_bounded_by_the_snapshot_and_by_the_irreversible_block() {
        // the usual case: the snapshot block is irreversible
        assert_eq!(start_for(None, 72, 75), Ok(72));
        assert_eq!(start_for(Some(60), 72, 75), Ok(60));
        assert_eq!(start_for(Some(72), 72, 75), Ok(72));
        let refused = start_for(Some(73), 72, 75).unwrap_err();
        assert!(
            refused
                .0
                .contains("above the newest signed snapshot (block 72)"),
            "{refused}"
        );
        assert!(refused.0.ends_with("up to block 72."), "{refused}");
        // the signatures of a snapshot arrived before this node committed
        // its block: the irreversible block is the bound
        assert_eq!(start_for(None, 72, 70), Ok(70));
        assert_eq!(start_for(Some(70), 72, 70), Ok(70));
        let refused = start_for(Some(71), 72, 70).unwrap_err();
        assert!(
            refused
                .0
                .contains("above the last irreversible block (block 70)"),
            "{refused}"
        );
        assert!(refused.0.ends_with("up to block 70."), "{refused}");
        assert!(start_for(Some(73), 72, 70)
            .unwrap_err()
            .0
            .contains("newest signed snapshot"));
    }

    #[test]
    fn block_log_keys() {
        assert_eq!(block_num_of(&[0, 0, 1, 2]), Some(258));
        assert_eq!(block_num_of(&[0, 0, 1]), None);
        assert_eq!(block_num_of(&[0, 0, 1, 2, 3]), None);
    }
}
