//! Index threads (gofractally/psibase#2405; the design book's
//! `psibase/events.md`, `threading.md`, `storage.md` "Databases by thread",
//! `index-billing.md`). What is built, requirement by requirement, is in
//! `../INDEX-THREADS.md`; this is the mechanism.
//!
//! * **The event log** ([`LogWriter`], [`LogReader`]): an append-only buffer
//!   with a published mark. The chain thread appends while a transaction
//!   runs and moves the mark when the transaction is applied; an index
//!   thread reads only below the mark. No lock, and the chain thread never
//!   waits for a reader while the block runs.
//! * **The record of failed events** ([`FailedBits`], [`pack_record`],
//!   [`unpack_record`]): one bit an event, set by the index thread that
//!   sees the failure with one atomic OR; in the block a 16-bit count and
//!   the bits, zero-compressed, in one valid form.
//! * **The threads** ([`IndexThreads`]): thread 0 runs the history index
//!   (`x-index`, `event_indexer.rs`) and writes `events0` (`writeOnly`);
//!   threads 1 to 3 run index requests (`indexEvent`) and write `events1`
//!   to `events3`. Each has a system context and a storage session of its
//!   own, made on the thread.
//! * **A block's index work** ([`BlockIndex`]): made when the block starts,
//!   fed as transactions are applied, joined before the header is closed.
//!
//! A node may run the same work on the chain thread instead
//! ([`Spawn::Inline`], the first phase of events.md): the partitions, the
//! order within each, the record of failures and every stored row are the
//! same (PB-E15); only when the work is done differs (at the join).

use crate::block_context::BlockContext;
use crate::db::ConstRevisionPtr;
use crate::db_mode::DbMode;
use crate::error::{check, Error, Result};
use crate::system_context::SystemContext;
use crate::transaction_context::TransactionContext;
use psibase as nt;
use psibase::{AccountNumber, Action, BlockNum, BlockTime, Checksum256, DbId, SignedTransaction};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::mem::MaybeUninit;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// How many index threads a chain has: `events0` to `events3`. The one
/// constant (`DbId::NUM_INDEX_THREADS`).
pub const NUM_INDEX_THREADS: usize = DbId::NUM_INDEX_THREADS as usize;
/// The most index requests one block may hold (PB-E10): an event number
/// and the count both fit 16 bits.
pub const MAX_BLOCK_INDEX_EVENTS: u32 = 65_535;
/// The longest key of an index request: what the owner settled for a
/// merkle event's key (PB-E-O28).
pub const MAX_INDEX_KEY: usize = 64;

/// What an `indexEvent` call must be whatever the block holds: the first
/// of the two parts of the rule of which calls are refused (the second,
/// which needs the block, is `BlockContext::emit_index_event`). The same
/// on every node and in a trial run. The lengths are those of the call's
/// arguments; the value's is held to its limit for a tombstone too.
/// `tests/data/index-refusal-vectors.txt` has both parts for a second
/// implementation.
pub fn check_index_request(
    thread: u32,
    gas: u64,
    key_len: u32,
    value_len: u32,
    flags: u32,
) -> crate::error::Result<()> {
    use crate::error::{check, Error};
    check(flags <= 1, "unknown index request flags")?;
    check(thread < DbId::NUM_INDEX_THREADS, "no such index thread")?;
    // (`events0` is the history index's until `x-index` takes index
    // requests: INDEX-THREADS.md)
    check(thread != 0, "index thread 0 takes no index requests")?;
    check(
        key_len as usize <= MAX_INDEX_KEY,
        "index request key too long",
    )?;
    check(
        value_len as usize <= crate::native_functions::MAX_UI_EVENT_SIZE,
        "index request value too large",
    )?;
    // The work of a service that cannot fail is bounded by the number
    // of its events and by their size: the same on every node.
    if thread == psibase::IndexConfigRow::CANNOT_FAIL_INDEX_THREAD
        && value_len > psibase::IndexConfigRow::MAX_CANNOT_FAIL_EVENT_VALUE
    {
        return Err(Error::msg(format!(
            "index request value exceeds MAX_CANNOT_FAIL_EVENT_VALUE ({}): the value of an index request to the services that cannot fail",
            psibase::IndexConfigRow::MAX_CANNOT_FAIL_EVENT_VALUE
        )));
    }
    // The thread of the services that cannot fail takes no gas: its
    // events are limited by their number.
    check(
        thread != psibase::IndexConfigRow::CANNOT_FAIL_INDEX_THREAD || gas == 0,
        "an index request to the thread of the services that cannot fail states no gas",
    )
}

/// The index thread of the index services that cannot fail (PB-E12,
/// `CodeRow::INDEX_CANNOT_FAIL`). Its engine counts no gas.
pub const CANNOT_FAIL_THREAD: usize = psibase::IndexConfigRow::CANNOT_FAIL_INDEX_THREAD as usize;

// ── The event log ───────────────────────────────────────────────────────────

/// How long a thread looks again before it sleeps, when it waits for the
/// other end of a log. The two ends hand over once a transaction: waking a
/// thread that sleeps takes longer than an event does.
const SPIN: Duration = Duration::from_micros(50);

/// Looks until `ready` or [`SPIN`] has passed.
fn spin(mut ready: impl FnMut() -> bool) -> bool {
    let began = Instant::now();
    loop {
        if ready() {
            return true;
        }
        for _ in 0..32 {
            std::hint::spin_loop();
        }
        if began.elapsed() >= SPIN {
            return false;
        }
    }
}

const SEGMENT: usize = 1024;
const SEGMENTS: usize = 4096;

struct LogShared<T> {
    spine: Box<[AtomicPtr<MaybeUninit<T>>]>,
    /// How many records are published. Records below it never change.
    mark: AtomicUsize,
    /// Nothing will be published after what `mark` says now.
    closed: AtomicBool,
    /// The block was given up: a reader stops where it is.
    abandoned: AtomicBool,
    reader: OnceLock<std::thread::Thread>,
}
// A record is written by the writer before the mark passes it and only
// read after; the two never touch one record at once.
unsafe impl<T: Send + Sync> Send for LogShared<T> {}
unsafe impl<T: Send + Sync> Sync for LogShared<T> {}

impl<T> LogShared<T> {
    fn slot(&self, index: usize) -> *mut MaybeUninit<T> {
        let segment = self.spine[index / SEGMENT].load(Ordering::Acquire);
        debug_assert!(!segment.is_null());
        // SAFETY: a segment has SEGMENT slots.
        unsafe { segment.add(index % SEGMENT) }
    }
    fn wake(&self) {
        if let Some(reader) = self.reader.get() {
            reader.unpark();
        }
    }
}
impl<T> Drop for LogShared<T> {
    fn drop(&mut self) {
        let published = *self.mark.get_mut();
        for index in 0..published {
            // SAFETY: published records are initialized; nobody else has
            // the log now.
            unsafe { (*self.slot(index)).assume_init_drop() };
        }
        for segment in self.spine.iter_mut() {
            let segment = *segment.get_mut();
            if !segment.is_null() {
                // SAFETY: allocated in `LogWriter::push` as a boxed slice
                // of SEGMENT slots.
                drop(unsafe {
                    Box::from_raw(std::ptr::slice_from_raw_parts_mut(segment, SEGMENT))
                });
            }
        }
    }
}

/// The chain thread's end of an event log.
pub struct LogWriter<T> {
    shared: Arc<LogShared<T>>,
    /// Records written, published or not.
    len: usize,
}
/// An index thread's end of an event log.
pub struct LogReader<T> {
    shared: Arc<LogShared<T>>,
}
impl<T> Clone for LogReader<T> {
    fn clone(&self) -> Self {
        LogReader {
            shared: self.shared.clone(),
        }
    }
}

/// What a reader finds at a position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wait {
    /// The record there is published.
    Ready,
    /// The log is closed and has no record there.
    Closed,
    /// The block was given up.
    Abandoned,
}

/// A new, empty log.
pub fn event_log<T: Send + Sync>() -> (LogWriter<T>, LogReader<T>) {
    let shared = Arc::new(LogShared {
        spine: (0..SEGMENTS)
            .map(|_| AtomicPtr::new(std::ptr::null_mut()))
            .collect(),
        mark: AtomicUsize::new(0),
        closed: AtomicBool::new(false),
        abandoned: AtomicBool::new(false),
        reader: OnceLock::new(),
    });
    (
        LogWriter {
            shared: shared.clone(),
            len: 0,
        },
        LogReader { shared },
    )
}

impl<T> LogWriter<T> {
    /// Appends a record. It is not visible to the reader until
    /// [`LogWriter::publish`]. False: the log is full (4 million records)
    /// and the record was not taken.
    pub fn push(&mut self, value: T) -> bool {
        let index = self.len;
        if index >= SEGMENT * SEGMENTS {
            return false;
        }
        let entry = &self.shared.spine[index / SEGMENT];
        if entry.load(Ordering::Relaxed).is_null() {
            let segment: Box<[MaybeUninit<T>]> =
                (0..SEGMENT).map(|_| MaybeUninit::uninit()).collect();
            entry.store(Box::into_raw(segment).cast(), Ordering::Release);
        }
        // SAFETY: above the mark; only this writer touches it.
        unsafe { (*self.shared.slot(index)).write(value) };
        self.len += 1;
        true
    }
    pub fn len(&self) -> usize {
        self.len
    }
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
    pub fn published(&self) -> usize {
        self.shared.mark.load(Ordering::Relaxed)
    }
    /// Forgets the records from `len` on. They must not be published.
    pub fn truncate(&mut self, len: usize) {
        assert!(
            len >= self.published(),
            "a published record is never taken back"
        );
        while self.len > len {
            self.len -= 1;
            // SAFETY: written by `push`, above the mark.
            unsafe { (*self.shared.slot(self.len)).assume_init_drop() };
        }
    }
    /// Moves the mark to the end: every record written is the reader's.
    /// One atomic store, and a wake-up of the reader if it sleeps.
    pub fn publish(&mut self) {
        if self.len != self.published() {
            self.shared.mark.store(self.len, Ordering::Release);
            self.shared.wake();
        }
    }
    /// Nothing more will be published.
    pub fn close(&mut self) {
        self.shared.closed.store(true, Ordering::Release);
        self.shared.wake();
    }
    /// The block was given up.
    pub fn abandon(&mut self) {
        self.shared.abandoned.store(true, Ordering::Release);
        self.shared.wake();
    }
}
impl<T> Drop for LogWriter<T> {
    fn drop(&mut self) {
        let published = self.published();
        self.truncate(published);
        if !self.shared.closed.load(Ordering::Relaxed) {
            self.abandon();
        }
    }
}

