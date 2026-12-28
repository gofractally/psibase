//! `Watchdog.hpp`, `Watchdog.cpp`: measuring a run and cancelling it at a
//! limit.
//!
//! One thread ([`WatchdogManager`]) cancels whichever [`Watchdog`]'s
//! deadline has passed. The threads being watched never evaluate their own
//! limits.
//!
//! ```text
//! deadline = (when it last started running) + limit - (time run before that)
//! ```
//!
//! The deadline is recomputed under the manager's mutex whenever the limit
//! changes or the run is resumed. A limit can be raised while the run is in
//! progress: a raise that returns before the worker has cancelled is
//! honoured, and the worker never cancels on a limit that is no longer
//! current. A raise after the cancel changes nothing.
//!
//! The first cancellation of a run is delivered when its deadline passes
//! (the worker sleeps until the earliest deadline). A run that is still
//! there afterwards is cancelled again every time the worker looks (every
//! [`WatchdogManager::IDLE_PERIOD`]) for as long as its watchdog exists, so
//! the handler has to tolerate being called more than once. (With the
//! wasmtime engine one delivery is sufficient; the repetition is the C++'s
//! guarantee and costs nothing.)
//!
//! The clock is the monotonic clock (C++ `RunClock`): time a run spends
//! blocked or descheduled is part of what it cost.
//!
//! Not here: `accounting::Request` (the cancellation of a storage call in
//! progress, `CpuAccounting.hpp`). The Rust storage adapter's accounting is
//! per call and has no request to cancel from another thread yet; a run is
//! interrupted at its next wasm loop iteration or function entry, and a
//! storage call in progress finishes first.

use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// What a watchdog calls when its deadline has passed. Runs on the
/// manager's thread, with the manager's mutex held.
pub type Handler = Box<dyn Fn() + Send + Sync>;

struct Child {
    id: u64,
    paused: bool,
    accumulated: Duration,
    running_since: Instant,
    /// `None`: no limit (C++ `RunClock::duration::max()`).
    limit: Option<Duration>,
    handler: Handler,
    /// Its deadline has passed and it has been cancelled; from then on it
    /// is cancelled again on every look.
    cancelled: bool,
}

impl Child {
    fn elapsed_at(&self, now: Instant) -> Duration {
        if self.paused {
            self.accumulated
        } else {
            self.accumulated + now.saturating_duration_since(self.running_since)
        }
    }
    fn deadline(&self) -> Option<Instant> {
        // A paused run has no deadline. Neither does one whose limit is
        // beyond any time that can be reached (which also keeps the sum
        // from wrapping).
        const UNREACHABLE: Duration = Duration::from_secs(24 * 365 * 100 * 3600);
        if self.paused {
            return None;
        }
        let remaining = self.limit?.saturating_sub(self.accumulated);
        if remaining >= UNREACHABLE {
            return None;
        }
        self.running_since.checked_add(remaining)
    }
}

struct State {
    children: Vec<Child>,
    done: bool,
    next_id: u64,
    /// When the worker will next look at the deadlines if nothing wakes it.
    next_look: Instant,
}

struct Shared {
    mutex: Mutex<State>,
    cond: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        // A handler that panicked must not take the node's limits with it.
        self.mutex.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// Called with the mutex held when a watchdog's deadline is set or
    /// moved. Wakes the worker only if the deadline is before its next
    /// look.
    fn deadline_changed(&self, state: &State, deadline: Option<Instant>) {
        if matches!(deadline, Some(deadline) if deadline < state.next_look) {
            self.cond.notify_one();
        }
    }
}

pub struct WatchdogManager {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}

impl WatchdogManager {
    /// The worker looks at the deadlines at least this often. A deadline
    /// further away than this never needs the worker to be woken, so
    /// starting a transaction with an ordinary limit costs no system call.
    pub const IDLE_PERIOD: Duration = Duration::from_millis(20);

    pub fn new() -> WatchdogManager {
        let shared = Arc::new(Shared {
            mutex: Mutex::new(State {
                children: Vec::new(),
                done: false,
                next_id: 0,
                next_look: Instant::now(),
            }),
            cond: Condvar::new(),
        });
        let worker = {
            let shared = shared.clone();
            std::thread::Builder::new()
                .name("watchdog".into())
                .spawn(move || run(&shared))
                .expect("the watchdog thread starts")
        };
        WatchdogManager {
            shared,
            worker: Some(worker),
        }
    }
}

