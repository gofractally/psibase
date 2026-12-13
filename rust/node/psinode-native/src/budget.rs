//! Not in the C++ (plan T32, phase 2): the time budget of whatever a thread
//! is running, enforced without a lock on the thread that runs it.
//!
//! The C++ way to limit a run is [`crate::watchdog`]: a manager thread with
//! a mutex and a condition variable, one registration per run, and a
//! mutex-guarded list of the run's instances. That is right for a
//! transaction and too much for a query that takes half a millisecond: it
//! is two or three mutex acquisitions on every request and a wake-up of the
//! manager for every deadline nearer than its idle period.
//!
//! Here a thread that serves queries has one [`ThreadBudget`] for its whole
//! life:
//!
//! * `deadline` (an atomic in a 128-byte line of the thread's own) is the
//!   monotonic time, in nanoseconds, at which what the thread is running is
//!   to be cut off; `IDLE` when it runs nothing with a limit;
//! * `flag` is the interrupt flag of **every instance the thread makes**
//!   (`psizam::engine::Instance::set_interrupt_flag`), so no list of instances
//!   is kept and none is locked.
//!
//! One thread, the [`BudgetClock`], looks at every registered deadline once
//! a tick. For a deadline that has passed it moves `deadline` from the
//! value it read to `FIRED` with one compare-and-swap, and only if that
//! succeeded raises the flag and ticks the engines (the flag first, as
//! `Interrupter::fire`). The owner ends a run with one swap of `deadline`
//! to `IDLE`:
//!
//! * it reads a time: the clock never fired for this run and never will
//!   (its compare-and-swap would fail), so the flag is not raised and no
//!   later run can be cut off by this one's deadline;
//! * it reads `FIRED`: the clock is raising the flag or has; the owner
//!   waits for the flag (a few instructions on the clock's side) and lowers
//!   it. Either way the flag is down when the next run begins.
//!
//! So a thread writes its own line twice per run and takes no lock; the
//! clock reads that line once a tick (which moves the line between the two
//! cores once a tick, not once a request) and writes it only to cut a run
//! off.
//!
//! The clock sleeps one tick at a time while any deadline is set, and parks
//! when none has been for a while; a thread that sets a deadline while the
//! clock is parked unparks it (one system call, on the first request after
//! an idle period only). A run is therefore cut off between its limit and
//! its limit plus one tick, plus whatever the instance needs to reach its
//! next loop iteration or function entry; a host function in progress (a
//! storage call) finishes first, as with the watchdog.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

const IDLE: u64 = 0;
const FIRED: u64 = u64::MAX;

fn now_ns() -> u64 {
    // Never 0 (IDLE) and never u64::MAX (FIRED).
    crate::transaction_context::monotonic_nanos() + 1
}

/// The line the owner writes on every run. Nothing else is in it.
#[repr(align(128))]
struct Line {
    deadline: AtomicU64,
}

/// One thread's budget. See the module documentation.
pub struct ThreadBudget {
    line: Line,
    /// Raised by the clock when it cut a run off; read by the thread's
    /// instances at an engine tick and by the thread after a failure.
    /// Written only when a run is cut off.
    flag: Arc<AtomicBool>,
    clock: Arc<ClockShared>,
    /// Runs the clock cut off (written by the clock only).
    cut: AtomicU64,
}

struct ClockShared {
    /// Registered budgets. Locked when a thread registers (once in its
    /// life) and by the clock when it sees `version` change.
    budgets: Mutex<Vec<Arc<ThreadBudget>>>,
    version: AtomicU64,
    parked: AtomicBool,
    stop: AtomicBool,
    thread: Mutex<Option<std::thread::Thread>>,
    tick: Duration,
}

/// The thread that cuts runs off. One per node.
pub struct BudgetClock {
    shared: Arc<ClockShared>,
    worker: Option<JoinHandle<()>>,
}

impl BudgetClock {
    /// `tick`: how often the deadlines are looked at while any is set; a
    /// run is cut off at most this long after its limit.
    pub fn new(tick: Duration) -> BudgetClock {
        let shared = Arc::new(ClockShared {
            budgets: Mutex::new(Vec::new()),
            version: AtomicU64::new(0),
            parked: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            thread: Mutex::new(None),
            tick: tick.max(Duration::from_micros(20)),
        });
        let worker = {
            let shared = shared.clone();
            std::thread::Builder::new()
                .name("budget-clock".into())
                .spawn(move || run_clock(&shared))
                .expect("a thread")
        };
        *shared.thread.lock().unwrap_or_else(|e| e.into_inner()) = Some(worker.thread().clone());
        BudgetClock {
            shared,
            worker: Some(worker),
        }
    }