impl<T> LogReader<T> {
    /// The record at `index`, if it is published.
    pub fn get(&self, index: usize) -> Option<&T> {
        if index < self.shared.mark.load(Ordering::Acquire) {
            // SAFETY: below the mark: initialized and never changed.
            Some(unsafe { (*self.shared.slot(index)).assume_init_ref() })
        } else {
            None
        }
    }
    /// Without waiting: what is at `index` now (`None`: nothing yet).
    pub fn poll(&self, index: usize) -> Option<Wait> {
        if self.shared.abandoned.load(Ordering::Acquire) {
            return Some(Wait::Abandoned);
        }
        // (closed is read before the mark: a close comes after the last
        // publication, so a mark read after it is final)
        let closed = self.shared.closed.load(Ordering::Acquire);
        if index < self.shared.mark.load(Ordering::Acquire) {
            return Some(Wait::Ready);
        }
        closed.then_some(Wait::Closed)
    }
    /// Waits until there is a record at `index`, or there never will be.
    /// One thread reads a log.
    pub fn wait(&self, index: usize) -> Wait {
        let mut found = None;
        if spin(|| {
            found = self.poll(index);
            found.is_some()
        }) {
            return found.expect("ready");
        }
        let _ = self.shared.reader.set(std::thread::current());
        loop {
            if let Some(found) = self.poll(index) {
                return found;
            }
            std::thread::park();
        }
    }
}

impl<T> LogReader<T> {
    /// How many records are published.
    pub fn published(&self) -> usize {
        self.shared.mark.load(Ordering::Acquire)
    }
}

// ── The record of failed events ─────────────────────────────────────────────

const FAILED_WORDS: usize = 1024;

/// One bit for each event a block may have (65,536 bits, 8 KB). An index
/// thread marks a failure with one atomic OR.
pub struct FailedBits {
    words: Box<[AtomicU64]>,
}
impl Default for FailedBits {
    fn default() -> Self {
        FailedBits {
            words: (0..FAILED_WORDS).map(|_| AtomicU64::new(0)).collect(),
        }
    }
}
impl FailedBits {
    pub fn set(&self, event: u32) {
        self.words[event as usize / 64].fetch_or(1 << (event % 64), Ordering::Relaxed);
    }
    pub fn test(&self, event: u32) -> bool {
        self.words[event as usize / 64].load(Ordering::Relaxed) & (1 << (event % 64)) != 0
    }
    fn word(&self, index: usize) -> u64 {
        self.words[index].load(Ordering::Relaxed)
    }
    fn load(&self, words: &[u64]) {
        for (slot, word) in self.words.iter().zip(words) {
            slot.store(*word, Ordering::Relaxed);
        }
    }
}

/// Zero-compresses 64-bit words with the packing of Cap'n Proto, in the
/// one form events.md allows: a run of zero words is as long as it can be
/// (255 more at most), and after a word without a zero byte the count of
/// words copied as they are is the number of following words that also
/// have no zero byte (255 at most).
pub fn pack_words(words: &[u64]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let bytes = words[i].to_le_bytes();
        i += 1;
        let mut tag = 0u8;
        for (bit, byte) in bytes.iter().enumerate() {
            if *byte != 0 {
                tag |= 1 << bit;
            }
        }
        out.push(tag);
        out.extend(bytes.iter().filter(|byte| **byte != 0));
        if tag == 0 {
            let run = words[i..]
                .iter()
                .take(255)
                .take_while(|word| **word == 0)
                .count();
            out.push(run as u8);
            i += run;
        } else if tag == 0xff {
            let run = words[i..]
                .iter()
                .take(255)
                .take_while(|word| word.to_le_bytes().iter().all(|byte| *byte != 0))
                .count();
            out.push(run as u8);
            for word in &words[i..i + run] {
                out.extend(word.to_le_bytes());
            }
            i += run;
        }
    }
    out
}

/// Expands exactly `count` words. `None`: the bytes are not the packing
/// of `count` words (too short, too long, or they describe more).
pub fn unpack_words(mut data: &[u8], count: usize) -> Option<Vec<u64>> {
    let mut words = Vec::with_capacity(count);
    let take = |data: &mut &[u8]| -> Option<u8> {
        let (first, rest) = data.split_first()?;
        *data = rest;
        Some(*first)
    };
    while words.len() < count {
        let tag = take(&mut data)?;
        let mut bytes = [0u8; 8];
        for (bit, byte) in bytes.iter_mut().enumerate() {
            if tag & (1 << bit) != 0 {
                *byte = take(&mut data)?;
            }
        }
        words.push(u64::from_le_bytes(bytes));
        if tag == 0 {
            let run = take(&mut data)? as usize;
            if words.len() + run > count {
                return None;
            }
            words.resize(words.len() + run, 0);
        } else if tag == 0xff {
            let run = take(&mut data)? as usize;
            if words.len() + run > count || data.len() < run * 8 {
                return None;
            }
            for chunk in data[..run * 8].chunks_exact(8) {
                words.push(u64::from_le_bytes(chunk.try_into().expect("8 bytes")));
            }
            data = &data[run * 8..];
        }
    }
    data.is_empty().then_some(words)
}

/// What a set bit of a record means: its first byte.
pub const RECORD_BITS_ARE_FAILED: u8 = 0;
pub const RECORD_BITS_ARE_INDEXED: u8 = 1;

/// The words of `count` bits, each bit turned over.
fn turned(words: &[u64], count: u32) -> Vec<u64> {
    let mut out: Vec<u64> = words.iter().map(|word| !word).collect();
    if count % 64 != 0 {
        *out.last_mut().expect("a count that is not zero") &= (1u64 << (count % 64)) - 1;
    }
    out
}

/// The block's record of failed events (events.md PB-E11; the form is the
/// owner's of 2026-12-08, INDEX-THREADS.md): `None` when no event failed.
/// Otherwise one byte that says what a set bit means, the count of the
/// block's index requests in 16 bits little-endian, and one bit an event
/// for exactly that many, as 64-bit words packed by [`pack_words`].
///
/// The meaning is the one that sets fewer bits: a set bit is a failed
/// event ([`RECORD_BITS_ARE_FAILED`]) unless more than half of the events
/// failed, and then a set bit is an indexed event
/// ([`RECORD_BITS_ARE_INDEXED`]). So a set of failures has one record.
pub fn pack_record(count: u32, bits: &FailedBits) -> Option<Vec<u8>> {
    debug_assert!(count > 0 && count <= MAX_BLOCK_INDEX_EVENTS);
    let words: Vec<u64> = (0..count.div_ceil(64) as usize)
        .map(|i| bits.word(i))
        .collect();
    let failed: u32 = words.iter().map(|word| word.count_ones()).sum();
    if failed == 0 {
        return None;
    }
    let indexed = failed > count - failed;
    let mut out = vec![if indexed {
        RECORD_BITS_ARE_INDEXED
    } else {
        RECORD_BITS_ARE_FAILED
    }];
    out.extend((count as u16).to_le_bytes());
    out.extend(pack_words(&if indexed {
        turned(&words, count)
    } else {
        words
    }));
    Some(out)
}

/// A record read from a block: its count and the words of its failed
/// events (a set bit is a failed event, whatever the record's first byte).
/// Refused unless it is the one record of what it says: a first byte of 0
/// or 1, a count that is not zero, exactly the words for that many events,
/// no bit set past the count, the bytes [`pack_words`] would write, at
/// least one failed event, and the meaning [`pack_record`] would choose.
pub fn unpack_record(record: &[u8]) -> Result<(u32, Vec<u64>)> {
    let refuse = || Error::msg("the block's record of failed events is not valid");
    if record.len() < 3 || record[0] > RECORD_BITS_ARE_INDEXED {
        return Err(refuse());
    }
    let count = u32::from(u16::from_le_bytes([record[1], record[2]]));
    if count == 0 {
        return Err(refuse());
    }
    let words = unpack_words(&record[3..], count.div_ceil(64) as usize).ok_or_else(refuse)?;
    if count % 64 != 0 && words[words.len() - 1] >> (count % 64) != 0 {
        return Err(refuse());
    }
    if pack_words(&words) != record[3..] {
        return Err(refuse());
    }
    let set: u32 = words.iter().map(|word| word.count_ones()).sum();
    let indexed = record[0] == RECORD_BITS_ARE_INDEXED;
    let failed = if indexed { count - set } else { set };
    if failed == 0 || indexed != (failed > count - failed) {
        return Err(refuse());
    }
    Ok((
        count,
        if indexed {
            turned(&words, count)
        } else {
            words
        },
    ))
}

// ── What goes to an index thread ────────────────────────────────────────────

/// One index request as the chain thread logged it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexRequest {
    /// The event's number in its block, from 0 (PB-E7).
    pub event_num: u32,
    /// The position in the block of the transaction that emitted it
    /// (PB-I1).
    pub trx_num: u32,
    pub emitter: AccountNumber,
    pub service: AccountNumber,
    pub gas: u64,
    pub key: Vec<u8>,
    /// `None`: a tombstone.
    pub value: Option<Vec<u8>>,
}

/// One history event: the service that emitted it and the packed event.
pub type HistoryRecord = (AccountNumber, Vec<u8>);

/// What the threads that index one block share with the chain thread.
pub struct BlockShared {
    pub block_num: BlockNum,
    pub time: BlockTime,
    /// The block is being produced here: this node decides which index
    /// requests fail. Otherwise it follows the block's record.
    pub producing: bool,
    /// The state of the block before: what the block is built on.
    pub base: ConstRevisionPtr,
    pub failed: FailedBits,
    /// For each thread, one more than the number of the last event it has
    /// finished (0: none).
    pub progress: [AtomicU32; NUM_INDEX_THREADS],
    /// For a test: the engine fails under this event.
    pub engine_fails_at: Option<u32>,
    /// For a test: the store fails under the first write of this event.
    pub storage_fails_at: Option<u32>,
    /// For a test: the store has no room under this event.
    pub store_full_at: Option<u32>,
    /// For a test: the thread cannot begin the block.
    pub begin_fails: bool,
    /// The chain's root service when the block began
    /// (`IndexConfigRow::eventRootService`): thread 1 calls its `endBlock`
    /// after the block's last event, and its root is the header's.
    pub root_service: Option<AccountNumber>,
}

// ── What this node has measured (local; nothing of it is consensus) ─────────

/// What one index event took, as the thread that ran it measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sample {
    pub thread: usize,
    pub service: AccountNumber,
    /// [`event_key`] of the request.
    pub key: u64,
    pub gas_stated: u64,
    pub gas_used: u64,
    pub ns: u64,
    pub failed: bool,
}