impl Default for WatchdogManager {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for WatchdogManager {
    fn drop(&mut self) {
        self.shared.lock().done = true;
        self.shared.cond.notify_one();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn run(shared: &Shared) {
    let mut state = shared.lock();
    while !state.done {
        let now = Instant::now();
        let mut look = now + WatchdogManager::IDLE_PERIOD;
        for child in &mut state.children {
            if child.cancelled {
                // Still here after it was cancelled: deliver it again. Its
                // owner removes it when the run has ended.
                (child.handler)();
                continue;
            }
            // The deadline is read here, under the mutex, so it reflects
            // every set_limit that has returned.
            match child.deadline() {
                Some(deadline) if deadline <= now => {
                    child.cancelled = true;
                    (child.handler)();
                }
                Some(deadline) if deadline < look => look = deadline,
                _ => {}
            }
        }
        state.next_look = look;
        let wait = look.saturating_duration_since(Instant::now());
        state = shared
            .cond
            .wait_timeout(state, wait)
            .unwrap_or_else(|e| e.into_inner())
            .0;
    }
}

/// Measures a run and cancels it at a limit.
pub struct Watchdog {
    shared: Arc<Shared>,
    id: u64,
}

impl Watchdog {
    pub fn new(manager: &WatchdogManager, handler: Handler) -> Watchdog {
        let shared = manager.shared.clone();
        let id = {
            let mut state = shared.lock();
            let id = state.next_id;
            state.next_id += 1;
            state.children.push(Child {
                id,
                paused: false,
                accumulated: Duration::ZERO,
                running_since: Instant::now(),
                limit: None,
                handler,
                cancelled: false,
            });
            id
        };
        Watchdog { shared, id }
    }

    fn with<R>(&self, f: impl FnOnce(&mut Child) -> R) -> (R, Option<Instant>) {
        let mut state = self.shared.lock();
        let child = state
            .children
            .iter_mut()
            .find(|c| c.id == self.id)
            .expect("removed only when dropped");
        let result = f(child);
        let deadline = child.deadline();
        self.shared.deadline_changed(&state, deadline);
        (result, deadline)
    }

    pub fn set_limit(&self, limit: Duration) {
        self.with(|child| child.limit = Some(limit));
    }

    /// Time between `pause` and `resume` is not measured.
    pub fn pause(&self) {
        self.with(|child| {
            debug_assert!(!child.paused);
            child.accumulated = child.elapsed_at(Instant::now());
            child.paused = true;
        });
    }

    pub fn resume(&self) {
        self.with(|child| {
            debug_assert!(child.paused);
            child.paused = false;
            child.running_since = Instant::now();
        });
    }

    pub fn elapsed(&self) -> Duration {
        self.with(|child| child.elapsed_at(Instant::now())).0
    }

    /// Whether the deadline has passed and the run was cancelled.
    pub fn cancelled(&self) -> bool {
        self.with(|child| child.cancelled).0
    }
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        // Taking the mutex waits for a cancellation of this watchdog that
        // is in progress: the worker cancels with the mutex held.
        let mut state = self.shared.lock();
        state.children.retain(|c| c.id != self.id);
    }
}

#[cfg(test)]
mod tests {
    //! `WatchdogTests.cpp`: the limit, pause and resume, a limit raised in
    //! flight, removal.
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn counted(manager: &WatchdogManager) -> (Watchdog, Arc<AtomicU32>) {
        let count = Arc::new(AtomicU32::new(0));
        let c = count.clone();
        let wd = Watchdog::new(
            manager,
            Box::new(move || {
                c.fetch_add(1, Ordering::SeqCst);
            }),
        );
        (wd, count)
    }

