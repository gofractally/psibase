//! What the node thread publishes for the health sampler
//! (gofractally/psibase#2396).
//!
//! The rule for every figure of the health record: the thread that produces
//! it writes it to a block of its own, 128 bytes aligned, that no other
//! thread writes, with a plain load and store (it is the only writer, so
//! nothing is lost and no `lock`-prefixed instruction runs); the sampler
//! reads the blocks with relaxed loads once a second, sums them, and takes
//! "in this second" as the difference from its previous sum. Nothing on the
//! path of a block or of a request takes a lock or writes a line another
//! thread writes.
//!
//! [`NodeCounters`] is the node thread's block: the chain's figures (the
//! node thread applies and produces the blocks) and the two gauges that
//! only it knows (peers, WebSockets of the socket set). The HTTP threads
//! have theirs in `psinode_http::threads::ThreadStats`.
//!
//! # The worst block of a second
//!
//! The longest block of "this second" is not a total, so it cannot be a
//! difference. The sampler owns a line of its own with a window number that
//! it raises once a second; the node thread reads it for each block (a
//! line it never writes, changed once a second) and keeps "the worst and
//! the largest block of window `w`" in its own block. The sampler raises
//! the number and then takes what the node thread kept for the window that
//! just ended. A block whose figures are being stored during that instant
//! (a few nanoseconds once a second) can be missed or counted for the next
//! second: the totals (blocks, transactions) are exact, the worst and the
//! largest are a sample.

use std::sync::atomic::Ordering::Relaxed;
use std::sync::atomic::{AtomicU32, AtomicU64};

/// The node thread's block. Written by the node thread only.
#[repr(align(128))]
#[derive(Default)]
pub struct NodeSlot {
    blocks_applied: AtomicU64,
    transactions_applied: AtomicU64,
    /// The window the next three belong to.
    window: AtomicU64,
    worst_us: AtomicU32,
    worst_number: AtomicU32,
    largest_bytes: AtomicU32,
    head_block: AtomicU32,
    head_block_time: AtomicU32,
    irreversible_block: AtomicU32,
    /// 1 once the chain has a head block.
    has_chain: AtomicU32,
    peers: AtomicU32,
    websockets: AtomicU32,
    /// For the activity line of the log (gofractally/psibase#2401):
    /// transactions that failed, and the slowest block of the activity
    /// window `activity_window`.
    transactions_failed: AtomicU64,
    activity_window: AtomicU64,
    slowest_us: AtomicU32,
    slowest_number: AtomicU32,
}

/// The sampler's line: the window number. Written by the sampler only.
#[repr(align(128))]
#[derive(Default)]
struct SamplerSlot {
    window: AtomicU64,
}

/// The activity line's own line: its window number. Written by the one
/// thread that writes the activity line ([`super::activity`]), once an
/// interval.
#[repr(align(128))]
struct ActivitySlot {
    window: AtomicU64,
}

pub struct NodeCounters {
    slot: NodeSlot,
    sampler: SamplerSlot,
    activity: ActivitySlot,
}

impl Default for NodeCounters {
    fn default() -> NodeCounters {
        NodeCounters::new()
    }
}

/// What the activity line takes of [`NodeCounters`]: totals since the
/// process started, and the slowest block of the window that just ended
/// (0, 0: no block in it).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct NodeActivity {
    pub blocks: u64,
    pub transactions: u64,
    pub transactions_failed: u64,
    pub slowest_block_us: u32,
    pub slowest_block_number: u32,
}

/// What the sampler reads of [`NodeCounters`]: totals since the process
/// started, gauges, and the worst and the largest block of the window that
/// just ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct NodeTotals {
    pub has_chain: bool,
    pub head_block: u32,
    pub head_block_time: u32,
    pub irreversible_block: u32,
    pub blocks_applied: u64,
    pub transactions_applied: u64,
    pub worst_block_us: u32,
    pub worst_block_number: u32,
    pub largest_block_bytes: u32,
    pub peers: u32,
    pub websockets: u32,
}

/// `to = value` unless it is that already: a gauge that does not change
/// leaves its line clean.
#[inline]
fn set(to: &AtomicU32, value: u32) {
    if to.load(Relaxed) != value {
        to.store(value, Relaxed);
    }
}