/// What names an index request to this node, whatever block or trial run
/// it is in: who made it, for whom, with what gas, key and value. A
/// transaction's trial run and its run in a block make the same requests,
/// so this pairs the two. Local: any hash would do.
pub fn event_key(request: &IndexRequest) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (
        request.emitter.value,
        request.service.value,
        request.gas,
        &request.key,
        &request.value,
    )
        .hash(&mut hasher);
    hasher.finish()
}

/// What a trial run found for an index request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Trial {
    pub gas_used: u64,
    pub ns: u64,
}

/// The trial runs this node remembers, by [`event_key`]. Shared by the
/// node's index threads and whatever does trial runs.
#[derive(Default)]
pub struct Estimates {
    trials: Mutex<HashMap<u64, Trial>>,
}
impl Estimates {
    /// The most it remembers; then it forgets all and begins again.
    pub const MOST: usize = 1 << 17;
    pub fn get(&self, key: u64) -> Option<Trial> {
        self.trials
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key)
            .copied()
    }
    pub fn len(&self) -> usize {
        self.trials.lock().unwrap_or_else(|e| e.into_inner()).len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn put(&self, key: u64, trial: Trial) {
        let mut trials = self.trials.lock().unwrap_or_else(|e| e.into_inner());
        if trials.len() >= Self::MOST {
            trials.clear();
        }
        trials.insert(key, trial);
    }
}

/// An index service's record on this node (the owner's "reputation"):
/// how long its events take, how even that is, and how the gas it uses
/// in a block compares with what the trial run of the same request used.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ServiceStats {
    pub events: u64,
    pub failed: u64,
    pub gas_used: u64,
    pub ns: u64,
    /// Sum of the squares of the events' times, in ns.
    pub ns_squares: f64,
    /// Events that had a trial run to compare with, and the sum and the
    /// sum of squares of (gas used in the block / gas used in the trial).
    pub compared: u64,
    pub ratio: f64,
    pub ratio_squares: f64,
}
impl ServiceStats {
    fn add(&mut self, sample: &Sample, trial: Option<Trial>) {
        self.events += 1;
        self.failed += u64::from(sample.failed);
        self.gas_used = self.gas_used.saturating_add(sample.gas_used);
        self.ns = self.ns.saturating_add(sample.ns);
        self.ns_squares += (sample.ns as f64).powi(2);
        if let Some(trial) = trial.filter(|trial| trial.gas_used != 0) {
            let ratio = sample.gas_used as f64 / trial.gas_used as f64;
            self.compared += 1;
            self.ratio += ratio;
            self.ratio_squares += ratio * ratio;
        }
    }
    /// Time for one gas, where the service's events used any.
    pub fn ns_per_gas(&self) -> Option<f64> {
        (self.gas_used != 0).then(|| self.ns as f64 / self.gas_used as f64)
    }
    pub fn mean_ns(&self) -> f64 {
        if self.events == 0 {
            0.0
        } else {
            self.ns as f64 / self.events as f64
        }
    }
    /// The standard deviation of an event's time.
    pub fn deviation_ns(&self) -> f64 {
        if self.events == 0 {
            return 0.0;
        }
        (self.ns_squares / self.events as f64 - self.mean_ns().powi(2))
            .max(0.0)
            .sqrt()
    }
    /// The mean and the standard deviation of (gas in the block / gas in
    /// the trial run).
    pub fn gas_ratio(&self) -> Option<(f64, f64)> {
        (self.compared != 0).then(|| {
            let mean = self.ratio / self.compared as f64;
            (
                mean,
                (self.ratio_squares / self.compared as f64 - mean * mean)
                    .max(0.0)
                    .sqrt(),
            )
        })
    }
}

/// Time for one gas where this node has measured nothing yet: the dearest
/// thing an index service can do (INDEX-THREADS.md, host calls).
pub const DEFAULT_NS_PER_GAS: f64 = 0.3;
/// What a producer keeps free at the end of a block for the join and the
/// header, unless told otherwise ([`IndexThreads::reserve`]).
pub const DEFAULT_RESERVE: Duration = Duration::from_millis(50);

/// Where the time of failed events went on the node that ran them: sums
/// over `failed_events` events. `context` is over every new instance, of a
/// failed event or not.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FailedParts {
    pub failed_events: u64,
    /// The execution context of a new instance (its watchdog too).
    pub context: Duration,
    /// Taking the instance from the pool.
    pub instantiate: Duration,
    /// The module's start function and its `start` export.
    pub start: Duration,
    /// The rest of the event up to its failure being known here: its
    /// database transaction opened, the call, the trap, the engine's
    /// report of it, the transaction dropped.
    pub run: Duration,
    /// Dropping the instance and its context.
    pub drop: Duration,
    /// Writing the row of the table of failed events.
    pub row: Duration,
}
impl FailedParts {
    fn add(&mut self, other: &FailedParts) {
        self.failed_events += other.failed_events;
        self.context += other.context;
        self.instantiate += other.instantiate;
        self.start += other.start;
        self.run += other.run;
        self.drop += other.drop;
        self.row += other.row;
    }
}

/// What an index thread hands back at the join.
pub struct PartitionResult {
    pub thread: usize,
    /// The state with the thread's `events` database as the block leaves
    /// it. `None`: nothing was stored, the database is the parent's.
    pub revision: Option<ConstRevisionPtr>,
    /// What the chain's root service reported with `indexSetRoot`.
    pub root: Option<Checksum256>,
    /// The time of the root service's `endBlock`.
    pub end_block: Duration,
    /// The block cannot be valid (its record marks an event of a service
    /// that cannot fail).
    pub invalid: Option<String>,
    /// The thread could not do the block's work, which says nothing of
    /// the block ([`thread_failure`]).
    pub node_failure: Option<Error>,
    pub events: u32,
    pub failed: u32,
    /// Time the thread worked on the block, not counting waits.
    pub busy: Duration,
    /// The most transactions whose events were the thread's to do at one
    /// time: how far behind the chain thread it got.
    pub queued: u32,
    /// The same in events.
    pub queued_events: u32,
    /// Time spent opening and committing the events' database
    /// transactions.
    pub transaction: Duration,
    pub parts: FailedParts,
    /// Gas the thread's events used.
    pub gas_used: u64,
    /// Each event, as measured.
    pub samples: Vec<Sample>,
    /// Instances of index services made for the block (one for a service
    /// and one more for each of its events that failed before its last).
    pub instances: u32,
    /// The write log of the thread's `events` database for the block
    /// (`db::WriteLog`): every write that was kept, in the order made.
    /// It joins the block's own log at the join, for the state delta.
    pub log: Vec<Vec<u8>>,
}

enum Job {
    Requests {
        thread: usize,
        shared: Arc<BlockShared>,
        log: LogReader<IndexRequest>,
        done: mpsc::Sender<PartitionResult>,
    },
    History {
        shared: Arc<BlockShared>,
        log: LogReader<HistoryRecord>,
        done: mpsc::Sender<PartitionResult>,
    },
}

/// Makes the system context of an index thread, on that thread. The
/// argument: the context is for index requests (threads 1 and up), whose
/// services run under gas: its module cache is a metered one
/// (`WasmCache::metered`) and it needs no watchdog. False for the history
/// index of thread 0.
pub type ContextFactory = Arc<dyn Fn(bool) -> Result<SystemContext> + Send + Sync>;

/// Where the index work of a block is done.
pub enum Spawn {
    /// Each index thread is a thread (the second phase of events.md).
    Threads(ContextFactory),
    /// On the chain thread, at the join (the first phase). `history`: the
    /// history index stays with `SystemContext::event_indexer`.
    Inline(Box<dyn Fn(bool) -> Result<SystemContext>>),
}

/// The row of an index request that was not indexed, in the table of
/// failed events of the database it was for
/// (`psibase::FailedIndexEventRow`). In a database transaction of its own:
/// the event's is gone.
fn log_failed(
    block: &BlockContext,
    writer: &crate::db::WriterPtr,
    db: DbId,
    block_num: BlockNum,
    time: BlockTime,
    request: &IndexRequest,
) -> Result<()> {
    let row = nt::FailedIndexEventRow {
        blockNum: block_num,
        blockTime: time,
        eventNum: request.event_num,
        service: request.service,
        emitter: request.emitter,
        key: request.key.clone(),
        value: request.value.clone(),
        gas: request.gas,
    };
    let session = block.db.start_write(writer.clone())?;
    block.db.kv_put(db, &row.key(), &row)?;
    session.commit()?;
    Ok(())
}

/// Whether an error an index event ended with is this node's and not the
/// event's. The list is closed: these kinds, and no other.
///
/// * [`Error::StorageFull`]: the store had no room.
/// * [`Error::Storage`]: the store failed in any other way (an I/O
///   error, a damaged file, a closed or read-only store, its budget):
///   every error of the storage layer itself.
/// * [`Error::Engine`]: the engine could not make an instance or reported
///   something that is not a wasm outcome.
/// * [`Error::Timeout`] and [`Error::Deferred`]: this node's clock or
///   queue. Nothing raises them for an index event; if something did, it
///   would not be the event's doing.
///
/// On such an error the thread stops, no event is marked failed, no row
/// is written, and the block is not valid on this node (a producer does
/// not produce it; a node that follows does not take it, and can take it
/// when the cause is gone).
///
/// Everything else is the event's failure, the same on every node: a
/// trap (out of gas and stack overflow are traps), `abortMessage`, a host
/// function's refusal, a missing export, no such service.
///
/// [`thread_failure`] is how such a failure of a thread goes to the chain
/// thread, and `fork_db.rs` (`execute_block`) what a node that follows
/// does with each kind.
pub fn is_node_failure(error: &Error) -> bool {
    match error {
        Error::StorageFull(_)
        | Error::Storage(_)
        | Error::Engine(_)
        | Error::Timeout
        | Error::Deferred(_) => true,
        Error::Other(_) => false,
    }
}

/// An index thread could not do a block's work: the error the block's
/// execution ends with on the chain thread. It keeps its kind, which is
/// what the fork database reads (never the text):
///
/// * no room stays [`Error::StorageFull`];
/// * another error of the store stays [`Error::Storage`];
/// * everything else is [`Error::Engine`]: the engine's failure under an
///   event, this node's clock or queue, and a thread that could not begin
///   the block at all (no context, no storage session, a thread that is
///   gone; kind 6 of the closed list). None of them is the block's.
pub fn thread_failure(thread: usize, error: Error) -> Error {
    let text = format!("index thread {thread} could not run: {error}");
    match error {
        Error::StorageFull(_) => Error::StorageFull(text),
        Error::Storage(_) => Error::Storage(text),
        Error::Engine(_) | Error::Timeout | Error::Deferred(_) | Error::Other(_) => {
            Error::Engine(text)
        }
    }
}

