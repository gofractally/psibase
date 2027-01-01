//! Blocks are stored twice so that the thread that executes them never
//! compresses: the row a block is written with has every part as it is
//! (`psibase::to_stored_with(.., None)`), and after that one worker thread
//! deflates it (`psibase::compress_stored`) and the block thread replaces
//! the row at a later block's write, in that block's commit. NOTES.md,
//! "The block log is compressed behind the block thread".
//!
//! Nothing here is consensus: the block log is in no checksum, and a row
//! in either form is the same block (doc/consensus/block-sections.md,
//! section 11).

use crate::block_store_stats as stats;
use psibase::{BlockNum, Checksum256};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

/// At most this many blocks wait for the worker or for their row to be
/// replaced. One more stays as it was written.
pub const MAX_PENDING_BLOCKS: usize = 64;
/// At most this many bytes of rows wait likewise.
pub const MAX_PENDING_BYTES: usize = 64 * 1024 * 1024;
/// At start, this many of the last blocks of the head's chain are looked
/// at again (`requeue`).
pub const REQUEUE_BLOCKS: u32 = 64;

/// At most this many rows are kept in memory for the peers
/// ([`BlockCompressor::row`]): rows the worker made that are not in the
/// block log yet, and rows that came from a peer and are not written yet.
pub const MAX_KEPT_BLOCKS: usize = 256;
/// At most this many bytes of them.
pub const MAX_KEPT_BYTES: usize = 64 * 1024 * 1024;

struct Job {
    num: BlockNum,
    id: Checksum256,
    row: Arc<Vec<u8>>,
}

/// What the worker made of a block's row.
pub struct Done {
    pub num: BlockNum,
    pub id: Checksum256,
    /// The length of the row it was given
    pub before: usize,
    /// The row to store in its place. `None`: nothing of it shrinks.
    pub row: Option<Arc<Vec<u8>>>,
}

/// What a sender is told of a block's row ([`BlockCompressor::want`]).
pub enum Wanted {
    /// The row to send: compressed, or one in which nothing shrinks.
    Ready(Arc<Vec<u8>>),
    /// The worker has it or will: the waker is called when a row is done.
    Pending,
}

#[derive(Default)]
struct Shared {
    /// The blocks the worker has been given and has not finished. True:
    /// the block log wants the result ([`BlockCompressor::finished`]).
    pending: HashMap<Checksum256, bool>,
    /// Rows by block id, each in the form that is sent and stored.
    kept: HashMap<Checksum256, Arc<Vec<u8>>>,
    kept_order: VecDeque<Checksum256>,
    kept_bytes: usize,
    waker: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl Shared {
    fn keep(&mut self, id: Checksum256, row: Arc<Vec<u8>>) {
        self.kept_bytes += row.len();
        if let Some(before) = self.kept.insert(id, row) {
            self.kept_bytes -= before.len();
        } else {
            self.kept_order.push_back(id);
        }
        while self.kept_order.len() > MAX_KEPT_BLOCKS
            || (self.kept_bytes > MAX_KEPT_BYTES && self.kept_order.len() > 1)
        {
            let Some(oldest) = self.kept_order.pop_front() else {
                break;
            };
            if let Some(row) = self.kept.remove(&oldest) {
                self.kept_bytes -= row.len();
            }
        }
    }
}

fn locked(shared: &Mutex<Shared>) -> std::sync::MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(|e| e.into_inner())
}

pub struct BlockCompressor {
    jobs: Sender<Job>,
    done: Receiver<Done>,
    shared: Arc<Mutex<Shared>>,
    pending_blocks: Arc<AtomicUsize>,
    pending_bytes: Arc<AtomicUsize>,
    /// Whether the block log's rows are compressed behind the block thread
    /// (`block-log-compression`). False: the worker serves the peers only.
    pub rows: bool,
}