impl NodeCounters {
    pub const fn new() -> NodeCounters {
        NodeCounters {
            slot: NodeSlot {
                blocks_applied: AtomicU64::new(0),
                transactions_applied: AtomicU64::new(0),
                window: AtomicU64::new(0),
                worst_us: AtomicU32::new(0),
                worst_number: AtomicU32::new(0),
                largest_bytes: AtomicU32::new(0),
                head_block: AtomicU32::new(0),
                head_block_time: AtomicU32::new(0),
                irreversible_block: AtomicU32::new(0),
                has_chain: AtomicU32::new(0),
                peers: AtomicU32::new(0),
                websockets: AtomicU32::new(0),
                transactions_failed: AtomicU64::new(0),
                activity_window: AtomicU64::new(0),
                slowest_us: AtomicU32::new(0),
                slowest_number: AtomicU32::new(0),
            },
            sampler: SamplerSlot {
                window: AtomicU64::new(0),
            },
            // (1: the node thread's block starts at window 0, so its first
            // block opens the window)
            activity: ActivitySlot {
                window: AtomicU64::new(1),
            },
        }
    }

    /// The node thread applied (validated or produced) block `number`: it
    /// took `micros` and is `bytes` long, with `transactions` transactions.
    /// No lock, no allocation, no write to a line another thread writes.
    #[inline]
    pub fn block_applied(&self, number: u32, micros: u64, bytes: u64, transactions: u64) {
        let s = &self.slot;
        s.blocks_applied
            .store(s.blocks_applied.load(Relaxed).wrapping_add(1), Relaxed);
        s.transactions_applied.store(
            s.transactions_applied
                .load(Relaxed)
                .wrapping_add(transactions),
            Relaxed,
        );
        let micros = micros.min(u32::MAX as u64) as u32;
        let bytes = bytes.min(u32::MAX as u64) as u32;
        // The slowest block of the activity window, kept as the worst
        // block of the second is below.
        let activity_window = self.activity.window.load(Relaxed);
        if s.activity_window.load(Relaxed) != activity_window {
            s.slowest_us.store(micros, Relaxed);
            s.slowest_number.store(number, Relaxed);
            s.activity_window.store(activity_window, Relaxed);
        } else if micros > s.slowest_us.load(Relaxed) || s.slowest_number.load(Relaxed) == 0 {
            s.slowest_us.store(micros, Relaxed);
            s.slowest_number.store(number, Relaxed);
        }
        let window = self.sampler.window.load(Relaxed);
        if s.window.load(Relaxed) != window {
            // the first block of a new window
            s.worst_us.store(micros, Relaxed);
            s.worst_number.store(number, Relaxed);
            s.largest_bytes.store(bytes, Relaxed);
            s.window.store(window, Relaxed);
        } else {
            if micros > s.worst_us.load(Relaxed) || s.worst_number.load(Relaxed) == 0 {
                s.worst_us.store(micros, Relaxed);
                s.worst_number.store(number, Relaxed);
            }
            if bytes > s.largest_bytes.load(Relaxed) {
                s.largest_bytes.store(bytes, Relaxed);
            }
        }
    }

    /// A transaction failed on the node thread.
    #[inline]
    pub fn transaction_failed(&self) {
        let s = &self.slot;
        s.transactions_failed
            .store(s.transactions_failed.load(Relaxed).wrapping_add(1), Relaxed);
    }

    /// The head, as the node thread sees it after a turn of its loop.
    /// `head_block_time`: unix seconds. `has_chain`: the chain has a head
    /// block.
    #[inline]
    pub fn set_head(
        &self,
        has_chain: bool,
        head_block: u32,
        head_block_time: u32,
        irreversible_block: u32,
    ) {
        set(&self.slot.has_chain, has_chain as u32);
        set(&self.slot.head_block, head_block);
        set(&self.slot.head_block_time, head_block_time);
        set(&self.slot.irreversible_block, irreversible_block);
    }
    /// Connected peers.
    #[inline]
    pub fn set_peers(&self, peers: usize) {
        set(&self.slot.peers, peers.min(u32::MAX as usize) as u32);
    }
    /// WebSockets of the node's socket set (peer connections included).
    #[inline]
    pub fn set_websockets(&self, websockets: usize) {
        set(
            &self.slot.websockets,
            websockets.min(u32::MAX as usize) as u32,
        );
    }

    /// The sampler's read: ends the window and takes its worst and largest
    /// block. One caller (the sampler thread), once a second.
    pub fn sample(&self) -> NodeTotals {
        let s = &self.slot;
        let ended = self.sampler.window.load(Relaxed);
        self.sampler.window.store(ended.wrapping_add(1), Relaxed);
        let in_window = s.window.load(Relaxed) == ended && ended != 0;
        // (window 0 is "before the first sample": blocks applied then are
        // in the totals; none of them is this second's worst)
        NodeTotals {
            has_chain: s.has_chain.load(Relaxed) != 0,
            head_block: s.head_block.load(Relaxed),
            head_block_time: s.head_block_time.load(Relaxed),
            irreversible_block: s.irreversible_block.load(Relaxed),
            blocks_applied: s.blocks_applied.load(Relaxed),
            transactions_applied: s.transactions_applied.load(Relaxed),
            worst_block_us: if in_window {
                s.worst_us.load(Relaxed)
            } else {
                0
            },
            worst_block_number: if in_window {
                s.worst_number.load(Relaxed)
            } else {
                0
            },
            largest_block_bytes: if in_window {
                s.largest_bytes.load(Relaxed)
            } else {
                0
            },
            peers: s.peers.load(Relaxed),
            websockets: s.websockets.load(Relaxed),
        }
    }