/// The first row of the table of failed events of `db`, if it is erased
/// for a block of time `now`: its key. The table is in block order, so an
/// erased row is always before every row that is not.
fn first_erased(
    database: &crate::db::Database,
    db: DbId,
    now: BlockTime,
) -> Result<Option<Vec<u8>>> {
    let prefix = psio::to_key(&nt::failed_index_event_prefix());
    Ok(database
        .kv_greater_equal_raw(db, &prefix, prefix.len())?
        .and_then(|found| {
            let row: nt::FailedIndexEventRow = psio::from_pssz(&found.value).ok()?;
            row.is_erased(now).then_some(found.key)
        }))
}

/// Whether the block of time `now` has rows to remove from the table of
/// failed events of `thread`'s database as the block before left it
/// (`database`: the block's own, on the chain thread). Such a block is
/// the thread's work even when it has no event for it.
pub fn has_erased(database: &crate::db::Database, thread: usize, now: BlockTime) -> Result<bool> {
    Ok(first_erased(
        database,
        DbId::events(thread as u32).expect("an index thread"),
        now,
    )?
    .is_some())
}

/// The block's removals from the table of failed events of `db`
/// (consensus: every node makes the same ones, and they are writes of the
/// block like any other). After the block's last event and the end of the
/// block: rows that are erased for the block's time `now` are removed in
/// key order from the start of the table, at most
/// `FAILED_INDEX_EVENT_REMOVALS` and `FAILED_INDEX_EVENT_REMOVALS_PER_FAILURE`
/// more for each row the block added to this table (`added`). What is
/// left over waits for a later block; no read returns an erased row in
/// the meantime. Whether it wrote.
fn remove_erased(
    block: &BlockContext,
    writer: &crate::db::WriterPtr,
    db: DbId,
    now: BlockTime,
    added: u64,
) -> Result<bool> {
    if first_erased(&block.db, db, now)?.is_none() {
        return Ok(false);
    }
    let limit =
        nt::FAILED_INDEX_EVENT_REMOVALS + nt::FAILED_INDEX_EVENT_REMOVALS_PER_FAILURE * added;
    let session = block.db.start_write(writer.clone())?;
    for _ in 0..limit {
        match first_erased(&block.db, db, now)? {
            Some(key) => block.db.kv_remove_raw(db, &key)?,
            None => break,
        }
    }
    session.commit()?;
    Ok(true)
}

/// The state an index thread keeps from block to block: its system
/// context, with the module cache and storage session of its own.
struct Partition {
    /// One whose engine counts gas and one whose engine does not (the
    /// chain thread, doing the work of every index thread, needs both).
    contexts: [Option<Rc<SystemContext>>; 2],
    port: Rc<crate::event_indexer::IndexerPort>,
    said: bool,
}

impl Partition {
    fn new() -> Partition {
        Partition {
            contexts: [None, None],
            port: Rc::default(),
            said: false,
        }
    }
    fn context(
        &mut self,
        make: &dyn Fn(bool) -> Result<SystemContext>,
        metered: bool,
    ) -> Result<Rc<SystemContext>> {
        if let Some(context) = &self.contexts[usize::from(metered)] {
            return Ok(context.clone());
        }
        let context = Rc::new(make(metered)?);
        check(
            context.wasm_cache.is_metered() == metered,
            "an index thread for index requests needs a metered module cache, and only it",
        )?;
        *context.indexer_port.borrow_mut() = Some(self.port.clone());
        self.contexts[usize::from(metered)] = Some(context.clone());
        Ok(context)
    }

    /// The index requests of one block for one thread, in the order of
    /// their event numbers, each in a database transaction of its own.
    fn run_requests(
        &mut self,
        make: &dyn Fn(bool) -> Result<SystemContext>,
        thread: usize,
        shared: &BlockShared,
        log: &LogReader<IndexRequest>,
    ) -> PartitionResult {
        let mut out = PartitionResult {
            thread,
            revision: None,
            root: None,
            invalid: None,
            node_failure: None,
            events: 0,
            failed: 0,
            busy: Duration::ZERO,
            queued: 0,
            queued_events: 0,
            parts: FailedParts::default(),
            gas_used: 0,
            samples: Vec::new(),
            transaction: Duration::ZERO,
            instances: 0,
            end_block: Duration::ZERO,
            log: Vec::new(),
        };
        let (log_sender, log_receiver) = mpsc::channel();
        let mut log_sender = Some(log_sender);
        let outcome = (|| -> Result<()> {
            if shared.begin_fails {
                return Err(Error::msg("no context (as a test asked)"));
            }
            let context = self.context(make, thread != CANNOT_FAIL_THREAD)?;
            let writer = context.shared_database.create_writer();
            let block =
                BlockContext::new(&context, shared.base.for_thread(), writer.clone(), true)?;
            // The time a read is made at: it decides which rows of the
            // table of failed events are erased.
            block.current.borrow_mut().header.time = shared.time;
            block.index_root_service.set(shared.root_service);
            // `getSequence` here: this block's time, and as root the number of
            // the thread's `events` database (1..: 0 is the main state)
            block.sequence_root.set(Some((
                crate::native_functions::sequence_seconds(shared.time),
                thread as u8,
            )));
            let db = DbId::events(thread as u32).expect("an index thread");
            block
                .db
                .set_owned_writer(db, Some(context.shared_database.create_owned_writer()?));
            // Every write to the thread's database that is kept is also a
            // record for the block's state delta (a failed event's are
            // cut with its session).
            block
                .db
                .set_write_log(log_sender.take().expect("set once"))?;
            let mut wrote = false;
            // Rows this block added to the table of failed events here
            let mut rows_added = 0u64;
            let mut next = 0;
            // The block's instances: one execution of each index service,
            // made at the service's first event of the block and kept to
            // the block's end. (An index service calls no service, so an
            // execution holds its own instance and no other.) See
            // "Instances" in INDEX-THREADS.md.
            let mut running: BTreeMap<AccountNumber, Rc<TransactionContext>> = BTreeMap::new();
            loop {
                match log.wait(next) {
                    Wait::Ready => {}
                    Wait::Closed => break,
                    Wait::Abandoned => return Ok(()),
                }
                let began = Instant::now();
                let request = log.get(next).expect("published");
                // What is published and not done: of how many transactions
                let last = log.get(log.published() - 1).expect("published");
                out.queued = out.queued.max(last.trx_num - request.trx_num + 1);
                out.queued_events = out.queued_events.max((log.published() - next) as u32);
                next += 1;
                out.events += 1;
                // The chain thread lets only a service that cannot fail
                // be indexed on this thread, and on no other.
                let cannot_fail = thread == CANNOT_FAIL_THREAD;
                // What the block says of the event, on a node that follows
                let marked = !shared.producing && shared.failed.test(request.event_num);
                if marked && cannot_fail {
                    out.invalid.get_or_insert_with(|| format!(
                        "the block's record of failed events marks event {} of {}, which cannot fail",
                        request.event_num, request.service
                    ));
                }
                {
                    block.index_cannot_fail.set(cannot_fail);
                    let root_before = block.index_root.get();
                    let sequence_before = block.sequence_count.get();
                    let tc = match running.get(&request.service) {
                        Some(tc) => tc.clone(),
                        None => {
                            out.instances += 1;
                            let making = Instant::now();
                            let tc = TransactionContext::new(
                                &block,
                                Rc::new(SignedTransaction::default()),
                                DbMode::index(thread as u8),
                            );
                            running.insert(request.service, tc.clone());
                            out.parts.context += making.elapsed();
                            tc
                        }
                    };
                    // (the context is the service's for the block: each
                    // request has its own share of sequence numbers)
                    tc.sequence_taken.set(0);
                    let (made_before, started_before) =
                        (tc.instantiate_time.get(), tc.start_time.get());
                    let event_began = Instant::now();
                    // The event's gas: what its emitter stated, the same
                    // on every node. A service that cannot fail has none.
                    let gas = if cannot_fail { u64::MAX } else { request.gas };
                    let result = (|| -> Result<()> {
                        // The event's own database transaction: kept if
                        // the event succeeds, gone with everything the
                        // event wrote if it does not.
                        let opening = Instant::now();
                        let session = block.db.start_write(writer.clone())?;
                        out.transaction += opening.elapsed();
                        let action = Action {
                            sender: AccountNumber::default(),
                            service: request.service,
                            method: psibase::index_method(),
                            rawData: psio::to_pssz(&psibase::IndexArgs {
                                emitter: request.emitter,
                                key: request.key.clone(),
                                value: request.value.clone(),
                                eventNum: request.event_num,
                                gas: request.gas,
                                blockNum: shared.block_num,
                                blockTime: shared.time,
                            }),
                        };
                        if shared.storage_fails_at == Some(request.event_num) {
                            block.db.fail_next_put.set(true);
                        }
                        if shared.store_full_at == Some(request.event_num) {
                            return Err(Error::StorageFull(
                                "the store has no room (as a test asked)".into(),
                            ));
                        }
                        if shared.engine_fails_at == Some(request.event_num) {
                            return Err(Error::Engine(
                                "the engine failed (as a test asked)".into(),
                            ));
                        }
                        tc.exec_again(gas, action)?;
                        let closing = Instant::now();
                        session.commit()?;
                        out.transaction += closing.elapsed();
                        Ok(())
                    })();
                    let used = gas - tc.fuel.get().unwrap_or(gas).min(gas);
                    out.gas_used += used;
                    if !result.as_ref().is_err_and(is_node_failure) {
                        out.samples.push(Sample {
                            thread,
                            service: request.service,
                            key: event_key(request),
                            gas_stated: request.gas,
                            gas_used: used,
                            ns: event_began.elapsed().as_nanos() as u64,
                            failed: result.is_err(),
                        });
                    }
                    match result {
                        Ok(()) => {
                            wrote = true;
                            if marked {
                                out.invalid.get_or_insert_with(|| format!(
                                    "the block's record of failed events marks event {} and index service {} indexed it here",
                                    request.event_num, request.service
                                ));
                            }
                        }
                        // The node's own failure, not the event's: the
                        // thread cannot go on.
                        Err(e) if is_node_failure(&e) => return Err(e),
                        Err(e) => {
                            // Where a failed event's time goes
                            let failed_in = event_began.elapsed();
                            let made = tc.instantiate_time.get() - made_before;
                            let started = tc.start_time.get() - started_before;
                            out.parts.failed_events += 1;
                            out.parts.instantiate += made;
                            out.parts.start += started;
                            out.parts.run += failed_in.saturating_sub(made + started);
                            let dropping = Instant::now();
                            // The event's writes are undone (the session
                            // was dropped) and what it reported is taken
                            // back. What it did to the memory of its
                            // instance cannot be undone: the instance
                            // goes, and the service's next event begins
                            // with a new one, on every node alike.
                            running.remove(&request.service);
                            drop(tc);
                            out.parts.drop += dropping.elapsed();
                            block.index_root.set(root_before);
                            block.sequence_count.set(sequence_before);
                            out.failed += 1;
                            if cannot_fail {
                                log::error!(target: "psinode",
                                    "Block {}: index service {} cannot fail and failed on event {}: {e}",
                                    shared.block_num, request.service, request.event_num);
                            } else {
                                // An event fails by what it does (an
                                // abort, a trap, its gas), so on every
                                // node. Where the block is produced the
                                // bit says so; a node that follows holds
                                // the block to it.
                                log::debug!(target: "psinode",
                                    "Block {}: event {} failed in index service {}: {e}",
                                    shared.block_num, request.event_num, request.service);
                                if shared.producing {
                                    shared.failed.set(request.event_num);
                                } else if !marked {
                                    out.invalid.get_or_insert_with(|| format!(
                                        "event {} of the block is not in its record of failed events and failed in index service {} here: {e}",
                                        request.event_num, request.service
                                    ));
                                }
                                let logging = Instant::now();
                                log_failed(
                                    &block,
                                    &writer,
                                    db,
                                    shared.block_num,
                                    shared.time,
                                    request,
                                )?;
                                out.parts.row += logging.elapsed();
                                rows_added += 1;
                                wrote = true;
                            }
                        }
                    }
                }
                shared.progress[thread].store(request.event_num + 1, Ordering::Release);
                out.busy += began.elapsed();
            }
            let began = Instant::now();
            // The end of the block for the chain's root service: after
            // the thread's last event, in every block, whether or not the
            // block had an event for it. Not an event: it has no number,
            // counts against no limit, is in no record, and no gas is
            // counted. What it writes is kept if it returns; if it does
            // not (a trap, an abort: the same on every node), its writes
            // are undone, the root is what the service last reported
            // before it in this block, and the node says so.
            if let (true, Some(service)) = (thread == CANNOT_FAIL_THREAD, shared.root_service) {
                block.index_cannot_fail.set(true);
                let root_before = block.index_root.get();
                let sequence_before = block.sequence_count.get();
                let tc = match running.get(&service) {
                    Some(tc) => tc.clone(),
                    None => {
                        out.instances += 1;
                        let tc = TransactionContext::new(
                            &block,
                            Rc::new(SignedTransaction::default()),
                            DbMode::index(thread as u8),
                        );
                        running.insert(service, tc.clone());
                        tc
                    }
                };
                tc.sequence_taken.set(0);
                let result = (|| -> Result<()> {
                    let session = block.db.start_write(writer.clone())?;
                    let action = Action {
                        sender: AccountNumber::default(),
                        service,
                        method: psibase::end_block_method(),
                        rawData: psio::to_pssz(&psibase::EndBlockArgs {
                            blockNum: shared.block_num,
                            blockTime: shared.time,
                        }),
                    };
                    tc.exec_again(u64::MAX, action)?;
                    session.commit()?;
                    Ok(())
                })();
                match result {
                    Ok(()) => wrote = true,
                    Err(e) if is_node_failure(&e) => return Err(e),
                    Err(e) => {
                        running.remove(&service);
                        drop(tc);
                        block.index_root.set(root_before);
                        block.sequence_count.set(sequence_before);
                        log::error!(target: "psinode",
                            "Block {}: the end of the block failed in root service {service}: {e}",
                            shared.block_num);
                    }
                }
                out.end_block = began.elapsed();
            }
            // The block's instances end with the block.
            running.clear();
            out.root = block.index_root.get();
            wrote |= remove_erased(&block, &writer, db, shared.time, rows_added)?;
            if wrote {
                out.revision = Some(block.db.get_modified_revision()?);
            }
            block.db.take_write_log();
            out.log = log_receiver.try_iter().collect();
            out.busy += began.elapsed();
            Ok(())
        })();
        if let Err(e) = outcome {
            // Not an event's failure: the thread itself could not work
            // (no storage session, no context, a store or an engine that
            // failed under an event). The block is not taken here,
            // because its index would not be every node's; the error
            // keeps its kind.
            out.node_failure = Some(thread_failure(thread, e));
        }
        out
    }

