//! The run queue's workers (C++ `WasmThreadPool`, `RunQueue.cpp`): the
//! threads that execute the action of a posted `speculative` or `verify`
//! run, so that the node thread, which applies blocks, does not.
//!
//! # Which thread does what
//!
//! * The **node thread** owns the run queue (`psinode_native::run_queue`):
//!   it takes the next row, and if the row is for a worker and a worker is
//!   free it gives the row to that worker ([`RunPool::dispatch`]). With
//!   every worker busy such a row waits in the queue, as in the C++ when
//!   every thread of the pool is busy; `rpc` rows and the timer run on the
//!   node thread whole. When a worker says that a row has ended
//!   ([`crate::node::Node::run_done`], a job of the node's queue) the row
//!   is no longer marked running and the worker is free.
//! * A **worker** (`run-N`; as many as `service-threads`, at most
//!   [`MAX_RUN_WORKERS`]: the C++ pool has `service-threads` of them) has
//!   the equipment of a query worker ([`LocalExec`]): a database handle
//!   attached to the store with a session and readers of the published
//!   head and node-local databases of its own, a system context, a module
//!   cache over the process's loaded modules, and a time budget. It runs
//!   the row's action on the head it reads when the run starts and then,
//!   as a thread of the C++ pool does, the row's continuation
//!   (`run_queue::run_row`): r-transact's records and the row's removal,
//!   in sections of the worker's own, and the answer to a client that
//!   waits, which is a message to the thread that has its socket.
//!
//! # What crosses threads, and how
//!
//! One ring per worker carries the row to it (single producer: the node
//! thread; single consumer: the worker; capacity 1, since the node thread
//! gives a worker a row only when it has none). "The row has ended"
//! returns through the node's job queue ([`crate::node::Executor`]), which
//! is what wakes the node's loop, with the flags of the rows the node acts
//! on that the continuation wrote (a run it posted). No lock is taken per
//! run by either side, and nothing is shared between two workers. A worker
//! with nothing to do parks; the node thread unparks it when it pushed a
//! row.
//!
//! # What an action on a worker can touch
//!
//! Nothing outside its thread. Changes of the chain's state are kept aside
//! in the worker's `Database` and dropped with it (a speculative run never
//! writes to the store). The node-local databases of a speculative run are
//! empty ones of its own (`checkout_empty_subjective`); a proof reads no
//! database. Which thread runs a row is decided by the row's mode before
//! it starts.
//!
//! # The time limit
//!
//! The row's `maxTime` (the proof timeout for `verify`) is the worker's
//! budget for the run (`psinode_native::budget`): the budget clock raises
//! the worker's flag, which is the interrupt flag of every instance the
//! worker makes, and the run fails with "transaction timed out" as under
//! the watchdog. Per thread, without a lock; loading or compiling a
//! service is off the clock, as with the watchdog.