    /// The activity line's read (gofractally/psibase#2401): the totals,
    /// and the slowest block since the previous call. Ends the activity
    /// window; does not touch the sampler's. One caller (the thread that
    /// writes the activity line), once an interval.
    pub fn activity(&self) -> NodeActivity {
        let s = &self.slot;
        let ended = self.activity.window.load(Relaxed);
        self.activity.window.store(ended.wrapping_add(1), Relaxed);
        let in_window = s.activity_window.load(Relaxed) == ended;
        NodeActivity {
            blocks: s.blocks_applied.load(Relaxed),
            transactions: s.transactions_applied.load(Relaxed),
            transactions_failed: s.transactions_failed.load(Relaxed),
            slowest_block_us: if in_window {
                s.slowest_us.load(Relaxed)
            } else {
                0
            },
            slowest_block_number: if in_window {
                s.slowest_number.load(Relaxed)
            } else {
                0
            },
        }
    }

    /// Where the node thread's block and the sampler's line lie (for the
    /// test that they share no cache line).
    pub fn addresses(&self) -> (usize, usize) {
        (
            &self.slot as *const NodeSlot as usize,
            &self.sampler as *const SamplerSlot as usize,
        )
    }
    /// Where the activity line's window lies (for the same test).
    pub fn activity_address(&self) -> usize {
        &self.activity as *const ActivitySlot as usize
    }
}

/// A kind of callback of a notify row (`BlockContext::notify`), as the
/// log names it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CallbackKind {
    OnTransaction,
    OnBlock,
    Other,
}

impl CallbackKind {
    /// The name in the log line and in `/native/admin/perf`.
    pub const fn name(self) -> &'static str {
        match self {
            CallbackKind::OnTransaction => "onTransaction",
            CallbackKind::OnBlock => "onBlock",
            CallbackKind::Other => "callback",
        }
    }
}

/// Callbacks that failed since the process started, by kind: the count of
/// the "<kind> failed: ..." lines of the log. Nothing else sees a
/// callback's failure (the block goes on), so the totals are shown on
/// `/native/admin/perf`. Not part of [`NodeSlot`]: a callback runs on
/// whichever thread executes the block or the trial run, and a failure is
/// rare, so these are added to atomically.
#[derive(Default)]
pub struct CallbackFailures {
    on_transaction: AtomicU64,
    on_block: AtomicU64,
    other: AtomicU64,
}

/// What is read of [`CallbackFailures`].
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct CallbackFailureTotals {
    pub on_transaction: u64,
    pub on_block: u64,
    pub other: u64,
}

impl CallbackFailures {
    pub const fn new() -> CallbackFailures {
        CallbackFailures {
            on_transaction: AtomicU64::new(0),
            on_block: AtomicU64::new(0),
            other: AtomicU64::new(0),
        }
    }

    /// A callback of this kind failed.
    pub fn failed(&self, kind: CallbackKind) {
        let counter = match kind {
            CallbackKind::OnTransaction => &self.on_transaction,
            CallbackKind::OnBlock => &self.on_block,
            CallbackKind::Other => &self.other,
        };
        counter.fetch_add(1, Relaxed);
    }

    pub fn totals(&self) -> CallbackFailureTotals {
        CallbackFailureTotals {
            on_transaction: self.on_transaction.load(Relaxed),
            on_block: self.on_block.load(Relaxed),
            other: self.other.load(Relaxed),
        }
    }
}

static CALLBACK_FAILURES: CallbackFailures = CallbackFailures::new();

/// The process's counts of failed callbacks.
pub fn callback_failures() -> &'static CallbackFailures {
    &CALLBACK_FAILURES
}

static NODE: NodeCounters = NodeCounters::new();

