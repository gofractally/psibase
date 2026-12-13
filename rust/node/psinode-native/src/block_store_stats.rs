//! What storing blocks in the block log cost this process, and what
//! became of each row: the block thread writes a row as it is, a worker
//! compresses it, and the block thread replaces it at a later write
//! (`block_compressor`).

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Duration;

macro_rules! counters {
    ($($name:ident),*) => { $(static $name: AtomicU64 = AtomicU64::new(0);)* };
}
counters!(
    WRITTEN,
    WRITE_NANOS,
    WRITE_LONGEST,
    WRITTEN_BYTES,
    WORKER_ROWS,
    WORKER_NANOS,
    WORKER_LONGEST,
    REPLACED,
    REPLACED_BEFORE,
    REPLACED_AFTER,
    REPLACE_NANOS,
    LAG_SUM,
    LAG_MAX,
    NOT_SHRUNK,
    DROPPED_FORK,
    DROPPED_FULL,
    DROPPED_SHUTDOWN,
    REQUEUED,
    KEPT,
    KEPT_BYTES,
    KEPT_NANOS
);

#[derive(Debug, Clone, Copy)]
pub enum Dropped {
    /// The row at that number was not that block's as it was written
    Fork,
    QueueFull,
    Shutdown,
}

/// The block thread wrote a block's row (as it is).
pub(crate) fn written(elapsed: Duration, bytes: usize) {
    let nanos = elapsed.as_nanos() as u64;
    WRITTEN.fetch_add(1, Relaxed);
    WRITE_NANOS.fetch_add(nanos, Relaxed);
    WRITE_LONGEST.fetch_max(nanos, Relaxed);
    WRITTEN_BYTES.fetch_add(bytes as u64, Relaxed);
}

/// The block thread wrote a block's row once, in the form it came in from
/// a peer or the worker had made for a peer already.
pub(crate) fn written_as_kept(elapsed: Duration, bytes: usize) {
    KEPT.fetch_add(1, Relaxed);
    KEPT_NANOS.fetch_add(elapsed.as_nanos() as u64, Relaxed);
    KEPT_BYTES.fetch_add(bytes as u64, Relaxed);
}

pub(crate) fn worker(elapsed: Duration) {
    let nanos = elapsed.as_nanos() as u64;
    WORKER_ROWS.fetch_add(1, Relaxed);
    WORKER_NANOS.fetch_add(nanos, Relaxed);
    WORKER_LONGEST.fetch_max(nanos, Relaxed);
}

/// The block thread replaced a row, `lag` blocks after it wrote it.
pub(crate) fn replaced(before: usize, after: usize, lag: u32, elapsed: Duration) {
    REPLACED.fetch_add(1, Relaxed);
    REPLACED_BEFORE.fetch_add(before as u64, Relaxed);
    REPLACED_AFTER.fetch_add(after as u64, Relaxed);
    REPLACE_NANOS.fetch_add(elapsed.as_nanos() as u64, Relaxed);
    LAG_SUM.fetch_add(u64::from(lag), Relaxed);
    LAG_MAX.fetch_max(u64::from(lag), Relaxed);
}

pub(crate) fn not_shrunk() {
    NOT_SHRUNK.fetch_add(1, Relaxed);
}

pub(crate) fn requeued() {
    REQUEUED.fetch_add(1, Relaxed);
}

pub(crate) fn dropped(why: Dropped) {
    match why {
        Dropped::Fork => &DROPPED_FORK,
        Dropped::QueueFull => &DROPPED_FULL,
        Dropped::Shutdown => &DROPPED_SHUTDOWN,
    }
    .fetch_add(1, Relaxed);
}

/// One line for the log, or nothing if no block was stored.
pub fn summary() -> Option<String> {
    let get = |c: &AtomicU64| c.load(Relaxed);
    let written = get(&WRITTEN);
    if written == 0 && get(&REQUEUED) == 0 && get(&KEPT) == 0 {
        return None;
    }
    let per = |nanos: u64, n: u64| nanos as f64 / 1e3 / n.max(1) as f64;
    Some(format!(
        "Block log: {} rows written as they are ({} bytes) in {:.1} us a block on the block thread (the longest {} us); \
         the worker compressed {} in {:.1} us a block (the longest {} us); \
         {} replaced ({} bytes to {}, {:.1} us a block on the block thread, {:.1} blocks later on average, at most {}); \
         {} left because nothing shrinks; dropped: {} for a fork or a missing row, {} for a full queue, {} at the stop; {} looked at again at the start; \
         {} rows written once as they came or were sent ({} bytes, {:.1} us a block)",
        written, get(&WRITTEN_BYTES), per(get(&WRITE_NANOS), written), get(&WRITE_LONGEST) / 1000,
        get(&WORKER_ROWS), per(get(&WORKER_NANOS), get(&WORKER_ROWS)), get(&WORKER_LONGEST) / 1000,
        get(&REPLACED), get(&REPLACED_BEFORE), get(&REPLACED_AFTER), per(get(&REPLACE_NANOS), get(&REPLACED)),
        get(&LAG_SUM) as f64 / get(&REPLACED).max(1) as f64, get(&LAG_MAX),
        get(&NOT_SHRUNK), get(&DROPPED_FORK), get(&DROPPED_FULL), get(&DROPPED_SHUTDOWN), get(&REQUEUED),
        get(&KEPT), get(&KEPT_BYTES), per(get(&KEPT_NANOS), get(&KEPT)),
    ))
}
