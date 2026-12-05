//! The run queue's workers (C++ `WasmThreadPool`, `RunQueue.cpp`): the
//! threads that execute the action of a posted `speculative` or `verify`
//! run, so that the node thread, which applies blocks, does not.
//!
//! # Which thread does what
//!
//! * The **node thread** owns the run queue (`psinode_native::run_queue`):
//!   it takes the next row, and if the row is for a worker and a worker is
//!   free it gives the row to that worker ([`RunPool::dispatch`]). When the
//!   result comes back ([`crate::node::Node::run_done`], a job of the
//!   node's queue like any other) it runs the row's continuation, which
//!   writes node-local rows and answers sockets. With every worker busy
//!   such a row waits in the queue, as in the C++ when every thread of the
//!   pool is busy; `rpc` rows and the timer run on the node thread whole.
//! * A **worker** (`run-N`; `service-threads` of them, as the C++ pool) has
//!   the equipment of a query worker ([`LocalExec`]): a database handle
//!   attached to the store with a read session and readers of the published
//!   head and node-local databases of its own, a system context, a module
//!   cache over the process's loaded modules, and a time budget. It runs
//!   the row's action on the head it reads when the run starts
//!   (`run_queue::run_action`) and posts the trace and the token to the
//!   node thread. A head that is replaced meanwhile stays alive for the run
//!   (the worker's reader holds it); the result is delivered whatever the
//!   head is by then, as in the C++.
//!
//! # What crosses threads, and how
//!
//! One ring per worker carries the row to it (single producer: the node
//! thread; single consumer: the worker; capacity 1, since the node thread
//! gives a worker a row only when it has none). The result returns through
//! the node's job queue ([`crate::node::Executor`]), which is what wakes
//! the node's loop. No lock is taken per run by either side, and nothing is
//! shared between two workers. A worker with nothing to do parks; the node
//! thread unparks it when it pushed a row.
//!
//! # What a run on a worker can touch
//!
//! Nothing outside its thread. Changes of the chain's state are kept aside
//! in the worker's `Database` and dropped with it (as on the node thread: a
//! speculative run never writes to the store). The node-local databases of
//! a speculative run are empty ones of its own
//! (`checkout_empty_subjective`); what it writes there is kept aside in the
//! worker's `Database` too and dropped. A proof reads no database. The
//! worker's socket set has only its own log socket, whose records are held
//! and written when the run's result is used.
//!
//! Anything else (a write of a published node-local row, a socket that is
//! not the worker's, making trees) fails where it would take effect and
//! marks the run "needs the node thread", as for a query
//! (`psinode-native`, `db.rs`). No service of this tree does that in a
//! speculative or verify run. If one did, nothing of the run would have
//! left the worker, and the node thread runs the row itself from the start,
//! as it did before there were workers: counted (`fellBack`) and logged,
//! because it puts a speculative run on the thread that applies blocks.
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
use crate::node::{Executor, Level};
use crate::ring::{ring, Consumer, Producer};
use crate::threads::{bump, LocalConfig, LocalExec, ThreadStats};
use psibase::{AccountNumber, RunRow};
use psinode_native::block_context::BlockContext;
use psinode_native::budget::{BudgetClock, ThreadBudget};
use psinode_native::run_queue::{run_action, ActionResult};
use psinode_native::usage_meter::{UsageHandle, UsageMeter};
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// A row for a worker.
struct RunItem {
    row: RunRow,
    usage: Option<UsageHandle>,
    proof_timeout: Option<Duration>,
}

/// A worker's answer.
pub struct RunDone {
    pub(crate) worker: usize,
    pub(crate) row: RunRow,
    /// `None`: the run needs the node thread (the module text); nothing of
    /// it is visible anywhere.
    pub(crate) result: Option<ActionResult>,
}

/// What every thread shares of one worker.
pub struct RunnerShared {
    pub index: usize,
    /// The worker's own block of counters (it alone writes them).
    pub stats: ThreadStats,
    parked: AtomicBool,
    thread: OnceLock<std::thread::Thread>,
    budget: OnceLock<Arc<ThreadBudget>>,
}