use crate::handle_request::Limits;
use crate::node::Executor;
use crate::node::Level;
use crate::ring::{ring, Consumer, Producer};
use crate::threads::{bump, LocalConfig, LocalExec, SharedLogger, ThreadStats};
use psibase::{AccountNumber, RunRow};
use psinode_native::block_context::BlockContext;
use psinode_native::budget::{BudgetClock, ThreadBudget};
use psinode_native::run_queue::run_row;
use psinode_native::usage_meter::{UsageHandle, UsageMeter};
use std::cell::{Cell, RefCell};
use std::sync::atomic::{fence, AtomicBool, Ordering};
use std::sync::{mpsc, Arc, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// A row for a worker.
struct RunItem {
    row: RunRow,
    usage: Option<UsageHandle>,
    proof_timeout: Option<Duration>,
}

/// A worker's answer: the row has ended there.
pub struct RunDone {
    pub(crate) worker: usize,
    /// The row's id.
    pub(crate) id: u64,
    /// `Err`: the worker could not make the run's context (the store
    /// failed it); neither the action nor the continuation ran.
    pub(crate) result: Result<(), String>,
    /// The rows the node acts on that the continuation wrote
    /// (`DatabaseCallbacks` flags).
    pub(crate) flags: psinode_native::db::CallbackFlags,
}

/// The most workers the run queue has, whatever `service-threads` is.
///
/// One thread produces blocks, and every transaction the workers pre-run
/// (the speculative run and the signature checks) still has to be executed
/// by that one thread to get into a block. Two threads pre-running
/// transactions already hand that thread more than it can take in; a
/// third would only let a flood of transactions use more of the machine
/// without one more of them reaching a block.
pub const MAX_RUN_WORKERS: usize = 2;

/// How many workers the run queue has with this `service-threads`: as
/// many, at least 1 and at most [`MAX_RUN_WORKERS`].
pub fn run_workers(service_threads: usize) -> usize {
    service_threads.clamp(1, MAX_RUN_WORKERS)
}

/// How long a worker with nothing to do parks before it looks at its ring
/// again by itself. It is woken when a row is pushed ([`Parking`]); this is
/// the second line of defence, so that no fault in a wake-up can leave a
/// row in a ring for good.
const PARK: Duration = Duration::from_secs(1);

/// How long the node waits for a worker to end when it stops.
const STOP_LIMIT: Duration = Duration::from_secs(5);

/// How a thread sleeps until another gives it work, without losing the
/// wake-up.
///
/// The sleeper: `parked = true`; fence; look for work; park if there is
/// none. The waker: make the work visible (push); fence; unpark if
/// `parked`. This is Dekker's pattern (each side stores, then loads what
/// the other stored), and it needs a full barrier between the store and
/// the load **on both sides**: without one, both stores can still be in
/// their cores' store buffers when both loads run, the waker reads
/// `parked == false`, the sleeper reads an empty ring, and the sleeper
/// parks with work waiting. (The ring's `tail` is stored with `Release`
/// and read with `Acquire`, which is enough for the ring and is not a
/// barrier: on x86-64 a `Release` store is a plain `mov`.) With a
/// sequentially consistent fence after each store, the two fences are
/// ordered: if the waker's is first, its push precedes the sleeper's fence
/// and the sleeper's look finds the work; if the sleeper's is first,
/// `parked = true` precedes the waker's fence and the waker's load reads
/// it and unparks. An unpark that comes before the park is kept by the
/// thread's token, so the park returns at once.
pub(crate) struct Parking {
    parked: AtomicBool,
    thread: OnceLock<std::thread::Thread>,
}

impl Parking {
    pub(crate) fn new() -> Parking {
        Parking {
            parked: AtomicBool::new(false),
            thread: OnceLock::new(),
        }
    }
    /// The sleeper's thread says that it is the one.
    pub(crate) fn attach(&self) {
        let _ = self.thread.set(std::thread::current());
    }
    pub(crate) fn unpark(&self) {
        if let Some(thread) = self.thread.get() {
            thread.unpark();
        }
    }
    /// The waker, after it made work visible to the sleeper.
    #[inline]
    pub(crate) fn wake(&self) {
        fence(Ordering::SeqCst);
        if self.parked.load(Ordering::SeqCst) {
            self.unpark();
        }
    }
    /// The sleeper: parks for at most `timeout` unless `has_work` says
    /// there is work (looked at after `parked` is raised).
    #[inline]
    pub(crate) fn park_unless(&self, has_work: impl FnOnce() -> bool, timeout: Duration) {
        self.parked.store(true, Ordering::SeqCst);
        fence(Ordering::SeqCst);
        if !has_work() {
            std::thread::park_timeout(timeout);
        }
        self.parked.store(false, Ordering::SeqCst);
    }
}

/// What every thread shares of one worker.
pub struct RunnerShared {
    pub index: usize,
    /// The worker's own block of counters (it alone writes them).
    pub stats: ThreadStats,
    parking: Parking,
    budget: OnceLock<Arc<ThreadBudget>>,
}

impl RunnerShared {
    /// How many runs the budget clock cut off on this worker.
    pub fn cut(&self) -> u64 {
        self.budget.get().map_or(0, |b| b.cut())
    }
}

/// Test only (the feature `test-faults`, which `psinode`'s `crash-points`
/// turns on; a release build without it has no trace of this): the run
/// that is the `after`-th on this process's workers fails in the way
/// `kind` says, once. 1: the worker cannot make the run's context. 2: the
/// run panics.
#[cfg(feature = "test-faults")]
pub mod fault {
    use std::sync::atomic::{AtomicU64, Ordering};
    pub const CONTEXT: u64 = 1;
    pub const PANIC: u64 = 2;
    static KIND: AtomicU64 = AtomicU64::new(0);
    static AFTER: AtomicU64 = AtomicU64::new(0);
    static RUNS: AtomicU64 = AtomicU64::new(0);
    pub fn arm(kind: u64, after: u64) {
        AFTER.store(after, Ordering::SeqCst);
        KIND.store(kind, Ordering::SeqCst);
    }
    /// `PSINODE_RS_RUN_FAULT=context:<n>` or `panic:<n>`.
    pub fn arm_from_env() {
        if let Ok(value) = std::env::var("PSINODE_RS_RUN_FAULT") {
            let mut parts = value.split(':');
            let kind = match parts.next() {
                Some("context") => CONTEXT,
                Some("panic") => PANIC,
                _ => return,
            };
            arm(kind, parts.next().and_then(|n| n.parse().ok()).unwrap_or(1));
        }
    }
    pub(super) fn take() -> u64 {
        let kind = KIND.load(Ordering::Relaxed);
        if kind == 0 {
            return 0;
        }
        if RUNS.fetch_add(1, Ordering::SeqCst) + 1 == AFTER.load(Ordering::SeqCst) {
            KIND.store(0, Ordering::SeqCst);
            return kind;
        }
        0
    }
}

struct Runner {
    shared: Arc<RunnerShared>,
    to: Producer<RunItem>,
    thread: Option<JoinHandle<()>>,
}

pub struct RunPoolConfig {
    /// How many workers ([`run_workers`]). At least 1.
    pub threads: usize,
    pub local: LocalConfig,
    pub usage: Option<Arc<UsageMeter>>,
    pub limits: Arc<Limits>,
    /// The node's budget clock (the server's): a run is cut off at most
    /// one of its ticks after its limit.
    pub clock: Arc<BudgetClock>,
    /// The way back onto the node thread.
    pub executor: Arc<dyn Executor>,
    /// The node's threads with sockets (a continuation answers a socket of
    /// another thread).
    pub router: Arc<psinode_native::socket::SocketRouter>,
    /// Every thread's counters, for the node's status: the workers' are
    /// added to it.
    pub status: Option<Arc<crate::threads::ThreadsStatus>>,
    /// The first worker's thread number in the node (its block of socket
    /// numbers); the others follow.
    pub first_number: u32,
}

/// The node thread's side of the pool. Lives on the node thread.
pub struct RunPool {
    runners: RefCell<Vec<Runner>>,
    /// The workers that have no row.
    idle: RefCell<Vec<usize>>,
    stop: Arc<AtomicBool>,
    /// Rows given to a worker; the most that were with workers at once;
    /// results that arrived after the head they were given out under had
    /// been replaced; the head's version when each worker got its row.
    dispatched: Cell<u64>,
    max_in_flight: Cell<usize>,
    head_moved: Cell<u64>,
    given_at: RefCell<Vec<u64>>,
    logger: SharedLogger,
    _clock: Arc<BudgetClock>,
}

struct RunnerArgs {
    shared: Arc<RunnerShared>,
    from: Consumer<RunItem>,
    local: LocalConfig,
    usage: Option<Arc<UsageMeter>>,
    limits: Arc<Limits>,
    clock: Arc<BudgetClock>,
    executor: Arc<dyn Executor>,
    router: Arc<psinode_native::socket::SocketRouter>,
    number: u32,
    stop: Arc<AtomicBool>,
    started: mpsc::Sender<Result<(), String>>,
}

impl RunPool {
    /// Starts the workers and waits until each has its equipment. An
    /// error: a worker could not start; none is left running, and the
    /// caller does not start the node (there is no running without the
    /// pool).
    pub fn start(config: RunPoolConfig) -> Result<RunPool, String> {
        let n = config.threads.max(1);
        let clock = config.clock.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let (started_tx, started_rx) = mpsc::channel();
        let mut runners = Vec::with_capacity(n);
        let mut failure = None;
        for index in 0..n {
            let shared = Arc::new(RunnerShared {
                index,
                stats: ThreadStats::default(),
                parking: Parking::new(),
                budget: OnceLock::new(),
            });
            let (to, from) = ring::<RunItem>(1);
            let args = RunnerArgs {
                shared: shared.clone(),
                from,
                local: config.local.clone(),
                usage: config.usage.clone(),
                limits: config.limits.clone(),
                clock: clock.clone(),
                executor: config.executor.clone(),
                router: config.router.clone(),
                number: config.first_number + index as u32,
                stop: stop.clone(),
                started: started_tx.clone(),
            };
            match std::thread::Builder::new()
                .name(format!("run-{index}"))
                .spawn(move || runner(args))
            {
                Ok(thread) => runners.push(Runner {
                    shared,
                    to,
                    thread: Some(thread),
                }),
                Err(e) => {
                    failure = Some(format!("run-{index}: {e}"));
                    break;
                }
            }
        }
        drop(started_tx);
        for _ in 0..runners.len() {
            match started_rx.recv() {
                Ok(Ok(())) => {}
                Ok(Err(e)) => failure = failure.or(Some(e)),
                Err(_) => {
                    failure =
                        failure.or(Some("a worker of the run queue ended as it started".into()))
                }
            }
        }
        if let Some(status) = &config.status {
            let _ = status
                .run
                .set(runners.iter().map(|r| r.shared.clone()).collect());
        }
        let pool = RunPool {
            logger: config.local.logger.clone(),
            idle: RefCell::new((0..runners.len()).rev().collect()),
            runners: RefCell::new(runners),
            stop,
            dispatched: Cell::new(0),
            max_in_flight: Cell::new(0),
            head_moved: Cell::new(0),
            given_at: RefCell::new(vec![0; n]),
            _clock: clock,
        };
        match failure {
            Some(e) => {
                pool.stop();
                Err(format!(
                    "the run queue's workers (service-threads = {n}) could not start: {e}"
                ))
            }
            None => Ok(pool),
        }
    }

    pub fn threads(&self) -> usize {
        self.runners.borrow().len()
    }

    /// Whether a worker has no row.
    pub fn has_idle(&self) -> bool {
        !self.idle.borrow().is_empty()
    }

    /// How many rows are with a worker.
    pub fn in_flight(&self) -> usize {
        self.runners.borrow().len() - self.idle.borrow().len()
    }

    /// Gives `row` to a worker. The caller has checked [`has_idle`]
    /// (`false`: there was none, or the pool has stopped; the row was not
    /// given).
    ///
    /// [`has_idle`]: RunPool::has_idle
    ///
    /// `head_version`: which head the node has now (for the count of runs
    /// that were in progress when the head moved).
    pub fn dispatch(
        &self,
        row: RunRow,
        usage: Option<UsageHandle>,
        proof_timeout: Option<Duration>,
        head_version: u64,
    ) -> bool {
        if self.stop.load(Ordering::Relaxed) {
            return false;
        }
        let Some(index) = self.idle.borrow_mut().pop() else {
            return false;
        };
        let runners = self.runners.borrow();
        let runner = &runners[index];
        // The ring is empty: the worker took its last row before it posted
        // that row's result, and only that put the worker back in `idle`.
        let pushed = runner.to.push(RunItem {
            row,
            usage,
            proof_timeout,
        });
        if pushed.is_err() {
            // It cannot be; if it were, the worker would never be given a
            // row again and nothing would say so.
            panic!("run queue: the ring of idle worker run-{index} was full");
        }
        self.given_at.borrow_mut()[index] = head_version;
        self.dispatched.set(self.dispatched.get() + 1);
        let in_flight = runners.len() - self.idle.borrow().len();
        if in_flight > self.max_in_flight.get() {
            self.max_in_flight.set(in_flight);
        }
        runner.shared.parking.wake();
        true
    }

    /// A worker's result arrived: the worker has no row again.
    pub(crate) fn returned(&self, done: &RunDone, head_version: u64) {
        self.idle.borrow_mut().push(done.worker);
        if self.given_at.borrow()[done.worker] != head_version {
            self.head_moved.set(self.head_moved.get() + 1);
        }
    }

    /// The workers end: a run in progress is cut off (its result is not
    /// used), and the threads are joined. A worker that has not ended
    /// after [`STOP_LIMIT`] (a host function that does not return) is
    /// reported and left behind: the node's stop does not wait for it.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        let mut runners = self.runners.borrow_mut();
        for runner in runners.iter() {
            runner.shared.parking.unpark();
        }
        let deadline = Instant::now() + STOP_LIMIT;
        for runner in runners.iter_mut() {
            let Some(thread) = runner.thread.take() else {
                continue;
            };
            while !thread.is_finished() && Instant::now() < deadline {
                // Again each time: a run that is loading a module is off
                // the clock and takes its limit back when it goes on.
                if let Some(budget) = runner.shared.budget.get() {
                    budget.expire();
                }
                runner.shared.parking.unpark();
                std::thread::sleep(Duration::from_millis(2));
            }
            if thread.is_finished() {
                let _ = thread.join();
            } else {
                (self.logger)(
                    Level::Error,
                    &format!(
                        "run queue: worker run-{} did not stop in {STOP_LIMIT:?}; the node stops without it",
                        runner.shared.index
                    ),
                );
            }
        }
    }

    /// For `/native/admin/rs/threads`.
    pub fn json(&self) -> String {
        let runners = self.runners.borrow();
        let threads: Vec<String> = runners
            .iter()
            .map(|r| r.shared.stats.json("run", r.shared.index, r.shared.cut()))
            .collect();
        format!(
            "{{\"threads\":{},\"inFlight\":{},\"maxInFlight\":{},\"dispatched\":{},\"headMoved\":{},\"workers\":[{}]}}",
            runners.len(),
            runners.len() - self.idle.borrow().len(),
            self.max_in_flight.get(),
            self.dispatched.get(),
            self.head_moved.get(),
            threads.join(",")
        )
    }
}