    /// The history events of one block: `x-index::run`, reading the log
    /// as the chain thread publishes it.
    fn run_history(
        &mut self,
        make: &dyn Fn(bool) -> Result<SystemContext>,
        shared: &BlockShared,
        log: &LogReader<HistoryRecord>,
    ) -> PartitionResult {
        let began = Instant::now();
        let result = self.context(make, false).and_then(|context| {
            crate::event_indexer::index_stream(
                &context,
                &self.port,
                shared.block_num,
                shared.base.for_thread(),
                log.clone(),
            )
        });
        let revision = match result {
            Ok(revision) => revision,
            Err(e) => {
                // A block is not held up, and never fails, for its
                // history index
                if !std::mem::replace(&mut self.said, true) {
                    log::warn!(target: "psinode",
                        "History events of block {} are not indexed: {e}", shared.block_num);
                }
                None
            }
        };
        PartitionResult {
            thread: 0,
            revision,
            root: None,
            invalid: None,
            node_failure: None,
            events: log.shared.mark.load(Ordering::Acquire) as u32,
            failed: 0,
            // (includes the waits inside `eventsWait`: the service's run
            // is one call)
            busy: began.elapsed(),
            queued: 0,
            queued_events: 0,
            parts: FailedParts::default(),
            gas_used: 0,
            samples: Vec::new(),
            transaction: Duration::ZERO,
            instances: 1,
            end_block: Duration::ZERO,
            log: Vec::new(),
        }
    }

    fn run(&mut self, make: &dyn Fn(bool) -> Result<SystemContext>, job: Job) {
        match job {
            Job::Requests {
                thread,
                shared,
                log,
                done,
            } => {
                let _ = done.send(self.run_requests(make, thread, &shared, &log));
            }
            Job::History { shared, log, done } => {
                let _ = done.send(self.run_history(make, &shared, &log));
            }
        }
    }
}

