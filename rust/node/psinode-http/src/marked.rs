//! The hand-off of marked UI events to the node-local service `x-notify`
//! (gofractally/psibase#2856): the end of the way that starts in
//! `psinode_native::ui_events` ("The outbox").
//!
//! A UI event that carries the notify mark is kept by the hub's dispatch
//! thread until its block is irreversible. Then the block's marked events
//! leave through the outlet this module gives the hub ([`Handoff`]): one
//! job for the node's thread, which calls `x-notify::marked(block)` in
//! `rpc` mode, as it calls the timer's callback. Never on the thread that
//! executes blocks, which waits for none of this.
//!
//! # On and off
//!
//! Off is how a node starts, and stays unless the `MarkedOutletRow`
//! (`nativeSubjective`, table 29) says on. Only the code of the local
//! service `x-notify` may write or remove that row
//! (`native_functions.rs`, `check_marked_outlet_writer`). The node reads it
//! when it starts to serve and whenever it is written
//! ([`Node::apply_marked_outlet`]). Off: the hub keeps no marked event
//! aside, the thread that executes blocks does not say where its commit
//! point is, and nothing is called. A node without `x-notify`, or with
//! nobody registered there, does no work for this.
//!
//! # Bounds
//!
//! At most [`MAX_BLOCKS_WAITING`] blocks' marked events wait for the node's
//! thread. One more is not taken: the outbox drops it and counts it
//! (`Counters::marked_dropped`). A call that fails is counted and not
//! repeated; a failure does not turn the hand-off off (only the row does).
//!
//! # Counters
//!
//! Each is written by one thread: [`Posted`] by the dispatch thread,
//! [`Called`] by the node's thread. What waits is the difference of two of
//! them. A reader sums nothing and stops nobody ([`MarkedStats`]).

use crate::node::{Executor, Level, Node};
use psibase::{AccountNumber, Action, MarkedBlock, MarkedOutletRow, MethodNumber};
use psinode_native::native_functions::NOTIFY_SERVICE;
use psinode_native::ui_events::{MarkedOutlet, UiEventHub};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// How many blocks' marked events may wait for the node's thread (named
/// with the hand-off's other bounds, `ui_events::marked_bounds`).
pub const MAX_BLOCKS_WAITING: u64 = psinode_native::ui_events::marked_bounds::CALLS_WAITING;

/// The action of `x-notify` that is handed a block's marked events.
pub const MARKED_METHOD: &str = "marked";

/// What the dispatch thread's end did. Written by the dispatch thread
/// only.
#[derive(Debug, Default)]
#[repr(align(128))]
pub struct Posted {
    /// Blocks given to the node's thread
    pub blocks: AtomicU64,
}

/// What the node's thread did. Written by the node's thread only.
#[derive(Debug, Default)]
#[repr(align(128))]
pub struct Called {
    /// Blocks `x-notify::marked` was called with (whether or not the call
    /// succeeded)
    pub blocks: AtomicU64,
    /// The marked events of the calls that succeeded
    pub events: AtomicU64,
    /// Calls that failed
    pub failed: AtomicU64,
}

fn bump(counter: &AtomicU64, by: u64) {
    // One writer per counter: a load and a store, no locked instruction.
    counter.store(
        counter.load(Ordering::Relaxed).wrapping_add(by),
        Ordering::Relaxed,
    );
}

/// The outlet the hub is given: a block's marked events become one job
/// for the node's thread.
pub struct Handoff {
    executor: Arc<dyn Executor>,
    pub posted: Posted,
    pub called: Called,
}

impl Handoff {
    pub fn new(executor: Arc<dyn Executor>) -> Arc<Handoff> {
        Arc::new(Handoff {
            executor,
            posted: Posted::default(),
            called: Called::default(),
        })
    }

    /// Blocks given to the node's thread that it has not called
    /// `x-notify` with yet
    pub fn waiting(&self) -> u64 {
        self.posted
            .blocks
            .load(Ordering::Relaxed)
            .wrapping_sub(self.called.blocks.load(Ordering::Relaxed))
    }
}

impl MarkedOutlet for Handoff {
    fn marked(&self, block: MarkedBlock) -> bool {
        if self.waiting() >= MAX_BLOCKS_WAITING {
            return false;
        }
        // Counted before it is posted: the job may have run before `post`
        // returns.
        bump(&self.posted.blocks, 1);
        let posted = self
            .executor
            .post(Box::new(move |node| node.call_marked(block)));
        if !posted {
            // The node has stopped; nothing will run it.
            self.posted.blocks.store(
                self.posted.blocks.load(Ordering::Relaxed).wrapping_sub(1),
                Ordering::Relaxed,
            );
        }
        posted
    }
}