    fn wait_for(f: impl Fn() -> bool, limit: Duration) -> bool {
        let end = Instant::now() + limit;
        while Instant::now() < end {
            if f() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        f()
    }

    #[test]
    fn no_limit_never_fires() {
        let manager = WatchdogManager::new();
        let (wd, count) = counted(&manager);
        std::thread::sleep(Duration::from_millis(60));
        assert_eq!(count.load(Ordering::SeqCst), 0);
        assert!(wd.elapsed() >= Duration::from_millis(60));
        assert!(!wd.cancelled());
    }

    #[test]
    fn fires_at_the_limit_and_again() {
        let manager = WatchdogManager::new();
        let (wd, count) = counted(&manager);
        let start = Instant::now();
        wd.set_limit(Duration::from_millis(30));
        assert!(wait_for(
            || count.load(Ordering::SeqCst) >= 1,
            Duration::from_secs(5)
        ));
        let fired = start.elapsed();
        assert!(fired >= Duration::from_millis(30), "fired after {fired:?}");
        assert!(fired < Duration::from_millis(1000), "fired after {fired:?}");
        assert!(wd.cancelled());
        // Still there: cancelled again on every look.
        assert!(wait_for(
            || count.load(Ordering::SeqCst) >= 3,
            Duration::from_secs(5)
        ));
    }

    #[test]
    fn a_short_limit_wakes_a_sleeping_worker() {
        let manager = WatchdogManager::new();
        std::thread::sleep(Duration::from_millis(5));
        let (wd, count) = counted(&manager);
        let start = Instant::now();
        wd.set_limit(Duration::from_millis(2));
        assert!(wait_for(
            || count.load(Ordering::SeqCst) >= 1,
            Duration::from_secs(5)
        ));
        assert!(start.elapsed() < Duration::from_millis(500));
    }

    #[test]
    fn paused_time_is_not_measured() {
        let manager = WatchdogManager::new();
        let (wd, count) = counted(&manager);
        wd.set_limit(Duration::from_millis(80));
        wd.pause();
        let before = wd.elapsed();
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(count.load(Ordering::SeqCst), 0);
        assert_eq!(wd.elapsed(), before);
        wd.resume();
        assert_eq!(count.load(Ordering::SeqCst), 0);
        assert!(wait_for(
            || count.load(Ordering::SeqCst) >= 1,
            Duration::from_secs(5)
        ));
        assert!(wd.elapsed() >= Duration::from_millis(80));
    }

    #[test]
    fn a_limit_raised_in_flight_is_honoured() {
        let manager = WatchdogManager::new();
        let (wd, count) = counted(&manager);
        let start = Instant::now();
        wd.set_limit(Duration::from_millis(60));
        std::thread::sleep(Duration::from_millis(20));
        wd.set_limit(Duration::from_millis(200));
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(
            count.load(Ordering::SeqCst),
            0,
            "cancelled on a limit that was raised"
        );
        assert!(wait_for(
            || count.load(Ordering::SeqCst) >= 1,
            Duration::from_secs(5)
        ));
        assert!(start.elapsed() >= Duration::from_millis(200));
    }

    // THE LIMIT SET LAST IS THE LIMIT, shorter as well as longer (the
    // test above): `transact` arms a default for a transaction's run and a
    // billing service may set another after it, either way.
    #[test]
    fn a_limit_lowered_in_flight_is_honoured() {
        let manager = WatchdogManager::new();
        let (wd, count) = counted(&manager);
        wd.set_limit(Duration::from_secs(3600));
        std::thread::sleep(Duration::from_millis(20));
        assert_eq!(count.load(Ordering::SeqCst), 0);
        wd.set_limit(Duration::from_millis(5));
        assert!(
            wait_for(
                || count.load(Ordering::SeqCst) >= 1,
                Duration::from_secs(10)
            ),
            "the limit that was set first still holds"
        );
        assert!(wd.cancelled());
    }

    #[test]
    fn a_raise_after_the_cancel_changes_nothing() {
        let manager = WatchdogManager::new();
        let (wd, count) = counted(&manager);
        wd.set_limit(Duration::from_millis(5));
        assert!(wait_for(
            || count.load(Ordering::SeqCst) >= 1,
            Duration::from_secs(5)
        ));
        wd.set_limit(Duration::from_secs(3600));
        let seen = count.load(Ordering::SeqCst);
        assert!(wait_for(
            || count.load(Ordering::SeqCst) > seen,
            Duration::from_secs(5)
        ));
        assert!(wd.cancelled());
    }

    #[test]
    fn a_removed_watchdog_is_not_called() {
        let manager = WatchdogManager::new();
        let (wd, count) = counted(&manager);
        wd.set_limit(Duration::from_millis(40));
        drop(wd);
        std::thread::sleep(Duration::from_millis(120));
        assert_eq!(count.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn many_watchdogs_each_at_its_own_limit() {
        let manager = WatchdogManager::new();
        let all: Vec<_> = (0..20u64)
            .map(|i| {
                let (wd, count) = counted(&manager);
                wd.set_limit(Duration::from_millis(10 + i * 5));
                (wd, count)
            })
            .collect();
        assert!(wait_for(
            || all.iter().all(|(_, c)| c.load(Ordering::SeqCst) >= 1),
            Duration::from_secs(5)
        ));
    }
}
