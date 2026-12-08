//! What storing blocks in the block log cost this process: the time to
//! put each block in its stored form (compression) and write the row.
//! Measured on the thread that executes blocks, where it is done.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

static BLOCKS: AtomicU64 = AtomicU64::new(0);
static NANOS: AtomicU64 = AtomicU64::new(0);
static LONGEST: AtomicU64 = AtomicU64::new(0);

pub(crate) fn record(elapsed: Duration) {
    let nanos = elapsed.as_nanos() as u64;
    BLOCKS.fetch_add(1, Ordering::Relaxed);
    NANOS.fetch_add(nanos, Ordering::Relaxed);
    LONGEST.fetch_max(nanos, Ordering::Relaxed);
}

/// Blocks stored, the time it took in all, and the longest of them.
pub fn totals() -> (u64, Duration, Duration) {
    (
        BLOCKS.load(Ordering::Relaxed),
        Duration::from_nanos(NANOS.load(Ordering::Relaxed)),
        Duration::from_nanos(LONGEST.load(Ordering::Relaxed)),
    )
}