/// The process's node-thread counters. A process runs one node.
pub fn node() -> &'static NodeCounters {
    &NODE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_callback_is_counted_under_its_kind() {
        let c = CallbackFailures::new();
        assert_eq!(c.totals(), CallbackFailureTotals::default());
        c.failed(CallbackKind::OnTransaction);
        c.failed(CallbackKind::OnTransaction);
        c.failed(CallbackKind::OnBlock);
        c.failed(CallbackKind::Other);
        c.failed(CallbackKind::Other);
        c.failed(CallbackKind::Other);
        assert_eq!(
            c.totals(),
            CallbackFailureTotals {
                on_transaction: 2,
                on_block: 1,
                other: 3
            }
        );
        assert_eq!(
            [
                CallbackKind::OnTransaction,
                CallbackKind::OnBlock,
                CallbackKind::Other
            ]
            .map(CallbackKind::name),
            ["onTransaction", "onBlock", "callback"]
        );
    }

    #[test]
    fn the_two_writers_share_no_line() {
        let counters = NodeCounters::new();
        let (slot, sampler) = counters.addresses();
        assert!(slot.abs_diff(sampler) >= 128);
        assert_eq!(slot % 128, 0);
        assert_eq!(sampler % 128, 0);
        assert_eq!(
            std::mem::size_of::<NodeSlot>(),
            128,
            "the node thread's figures fit one block"
        );
        let activity = counters.activity_address();
        assert_eq!(activity % 128, 0);
        assert!(activity.abs_diff(slot) >= 128);
        assert!(activity.abs_diff(sampler) >= 128);
    }

    #[test]
    fn the_slowest_block_belongs_to_its_activity_interval() {
        let c = NodeCounters::new();
        assert_eq!(c.activity(), NodeActivity::default());
        // blocks before the first read of an interval are that interval's
        c.block_applied(6, 300, 4000, 1);
        c.block_applied(7, 700, 200, 0);
        c.block_applied(8, 100, 300, 5);
        c.transaction_failed();
        c.transaction_failed();
        // (the sampler's window is its own: its read changes nothing here)
        c.sample();
        c.sample();
        assert_eq!(
            c.activity(),
            NodeActivity {
                blocks: 3,
                transactions: 6,
                transactions_failed: 2,
                slowest_block_us: 700,
                slowest_block_number: 7
            }
        );
        // an interval without a block
        assert_eq!(
            c.activity(),
            NodeActivity {
                blocks: 3,
                transactions: 6,
                transactions_failed: 2,
                slowest_block_us: 0,
                slowest_block_number: 0
            }
        );
        // the next interval has its own slowest block; and the sampler's
        // worst block of the second is not disturbed by this read
        c.block_applied(9, 50, 100, 1);
        let a = c.activity();
        assert_eq!(
            (a.blocks, a.slowest_block_us, a.slowest_block_number),
            (4, 50, 9)
        );
        assert_eq!(c.sample().worst_block_us, 50);
    }

    #[test]
    fn totals_are_exact_and_the_worst_block_belongs_to_its_window() {
        let c = NodeCounters::new();
        // before the first sample: counted, but no window's worst
        c.block_applied(5, 900, 100, 2);
        let t = c.sample();
        assert_eq!((t.blocks_applied, t.transactions_applied), (1, 2));
        assert_eq!(
            (
                t.worst_block_us,
                t.worst_block_number,
                t.largest_block_bytes
            ),
            (0, 0, 0)
        );
        // a window with three blocks
        c.block_applied(6, 300, 4000, 1);
        c.block_applied(7, 700, 200, 0);
        c.block_applied(8, 100, 300, 5);
        c.set_head(true, 8, 1_800_000_000, 6);
        c.set_peers(3);
        c.set_websockets(2);
        let t = c.sample();
        assert_eq!(
            t,
            NodeTotals {
                has_chain: true,
                head_block: 8,
                head_block_time: 1_800_000_000,
                irreversible_block: 6,
                blocks_applied: 4,
                transactions_applied: 8,
                worst_block_us: 700,
                worst_block_number: 7,
                largest_block_bytes: 4000,
                peers: 3,
                websockets: 2,
            }
        );
        // a window without a block
        let t = c.sample();
        assert_eq!(
            (
                t.blocks_applied,
                t.worst_block_us,
                t.worst_block_number,
                t.largest_block_bytes
            ),
            (4, 0, 0, 0)
        );
        // sizes and times past 32 bits saturate
        c.block_applied(9, u64::MAX, u64::MAX, 0);
        let t = c.sample();
        assert_eq!(
            (
                t.worst_block_us,
                t.worst_block_number,
                t.largest_block_bytes
            ),
            (u32::MAX, 9, u32::MAX)
        );
    }

    #[test]
    fn a_sampler_reading_while_the_node_thread_writes_sees_every_block_in_the_totals() {
        let c = std::sync::Arc::new(NodeCounters::new());
        let writer = {
            let c = c.clone();
            std::thread::spawn(move || {
                for n in 1..=200_000u32 {
                    c.block_applied(n, (n % 1000) as u64, 100, 3);
                }
            })
        };
        let mut last = 0;
        while !writer.is_finished() {
            let t = c.sample();
            assert!(t.blocks_applied >= last, "a total never goes back");
            assert!(t.worst_block_us < 1000);
            last = t.blocks_applied;
        }
        writer.join().unwrap();
        let t = c.sample();
        assert_eq!(
            (t.blocks_applied, t.transactions_applied),
            (200_000, 600_000)
        );
    }
}