impl Node {
    /// The node serves from now on: the hand-off of marked events has
    /// somewhere to go (`executor`: the way onto this thread), and the row
    /// that turns it on is read. Without a hub (`ui-events = off`) there
    /// is nothing to hand over.
    pub fn attach_marked_outlet(&self, executor: Arc<dyn Executor>) {
        if self.thread || self.system.ui_events.borrow().is_none() {
            return;
        }
        *self.marked.borrow_mut() = Some(Handoff::new(executor));
        self.apply_marked_outlet();
    }

    /// The hand-off's counters, once the node serves.
    pub fn marked_handoff(&self) -> Option<Arc<Handoff>> {
        self.marked.borrow().clone()
    }

    /// Whether the `MarkedOutletRow` says on, as the node-local database
    /// has it now.
    fn marked_outlet_row(&self) -> bool {
        self.system
            .shared_database
            .kv_get_subjective(
                &self.writer,
                MarkedOutletRow::DB,
                &psio::to_key(&psibase::marked_outlet_key()),
            )
            .ok()
            .flatten()
            .and_then(|row| psio::from_pssz::<MarkedOutletRow>(&row).ok())
            .is_some_and(|row| row.on)
    }

    /// Reads the row that turns the hand-off on and off, and tells the hub
    /// if that is not how it is. At the start, and whenever the row is
    /// written or removed (the `marked_outlet` callback of the database).
    pub(crate) fn apply_marked_outlet(&self) {
        let Some(hub) = self.system.ui_events.borrow().clone() else {
            return;
        };
        let Some(handoff) = self.marked.borrow().clone() else {
            // (not serving yet: `attach_marked_outlet` reads the row)
            return;
        };
        let on = self.marked_outlet_row();
        if on == hub.marked_outlet_on() {
            return;
        }
        hub.set_marked_outlet(on.then(|| handoff as Arc<dyn MarkedOutlet>));
        self.log(
            Level::Info,
            match on {
                true => "Marked events of irreversible blocks are handed to x-notify",
                false => "Marked events are no longer handed to x-notify",
            },
        );
    }

    /// A job of this thread: the marked events of one irreversible block
    /// are given to `x-notify`. A failure is counted and logged (the
    /// first, and then every time the count doubles); the block is not
    /// tried again.
    pub(crate) fn call_marked(&self, block: MarkedBlock) {
        let events = block.events.len() as u64;
        let number = block.block;
        let action = Action {
            sender: AccountNumber::default(),
            service: NOTIFY_SERVICE,
            method: MethodNumber::from(MARKED_METHOD),
            rawData: psio::to_pssz(&(block,)).into(),
        };
        let (_, result) = psinode_native::run_queue::call_local(&self.system, &self.writer, action);
        self.drain_local();
        let handoff = self.marked.borrow().clone();
        let Some(handoff) = handoff else {
            return;
        };
        bump(&handoff.called.blocks, 1);
        match result {
            Ok(()) => bump(&handoff.called.events, events),
            Err(e) => {
                bump(&handoff.called.failed, 1);
                let failed = handoff.called.failed.load(Ordering::Relaxed);
                if failed.is_power_of_two() {
                    self.log(
                        Level::Warning,
                        &format!(
                            "x-notify::{MARKED_METHOD} failed for the marked events of block {number} ({failed} such calls failed so far): {e}"
                        ),
                    );
                }
            }
        }
    }
}

/// What became of the marked events since the node started, for whoever
/// measures (`/native/admin/perf`, the member `marked`). Not in the C++:
/// that node has no outlet (gofractally/psibase#2857). Relaxed loads of
/// counters that each have one writer; no thread is stopped or asked.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MarkedStats {
    /// Whether the hand-off is on (the row `x-notify` writes says so)
    pub on: bool,
    /// Marked events that wait for their block to be irreversible
    pub waiting: u64,
    /// Marked events that left the hub, their block being irreversible
    pub handed: u64,
    /// Blocks they were in
    pub blocks: u64,
    /// Marked events of blocks that did not become irreversible, or that
    /// could not be shown to have
    pub taken_back: u64,
    /// Marked events dropped at a bound, or waiting when the hand-off was
    /// turned off
    pub dropped: u64,
    /// How many blocks behind the newest block the last block handed over
    /// was: how long its marked events waited for final, in blocks
    pub lag: u64,
    /// The most that ever was
    pub lag_max: u64,
    /// Blocks that wait for the node's thread
    pub calls_waiting: u64,
    /// Calls of `x-notify::marked` made
    pub calls: u64,
    /// The marked events of the calls that succeeded
    pub delivered: u64,
    /// Calls that failed
    pub failed: u64,
}