impl BlockCompressor {
    /// Starts the worker: one thread of the node's own, which ends when
    /// this is dropped (after the row it is working on).
    pub fn start() -> std::io::Result<BlockCompressor> {
        let (jobs, work) = channel::<Job>();
        let (results, done) = channel::<Done>();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let pending_blocks = Arc::new(AtomicUsize::new(0));
        let pending_bytes = Arc::new(AtomicUsize::new(0));
        let (state, blocks, bytes) = (
            shared.clone(),
            pending_blocks.clone(),
            pending_bytes.clone(),
        );
        std::thread::Builder::new()
            .name("block-log".into())
            .spawn(move || {
                while let Ok(job) = work.recv() {
                    let started = std::time::Instant::now();
                    // (A row this node made a moment ago: it is a row.)
                    let row = psibase::compress_stored(&job.row)
                        .ok()
                        .flatten()
                        .map(Arc::new);
                    stats::worker(started.elapsed());
                    let mut shared = locked(&state);
                    let store = shared.pending.remove(&job.id).unwrap_or(false);
                    // The row as it is sent from now on: what was made, or the
                    // one it was made from when nothing shrinks.
                    shared.keep(job.id, row.clone().unwrap_or_else(|| job.row.clone()));
                    if store {
                        // (Counted until the block thread has taken it.)
                        if results
                            .send(Done {
                                num: job.num,
                                id: job.id,
                                before: job.row.len(),
                                row,
                            })
                            .is_err()
                        {
                            break;
                        }
                    } else {
                        blocks.fetch_sub(1, Ordering::Relaxed);
                        bytes.fetch_sub(job.row.len(), Ordering::Relaxed);
                    }
                    // (Called without the lock: it may wait for the node.)
                    let waker = shared.waker.clone();
                    drop(shared);
                    if let Some(waker) = waker {
                        waker();
                    }
                }
            })?;
        Ok(BlockCompressor {
            jobs,
            done,
            shared,
            pending_blocks,
            pending_bytes,
            rows: true,
        })
    }

    /// What is called, on the worker's thread, each time a row is done.
    /// It may wait for the node's thread to take what it is told, not for
    /// anything the node's thread waits for.
    pub fn set_waker(&self, waker: Box<dyn Fn() + Send + Sync>) {
        locked(&self.shared).waker = Some(waker.into());
    }

    fn full(&self, more: usize) -> bool {
        self.pending_blocks.load(Ordering::Relaxed) >= MAX_PENDING_BLOCKS
            || self.pending_bytes.load(Ordering::Relaxed) + more > MAX_PENDING_BYTES
    }

    fn give(
        &self,
        shared: &mut Shared,
        num: BlockNum,
        id: Checksum256,
        row: Arc<Vec<u8>>,
        store: bool,
    ) -> bool {
        self.pending_blocks.fetch_add(1, Ordering::Relaxed);
        self.pending_bytes.fetch_add(row.len(), Ordering::Relaxed);
        shared.pending.insert(id, store);
        // (False: the worker is gone, and nothing will come back.)
        self.jobs.send(Job { num, id, row }).is_ok()
    }

    /// Gives the worker a block's row for the block log (the buffer is
    /// shared, not copied). False: too much waits already, and the row
    /// stays as it is.
    pub fn submit(&self, num: BlockNum, id: Checksum256, row: Arc<Vec<u8>>) -> bool {
        let mut shared = locked(&self.shared);
        if let Some(store) = shared.pending.get_mut(&id) {
            // A peer's sender asked first: the block log wants it too.
            if !*store {
                *store = true;
            }
            return true;
        }
        if self.full(row.len()) {
            stats::dropped(stats::Dropped::QueueFull);
            return false;
        }
        self.give(&mut shared, num, id, row, true)
    }