struct Worker {
    jobs: mpsc::Sender<Job>,
    handle: Option<std::thread::JoinHandle<()>>,
}
impl Drop for Worker {
    fn drop(&mut self) {
        // (the channel closes with `jobs`; the thread ends after the job
        // it has)
        let (closed, _) = mpsc::channel();
        drop(std::mem::replace(&mut self.jobs, closed));
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

/// What the joins cost, since the node started.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IndexStats {
    /// Blocks joined.
    pub blocks: u64,
    /// Blocks that had index work (an event of either sort).
    pub blocks_with_work: u64,
    /// Time the chain thread spent in the join: from closing the logs to
    /// having every thread's result.
    pub join_ns: u64,
    pub join_max_ns: u64,
    /// Time the index threads worked, all threads together.
    pub busy_ns: u64,
    pub requests: u64,
    pub history_events: u64,
    pub failed: u64,
    /// The most transactions whose index requests a thread had to do at
    /// one time.
    pub max_queued: u32,
    /// The most events a thread had to do at one time.
    pub max_queued_events: u32,
    /// Instances of index services made.
    pub instances: u64,
    /// Where the time of failed events went.
    pub parts: FailedParts,
    /// Gas the index requests used.
    pub gas_used: u64,
    /// Time the index threads spent opening and committing the database
    /// transaction of each event (part of `busy_ns`).
    pub transaction_ns: u64,
    /// Calls of the root service's `endBlock`, and their time (part of
    /// `busy_ns`).
    pub end_blocks: u64,
    pub end_block_ns: u64,
}

/// What a node shows of its index threads (`/native/admin/perf`). Written
/// by the chain thread at each join, read by whichever thread answers.
#[derive(Debug, Clone, Default)]
pub struct IndexPerf {
    pub stats: IndexStats,
    /// Each index service's record ([`ServiceStats`]).
    pub services: BTreeMap<AccountNumber, ServiceStats>,
    /// Transactions put off because an index thread had no time left.
    pub postponed: u64,
    /// For each thread, the most time that was ever allowed at one moment
    /// for requests it had been given and had not finished.
    pub backlog_high_ns: [u64; NUM_INDEX_THREADS],
}
impl IndexPerf {
    /// The member `indexThreads` of the answer of `/native/admin/perf`.
    /// Times in nanoseconds unless the name says otherwise.
    pub fn json(&self, trials: usize) -> String {
        fn number(value: f64) -> String {
            if value.is_finite() {
                format!("{value:.3}")
            } else {
                "null".to_string()
            }
        }
        let services: Vec<String> = self
            .services
            .iter()
            .map(|(service, s)| {
                let ratio = s.gas_ratio();
                format!(
                    "{{\"service\":\"{service}\",\"events\":{},\"failed\":{},\"gasUsed\":{},\"ns\":{},\"nsPerGas\":{},\"meanNs\":{},\"deviationNs\":{},\"comparedWithTrial\":{},\"gasRatio\":{},\"gasRatioDeviation\":{}}}",
                    s.events,
                    s.failed,
                    s.gas_used,
                    s.ns,
                    s.ns_per_gas().map_or("null".to_string(), number),
                    number(s.mean_ns()),
                    number(s.deviation_ns()),
                    s.compared,
                    ratio.map_or("null".to_string(), |(mean, _)| number(mean)),
                    ratio.map_or("null".to_string(), |(_, deviation)| number(deviation)),
                )
            })
            .collect();
        let st = &self.stats;
        format!(
            "{{\"blocks\":{},\"blocksWithWork\":{},\"joinNs\":{},\"joinMaxNs\":{},\"busyNs\":{},\"requests\":{},\"historyEvents\":{},\"failed\":{},\"gasUsed\":{},\"endBlocks\":{},\"endBlockNs\":{},\"postponed\":{},\"backlogHighNs\":[{}],\"trialsRemembered\":{trials},\"services\":[{}]}}",
            st.blocks,
            st.blocks_with_work,
            st.join_ns,
            st.join_max_ns,
            st.busy_ns,
            st.requests,
            st.history_events,
            st.failed,
            st.gas_used,
            st.end_blocks,
            st.end_block_ns,
            self.postponed,
            self.backlog_high_ns.iter().map(u64::to_string).collect::<Vec<_>>().join(","),
            services.join(","),
        )
    }
}

/// What a thread that tries transactions before they are in a block needs
/// to run their index requests too ([`IndexThreads::for_trials`]): how the
/// node makes an index thread's context, the trial runs the node
/// remembers, and what the node shows of its index threads.
#[derive(Clone)]
pub struct TrialIndexing {
    make: ContextFactory,
    pub estimates: Arc<Estimates>,
    pub perf: Arc<Mutex<IndexPerf>>,
}

/// The index threads of a node: in the chain thread's system context.
pub struct IndexThreads {
    spawn: Spawn,
    workers: RefCell<[Option<Worker>; NUM_INDEX_THREADS]>,
    /// [`Spawn::Inline`]: the one partition state of the chain thread.
    inline: RefCell<Partition>,
    /// For a test: the engine fails under the event of this number, in
    /// every block begun from now on.
    #[doc(hidden)]
    pub engine_fails_at: Cell<Option<u32>>,
    /// For a test: the store fails under the first write of the event of
    /// this number, in every block begun from now on.
    #[doc(hidden)]
    pub storage_fails_at: Cell<Option<u32>>,
    /// For a test: the store has no room under the event of this number,
    /// in every block begun from now on.
    #[doc(hidden)]
    pub store_full_at: Cell<Option<u32>>,
    /// For a test: no thread can begin a block begun from now on.
    #[doc(hidden)]
    pub begin_fails: Cell<bool>,
    stats: Cell<IndexStats>,
    /// Each index service's record on this node.
    reputation: RefCell<BTreeMap<AccountNumber, ServiceStats>>,
    /// The trial runs this node remembers.
    pub estimates: Arc<Estimates>,
    /// What a producer keeps free at the end of a block.
    pub reserve: Cell<Duration>,
    /// Transactions put off because an index thread had no time left.
    pub postponed: Cell<u64>,
    /// The partition state of trial runs on this thread.
    trial: RefCell<Partition>,
    /// Trial runs only ([`IndexThreads::for_trials`]): no block's index
    /// work is begun from this.
    trial_only: bool,
    /// What the node shows of all this.
    pub perf: Arc<Mutex<IndexPerf>>,
    backlog_high_ns: Cell<[u64; NUM_INDEX_THREADS]>,
}

impl IndexThreads {
    pub fn new(spawn: Spawn) -> IndexThreads {
        IndexThreads {
            spawn,
            workers: RefCell::new(std::array::from_fn(|_| None)),
            inline: RefCell::new(Partition::new()),
            engine_fails_at: Cell::new(None),
            storage_fails_at: Cell::new(None),
            store_full_at: Cell::new(None),
            begin_fails: Cell::new(false),
            stats: Cell::new(IndexStats::default()),
            reputation: RefCell::default(),
            estimates: Arc::default(),
            reserve: Cell::new(DEFAULT_RESERVE),
            postponed: Cell::new(0),
            trial: RefCell::new(Partition::new()),
            trial_only: false,
            perf: Arc::default(),
            backlog_high_ns: Cell::new([0; NUM_INDEX_THREADS]),
        }
    }
    /// What another thread of this node needs to do trial runs. `None`
    /// where the index work is done on the chain thread (its contexts
    /// cannot be made on another).
    pub fn trial_indexing(&self) -> Option<TrialIndexing> {
        match &self.spawn {
            Spawn::Threads(make) => Some(TrialIndexing {
                make: make.clone(),
                estimates: self.estimates.clone(),
                perf: self.perf.clone(),
            }),
            Spawn::Inline(_) => None,
        }
    }
    /// For a thread that tries transactions and executes no block: trial
    /// runs ([`IndexThreads::trial`]) with the node's memory of them, and
    /// nothing else. No index thread is ever started from it.
    pub fn for_trials(node: TrialIndexing) -> IndexThreads {
        let mut threads = IndexThreads::new(Spawn::Threads(node.make));
        threads.estimates = node.estimates;
        threads.perf = node.perf;
        threads.trial_only = true;
        threads
    }
    /// Whether this does trial runs only.
    pub fn trial_only(&self) -> bool {
        self.trial_only
    }
    /// The member `indexThreads` of `/native/admin/perf`.
    pub fn perf_json(&self) -> String {
        let perf = self.perf.lock().unwrap_or_else(|e| e.into_inner()).clone();
        perf.json(self.estimates.len())
    }
    fn publish_perf(&self) {
        let mut perf = self.perf.lock().unwrap_or_else(|e| e.into_inner());
        perf.stats = self.stats.get();
        perf.services = self.reputation.borrow().clone();
        perf.postponed = self.postponed.get();
        perf.backlog_high_ns = self.backlog_high_ns.get();
    }
    /// Each index service's record on this node.
    pub fn reputation(&self) -> BTreeMap<AccountNumber, ServiceStats> {
        self.reputation.borrow().clone()
    }

    /// The time a producer allows for an index request before it has run:
    /// what its trial run took, widened by one standard deviation of the
    /// service's times; without a trial run, the service's mean and two
    /// deviations; and never more than its stated gas at the service's
    /// time for a gas (with nothing measured: the stated gas at
    /// [`DEFAULT_NS_PER_GAS`]). Local.
    pub fn estimate_ns(&self, request: &IndexRequest) -> u64 {
        let stats = self
            .reputation
            .borrow()
            .get(&request.service)
            .copied()
            .unwrap_or_default();
        let ceiling = request.gas as f64 * stats.ns_per_gas().unwrap_or(DEFAULT_NS_PER_GAS);
        let expected = match self.estimates.get(event_key(request)) {
            Some(trial) => trial.ns as f64 + stats.deviation_ns(),
            None if stats.events != 0 => stats.mean_ns() + 2.0 * stats.deviation_ns(),
            None => ceiling,
        };
        expected.min(ceiling) as u64
    }

    /// The trial run of a transaction's index requests (`thread` and
    /// request, in the order they were made): each is run on this thread
    /// as its index thread would run it, on the state `base`, and nothing
    /// it writes is kept. What each used is remembered for the producer's
    /// budget ([`IndexThreads::estimate_ns`]) and for the services'
    /// records. Local: another node's trial runs differ and nothing
    /// depends on them.
    pub fn trial(
        &self,
        base: ConstRevisionPtr,
        block_num: BlockNum,
        time: BlockTime,
        requests: &[(usize, IndexRequest)],
    ) -> Result<Vec<Sample>> {
        let shared = BlockShared {
            block_num,
            time,
            producing: true,
            base,
            failed: FailedBits::default(),
            progress: std::array::from_fn(|_| AtomicU32::new(0)),
            engine_fails_at: None,
            storage_fails_at: None,
            store_full_at: None,
            begin_fails: false,
            // (the end of a block is no part of a transaction's trial)
            root_service: None,
        };
        let make: &dyn Fn(bool) -> Result<SystemContext> = match &self.spawn {
            Spawn::Threads(make) => &**make,
            Spawn::Inline(make) => &**make,
        };
        let mut samples = Vec::new();
        for thread in 1..NUM_INDEX_THREADS {
            let (mut writer, reader) = event_log();
            for (_, request) in requests.iter().filter(|(to, _)| *to == thread) {
                check(
                    writer.push(request.clone()),
                    "the trial run's event log is full",
                )?;
            }
            if writer.len() == 0 {
                continue;
            }
            writer.publish();
            writer.close();
            let result = self
                .trial
                .borrow_mut()
                .run_requests(make, thread, &shared, &reader);
            if let Some(failure) = result.node_failure {
                return Err(failure);
            }
            if let Some(invalid) = result.invalid {
                return Err(Error::msg(invalid));
            }
            // (`result.revision`, with everything the events wrote, ends
            // here)
            samples.extend(result.samples);
        }
        for sample in &samples {
            self.estimates.put(
                sample.key,
                Trial {
                    gas_used: sample.gas_used,
                    ns: sample.ns,
                },
            );
        }
        Ok(samples)
    }

    /// Whether index work runs on threads of its own.
    pub fn threaded(&self) -> bool {
        matches!(self.spawn, Spawn::Threads(_))
    }
    pub fn stats(&self) -> IndexStats {
        self.stats.get()
    }

    fn send(&self, thread: usize, job: Job) -> Result<()> {
        let Spawn::Threads(factory) = &self.spawn else {
            return Err(Error::msg("index work is done at the join here"));
        };
        let mut workers = self.workers.borrow_mut();
        if workers[thread].is_none() {
            let (jobs, queue) = mpsc::channel::<Job>();
            let factory = factory.clone();
            let handle = std::thread::Builder::new()
                .name(format!("index-{thread}"))
                .spawn(move || {
                    let mut partition = Partition::new();
                    for job in queue {
                        partition.run(&*factory, job);
                    }
                })
                .map_err(|e| {
                    thread_failure(
                        thread,
                        Error::msg(format!("the thread was not started: {e}")),
                    )
                })?;
            workers[thread] = Some(Worker {
                jobs,
                handle: Some(handle),
            });
        }
        workers[thread]
            .as_ref()
            .expect("made")
            .jobs
            .send(job)
            .map_err(|_| thread_failure(thread, Error::msg("the thread is gone")))
    }
}

// ── One block ───────────────────────────────────────────────────────────────

struct Stream<T> {
    writer: LogWriter<T>,
    reader: LogReader<T>,
    /// The thread was given the block (at the first publication).
    result: Option<mpsc::Receiver<PartitionResult>>,
}
impl<T: Send + Sync> Stream<T> {
    fn new() -> Stream<T> {
        let (writer, reader) = event_log();
        Stream {
            writer,
            reader,
            result: None,
        }
    }
}

/// Where a block's logs were when a transaction began.
#[derive(Debug, Clone, Copy, Default)]
pub struct IndexMark {
    requests: [usize; NUM_INDEX_THREADS],
    history: usize,
    admissions: [u64; NUM_INDEX_THREADS],
}

/// What the join gives the block.
pub struct Joined {
    /// For each thread, the state holding its `events` database, if the
    /// thread stored something.
    pub revisions: [Option<ConstRevisionPtr>; NUM_INDEX_THREADS],
    /// The header's `eventMerkleRoot`, on a chain that names a root
    /// service: the last root the service reported in the block, or zero.
    /// `None` on a chain without one (the header's root is not the index
    /// threads').
    pub root: Option<Checksum256>,
    /// The record of failed events for the block, if it has index
    /// requests (a producer's; a node that follows has the block's own).
    pub record: Option<Vec<u8>>,
    /// The write logs of the threads' `events` databases for the block:
    /// what the block's state delta holds of them.
    pub logs: Vec<Vec<u8>>,
    /// How long the chain thread waited.
    pub waited: Duration,
}

/// The index work of the block a `BlockContext` builds or applies.
pub struct BlockIndex {
    shared: Arc<BlockShared>,
    requests: [Option<Stream<IndexRequest>>; NUM_INDEX_THREADS],
    history: Option<Stream<HistoryRecord>>,
    /// Whether history events go to thread 0 (else the block's own
    /// buffer and `SystemContext::event_indexer`, as before).
    pub history_threaded: bool,
    /// When the block must be closed, on the node that produces it and
    /// was told. Without it nothing is put off for time.
    pub deadline: Option<Instant>,
    /// For each thread, the requests admitted and not yet seen finished
    /// (event number and the time allowed for it), the sum of those
    /// times, and how many were ever admitted.
    admitted: [VecDeque<(u32, u64)>; NUM_INDEX_THREADS],
    backlog_ns: [u64; NUM_INDEX_THREADS],
    admissions: [u64; NUM_INDEX_THREADS],
    /// THE LAST FIELD, so the last dropped: a block that is dropped open
    /// may be the last to have the threads, and dropping them waits for
    /// each thread to end. A thread that reads this block's logs ends
    /// only once they are given up, which dropping `requests` and
    /// `history` above does.
    threads: Rc<IndexThreads>,
}

impl BlockIndex {
    pub fn begin(
        threads: &Rc<IndexThreads>,
        block_num: BlockNum,
        time: BlockTime,
        base: ConstRevisionPtr,
        producing: bool,
        root_service: Option<AccountNumber>,
    ) -> BlockIndex {
        BlockIndex {
            threads: threads.clone(),
            shared: Arc::new(BlockShared {
                block_num,
                time,
                producing,
                base,
                failed: FailedBits::default(),
                progress: std::array::from_fn(|_| AtomicU32::new(0)),
                engine_fails_at: threads.engine_fails_at.get(),
                storage_fails_at: threads.storage_fails_at.get(),
                store_full_at: threads.store_full_at.get(),
                begin_fails: threads.begin_fails.get(),
                root_service,
            }),
            requests: std::array::from_fn(|_| None),
            history: None,
            history_threaded: false,
            deadline: None,
            admitted: std::array::from_fn(|_| VecDeque::new()),
            backlog_ns: [0; NUM_INDEX_THREADS],
            admissions: [0; NUM_INDEX_THREADS],
        }
    }