    /// The budget of the calling thread (or of whichever one thread will
    /// use it). Keep it for the thread's life.
    pub fn register(&self) -> Arc<ThreadBudget> {
        let budget = Arc::new(ThreadBudget {
            line: Line {
                deadline: AtomicU64::new(IDLE),
            },
            flag: Arc::new(AtomicBool::new(false)),
            clock: self.shared.clone(),
            cut: AtomicU64::new(0),
        });
        self.shared
            .budgets
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(budget.clone());
        self.shared.version.fetch_add(1, Ordering::SeqCst);
        budget
    }

    pub fn tick(&self) -> Duration {
        self.shared.tick
    }
}

impl Drop for BudgetClock {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        if let Some(worker) = self.worker.take() {
            worker.thread().unpark();
            let _ = worker.join();
        }
    }
}

fn run_clock(shared: &ClockShared) {
    let mut budgets: Vec<Arc<ThreadBudget>> = Vec::new();
    let mut version = u64::MAX;
    // Ticks without any deadline set before the clock parks.
    let mut quiet = 0u32;
    const QUIET_TICKS: u32 = 200;
    while !shared.stop.load(Ordering::SeqCst) {
        let current = shared.version.load(Ordering::SeqCst);
        if current != version {
            budgets = shared
                .budgets
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            version = current;
        }
        let armed = scan(&budgets);
        if armed {
            quiet = 0;
        } else {
            quiet += 1;
        }
        if quiet >= QUIET_TICKS {
            // Park, unless a deadline was set between the scan and here:
            // the flag goes up first and the deadlines are read again, and
            // a thread that sets a deadline reads the flag after it wrote
            // (both SeqCst), so one of the two sees the other.
            shared.parked.store(true, Ordering::SeqCst);
            if !scan(&budgets) && shared.version.load(Ordering::SeqCst) == version {
                std::thread::park_timeout(Duration::from_millis(500));
            }
            shared.parked.store(false, Ordering::SeqCst);
            // Woken by a thread that set a deadline, the next look finds
            // it and the ticks begin; woken by the timeout, the next look
            // finds nothing and the clock parks again (it does not tick
            // while no thread runs anything with a limit).
            quiet = QUIET_TICKS - 1;
        } else {
            std::thread::sleep(shared.tick);
        }
    }
}