    /// For a sender: the row of block `id` in the form that is sent to a
    /// peer that asked for compressed blocks. `row` makes the row the
    /// worker is given if it has none (it is not called otherwise). Never
    /// compresses and never waits: `Pending` until the worker is done.
    /// When too much waits already the answer is `Pending` too, and the
    /// sender asks again at the next row that is done.
    pub fn want(
        &self,
        num: BlockNum,
        id: Checksum256,
        row: impl FnOnce() -> Arc<Vec<u8>>,
    ) -> Wanted {
        let mut shared = locked(&self.shared);
        if let Some(row) = shared.kept.get(&id) {
            return Wanted::Ready(row.clone());
        }
        if shared.pending.contains_key(&id) {
            return Wanted::Pending;
        }
        let row = row();
        if !wants_compressing(&row) {
            return Wanted::Ready(row);
        }
        if self.full(row.len()) {
            if shared.pending.is_empty() {
                // (One row longer than the bound, and nothing to wait
                // for: as it is.)
                return Wanted::Ready(row);
            }
            return Wanted::Pending;
        }
        if self.give(&mut shared, num, id, row.clone(), false) {
            Wanted::Pending
        } else {
            Wanted::Ready(row)
        }
    }

    /// The row of block `id`, if it is kept: one the worker made, or one
    /// that came from a peer ([`BlockCompressor::keep`]).
    pub fn row(&self, id: &Checksum256) -> Option<Arc<Vec<u8>>> {
        locked(&self.shared).kept.get(id).cloned()
    }

    /// Keeps the row a block came in, once the block has been checked
    /// against its header: it is what the block log stores for the block
    /// and what is sent on, the same bytes.
    pub fn keep(&self, id: Checksum256, row: Arc<Vec<u8>>) {
        locked(&self.shared).keep(id, row);
    }

    /// The next row the worker has finished for the block log, if there is
    /// one. Never waits.
    pub fn finished(&self) -> Option<Done> {
        let done = self.done.try_recv().ok()?;
        self.pending_blocks.fetch_sub(1, Ordering::Relaxed);
        self.pending_bytes.fetch_sub(done.before, Ordering::Relaxed);
        Some(done)
    }

    /// At a start: the last [`REQUEUE_BLOCKS`] rows of the chain `db` is
    /// at, up to `head`, that are still as they were written go to the
    /// worker again (a node that stopped before they were replaced).
    /// Returns how many.
    pub fn requeue(&self, db: &crate::db::Database, head: BlockNum) -> crate::Result<u32> {
        let mut queued = 0;
        for num in head.saturating_sub(REQUEUE_BLOCKS - 1)..=head {
            let Some(row) = db.kv_get_raw(psibase::DbId::BlockLog, &psio::to_key(&num))? else {
                continue;
            };
            if !wants_compressing(&row) {
                continue;
            }
            let Ok(id) = psibase::stored_block_id(&row) else {
                continue;
            };
            if self.submit(num, id, Arc::new(row)) {
                stats::requeued();
                queued += 1;
            }
        }
        Ok(queued)
    }

    /// Blocks that wait for the worker or for their row to be replaced.
    pub fn pending(&self) -> usize {
        self.pending_blocks.load(Ordering::Relaxed)
    }
}

impl Drop for BlockCompressor {
    fn drop(&mut self) {
        // A clean stop does not wait for compression: what was not
        // replaced stays as it is, and is looked at again at the next
        // start (`REQUEUE_BLOCKS`).
        let shared = locked(&self.shared);
        for _ in 0..shared.pending.values().filter(|store| **store).count()
            + self.done.try_iter().count()
        {
            stats::dropped(stats::Dropped::Shutdown);
        }
    }
}

/// What to do with a finished row, given the row that is at that number
/// in the revision being written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Replace {
    /// Store the new row in its place.
    Yes,
    /// The worker found nothing to gain.
    NotShrunk,
    /// No row at that number here (a fork that does not have the block, a
    /// log that was truncated).
    Missing,
    /// The row at that number is another block's (the block was on a fork
    /// that was abandoned).
    AnotherBlock,
    /// The row there is not wholly as it is any more.
    AlreadyCompressed,
}