    /// The time allowed for the requests a thread was given and has not
    /// finished. What the thread has finished is taken off first (the
    /// thread publishes how far it is), so time that was allowed and not
    /// used comes back.
    pub fn backlog_ns(&mut self, thread: usize) -> u64 {
        let done = self.shared.progress[thread].load(Ordering::Acquire);
        while self.admitted[thread]
            .front()
            .is_some_and(|(event, _)| *event < done)
        {
            let (_, allowed) = self.admitted[thread].pop_front().expect("a front");
            self.backlog_ns[thread] -= allowed;
        }
        self.backlog_ns[thread]
    }

    /// One more than the number of the last event `thread` finished.
    pub fn progress(&self, thread: usize) -> u32 {
        self.shared.progress[thread].load(Ordering::Acquire)
    }
    pub fn mark(&self) -> IndexMark {
        IndexMark {
            requests: std::array::from_fn(|i| {
                self.requests[i].as_ref().map_or(0, |s| s.writer.len())
            }),
            history: self.history.as_ref().map_or(0, |s| s.writer.len()),
            admissions: self.admissions,
        }
    }
    /// The transaction that began at `mark` is not in the block.
    pub fn rollback(&mut self, mark: &IndexMark) {
        for (stream, len) in self.requests.iter_mut().zip(mark.requests) {
            if let Some(stream) = stream {
                stream.writer.truncate(len);
            }
        }
        if let Some(stream) = &mut self.history {
            stream.writer.truncate(mark.history);
        }
        // (its requests were never the thread's: they are the last
        // admitted)
        for thread in 0..NUM_INDEX_THREADS {
            while self.admissions[thread] > mark.admissions[thread] {
                let (_, allowed) = self.admitted[thread]
                    .pop_back()
                    .expect("admitted since the mark");
                self.backlog_ns[thread] -= allowed;
                self.admissions[thread] -= 1;
            }
        }
    }

    /// One index request of the transaction being executed.
    ///
    /// `from_queue`: the node produces the block and took the transaction
    /// from its queue, so it may put it off. It does when the thread
    /// cannot be expected to finish the request before the block must be
    /// closed: the time allowed for what the thread still has to do, and
    /// for this request ([`IndexThreads::estimate_ns`]), is more than the
    /// time to the deadline less the reserve. This is the producer's own
    /// judgement, by its own clock and its own measurements; nothing of
    /// it is in the block. The thread of the services that cannot fail
    /// is limited by the number of its events instead.
    pub fn emit(&mut self, thread: usize, request: IndexRequest, from_queue: bool) -> Result<()> {
        if let (true, Some(deadline)) = (from_queue && thread != CANNOT_FAIL_THREAD, self.deadline)
        {
            let allowed = self.threads.estimate_ns(&request);
            let left = deadline
                .saturating_duration_since(Instant::now())
                .saturating_sub(self.threads.reserve.get())
                .as_nanos() as u64;
            if self.backlog_ns(thread).saturating_add(allowed) > left {
                self.threads.postponed.set(self.threads.postponed.get() + 1);
                return Err(Error::Deferred(
                    "an index thread has no time left in the block for the transaction's index requests".into(),
                ));
            }
            self.admitted[thread].push_back((request.event_num, allowed));
            self.backlog_ns[thread] += allowed;
            self.admissions[thread] += 1;
            let mut high = self.threads.backlog_high_ns.get();
            high[thread] = high[thread].max(self.backlog_ns[thread]);
            self.threads.backlog_high_ns.set(high);
        }
        let stream = self.requests[thread].get_or_insert_with(Stream::new);
        check(stream.writer.push(request), "the block's event log is full")
    }
    /// One history event of the transaction being executed.
    pub fn emit_history(&mut self, service: AccountNumber, event: &[u8]) {
        let stream = self.history.get_or_insert_with(Stream::new);
        // (a log that is full takes no more: the history index, which a
        // node keeps for itself, lacks those events)
        let _ = stream.writer.push((service, event.to_vec()));
    }

    /// The block's record of failed events, on a node that follows. A
    /// block without one says that no event failed.
    pub fn follow(&mut self, words: &[u64]) {
        self.shared.failed.load(words);
    }

    /// The transaction was applied: its events are the index threads'.
    pub fn publish(&mut self) -> Result<()> {
        let threaded = self.threads.threaded();
        for thread in 0..NUM_INDEX_THREADS {
            let Some(stream) = &mut self.requests[thread] else {
                continue;
            };
            if stream.writer.len() == stream.writer.published() {
                continue;
            }
            stream.writer.publish();
            if threaded && stream.result.is_none() {
                let (done, result) = mpsc::channel();
                self.threads.send(
                    thread,
                    Job::Requests {
                        thread,
                        shared: self.shared.clone(),
                        log: stream.reader.clone(),
                        done,
                    },
                )?;
                stream.result = Some(result);
            }
        }
        if let Some(stream) = &mut self.history {
            if stream.writer.len() != stream.writer.published() {
                stream.writer.publish();
                if threaded && stream.result.is_none() {
                    let (done, result) = mpsc::channel();
                    // (a history index that cannot be started is not the
                    // block's failure)
                    if self
                        .threads
                        .send(
                            0,
                            Job::History {
                                shared: self.shared.clone(),
                                log: stream.reader.clone(),
                                done,
                            },
                        )
                        .is_ok()
                    {
                        stream.result = Some(result);
                    }
                }
            }
        }
        Ok(())
    }