impl Drop for RunPool {
    fn drop(&mut self) {
        self.stop();
    }
}

/// A worker's loop.
fn runner(args: RunnerArgs) {
    args.shared.parking.attach();
    // (No socket outlives a run here: the worker is not one of the threads
    // operations on sockets are posted to.)
    let exec = match LocalExec::new(
        &args.local,
        args.usage.clone(),
        args.limits.clone(),
        &args.clock,
        args.number,
        true,
        args.executor.clone(),
        &args.router,
        None,
    ) {
        Ok(exec) => {
            let _ = args.shared.budget.set(exec.budget().clone());
            let _ = args.started.send(Ok(()));
            exec
        }
        Err(e) => {
            let _ = args
                .started
                .send(Err(format!("run-{}: {e}", args.shared.index)));
            return;
        }
    };
    let stats = &args.shared.stats;
    // After its last run the worker parks briefly twice, to let go of the
    // published values it read (`LocalExec::idle`), and then for `PARK` at
    // a time.
    let mut idle_rounds = 0u8;
    while !args.stop.load(Ordering::SeqCst) {
        let Some(item) = args.from.pop() else {
            let timeout = if idle_rounds < 2 {
                Duration::from_millis(250)
            } else {
                PARK
            };
            args.shared.parking.park_unless(
                || !args.from.is_empty() || args.stop.load(Ordering::SeqCst),
                timeout,
            );
            if idle_rounds < 2 && args.from.is_empty() {
                idle_rounds += 1;
                exec.idle();
            }
            continue;
        };
        idle_rounds = 0;
        let RunItem {
            row,
            usage,
            proof_timeout,
        } = item;
        let started = Instant::now();
        // A panic in a run is not survived: what the run left of this
        // thread's state is unknown, and a worker that ended quietly would
        // leave its row running and the node with one worker fewer for
        // good. It is reported and given to the node thread, which panics
        // with it as it would have had the run been its own: the node
        // stops, visibly.
        let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            run_here(&exec, &row, proof_timeout, usage.as_ref())
        }));
        let result = match ran {
            Ok(ran) => ran,
            Err(payload) => {
                let what = payload
                    .downcast_ref::<&str>()
                    .map(|s| s.to_string())
                    .or_else(|| payload.downcast_ref::<String>().cloned())
                    .unwrap_or_else(|| "a panic that is not a text".to_string());
                let text = format!(
                    "run queue: worker run-{} panicked in run {} ({}::{}): {what}; the node stops",
                    args.shared.index, row.id, row.action.service, row.action.method
                );
                (args.local.logger)(Level::Critical, &text);
                let _ = args.executor.post(Box::new(move |_| panic!("{text}")));
                // (The thread's contexts are not used again, and not
                // dropped: they may be what is broken.)
                std::mem::forget(exec);
                return;
            }
        };
        stats.ran(started.elapsed().as_nanos() as u64);
        exec.mirror(stats);
        let timed_out = psinode_native::Error::Timeout.to_string();
        if let Ok((action, continued)) = &result {
            if action.as_deref() == Some(timed_out.as_str()) {
                bump(&stats.timeouts, 1);
            }
            if *continued {
                bump(&stats.continuations, 1);
            }
        }
        let done = RunDone {
            worker: args.shared.index,
            id: row.id,
            result: result.map(|_| ()),
            flags: exec.node.take_thread_flags(),
        };
        if !args
            .executor
            .post(Box::new(move |node| node.run_done(done)))
        {
            // The node has stopped.
            break;
        }
    }
    exec.shutdown();
}

