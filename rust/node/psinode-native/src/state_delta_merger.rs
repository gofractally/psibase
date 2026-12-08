//! The merge thread of a node (`doc/consensus/state-deltas.md`, section
//! 12; the design is `doc/src/psibase/state-deltas.md`, "One merge
//! thread").
//!
//! One thread owns the schedule, runs every merge, writes the delta set
//! of each checkpoint and its own state (`state_delta_set::Merger`).
//!
//! | Thread | Reads | Writes | Synchronized by |
//! |---|---|---|---|
//! | Merge thread | The status row and the block log, through a read session of its own. Delta files that are complete | Merged files, the sets, its state file. One slot: the last finished checkpoint, its set and the state a joining node is given | A file is written under another name and renamed when whole. The slot is behind a mutex that is held for a copy |
//! | Whoever serves (HTTP, the stream) | The slot. The files | Nothing | |
//! | The thread that makes blocks | Nothing of this | Nothing of this | It never waits for the merge thread: nothing here is called from it but [`MergeThread::start`] and the stop |
//!
//! Order of work: a checkpoint that is irreversible is done first (the
//! merges that take their place there are finished, then the level-L
//! merge); otherwise a step of the decided merge whose place comes
//! first; otherwise the thread sleeps and looks again.
//!
//! Through a stop at any point: a merged file is renamed to its id only
//! when it is whole, and the state file is replaced only after the files
//! it names are there. A node that starts again goes on from its state
//! file; a merge that was under way is made again from its inputs.
//!
//! Not built: nothing is removed (no set is attested yet).

use crate::db::{Database, SharedDatabaseRef};
use crate::state_delta_set::{Merger, Params, SetAt};
use crate::state_deltas;
use psibase::{Block, DbId, StatusRow};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// What the merge thread has finished: the set of its last checkpoint
/// and its state as a joining node is given it
/// (`state_delta_set::Merger::state_text`).
#[derive(Debug, Clone)]
pub struct Finished {
    pub set: SetAt,
    pub state: String,
}

/// The slot.
pub type Slot = Arc<Mutex<Option<Finished>>>;

/// Where a node keeps its merged deltas, its sets and the merge state,
/// under the directory of its deltas (`state_deltas::directory_of`).
pub fn merged_directory(deltas: &Path) -> PathBuf {
    deltas.join("merged")
}
pub fn sets_directory(deltas: &Path) -> PathBuf {
    deltas.join("sets")
}
pub fn state_file(deltas: &Path) -> PathBuf {
    deltas.join("merge-state.txt")
}

/// The file of the delta of block `number` among the block deltas in
/// `directory`, found by its name alone: a block's id begins with its
/// number. `None`: there is none, or more than one (forks).
pub fn block_delta_by_number(directory: &Path, number: u32) -> Option<PathBuf> {
    let prefix = format!("{number:08X}");
    let mut found = None;
    for file in std::fs::read_dir(directory).ok()?.flatten() {
        let name = file.file_name();
        let name = name.to_string_lossy();
        if name.len() == 70 && name.starts_with(&prefix) && name.ends_with(".delta") {
            if found.is_some() {
                return None;
            }
            found = Some(file.path());
        }
    }
    found
}

pub struct MergeThread {
    pub slot: Slot,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl MergeThread {
    /// `deltas`: the directory of the node's block deltas.
    pub fn start(database: SharedDatabaseRef, deltas: PathBuf, params: Params) -> Result<MergeThread, String> {
        params.check()?;
        let slot: Slot = Arc::default();
        let stop = Arc::new(AtomicBool::new(false));
        let (thread_slot, thread_stop) = (slot.clone(), stop.clone());
        let thread = std::thread::Builder::new()
            .name("state-delta-merge".to_string())
            .spawn(move || {
                if let Err(e) = run(database, &deltas, params, &thread_slot, &thread_stop) {
                    log::error!(target: "state-delta", "The merge thread has stopped: {e}");
                }
            })
            .map_err(|e| format!("state delta merge thread: {e}"))?;
        Ok(MergeThread { slot, stop, thread: Some(thread) })
    }
}

impl Drop for MergeThread {
    /// The thread ends at its next step. What it had not finished is
    /// made again when the node starts.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// How much of a long merge is done before the thread looks for a
/// checkpoint again.
const STEP: usize = 4 << 20;

fn publish(slot: &Slot, merger: &Merger) {
    if let Some(set) = merger.set() {
        *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(Finished { set, state: merger.state_text() });
    }
}

fn run(database: SharedDatabaseRef, deltas: &Path, params: Params, slot: &Slot, stop: &AtomicBool) -> Result<(), String> {
    let shared = database.attach().map_err(|e| e.to_string())?;
    let mut merger = Merger::open(params, &merged_directory(deltas), Some(&sets_directory(deltas)), Some(&state_file(deltas)))?;
    publish(slot, &merger);
    // For the tests of a stop in the middle of a merge: the thread is
    // this late with every step.
    let late = std::env::var("PSINODE_RS_TEST_STATE_DELTA_MERGE_LATE_MS")
        .ok()
        .and_then(|ms| ms.parse().ok())
        .map(Duration::from_millis);
    while !stop.load(Ordering::Relaxed) {
        // What is irreversible, by the head's own header.
        let next = merger.schedule.next_checkpoint();
        let mut done = false;
        {
            let reading = Database::new(shared.clone(), shared.get_head());
            let session = reading.start_read().map_err(|e| e.to_string())?;
            let head = reading
                .kv_get::<StatusRow, _>(StatusRow::DB, &psibase::status_key())
                .map_err(|e| e.to_string())?
                .and_then(|status| status.head);
            if let Some(head) = head.filter(|head| next <= head.header.commitNum as u64) {
                let checkpoint = next as u32;
                let mut missing = false;
                let mut block_delta = |number: u32| -> Result<Vec<u8>, String> {
                    // The id of block N is what the header of N + 1 builds on.
                    let id = if number == head.header.blockNum {
                        Some(head.blockId)
                    } else {
                        reading
                            .kv_get::<Block, _>(DbId::BlockLog, &(number + 1))
                            .map_err(|e| e.to_string())?
                            .map(|block| block.header.previous)
                    };
                    let bytes = match id {
                        Some(id) => state_deltas::read_stored(deltas, &id).map_err(|e| e.to_string())?,
                        // A node that joined by deltas has the files of
                        // blocks it never had in its block log.
                        None => match block_delta_by_number(deltas, number) {
                            Some(path) => Some(std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?),
                            None => None,
                        },
                    };
                    bytes.ok_or_else(|| {
                        missing = true;
                        format!("this node does not have the state delta of block {number}")
                    })
                };
                match merger.checkpoint(checkpoint, &mut block_delta) {
                    Ok(set) => {
                        log::info!(target: "state-delta", "Delta set at block {checkpoint}: {} ({} deltas)", psio::hex::to_hex(&set.id), set.entries.len());
                        publish(slot, &merger);
                        done = true;
                    }
                    // (a file that is still being written: looked for again)
                    Err(e) if missing => log::debug!(target: "state-delta", "checkpoint {checkpoint} waits: {e}"),
                    Err(e) => return Err(format!("checkpoint {checkpoint}: {e}")),
                }
            }
            drop(session);
        }
        if !done {
            done = merger.work(STEP)?;
            if done {
                publish(slot, &merger);
            }
        }
        match (done, late) {
            (true, Some(late)) => std::thread::sleep(late),
            (true, None) => {}
            (false, _) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
    Ok(())
}
