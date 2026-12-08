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
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

/// At most this many blocks wait for the worker or for their row to be
/// replaced. One more stays as it was written.
pub const MAX_PENDING_BLOCKS: usize = 64;
/// At most this many bytes of rows wait likewise.
pub const MAX_PENDING_BYTES: usize = 64 * 1024 * 1024;
/// At start, this many of the last blocks of the head's chain are looked
/// at again (`requeue`).
pub const REQUEUE_BLOCKS: u32 = 64;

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
    pub row: Option<Vec<u8>>,
}

pub struct BlockCompressor {
    jobs: Sender<Job>,
    done: Receiver<Done>,
    pending_blocks: AtomicUsize,
    pending_bytes: AtomicUsize,
}

impl BlockCompressor {
    /// Starts the worker: one thread of the node's own, which ends when
    /// this is dropped (after the row it is working on).
    pub fn start() -> std::io::Result<BlockCompressor> {
        let (jobs, work) = channel::<Job>();
        let (results, done) = channel::<Done>();
        std::thread::Builder::new().name("block-log".into()).spawn(move || {
            while let Ok(job) = work.recv() {
                let started = std::time::Instant::now();
                // (A row this node wrote a moment ago: it is a row.)
                let row = psibase::compress_stored(&job.row).ok().flatten();
                stats::worker(started.elapsed());
                if results.send(Done { num: job.num, id: job.id, before: job.row.len(), row }).is_err() {
                    break;
                }
            }
        })?;
        Ok(BlockCompressor { jobs, done, pending_blocks: AtomicUsize::new(0), pending_bytes: AtomicUsize::new(0) })
    }

    /// Gives the worker a block's row (the buffer is shared, not copied).
    /// False: too much waits already, and the row stays as it is.
    pub fn submit(&self, num: BlockNum, id: Checksum256, row: Arc<Vec<u8>>) -> bool {
        if self.pending_blocks.load(Ordering::Relaxed) >= MAX_PENDING_BLOCKS
            || self.pending_bytes.load(Ordering::Relaxed) + row.len() > MAX_PENDING_BYTES
        {
            stats::dropped(stats::Dropped::QueueFull);
            return false;
        }
        self.pending_blocks.fetch_add(1, Ordering::Relaxed);
        self.pending_bytes.fetch_add(row.len(), Ordering::Relaxed);
        if self.jobs.send(Job { num, id, row }).is_err() {
            // (The worker is gone: nothing will come back.)
            return false;
        }
        true
    }

    /// The next row the worker has finished, if there is one. Never waits.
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
            let Ok(header) = psibase::stored_header(&row) else {
                continue;
            };
            if self.submit(num, psibase::block_id(&header), Arc::new(row)) {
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
        for _ in 0..self.pending_blocks.load(Ordering::Relaxed) {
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
    let Ok(header) = psibase::stored_header(existing) else {
        return Replace::Missing;
    };
    if psibase::block_id(&header) != done.id {
        return Replace::AnotherBlock;
    }
    match psibase::stored_parts(existing) {
        Ok([(psibase::PART_PLAIN, _), (psibase::PART_PLAIN, _), _]) => Replace::Yes,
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
        Ok([(psibase::PART_PLAIN, a), (psibase::PART_PLAIN, b), _]) if a > 64 || b > 64
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use psibase::{Block, SignedTransaction};

    fn block(num: u32, term: u32) -> Block {
        let mut block = Block { proofs: Some(Vec::new()), ..Default::default() };
        block.header.blockNum = num;
        block.header.term = term;
        for _ in 0..30 {
            block.push(SignedTransaction { subjectiveData: Some(vec![vec![5; 8]]), ..Default::default() });
        }
        block
    }

    fn done(block: &Block) -> Done {
        let plain = psibase::to_stored_with(block, None);
        Done {
            num: block.header.blockNum,
            id: psibase::block_id(&block.header),
            before: plain.len(),
            row: psibase::compress_stored(&plain).unwrap(),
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
        assert_eq!(psibase::from_stored(result.row.as_ref().unwrap()).unwrap(), ours);
        // Another block at that number (the fork changed).
        let theirs = psibase::to_stored_with(&block(7, 2), None);
        assert_eq!(replace(Some(&theirs), &result), Replace::AnotherBlock);
        // No row there, or not a row.
        assert_eq!(replace(None, &result), Replace::Missing);
        assert_eq!(replace(Some(&[9, 9]), &result), Replace::Missing);
        // Compressed already (a second result for the block, a row a
        // snapshot loaded): left.
        assert_eq!(replace(Some(result.row.as_ref().unwrap()), &result), Replace::AlreadyCompressed);
        // Nothing gained.
        let small = done(&Block::header_only(ours.header.clone()));
        assert!(small.row.is_none());
        assert_eq!(replace(Some(&plain), &small), Replace::NotShrunk);

        assert!(wants_compressing(&plain));
        assert!(!wants_compressing(result.row.as_ref().unwrap()));
        assert!(!wants_compressing(&psibase::to_stored_with(&Block::header_only(ours.header.clone()), None)));
        assert!(!wants_compressing(&[1, 2, 3]));
    }

    #[test]
    fn the_worker_compresses_what_it_is_given_and_no_more_than_the_bounds() {
        let compressor = BlockCompressor::start().unwrap();
        let ours = block(7, 1);
        let plain = Arc::new(psibase::to_stored_with(&ours, None));
        for num in 0..MAX_PENDING_BLOCKS as u32 {
            assert!(compressor.submit(num, [num as u8; 32], plain.clone()));
        }
        // One more than the bound: refused, and it stays as it is.
        assert!(!compressor.submit(999, [9; 32], plain.clone()));
        assert_eq!(compressor.pending(), MAX_PENDING_BLOCKS);
        let mut got = Vec::new();
        while got.len() < MAX_PENDING_BLOCKS {
            match compressor.finished() {
                Some(done) => got.push(done),
                None => std::thread::yield_now(),
            }
        }
        assert_eq!(compressor.pending(), 0);
        assert!(got.iter().enumerate().all(|(i, d)| d.num == i as u32 && d.id == [i as u8; 32]), "in order");
        assert_eq!(psibase::from_stored(got[0].row.as_ref().unwrap()).unwrap(), ours);
        // Room again.
        assert!(compressor.submit(1000, [1; 32], plain));
    }
}