impl MarkedStats {
    pub fn of(hub: &UiEventHub, handoff: Option<&Handoff>) -> MarkedStats {
        use Ordering::Relaxed;
        let c = &hub.counters;
        MarkedStats {
            on: hub.marked_outlet_on(),
            waiting: c.marked_waiting.load(Relaxed),
            handed: c.marked_handed.load(Relaxed),
            blocks: c.marked_blocks.load(Relaxed),
            taken_back: c.marked_taken_back.load(Relaxed),
            dropped: c.marked_dropped.load(Relaxed),
            lag: c.marked_lag.load(Relaxed),
            lag_max: c.marked_lag_max.load(Relaxed),
            calls_waiting: handoff.map_or(0, |h| h.waiting()),
            calls: handoff.map_or(0, |h| h.called.blocks.load(Relaxed)),
            delivered: handoff.map_or(0, |h| h.called.events.load(Relaxed)),
            failed: handoff.map_or(0, |h| h.called.failed.load(Relaxed)),
        }
    }
}

impl MarkedStats {
    /// The member `marked` of `/native/admin/perf`.
    pub fn json(&self) -> String {
        format!(
            concat!(
                r#"{{"on":{},"waiting":{},"handed":{},"blocks":{},"takenBack":{},"dropped":{},"#,
                r#""lag":{},"lagMax":{},"#,
                r#""callsWaiting":{},"calls":{},"delivered":{},"failed":{}}}"#
            ),
            self.on,
            self.waiting,
            self.handed,
            self.blocks,
            self.taken_back,
            self.dropped,
            self.lag,
            self.lag_max,
            self.calls_waiting,
            self.calls,
            self.delivered,
            self.failed
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// An executor that keeps the jobs, or is stopped.
    #[derive(Default)]
    struct Kept {
        jobs: Mutex<Vec<crate::node::Job>>,
        stopped: std::sync::atomic::AtomicBool,
    }
    impl Executor for Kept {
        fn post(&self, job: crate::node::Job) -> bool {
            if self.stopped.load(Ordering::SeqCst) {
                return false;
            }
            self.jobs.lock().unwrap().push(job);
            true
        }
    }

    fn block(n: u32) -> MarkedBlock {
        MarkedBlock {
            block: n,
            ..Default::default()
        }
    }

    #[test]
    fn so_many_blocks_wait_for_the_node_thread_and_one_more_is_not_taken() {
        let kept = Arc::new(Kept::default());
        let handoff = Handoff::new(kept.clone());
        for n in 0..MAX_BLOCKS_WAITING {
            assert!(handoff.marked(block(n as u32)));
        }
        assert_eq!(handoff.waiting(), MAX_BLOCKS_WAITING);
        assert!(!handoff.marked(block(1000)));
        assert_eq!(kept.jobs.lock().unwrap().len() as u64, MAX_BLOCKS_WAITING);
        // The node's thread has made one call: there is room for one.
        bump(&handoff.called.blocks, 1);
        assert!(handoff.marked(block(1001)));
        assert!(!handoff.marked(block(1002)));
    }

    #[test]
    fn a_node_that_has_stopped_takes_nothing_and_nothing_is_counted_as_waiting() {
        let kept = Arc::new(Kept::default());
        let handoff = Handoff::new(kept.clone());
        kept.stopped.store(true, Ordering::SeqCst);
        assert!(!handoff.marked(block(1)));
        assert_eq!(handoff.waiting(), 0);
    }

    #[test]
    fn the_member_of_the_perf_record() {
        let stats = MarkedStats {
            on: true,
            waiting: 1,
            handed: 2,
            blocks: 3,
            taken_back: 4,
            dropped: 5,
            lag: 10,
            lag_max: 11,
            calls_waiting: 6,
            calls: 7,
            delivered: 8,
            failed: 9,
        };
        assert_eq!(
            stats.json(),
            concat!(
                r#"{"on":true,"waiting":1,"handed":2,"blocks":3,"takenBack":4,"dropped":5,"#,
                r#""lag":10,"lagMax":11,"#,
                r#""callsWaiting":6,"calls":7,"delivered":8,"failed":9}"#
            )
        );
    }
}