    /// The join (PB-E6, PB-I3): no more events; every thread's result.
    /// `count`: how many index requests the block made. `removes`: for
    /// each thread, whether the block has rows to remove from its table
    /// of failed events ([`has_erased`]).
    pub fn join(mut self, count: u32, removes: [bool; NUM_INDEX_THREADS]) -> Result<Joined> {
        let began = Instant::now();
        let mut results = Vec::new();
        let mut waiting = Vec::new();
        // The root service's end of the block is thread 1's work in
        // every block, with or without an event.
        let ends_block = self.shared.root_service.is_some();
        // What a thread does in a block with no event for it: the root
        // service's end of the block (thread 1), and the block's removals
        // from its table of failed events.
        let mut works = removes;
        works[CANNOT_FAIL_THREAD] |= ends_block;
        for thread in 1..NUM_INDEX_THREADS {
            if works[thread] {
                self.requests[thread].get_or_insert_with(Stream::new);
            }
        }
        for thread in 0..NUM_INDEX_THREADS {
            let Some(stream) = &mut self.requests[thread] else {
                continue;
            };
            stream.writer.close();
            match stream.result.take() {
                Some(result) => waiting.push((thread, result)),
                None if stream.writer.published() != 0 || works[thread] => {
                    match &self.threads.spawn {
                        // On this thread, now
                        Spawn::Inline(make) => {
                            results.push(self.threads.inline.borrow_mut().run_requests(
                                &**make,
                                thread,
                                &self.shared,
                                &stream.reader,
                            ))
                        }
                        // (the thread had no event of the block: it is
                        // given the block now, for its end)
                        Spawn::Threads(_) if stream.writer.published() == 0 => {
                            let (done, result) = mpsc::channel();
                            self.threads.send(
                                thread,
                                Job::Requests {
                                    thread,
                                    shared: self.shared.clone(),
                                    log: stream.reader.clone(),
                                    done,
                                },
                            )?;
                            waiting.push((thread, result));
                        }
                        Spawn::Threads(_) => {
                            return Err(Error::msg("an index thread was never given its block"))
                        }
                    }
                }
                None => {}
            }
        }
        if let Some(stream) = &mut self.history {
            stream.writer.close();
            if let Some(result) = stream.result.take() {
                waiting.push((0, result));
            }
        }
        let had_work = !waiting.is_empty() || !results.is_empty();
        for (thread, result) in waiting {
            results.push(result.recv().map_err(|_| {
                thread_failure(thread, Error::msg("the thread ended without its result"))
            })?);
        }
        let waited = began.elapsed();

        let mut joined = Joined {
            revisions: std::array::from_fn(|_| None),
            root: None,
            record: None,
            logs: Vec::new(),
            waited,
        };
        let mut stats = self.threads.stats.get();
        stats.blocks += 1;
        stats.blocks_with_work += u64::from(had_work);
        stats.join_ns += waited.as_nanos() as u64;
        stats.join_max_ns = stats.join_max_ns.max(waited.as_nanos() as u64);
        let history = self.history.is_some();
        // What each index service did in this block, for the log
        let mut active: BTreeMap<AccountNumber, ServiceStats> = BTreeMap::new();
        for result in results {
            stats.busy_ns += result.busy.as_nanos() as u64;
            stats.parts.add(&result.parts);
            for sample in &result.samples {
                let trial = self.threads.estimates.get(sample.key);
                let mut reputation = self.threads.reputation.borrow_mut();
                reputation
                    .entry(sample.service)
                    .or_default()
                    .add(sample, trial);
                active.entry(sample.service).or_default().add(sample, trial);
            }
            stats.gas_used = stats.gas_used.saturating_add(result.gas_used);
            stats.max_queued = stats.max_queued.max(result.queued);
            stats.max_queued_events = stats.max_queued_events.max(result.queued_events);
            stats.transaction_ns += result.transaction.as_nanos() as u64;
            if self.shared.root_service.is_some()
                && result.thread == CANNOT_FAIL_THREAD
                && !(history && result.thread == 0)
            {
                stats.end_blocks += 1;
                stats.end_block_ns += result.end_block.as_nanos() as u64;
            }
            if !(history && result.thread == 0) {
                stats.instances += u64::from(result.instances);
            }
            stats.failed += u64::from(result.failed);
            if history && result.thread == 0 {
                stats.history_events += u64::from(result.events);
            } else {
                stats.requests += u64::from(result.events);
            }
            if let Some(failure) = result.node_failure {
                self.threads.stats.set(stats);
                self.threads.publish_perf();
                return Err(failure);
            }
            if let Some(invalid) = result.invalid {
                self.threads.stats.set(stats);
                self.threads.publish_perf();
                return Err(Error::msg(invalid));
            }
            if result.thread == CANNOT_FAIL_THREAD && !(history && result.thread == 0) {
                joined.root = result.root;
            }
            joined.revisions[result.thread] = result.revision;
            joined.logs.extend(result.log);
        }
        self.threads.stats.set(stats);
        self.threads.publish_perf();
        for (service, block) in &active {
            let all = self
                .threads
                .reputation
                .borrow()
                .get(service)
                .copied()
                .unwrap_or_default();
            let ratio = all
                .gas_ratio()
                .map_or("no trial run".to_string(), |(mean, deviation)| {
                    format!(
                        "gas against the trial run {mean:.2} (deviation {deviation:.2}, {} events)",
                        all.compared
                    )
                });
            log::info!(target: "psinode",
                "Block {}: index service {service}: {} events ({} failed), {} gas, {} us; so far {:.3} ns a gas, {:.1} us an event (deviation {:.1} us), {ratio}",
                self.shared.block_num, block.events, block.failed, block.gas_used, block.ns / 1000,
                all.ns_per_gas().unwrap_or(0.0), all.mean_ns() / 1e3, all.deviation_ns() / 1e3);
        }
        // On a chain with a root service the header always has a root:
        // zero when the service reported none in the block.
        joined.root = self
            .shared
            .root_service
            .map(|_| joined.root.unwrap_or([0u8; 32].into()));
        if count != 0 && self.shared.producing {
            // Every thread's mark is at the block's last event: the bits
            // are final.
            joined.record = pack_record(count, &self.shared.failed);
        }
        Ok(joined)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reader_sees_only_what_is_published() {
        let (mut writer, reader) = event_log::<Vec<u8>>();
        assert_eq!(reader.poll(0), None);
        assert!(writer.push(vec![1]));
        assert!(writer.push(vec![2]));
        assert_eq!(reader.poll(0), None);
        assert!(reader.get(0).is_none());
        // A transaction that failed: taken back, never seen.
        writer.truncate(1);
        writer.publish();
        assert_eq!(reader.poll(0), Some(Wait::Ready));
        assert_eq!(reader.get(0), Some(&vec![1]));
        assert_eq!(reader.poll(1), None);
        assert!(writer.push(vec![3]));
        writer.publish();
        assert_eq!(reader.get(1), Some(&vec![3]));
        writer.close();
        assert_eq!(reader.wait(1), Wait::Ready);
        assert_eq!(reader.wait(2), Wait::Closed);
    }

    #[test]
    fn a_log_that_is_dropped_before_it_is_closed_is_abandoned() {
        let (mut writer, reader) = event_log::<Vec<u8>>();
        writer.push(vec![1]);
        writer.publish();
        writer.push(vec![2]);
        drop(writer);
        assert_eq!(reader.wait(0), Wait::Abandoned);
    }

    #[test]
    fn a_thread_follows_the_mark_across_segments() {
        let (mut writer, reader) = event_log::<u64>();
        let total = 3 * SEGMENT as u64 + 17;
        let follower = std::thread::spawn(move || {
            let mut sum = 0u64;
            let mut next = 0;
            while reader.wait(next) == Wait::Ready {
                assert_eq!(*reader.get(next).unwrap(), next as u64);
                sum += next as u64;
                next += 1;
            }
            (next as u64, sum)
        });
        for i in 0..total {
            assert!(writer.push(i));
            if i % 7 == 0 {
                writer.publish();
            }
        }
        writer.publish();
        writer.close();
        assert_eq!(follower.join().unwrap(), (total, total * (total - 1) / 2));
    }

    fn bits(set: &[u32]) -> FailedBits {
        let bits = FailedBits::default();
        for event in set {
            bits.set(*event);
        }
        bits
    }

    /// The sizes of a record: its first byte, the two of the count, the
    /// packed bits.
    #[test]
    fn the_record_has_these_sizes() {
        let size =
            |count: u32, set: &[u32]| pack_record(count, &bits(set)).map(|record| record.len());
        // No failure: no record
        assert_eq!(size(800, &[]), None);
        assert_eq!(size(65_535, &[]), None);
        // One isolated failure: the word with the bit (2 bytes) and the
        // run it splits (2 bytes each side)
        assert_eq!(size(800, &[400]), Some(3 + 2 + 4));
        assert_eq!(size(500, &[250]), Some(9));
        assert_eq!(size(65_535, &[40_000]), Some(15));
        // Up to 8 failures in one byte cost the same
        assert_eq!(size(800, &[400, 401, 402, 407]), Some(3 + 2 + 4));
        // All but one failed: the bits say which were indexed, and cost
        // what one failure costs
        let all_but = |count: u32, one: u32| (0..count).filter(|n| *n != one).collect::<Vec<u32>>();
        assert_eq!(size(500, &all_but(500, 250)), Some(9));
        assert_eq!(size(65_535, &all_but(65_535, 40_000)), Some(15));
        // All failed
        assert_eq!(
            pack_record(500, &bits(&all_but(500, 500))).unwrap(),
            [1, 0xf4, 0x01, 0, 7]
        );
        // Every other event: about 8.2 KB, the most a record can be
        let every_other: Vec<u32> = (0..65_535).step_by(2).collect();
        let worst = size(65_535, &every_other).unwrap();
        assert!((8192..8192 + 64).contains(&worst), "{worst}");
    }

    #[test]
    fn a_record_expands_to_what_was_packed() {
        for (count, set) in [
            (1u32, vec![0]),
            (2, vec![0]),
            (2, vec![1]),
            (2, vec![0, 1]),
            (128, (0..64).collect()),
            (128, (0..65).collect()),
            (64, vec![63]),
            (65, vec![0, 64]),
            (800, vec![1, 2, 3, 500, 799]),
            (65_535, vec![0, 65_534]),
            (65_535, (0..65_535).collect()),
            (1000, (0..1000).step_by(3).collect()),
        ] {
            let failed = bits(&set);
            let record = pack_record(count, &failed).unwrap();
            assert_eq!(
                record[0] == RECORD_BITS_ARE_INDEXED,
                2 * set.len() > count as usize,
                "{count}"
            );
            let (got, words) = unpack_record(&record).unwrap();
            assert_eq!(got, count);
            let expanded = FailedBits::default();
            expanded.load(&words);
            for event in 0..count {
                assert_eq!(
                    expanded.test(event),
                    set.contains(&event),
                    "{count} {event}"
                );
            }
        }
    }

    #[test]
    fn a_record_in_any_other_form_is_refused() {
        // Nothing, no count, a count of zero, a first byte that means
        // nothing
        assert!(unpack_record(&[]).is_err());
        assert!(unpack_record(&[0, 3]).is_err());
        assert!(unpack_record(&[0, 0, 0, 0, 0]).is_err());
        assert!(unpack_record(&[2, 3, 0, 0x01, 0b0100]).is_err());
        // 3 events, event 2 failed
        assert!(unpack_record(&[0, 3, 0, 0x01, 0b0100]).is_ok());
        // A bit past the count (bit 3)
        assert!(unpack_record(&[0, 3, 0, 0x01, 0b1000]).is_err());
        // No event failed: such a block has no record
        assert!(unpack_record(&[0, 3, 0, 0, 0]).is_err());
        assert!(unpack_record(&[1, 3, 0, 0x01, 0b0111]).is_err());
        // The other meaning than the one with fewer bits: 2 of 3 failed
        // is written as the one that was indexed
        assert!(unpack_record(&[0, 3, 0, 0x01, 0b0110]).is_err());
        assert_eq!(
            unpack_record(&[1, 3, 0, 0x01, 0b0001]).unwrap(),
            (3, vec![0b0110])
        );
        assert!(unpack_record(&[1, 3, 0, 0x01, 0b0110]).is_err());
        // As many failed as not: a set bit is a failed event
        assert!(unpack_record(&[0, 2, 0, 0x01, 0b01]).is_ok());
        assert!(unpack_record(&[1, 2, 0, 0x01, 0b10]).is_err());
        // 800 events, event 0 failed: the word, then `00 0b`. A zero run
        // cut in two is not the one form.
        assert!(unpack_record(&[0, 0x20, 0x03, 0x01, 1, 0x00, 11]).is_ok());
        assert!(unpack_record(&[0, 0x20, 0x03, 0x01, 1, 0x00, 5, 0x00, 5]).is_err());
        // Too few words, too many, bytes left over
        assert!(unpack_record(&[0, 0x20, 0x03, 0x01, 1, 0x00, 10]).is_err());
        assert!(unpack_record(&[0, 0x20, 0x03, 0x01, 1, 0x00, 12]).is_err());
        assert!(unpack_record(&[0, 0x20, 0x03, 0x01, 1, 0x00, 11, 0x00]).is_err());
        // A full word followed by a full word must be counted with it
        // (256 events, the first 128 failed)
        let full = |more: u8| [0xff].into_iter().chain([0xff; 8]).chain([more]);
        let two_full: Vec<u8> = [0u8, 0, 1]
            .into_iter()
            .chain(full(1))
            .chain([0xff; 8])
            .chain([0, 1])
            .collect();
        assert!(unpack_record(&two_full).is_ok());
        let split: Vec<u8> = [0u8, 0, 1]
            .into_iter()
            .chain(full(0))
            .chain(full(0))
            .chain([0, 1])
            .collect();
        assert!(unpack_record(&split).is_err());
    }
}