impl RunnerShared {
    fn unpark(&self) {
        if let Some(thread) = self.thread.get() {
            thread.unpark();
        }
    }
    /// A row was pushed into the worker's ring.
    fn wake(&self) {
        // The worker raises `parked` and then looks at its ring again; the
        // push happened before this load: one of the two sees the other
        // (both SeqCst).
        if self.parked.load(Ordering::SeqCst) {
            self.unpark();
        }
    }
}

struct Runner {
    shared: Arc<RunnerShared>,
    to: Producer<RunItem>,
    thread: Option<JoinHandle<()>>,
}

pub struct RunPoolConfig {
    /// How many workers (`service-threads`). At least 1.
    pub threads: usize,
    pub local: LocalConfig,
    pub usage: Option<Arc<UsageMeter>>,
    pub limits: Arc<Limits>,
    /// The node's budget clock (the server's): a run is cut off at most
    /// one of its ticks after its limit.
    pub clock: Arc<BudgetClock>,
    /// The way back onto the node thread.
    pub executor: Arc<dyn Executor>,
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
    /// Rows a worker gave back for the node thread to run.
    fell_back: Cell<u64>,
    /// Rows given to a worker; the most that were with workers at once;
    /// results that arrived after the head they were given out under had
    /// been replaced; the head's version when each worker got its row.
    dispatched: Cell<u64>,
    max_in_flight: Cell<usize>,
    head_moved: Cell<u64>,
    given_at: RefCell<Vec<u64>>,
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
                parked: AtomicBool::new(false),
                thread: OnceLock::new(),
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
                Err(_) => failure = failure.or(Some("a worker of the run queue ended as it started".into())),
            }
        }
        let pool = RunPool {
            idle: RefCell::new((0..runners.len()).rev().collect()),
            runners: RefCell::new(runners),
            stop,
            fell_back: Cell::new(0),
            dispatched: Cell::new(0),
            max_in_flight: Cell::new(0),
            head_moved: Cell::new(0),
            given_at: RefCell::new(vec![0; n]),
            _clock: clock,
        };
        match failure {
            Some(e) => {
                pool.stop();
                Err(format!("the run queue's workers (service-threads = {n}) could not start: {e}"))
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
        debug_assert!(pushed.is_ok(), "an idle worker's ring was full");
        self.given_at.borrow_mut()[index] = head_version;
        self.dispatched.set(self.dispatched.get() + 1);
        let in_flight = runners.len() - self.idle.borrow().len();
        if in_flight > self.max_in_flight.get() {
            self.max_in_flight.set(in_flight);
        }
        runner.shared.wake();
        pushed.is_ok()
    }

    /// A worker's result arrived: the worker has no row again.
    pub(crate) fn returned(&self, done: &RunDone, head_version: u64) {
        self.idle.borrow_mut().push(done.worker);
        if self.given_at.borrow()[done.worker] != head_version {
            self.head_moved.set(self.head_moved.get() + 1);
        }
        if done.result.is_none() {
            self.fell_back.set(self.fell_back.get() + 1);
        }
    }

    pub fn fell_back(&self) -> u64 {
        self.fell_back.get()
    }

    /// The workers end: a run in progress is cut off (its result is not
    /// used), and the threads are joined.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        let mut runners = self.runners.borrow_mut();
        for runner in runners.iter() {
            runner.shared.unpark();
        }
        for runner in runners.iter_mut() {
            let Some(thread) = runner.thread.take() else {
                continue;
            };
            while !thread.is_finished() {
                // Again each time: a run that is loading a module is off
                // the clock and takes its limit back when it goes on.
                if let Some(budget) = runner.shared.budget.get() {
                    budget.expire();
                }
                runner.shared.unpark();
                std::thread::sleep(Duration::from_millis(2));
            }
            let _ = thread.join();
        }
    }

    /// For `/native/admin/rs/threads`.
    pub fn json(&self) -> String {
        let runners = self.runners.borrow();
        let threads: Vec<String> = runners
            .iter()
            .map(|r| {
                r.shared
                    .stats
                    .json("run", r.shared.index, r.shared.budget.get().map_or(0, |b| b.cut()))
            })
            .collect();
        format!(
            "{{\"threads\":{},\"inFlight\":{},\"maxInFlight\":{},\"dispatched\":{},\"headMoved\":{},\"fellBack\":{},\"workers\":[{}]}}",
            runners.len(),
            runners.len() - self.idle.borrow().len(),
            self.max_in_flight.get(),
            self.dispatched.get(),
            self.head_moved.get(),
            self.fell_back.get(),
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
    let _ = args.shared.thread.set(std::thread::current());
    let exec = match LocalExec::new(&args.local, args.usage.clone(), args.limits.clone(), &args.clock, args.number, true) {
        Ok(exec) => {
            let _ = args.shared.budget.set(exec.budget().clone());
            let _ = args.started.send(Ok(()));
            exec
        }
        Err(e) => {
            let _ = args.started.send(Err(format!("run-{}: {e}", args.shared.index)));
            return;
        }
    };
    let stats = &args.shared.stats;
    // Parks with a timeout twice after its last run, to let go of the
    // published values it read (`LocalExec::idle`), and then for good.
    let mut idle_rounds = 0u8;
    while !args.stop.load(Ordering::SeqCst) {
        let Some(item) = args.from.pop() else {
            args.shared.parked.store(true, Ordering::SeqCst);
            if args.from.is_empty() && !args.stop.load(Ordering::SeqCst) {
                if idle_rounds < 2 {
                    std::thread::park_timeout(Duration::from_millis(250));
                    if args.from.is_empty() {
                        idle_rounds += 1;
                        exec.idle();
                    }
                } else {
                    std::thread::park();
                }
            }
            args.shared.parked.store(false, Ordering::SeqCst);
            continue;
        };
        idle_rounds = 0;
        let RunItem { row, usage, proof_timeout } = item;
        let started = Instant::now();
        let result = run_here(&exec, &row, proof_timeout, usage.as_ref());
        stats.ran(started.elapsed().as_nanos() as u64);
        exec.mirror(stats);
        match &result {
            Some(done) if matches!(&done.trace.error, Some(e) if e == &psinode_native::Error::Timeout.to_string()) => {
                bump(&stats.timeouts, 1)
            }
            Some(_) => {}
            None => {
                bump(&stats.needs_node, 1);
                (args.local.logger)(
                    Level::Warning,
                    &format!(
                        "run {} ({}::{}) could not be executed on a worker of the run queue; the node thread runs it",
                        row.id, row.action.service, row.action.method
                    ),
                );
            }
        }
        let done = RunDone {
            worker: args.shared.index,
            row,
            result,
        };
        if !args.executor.post(Box::new(move |node| node.run_done(done))) {
            // The node has stopped.
            break;
        }
    }
    exec.shutdown();
}

/// The row's action on this worker. `None`: it needs the node thread.
fn run_here(
    exec: &LocalExec,
    row: &RunRow,
    proof_timeout: Option<Duration>,
    usage: Option<&UsageHandle>,
) -> Option<ActionResult> {
    let system = &exec.node.system;
    let db = &system.shared_database;
    db.clear_needs_node();
    exec.mark_active();
    let result = (|| -> psinode_native::Result<ActionResult> {
        // The head as this thread reads it now; the run finishes on it.
        let bc = BlockContext::new(system, db.get_head(), exec.node.writer.clone(), true)?;
        bc.start(None, AccountNumber::default(), 0, 0)?;
        Ok(run_action(&bc, row, proof_timeout, usage))
    })();
    let needs_node = db.needs_node() || system.wasm_cache.take_deferred();
    // Nothing of a run stays: a socket its context did not close, and that
    // socket's row.
    if exec.node.sockets.count() > 1 {
        exec.node.sockets.clear_thread();
        db.clear_thread_rows();
    }
    let result = match result {
        Ok(done) if !needs_node => Some(done),
        // (A context that cannot be made here is the node thread's to
        // report, as it always has.)
        _ => None,
    };
    exec.finish_logs(result.is_some());
    result
}