/// Cuts off every run whose deadline has passed. Whether any deadline is
/// set.
fn scan(budgets: &[Arc<ThreadBudget>]) -> bool {
    let mut armed = false;
    let mut fired = false;
    let now = now_ns();
    for budget in budgets {
        let deadline = budget.line.deadline.load(Ordering::SeqCst);
        if deadline == IDLE || deadline == FIRED {
            continue;
        }
        armed = true;
        if now >= deadline
            && budget
                .line
                .deadline
                .compare_exchange(deadline, FIRED, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
        {
            // The owner has not ended this run (it would have swapped the
            // deadline away) and, having read FIRED when it does, waits
            // for this store.
            budget.flag.store(true, Ordering::SeqCst);
            budget.cut.fetch_add(1, Ordering::Relaxed);
            fired = true;
        }
    }
    if fired {
        // After the flags: one tick reaches every store of every engine.
        crate::vm_engine::tick_engines();
    }
    armed
}

impl ThreadBudget {
    /// The flag to give every instance this thread makes.
    pub fn flag(&self) -> &Arc<AtomicBool> {
        &self.flag
    }

    /// Whether the run in progress was cut off.
    #[inline]
    pub fn fired(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }

    /// A run begins: it is cut off `limit` from now. `None`: no limit.
    /// The previous run must have been ended with [`ThreadBudget::end`].
    #[inline]
    pub fn begin(&self, limit: Option<Duration>) {
        debug_assert!(!self.fired());
        let Some(limit) = limit else {
            return;
        };
        let deadline = now_ns().saturating_add(limit.as_nanos().min(u64::MAX as u128 / 2) as u64);
        self.line
            .deadline
            .store(deadline.min(FIRED - 1), Ordering::SeqCst);
        if self.clock.parked.load(Ordering::SeqCst) {
            if let Some(thread) = &*self.clock.thread.lock().unwrap_or_else(|e| e.into_inner()) {
                thread.unpark();
            }
        }
    }

    /// The run has ended. Whether it was cut off. The flag is down
    /// afterwards.
    #[inline]
    pub fn end(&self) -> bool {
        match self.line.deadline.swap(IDLE, Ordering::SeqCst) {
            FIRED => {
                // The clock won the race for this run: wait for its flag
                // (it is stored right after the compare-and-swap).
                while !self.flag.load(Ordering::SeqCst) {
                    std::hint::spin_loop();
                }
                self.flag.store(false, Ordering::SeqCst);
                true
            }
            _ => false,
        }
    }

    /// By the owner, during a run: the run is now cut off `limit` after
    /// `begin` was called with `first` (`None`: never), instead of `first`
    /// after it. `false`: the run was cut off already, and stays so.
    pub fn extend(&self, first: Duration, limit: Option<Duration>) -> bool {
        let deadline = self.line.deadline.load(Ordering::SeqCst);
        if deadline == IDLE || deadline == FIRED {
            // (IDLE: the run had no limit, or is off the clock; nothing to
            // extend.)
            return deadline == IDLE;
        }
        let next = match limit {
            Some(limit) => deadline
                .saturating_sub(first.as_nanos().min(u64::MAX as u128 / 2) as u64)
                .saturating_add(limit.as_nanos().min(u64::MAX as u128 / 2) as u64)
                .min(FIRED - 1),
            None => IDLE,
        };
        self.line
            .deadline
            .compare_exchange(deadline, next, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    }

    /// The time left of the run in progress, taken off the clock (loading
    /// or compiling a module is not the query's time, as the watchdog's
    /// `BillingPause`). `None`: no deadline was set, or the run was cut off
    /// already. Give the value to [`ThreadBudget::resume`].
    pub fn pause(&self) -> Option<u64> {
        let deadline = self.line.deadline.load(Ordering::SeqCst);
        if deadline == IDLE || deadline == FIRED {
            return None;
        }
        let remaining = deadline.saturating_sub(now_ns()).max(1);
        match self.line.deadline.compare_exchange(
            deadline,
            IDLE,
            Ordering::SeqCst,
            Ordering::SeqCst,
        ) {
            Ok(_) => Some(remaining),
            // Cut off meanwhile.
            Err(_) => None,
        }
    }

    pub fn resume(&self, remaining: Option<u64>) {
        if let Some(remaining) = remaining {
            let deadline = now_ns().saturating_add(remaining).min(FIRED - 1);
            // Only if nothing else happened to the run (IDLE is what
            // `pause` left).
            let _ = self.line.deadline.compare_exchange(
                IDLE,
                deadline,
                Ordering::SeqCst,
                Ordering::SeqCst,
            );
            // The clock may have parked while the run was off it (a long
            // compile): woken as in `begin`, or the run could go on past
            // its limit until the clock's park ends.
            if self.clock.parked.load(Ordering::SeqCst) {
                if let Some(thread) = &*self.clock.thread.lock().unwrap_or_else(|e| e.into_inner())
                {
                    thread.unpark();
                }
            }
        }
    }

    /// From any thread: the run in progress, if it has a limit, is cut off
    /// at the clock's next look (the node is stopping). Nothing if the
    /// thread runs nothing with a limit just now, or has its run off the
    /// clock (`pause`): call it again.
    pub fn expire(&self) {
        let deadline = self.line.deadline.load(Ordering::SeqCst);
        if deadline == IDLE || deadline == FIRED {
            return;
        }
        // 1: a time that has passed (`now_ns` is never below it). Only if
        // the owner has not ended or paused the run meanwhile.
        let _ =
            self.line
                .deadline
                .compare_exchange(deadline, 1, Ordering::SeqCst, Ordering::SeqCst);
        if self.clock.parked.load(Ordering::SeqCst) {
            if let Some(thread) = &*self.clock.thread.lock().unwrap_or_else(|e| e.into_inner()) {
                thread.unpark();
            }
        }
    }

    /// How many runs of this thread the clock cut off.
    pub fn cut(&self) -> u64 {
        self.cut.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod resume_tests {
    use super::*;
    use std::time::Instant;

    /// A run that was off the clock for long enough for the clock to park
    /// (a first-use compile) is still cut off at its limit when it goes
    /// on: within a few ticks, not when the clock's park ends.
    #[test]
    fn a_run_that_resumes_after_a_long_pause_is_cut_off_at_its_limit() {
        let clock = BudgetClock::new(Duration::from_millis(1));
        let budget = clock.register();
        for round in 0..6 {
            budget.begin(Some(Duration::from_millis(30)));
            let remaining = budget.pause();
            assert!(remaining.is_some());
            // Long enough for the clock to see nothing armed and park,
            // and a different point of its park each round.
            std::thread::sleep(Duration::from_millis(300 + 70 * round));
            let resumed = Instant::now();
            budget.resume(remaining);
            while !budget.fired() {
                assert!(
                    resumed.elapsed() < Duration::from_millis(150),
                    "round {round}: not cut off {:?} after it resumed with at most 30 ms left",
                    resumed.elapsed()
                );
                std::hint::spin_loop();
            }
            assert!(budget.end());
        }
    }
}