/// The row on this worker: its action, then its continuation. `Ok`: the
/// action's failure, if it failed, and that the continuation ran.
fn run_here(
    exec: &LocalExec,
    row: &RunRow,
    proof_timeout: Option<Duration>,
    usage: Option<&UsageHandle>,
) -> Result<(Option<String>, bool), String> {
    let system = &exec.node.system;
    let db = &system.shared_database;
    db.begin_run();
    exec.mark_active();
    let result = (|| -> psinode_native::Result<(Option<String>, bool)> {
        #[cfg(feature = "test-faults")]
        match fault::take() {
            fault::CONTEXT => {
                return Err(psinode_native::Error::msg(
                    "test fault: no context for this run",
                ))
            }
            fault::PANIC => panic!("test fault: a panic in a run"),
            _ => {}
        }
        // The head as this thread reads it now; the run finishes on it.
        let bc = BlockContext::new(system, db.get_head(), exec.node.writer.clone(), true)?;
        bc.start(None, AccountNumber::default(), 0, 0)?;
        let (action, _continuation) = run_row(&bc, row, proof_timeout, usage);
        Ok((action.error.map(|e| e.to_string()), true))
    })();
    // What the continuation's sockets posted (none outlives a run here).
    exec.node.drain_local();
    // What the run logged through the worker's log socket.
    exec.finish_logs(true);
    result.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;

    /// The wake-up of a worker is not lost ([`Parking`]): a sleeper that
    /// parks for a minute at a time (so that a lost wake-up shows) and a
    /// waker that pushes just as the sleeper goes to sleep, 300,000 times;
    /// every value is taken within seconds of its push.
    #[test]
    fn a_push_always_wakes_the_sleeper() {
        const ROUNDS: u64 = 300_000;
        let (to, from) = ring::<u64>(1);
        let parking = Arc::new(Parking::new());
        let taken = Arc::new(AtomicU64::new(0));
        let sleeper = {
            let (parking, taken) = (parking.clone(), taken.clone());
            std::thread::spawn(move || {
                parking.attach();
                let mut next = 0;
                while next < ROUNDS {
                    match from.pop() {
                        Some(value) => {
                            assert_eq!(value, next);
                            next += 1;
                            taken.store(next, Ordering::SeqCst);
                        }
                        None => parking.park_unless(|| !from.is_empty(), Duration::from_secs(60)),
                    }
                }
            })
        };
        let mut waited = 0u32;
        for round in 0..ROUNDS {
            // Push when the sleeper has taken the last value and is on its
            // way to sleep: at once, or a few hundred nanoseconds later
            // (the window is between its look at the ring and its park).
            for _ in 0..(round % 7) * 40 {
                std::hint::spin_loop();
            }
            to.push(round).expect("the sleeper took the last value");
            parking.wake();
            let pushed = Instant::now();
            while taken.load(Ordering::SeqCst) != round + 1 {
                if pushed.elapsed() > Duration::from_secs(10) {
                    panic!("round {round}: the value was pushed and the sleeper did not wake");
                }
                waited += 1;
                if waited.is_multiple_of(64) {
                    std::thread::yield_now();
                } else {
                    std::hint::spin_loop();
                }
            }
        }
        sleeper.join().unwrap();
    }
}