/// The replace rule. `existing`: the row at `done.num` in the revision
/// being written.
pub fn replace(existing: Option<&[u8]>, done: &Done) -> Replace {
    if done.row.is_none() {
        return Replace::NotShrunk;
    }
    let Some(existing) = existing else {
        return Replace::Missing;
    };
    let Ok(id) = psibase::stored_block_id(existing) else {
        return Replace::Missing;
    };
    if id != done.id {
        return Replace::AnotherBlock;
    }
    match psibase::stored_parts(existing) {
        Ok([(psibase::PART_PLAIN, _), (psibase::PART_PLAIN, _), ..]) => Replace::Yes,
        _ => Replace::AlreadyCompressed,
    }
}

/// Whether a row is worth giving to the worker: it is a row whose
/// transactions and subjective data are both as they are, and one of them
/// is long enough to be tried. (A row the worker once found nothing to
/// gain in looks the same: at a start it is tried once more, which for a
/// long part is a probe.)
pub fn wants_compressing(row: &[u8]) -> bool {
    matches!(
        psibase::stored_parts(row),
        Ok([(psibase::PART_PLAIN, a), (psibase::PART_PLAIN, b), ..]) if a > 64 || b > 64
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use psibase::{Block, SignedTransaction};

    fn block(num: u32, term: u32) -> Block {
        let mut block = Block {
            proofs: Some(Vec::new()),
            ..Default::default()
        };
        block.header.blockNum = num;
        block.header.term = term;
        for _ in 0..30 {
            block.push(SignedTransaction {
                subjectiveData: Some(vec![vec![5; 8]]),
                ..Default::default()
            });
        }
        block
    }

    fn done(block: &Block) -> Done {
        let plain = psibase::to_stored_with(block, None);
        Done {
            num: block.header.blockNum,
            id: psibase::block_id(&block.header),
            before: plain.len(),
            row: psibase::compress_stored(&plain).unwrap().map(Arc::new),
        }
    }

    #[test]
    fn a_row_is_replaced_only_by_the_same_blocks_row() {
        let ours = block(7, 1);
        let plain = psibase::to_stored_with(&ours, None);
        let result = done(&ours);
        assert!(result.row.is_some());
        // The block, as it was written: replaced, by the same block.
        assert_eq!(replace(Some(&plain), &result), Replace::Yes);
        assert_eq!(
            psibase::from_stored(result.row.as_ref().unwrap()).unwrap(),
            ours
        );
        // Another block at that number (the fork changed).
        let theirs = psibase::to_stored_with(&block(7, 2), None);
        assert_eq!(replace(Some(&theirs), &result), Replace::AnotherBlock);
        // No row there, or not a row.
        assert_eq!(replace(None, &result), Replace::Missing);
        assert_eq!(replace(Some(&[9, 9]), &result), Replace::Missing);
        // Compressed already (a second result for the block, a row a
        // snapshot loaded): left.
        assert_eq!(
            replace(Some(&result.row.as_ref().unwrap()[..]), &result),
            Replace::AlreadyCompressed
        );
        // Nothing gained.
        let small = done(&Block::header_only(ours.header.clone()));
        assert!(small.row.is_none());
        assert_eq!(replace(Some(&plain), &small), Replace::NotShrunk);

        assert!(wants_compressing(&plain));
        assert!(!wants_compressing(result.row.as_ref().unwrap()));
        assert!(!wants_compressing(&psibase::to_stored_with(
            &Block::header_only(ours.header.clone()),
            None
        )));
        assert!(!wants_compressing(&[1, 2, 3]));
    }

    #[test]
    fn the_worker_compresses_what_it_is_given_and_no_more_than_the_bounds() {
        let compressor = BlockCompressor::start().unwrap();
        let ours = block(7, 1);
        let plain = Arc::new(psibase::to_stored_with(&ours, None));
        for num in 0..MAX_PENDING_BLOCKS as u32 {
            assert!(compressor.submit(num, [num as u8; 32].into(), plain.clone()));
        }
        // One more than the bound: refused, and it stays as it is.
        assert!(!compressor.submit(999, [250; 32].into(), plain.clone()));
        assert_eq!(compressor.pending(), MAX_PENDING_BLOCKS);
        let mut got = Vec::new();
        while got.len() < MAX_PENDING_BLOCKS {
            match compressor.finished() {
                Some(done) => got.push(done),
                None => std::thread::yield_now(),
            }
        }
        assert_eq!(compressor.pending(), 0);
        assert!(
            got.iter()
                .enumerate()
                .all(|(i, d)| d.num == i as u32 && d.id == [i as u8; 32]),
            "in order"
        );
        assert_eq!(
            psibase::from_stored(got[0].row.as_ref().unwrap()).unwrap(),
            ours
        );
        // Room again.
        assert!(compressor.submit(1000, [200; 32].into(), plain));
    }

    #[test]
    fn a_sender_is_given_a_row_once_and_the_same_row_after() {
        let compressor = BlockCompressor::start().unwrap();
        let (woken, wakes) = channel::<()>();
        compressor.set_waker(Box::new(move || {
            let _ = woken.send(());
        }));
        let ours = block(7, 1);
        let id = psibase::block_id(&ours.header);
        let plain = Arc::new(psibase::to_stored_with(&ours, None));
        assert!(compressor.row(&id).is_none());
        assert!(matches!(
            compressor.want(7, id, || plain.clone()),
            Wanted::Pending
        ));
        // Asked again meanwhile: nothing more is given to the worker.
        let again = compressor.want(7, id, || panic!("the worker has it"));
        wakes.recv().unwrap();
        let Wanted::Ready(row) = compressor.want(7, id, || panic!("it is kept")) else {
            panic!("done")
        };
        assert!(matches!(again, Wanted::Pending) || matches!(again, Wanted::Ready(_)));
        assert_eq!(*row, psibase::to_stored(&ours));
        assert!(Arc::ptr_eq(&row, &compressor.row(&id).unwrap()));
        // It was not for the block log: nothing to replace, nothing waits.
        assert!(compressor.finished().is_none());
        assert_eq!(compressor.pending(), 0);

        // A row in which nothing shrinks is sent as it is, at once.
        let small = Block::header_only(block(8, 1).header);
        let small_row = Arc::new(psibase::to_stored_with(&small, None));
        let Wanted::Ready(row) =
            compressor.want(8, psibase::block_id(&small.header), || small_row.clone())
        else {
            panic!("as it is")
        };
        assert!(Arc::ptr_eq(&row, &small_row));

        // A row that came from a peer is kept as it came.
        let theirs = Arc::new(psibase::to_stored_with(&block(9, 1), Some(1)));
        compressor.keep([9; 32].into(), theirs.clone());
        let Wanted::Ready(row) = compressor.want(9, [9; 32].into(), || panic!("it is kept")) else {
            panic!("kept")
        };
        assert!(Arc::ptr_eq(&row, &theirs));

        // Asked by a sender and then by the block log: one job, and the
        // block log gets its result.
        let other = block(10, 1);
        let other_id = psibase::block_id(&other.header);
        let other_row = Arc::new(psibase::to_stored_with(&other, None));
        let first = compressor.want(10, other_id, || other_row.clone());
        if matches!(first, Wanted::Pending) && compressor.row(&other_id).is_none() {
            // (Still with the worker, most likely.)
            compressor.submit(10, other_id, other_row.clone());
        }
        wakes.recv().unwrap();
        assert_eq!(
            *compressor.row(&other_id).unwrap(),
            psibase::to_stored(&other)
        );
    }
}
