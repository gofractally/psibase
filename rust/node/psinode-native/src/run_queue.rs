//! `RunQueue.{hpp,cpp}` and the entries of `BlockContext.cpp` that run what
//! a node-local service posted: `callRun` (a `RunRow`, table 15 of
//! `nativeSubjective`, then its continuation), `callTimer` (the `TimerRow`,
//! table 19 of `nativeSession`), `execAsyncAction` and `execAsyncExport`.
//!
//! # What a run is
//!
//! A service posts a run by writing a `RunRow` (`x-run`); the write sets
//! the run-queue callback flag of its section and the node is told when
//! the section is published ([`DatabaseCallbacks::run_queue`]). The node
//! takes the row with the lowest id not below the one it took last (then
//! wraps), runs the row's action in the row's mode on the head state with
//! the row's time limit, and then runs the row's continuation in `rpc`
//! mode with `(id, trace, token)`. The continuation, not the node, removes
//! the row. The timer row is looked at first: when its expiration (on the
//! monotonic clock services read with `clockTimeGet(1)`) has passed, its
//! action runs in `rpc` mode.
//!
//! * `verify`: the action is a claim's `verifySys`; the limit is the
//!   node's proof timeout if it has one.
//! * `verifyTransaction`: the row holds a pushed transaction, and its
//!   action is not run: the node checks all the transaction's claims
//!   under the budget the transaction states (`check_transaction`).
//!   The limit, likewise, is of each claim's run.
//! * `speculative`: a transaction is tried; it runs in `transaction` mode
//!   on empty node-local databases that are thrown away.
//! * `rpc`: an ordinary callback.
//!
//! # Threads
//!
//! The C++ runs these on `--service-threads` threads (`WasmThreadPool`),
//! each with its own system context, woken through a condition variable;
//! the row's action and its continuation run on the same thread, and what
//! they do to the node-local databases is serialized by those databases'
//! mutex.
//!
//! Here the queue is one thread's (the thread that owns the HTTP side's
//! `Node`): it takes the rows ([`RunQueue::take`]), so the cursor and the
//! set of running ids need no lock. A row is run in two halves, both on the
//! thread the row was given to, as in the C++:
//!
//! * [`run_action`]: the row's action. For a `speculative` or a `verify`
//!   row it writes nothing that outlives it (a speculative run is on empty
//!   node-local databases that are thrown away, a proof reads no database);
//!   nor does the check of a `verifyTransaction` row.
//! * [`run_continuation`]: the row's continuation with that result
//!   ([`ActionResult`]), in `rpc` mode, on the head the thread reads then.
//!   It writes node-local rows (it removes the run's row, and
//!   `r-transact`'s records) in sections of its own, like any service code
//!   on any thread, and answers sockets, which are other threads'
//!   (`socket.rs`, `SocketRouter`).
//!
//! The node gives `speculative`, `verify` and `verifyTransaction` rows to
//! a pool of at most two workers (`psinode-http`, `run_pool.rs`), each of
//! which runs both halves ([`run_row`]) and tells the queue's thread that
//! the row has ended ([`RunQueue::release`]). Which thread runs a row is decided by the row's
//! mode before the run starts, never by how the run goes. `rpc` rows and the
//! timer run whole on the queue's thread ([`RunQueue::run_taken`]), as does
//! everything where there is no pool ([`RunQueue::run_one`]: a tool, a
//! test).
//!
//! The one thing no such thread can do is make trees of changes to the
//! chain's state (`db.rs`, `NO_TREES_HERE`): revisions are written by the
//! thread that executes blocks, and no run needs one.
//!
//! [`DatabaseCallbacks::run_queue`]: crate::db::DatabaseCallbacks

use crate::action_context::empty_action_trace;
use crate::block_context::BlockContext;
use crate::db::{Database, WriterPtr};
use crate::db_mode::DbMode;
use crate::error::{Error, Result};
use crate::system_context::SystemContext;
use crate::transaction_context::{monotonic_nanos, TransactionContext};
use crate::usage::UsageField;
use psibase as nt;
use psibase::{
    AccountNumber, Action, Checksum256, RunMode, RunRow, SignedTransaction, TimerRow,
    TransactionTrace,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// What the action of a row ended with ([`run_action`]): everything its
/// continuation is given. Plain data: it crosses threads.
#[derive(Debug, Clone)]
pub struct ActionResult {
    pub trace: TransactionTrace,
    /// The run token (`VerifyTokenData`, 32 bytes), made with the verify
    /// context of the state the action ran on. Of a row of the mode
    /// `verifyTransaction`: the tokens of the claims' runs in the order
    /// of the claims, 32 bytes each, and no byte where the transaction
    /// was refused. An error here is the continuation's failure, as when
    /// the C++ makes the token inside the continuation's `try`.
    pub token: Result<psibase::RunToken>,
}

/// What [`RunQueue::take`] took.
pub enum Taken {
    /// Nothing to run. Look again when the queue is notified, or at the
    /// timer's expiration if there is one.
    Idle {
        timer_at_micros: Option<i64>,
    },
    /// The next row is one for a worker and the caller said none is free
    /// (C++: every thread of the pool is busy). It was not taken. Look
    /// again when a worker is free.
    Held {
        timer_at_micros: Option<i64>,
    },
    Timer(TimerRow),
    /// The row is marked running until [`RunQueue::finish`] or
    /// [`RunQueue::run_taken`] has run its continuation.
    Run(RunRow),
}

/// Whether a row's action may run on a thread that is not the node thread:
/// see the module documentation.
pub fn runs_on_a_worker(row: &RunRow) -> bool {
    row.mode == RunMode::SPECULATIVE
        || row.mode == RunMode::VERIFY
        || row.mode == RunMode::VERIFY_TRANSACTION
}

/// What [`RunQueue::run_one`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Polled {
    /// An item ran; there may be more.
    Ran,
    /// Nothing to run. Look again when the queue is notified, or at the
    /// timer's expiration if there is one (microseconds on the clock of
    /// [`monotonic_nanos`]).
    Idle { timer_at_micros: Option<i64> },
}

/// What happened to the last item, for whoever logs it (the C++ logs the
/// trace on the `transaction` channel).
pub struct RunReport {
    pub what: String,
    pub trace: TransactionTrace,
}

pub struct RunQueue {
    next: Cell<u64>,
    /// C++ `Impl::running`: the rows that were taken and whose continuation
    /// has not run. Only the node thread takes rows, so no lock.
    running: RefCell<Vec<u64>>,
    timer_running: Cell<bool>,
    /// Operator policy for asynchronous context-free proof admission only.
    proof_timeout: Option<Duration>,
    /// Rust only: given every finished run and continuation.
    pub report: Option<Box<dyn Fn(RunReport)>>,
}

enum Popped {
    None,
    Held,
    Run(RunRow),
}

impl RunQueue {
    pub fn new(proof_timeout: Option<Duration>) -> RunQueue {
        RunQueue {
            next: Cell::new(0),
            running: RefCell::new(Vec::new()),
            timer_running: Cell::new(false),
            proof_timeout,
            report: None,
        }
    }

    /// C++ `Impl::pop_impl`. `hold`: whether a row is left in the queue
    /// for now (it is for a worker and none is free).
    fn pop_run(&self, db: &Database, hold: &dyn Fn(&RunRow) -> bool) -> Result<Popped> {
        let prefix = psio::to_key(&nt::run_prefix());
        let mut search_key = psio::to_key(&nt::run_key(self.next.get()));
        let mut wrapped = false;
        loop {
            let mut kv = db.kv_greater_equal_raw(RunRow::DB, &search_key, prefix.len())?;
            if kv.is_none() && !wrapped {
                wrapped = true;
                kv = db.kv_greater_equal_raw(RunRow::DB, &prefix, prefix.len())?;
            }
            let Some(kv) = kv else {
                self.next.set(0);
                return Ok(Popped::None);
            };
            let skip = |key: &[u8]| {
                let mut next = key.to_vec();
                next.push(0);
                next
            };
            if psio::validate_pssz::<RunRow>(&kv.value).is_err() {
                search_key = skip(&kv.key);
                continue;
            }
            let row: RunRow = psio::from_pssz_trusted(&kv.value);
            if psio::to_key(&nt::run_key(row.id)) != kv.key {
                search_key = skip(&kv.key);
                continue;
            }
            if self.running.borrow().contains(&row.id) {
                // (C++: "TODO: Don't ignore available rows in the middle
                // of the running set.") The queue is looked at again when
                // a running row has finished.
                return Ok(Popped::None);
            }
            if hold(&row) {
                return Ok(Popped::Held);
            }
            self.next.set(row.id.wrapping_add(1));
            self.running.borrow_mut().push(row.id);
            return Ok(Popped::Run(row));
        }
    }

    /// C++ `Impl::popTimer`.
    fn pop_timer(
        &self,
        db: &Database,
        next_expiration: &mut Option<i64>,
    ) -> Result<Option<TimerRow>> {
        if self.timer_running.get() {
            return Ok(None);
        }
        let Some(row) = db.kv_get_raw(TimerRow::DB, &psio::to_key(&nt::timer_key()))? else {
            return Ok(None);
        };
        if psio::validate_pssz::<TimerRow>(&row).is_err() {
            return Ok(None);
        }
        let timer: TimerRow = psio::from_pssz_trusted(&row);
        let expiration = timer.expiration.ticks();
        if expiration < (monotonic_nanos() / 1000) as i64 {
            Ok(Some(timer))
        } else {
            *next_expiration = Some(expiration);
            Ok(None)
        }
    }

    /// C++ `Impl::pop`, without its wait: the timer if it is due, else the
    /// next row. `hold`: see [`Taken::Held`].
    pub fn take(
        &self,
        system: &SystemContext,
        writer: &WriterPtr,
        hold: &dyn Fn(&RunRow) -> bool,
    ) -> Result<Taken> {
        let db = Database::new(
            system.shared_database.clone(),
            system.shared_database.empty_revision(),
        );
        let _session = db.start_write(writer.clone())?;
        let mut timer_at_micros = None;
        if let Some(timer) = self.pop_timer(&db, &mut timer_at_micros)? {
            return Ok(Taken::Timer(timer));
        }
        Ok(match self.pop_run(&db, hold)? {
            Popped::Run(row) => Taken::Run(row),
            Popped::Held => Taken::Held { timer_at_micros },
            Popped::None => Taken::Idle { timer_at_micros },
        })
    }

    fn report(&self, what: String, trace: TransactionTrace) {
        if let Some(report) = &self.report {
            report(RunReport { what, trace });
        }
    }

    fn head_context(system: &Rc<SystemContext>, writer: &WriterPtr) -> Result<Rc<BlockContext>> {
        let revision = system.shared_database.get_head();
        let bc = BlockContext::new(system, revision, writer.clone(), true)?;
        bc.start(None, AccountNumber::default(), 0, 0)?;
        Ok(bc)
    }

    /// A row that [`RunQueue::take`] gave out is not going to be run now:
    /// it is no longer marked running and is met again when the queue
    /// comes round.
    pub fn release(&self, id: u64) {
        self.running.borrow_mut().retain(|running| *running != id);
    }

    pub fn proof_timeout(&self) -> Option<Duration> {
        self.proof_timeout
    }

    /// How many taken rows are marked running (for tests and the status).
    pub fn running(&self) -> usize {
        self.running.borrow().len()
    }

    /// Runs what [`RunQueue::take`] took, whole, on this thread (C++
    /// `WasmThreadPool::Impl::run`, the body of its loop).
    pub fn run_taken(
        &self,
        system: &Rc<SystemContext>,
        writer: &WriterPtr,
        taken: Taken,
    ) -> Result<Polled> {
        match taken {
            Taken::Idle { timer_at_micros } | Taken::Held { timer_at_micros } => {
                Ok(Polled::Idle { timer_at_micros })
            }
            Taken::Run(row) => {
                let result = self.finish(system, writer, &row, None);
                result.map(|()| Polled::Ran)
            }
            Taken::Timer(row) => {
                let bc = Self::head_context(system, writer)?;
                self.timer_running.set(true);
                let trace = call_timer(&bc, &row);
                self.timer_running.set(false);
                self.report(
                    format!("timer callback {}::{}", row.service, row.method),
                    trace,
                );
                Ok(Polled::Ran)
            }
        }
    }

    /// The end of a row that [`RunQueue::take`] gave out, on the node
    /// thread, on the head it has now. `done`: what the row's action ended
    /// with where it ran ([`run_action`] on a worker); `None`: the action
    /// runs here first. Then the continuation; the row is no longer marked
    /// running, whatever happened.
    pub fn finish(
        &self,
        system: &Rc<SystemContext>,
        writer: &WriterPtr,
        row: &RunRow,
        done: Option<ActionResult>,
    ) -> Result<()> {
        let result = (|| -> Result<()> {
            let bc = Self::head_context(system, writer)?;
            let usage = run_usage(&bc, row, done.is_none());
            // Counted here, once, wherever the action ran (a row a worker
            // gave back runs here and is still one run).
            count_run(usage.as_ref(), row);
            let done = match done {
                Some(done) => done,
                None => run_action(&bc, row, self.proof_timeout, usage.as_ref()),
            };
            self.report(action_report(row, &done), done.trace.clone());
            deliver(&bc, row, done, usage.as_ref(), &|what, trace| {
                self.report(what, trace)
            });
            Ok(())
        })();
        self.running.borrow_mut().retain(|id| *id != row.id);
        result
    }

    /// Runs at most one item, whole, on this thread.
    pub fn run_one(&self, system: &Rc<SystemContext>, writer: &WriterPtr) -> Result<Polled> {
        let taken = self.take(system, writer, &|_| false)?;
        self.run_taken(system, writer, taken)
    }
}

/// The identity a run is charged to (usage metering): the one that posted
/// it. Set as the block context's, so that what the context posts in turn
/// inherits it. `begins`: the run begins here, so the meter's quota is
/// enforced (once per run: [`origin`] has done it for a row that was given
/// to a worker).
pub fn run_usage(
    bc: &Rc<BlockContext>,
    row: &RunRow,
    begins: bool,
) -> Option<crate::usage_meter::UsageHandle> {
    let usage = bc.system_context.usage_meter().and_then(|meter| {
        let usage = meter.run_origin(row.id);
        if begins {
            meter.enforce_quota(usage.as_ref());
        }
        usage
    });
    if let Some(usage) = &usage {
        *bc.usage.borrow_mut() = Some(usage.clone());
    }
    usage
}

/// A row is about to be given to a worker: the identity it is charged to,
/// with the quota enforced. On the node thread (the meter's map of origins
/// is behind a mutex; the workers do not take it).
pub fn origin(system: &SystemContext, row: &RunRow) -> Option<crate::usage_meter::UsageHandle> {
    let meter = system.usage_meter()?;
    let usage = meter.run_origin(row.id);
    meter.enforce_quota(usage.as_ref());
    usage
}

/// Counts the run itself, once, where it begins. (A row of the mode
/// `verifyTransaction` is as many verify runs as claims it came to: they
/// are counted where they are made, `check_transaction`.)
pub fn count_run(usage: Option<&crate::usage_meter::UsageHandle>, row: &RunRow) {
    if let Some(usage) = usage {
        if row.mode == RunMode::SPECULATIVE {
            usage.add(UsageField::TrxPushed, 1);
        } else if row.mode == RunMode::VERIFY {
            usage.add(UsageField::VerifyRuns, 1);
        }
    }
}

/// The line a posted run is reported by. A run in the mode `verify` names
/// code by its hash and no service: its line names the code by its whole
/// hash, written as the line for a producer's signature writes a code's
/// hash (`fork_db.rs`). Every other run is named by its service.
fn action_report(row: &RunRow, done: &ActionResult) -> String {
    if row.mode == RunMode::VERIFY_TRANSACTION {
        // (the row names no service and no method: its action is not run)
        return format!(
            "async check of a transaction's claims{}",
            if done.trace.error.is_some() {
                " failed"
            } else {
                " succeeded"
            }
        );
    }
    let code = (row.mode == RunMode::VERIFY)
        .then(|| nt::code_named(&row.action).ok())
        .flatten();
    format!(
        "async {}::{}{}",
        match code {
            Some((code, _)) => psio::hex::to_hex(code),
            None => row.action.service.to_string(),
        },
        row.action.method,
        if done.trace.error.is_some() {
            " failed"
        } else {
            " succeeded"
        }
    )
}

/// THE TRACE OF A POSTED RUN THAT HAS ENDED, as the node hands it on: the
/// trace the run made, with one empty action where the run made none, and
/// the error where it failed. The replay tool asks this too for a run it
/// makes again: it has no second form of it.
pub fn finish_trace(tc: &TransactionContext, result: &Result<()>) -> TransactionTrace {
    if result.is_err() {
        tc.set_failed();
    }
    let mut trace = tc.take_trace();
    if trace.action_traces.is_empty() {
        // (C++: the action's trace is made before anything can fail)
        trace.action_traces.push(empty_action_trace());
    }
    if let Err(e) = result {
        crate::error::fail_trace(&mut trace, &e);
    }
    trace
}

/// C++ `BlockContext::callRun`, its first half: the row's action in the
/// row's mode, under the row's time limit. `usage`: whom its time is
/// charged to. On a thread with a time budget (`budget.rs`: a worker) the
/// budget is the limit; elsewhere the context's watchdog.
///
/// A `speculative` or `verify` action leaves nothing behind but the
/// result, so this half may run on a thread that is not the node thread
/// (the module documentation).
pub fn run_action(
    bc: &Rc<BlockContext>,
    row: &RunRow,
    proof_timeout: Option<Duration>,
    usage: Option<&crate::usage_meter::UsageHandle>,
) -> ActionResult {
    let Some(writer) = bc.writer.clone() else {
        return ActionResult {
            trace: TransactionTrace {
                action_traces: vec![empty_action_trace()],
                error: None,
                cause: None,
            },
            token: Err(Error::msg("block context has no writer")),
        };
    };
    if row.mode == RunMode::VERIFY_TRANSACTION {
        // (the row's action is not run: it holds the transaction)
        return check_transaction(bc, row, &writer, proof_timeout, usage);
    }
    let action = row.action.clone();
    let mode = match row.mode {
        RunMode::VERIFY => DbMode::verify(),
        RunMode::SPECULATIVE => DbMode::transaction(),
        // (C++ default: "Wrong run mode should be caught earlier")
        _ => DbMode::rpc(),
    };
    // WHAT THE TOKEN OF A CLAIM'S RUN IS MADE OVER besides its action
    // (doc/consensus/claims-build.md, 4.5). A run that made no call: the
    // claim's code and the limits for proofs, the bytes it has always
    // been. A run that made a call and ACCEPTED (`calls`): those, the
    // limit of open calls it was held to and each code it called
    // (`BlockContext::claim_calling_context`). A run that made a call and
    // did not accept (`made_call` alone): a value no check of a claim
    // expects, as before.
    let token_of = |failed: bool, made_call: bool, calls: Option<&Calls>| -> Result<Checksum256> {
        let _session = bc.db.start_write(writer.clone())?;
        let context = if row.mode == RunMode::VERIFY {
            // (the hash is taken out of the row's action by the library's
            // one function. An action that is none, and code the chain
            // does not hold: the run failed, in the root's words or in
            // the claim's, and no check expects the token of a failure)
            match (psibase::code_named(&action), calls) {
                (Err(_), _) => None,
                (Ok((named, _)), Some(calls)) => {
                    bc.claim_calling_context(&named, calls.depth_limit, &calls.called)?
                }
                (Ok((named, _)), None) => bc.claim_run_context(&named, made_call)?,
            }
            .unwrap_or([0u8; 32].into())
        } else {
            [0u8; 32].into()
        };
        Ok(crate::block_context::run_token(
            !failed, row.mode, &action, context,
        ))
    };
    if let Some(usage) = usage {
        if bc.usage.borrow().is_none() {
            *bc.usage.borrow_mut() = Some(usage.clone());
        }
    }
    let budget = bc.system_context.thread_budget.borrow().clone();

    let (trace, made_call, run, calls) = {
        let tc = TransactionContext::new(bc, Rc::new(SignedTransaction::default()), mode);
        let result = (|| -> Result<()> {
            let _session = bc.db.start_write(writer.clone())?;
            let mut max_time = Duration::from_micros(row.maxTime.ticks().max(0) as u64);
            if row.mode == RunMode::VERIFY {
                if let Some(proof_timeout) = proof_timeout {
                    max_time = proof_timeout;
                }
            }
            tc.set_watchdog(max_time);
            if let Some(budget) = &budget {
                budget.begin(Some(max_time));
            }
            if row.mode == RunMode::SPECULATIVE {
                // The limit measures the transaction's own execution:
                // compiling what it needs is outside it.
                bc.db.checkout_empty_subjective()?;
                // What it changes is never written and is held in memory:
                // bounded, the same on whichever thread this is.
                bc.db
                    .set_change_limit(Some(crate::db::SPECULATIVE_CHANGE_LIMIT));
                // The index requests it makes are run too, here, after
                // it, where this thread can (`IndexThreads::trial`): what
                // they take is what a producer allows for them.
                *bc.trial_index.borrow_mut() = Some(Vec::new());
                // A trial run decides no block and has no check of the
                // transaction's proofs in hand: the one rule that asks
                // for it (a put that changes the claim gas pair, G6) is
                // asked where the transaction is applied.
                *tc.proofs.borrow_mut() = crate::transaction_context::ProofsOf::NotJudged;
                let result = tc.exec_non_trx_action(0, action.clone());
                if result.is_ok() {
                    if let Err(e) = bc.run_trial_index() {
                        log::debug!(target: "psinode", "the trial run of index requests failed: {e}");
                    }
                }
                bc.trial_index.borrow_mut().take();
                bc.db.set_change_limit(None);
                let _ = bc.db.abort_subjective();
                result
            } else {
                if row.mode == RunMode::VERIFY {
                    // (counted, like any run of a claim's code)
                    tc.count_pre_check()?;
                    crate::claim_memory::count_on_worker();
                }
                let result = tc.exec_non_trx_action(0, action.clone());
                // Over what it was given, whatever else it did
                match result {
                    Err(Error::Timeout) => Err(Error::Timeout),
                    _ if row.mode == RunMode::VERIFY && tc.claim_run().is_none() => {
                        Err(crate::transaction_context::run_over())
                    }
                    other => other,
                }
            }
        })();
        if let Some(budget) = &budget {
            // The flag is down for whatever this thread runs next. (The
            // failure, if the run was cut off, is `Error::Timeout`
            // already.)
            budget.end();
        }
        if let Some(usage) = usage {
            // The time the action ran: elapsed time, so that a stall on
            // cold data is charged (gofractally/psibase#2253), with loading
            // and compiling services taken out. For a pushed transaction
            // that part is charged too, as its own counter (C++
            // `reportSpeculativeCompile`, gofractally/psibase#2256).
            let time = tc.get_billable_time();
            if row.mode == RunMode::SPECULATIVE {
                usage.add(
                    if result.is_err() {
                        UsageField::TrialFailed
                    } else {
                        UsageField::TrialOk
                    },
                    1,
                );
                usage.add_time(UsageField::TrialNs, time);
                usage.add_time(UsageField::CompileNs, tc.unbilled_time());
            } else if row.mode == RunMode::VERIFY {
                usage.add_time(UsageField::VerifyNs, time);
            } else {
                usage.add_time(UsageField::CallbackNs, time);
            }
        }
        // What a pre-check that accepted used: the check of the claim's
        // transaction holds the claim to its budget by it, where it is
        // handed this run's token and the token stands for the run.
        let run = if row.mode == RunMode::VERIFY && result.is_ok() {
            tc.claim_run()
        } else {
            None
        };
        // WHETHER THE RUN MADE A CALL is asked of the run, and not of how
        // many codes it called: code that calls its own hash enters no
        // other code and draws the `setup` of none, and its outcome hangs
        // on the limit of open calls all the same (3.2).
        let made_call = tc.verify_made_call.get();
        let calls = (run.is_some() && made_call).then(|| Calls {
            depth_limit: tc.config.borrow().call_depth_limit(),
            called: tc.claim_called_codes.take(),
        });
        (finish_trace(&tc, &result), made_call, run, calls)
    };
    let token = token_of(trace.error.is_some(), made_call, calls.as_ref());
    // REMEMBERED: a run that accepted, and no other, with whether it made
    // a call and the codes it called (`claim_memory`).
    if let (Some(run), Ok(token)) = (run, &token) {
        let called = calls.as_ref().map(|calls| calls.called.as_slice());
        crate::claim_memory::remember_run(token, run, called);
    }
    ActionResult {
        trace,
        token: token.map(|token| token.to_vec()),
    }
}

/// A ROW OF THE MODE `verifyTransaction`: THE NODE'S OWN PRE-CHECK OF ALL
/// THE CLAIMS OF THE PUSHED TRANSACTION THE ROW HOLDS, UNDER THE BUDGET
/// THE TRANSACTION STATES (doc/consensus/claims-build.md, 4.5). The row's
/// action is not run: its data is the packed `SignedTransaction`, and the
/// node itself asks the check a block's door asks
/// (`BlockContext::pre_check_proofs`), on the head this thread reads. So
/// what a transaction pushed this way can make this node run before the
/// transaction is in a block is within the gas it states, by the rule
/// every node holds it to in a block. The service that posts the row
/// hands the node the transaction and has no part in the rule: it counts
/// no claim and adds up no run.
///
/// The row's time limit (the node's proof timeout if it has one) is of
/// each claim's run, as it was of each when a claim was a row of its own.
///
/// WHAT THE CONTINUATION IS GIVEN. The trace: the actions of the claims
/// that were run, in their order, and where the transaction was refused
/// the refusal's words, which are the check's (a sender can act on them:
/// "the budget is under the setup of its claims", "the runs together are
/// over the budget", a claim's own failure). The token: the tokens of the
/// claims' runs, 32 bytes each in the order of the claims, each standing
/// for its claim's run where the transaction is checked for a block
/// (`BlockContext::remembered_run`); no byte where the transaction was
/// refused.
fn check_transaction(
    bc: &Rc<BlockContext>,
    row: &RunRow,
    writer: &WriterPtr,
    proof_timeout: Option<Duration>,
    usage: Option<&crate::usage_meter::UsageHandle>,
) -> ActionResult {
    let limit = match proof_timeout {
        Some(proof_timeout) => proof_timeout,
        None => Duration::from_micros(row.maxTime.ticks().max(0) as u64),
    };
    let (trace, made) = match bc.db.start_write(writer.clone()) {
        Ok(_session) => check_pushed(bc, &row.action.rawData, Some(limit)),
        Err(e) => {
            let mut trace = TransactionTrace {
                action_traces: vec![empty_action_trace()],
                error: None,
                cause: None,
            };
            crate::error::fail_trace(&mut trace, &Error::from(e));
            (trace, Default::default())
        }
    };
    if let Some(usage) = usage {
        usage.add(UsageField::VerifyRuns, made.runs);
        usage.add_time(UsageField::VerifyNs, made.time);
    }
    ActionResult {
        trace,
        token: Ok(made.tokens.concat()),
    }
}

/// THE CHECK A `verifyTransaction` ROW ASKS FOR, for whoever runs such a
/// row: the node's queue (`check_transaction`) and the tester's host,
/// which runs a posted row by its mode (`psitest`). `pushed`: the packed
/// `SignedTransaction`, read by the serialization library's checked
/// reader. `limit`: the time limit of each claim's run, if there is one.
///
/// One trace: the actions of the claims that were run, in their order,
/// and what the check ended with (the refusal's words, where it refused).
/// And what the check made (`BlockContext::pre_check_proofs`).
pub fn check_pushed(
    bc: &BlockContext,
    pushed: &[u8],
    limit: Option<Duration>,
) -> (TransactionTrace, crate::block_context::PreChecked) {
    let (traces, verdict, made) = match psio::from_pssz::<SignedTransaction>(pushed) {
        Ok(pushed) => bc.pre_check_proofs(pushed.transaction.bytes(), &pushed.proofs, limit),
        Err(e) => (
            Vec::new(),
            Err(Error::msg(format!("invalid transaction: {e}"))),
            Default::default(),
        ),
    };
    (check_trace(traces, &verdict), made)
}

/// THE ONE TRACE OF A CHECK OF A TRANSACTION'S PROOFS, as a node answers a
/// transaction it is pushed: the actions of the claims that were run, in
/// their order, and what the check ended with (the refusal's words, where
/// it refused). A check that refused before any run has the one empty
/// action a posted run's trace always has (`finish_trace`).
///
/// `traces`, `verdict`: what the check gave
/// (`BlockContext::pre_check_proofs`, `BlockContext::verify_proofs`).
/// The replay tool asks this too, for the trace of a transaction that was
/// refused at this door: it has no second form of it.
pub fn check_trace<T>(traces: Vec<TransactionTrace>, verdict: &Result<T>) -> TransactionTrace {
    let mut trace = TransactionTrace {
        action_traces: Vec::new(),
        error: None,
        cause: None,
    };
    for of_claim in traces {
        trace.action_traces.extend(of_claim.action_traces);
        // (the last is the one a refusal is in)
        trace.error = of_claim.error;
        trace.cause = of_claim.cause;
    }
    if let (Err(e), None) = (verdict, &trace.error) {
        crate::error::fail_trace(&mut trace, e);
    }
    if trace.action_traces.is_empty() {
        trace.action_traces.push(empty_action_trace());
    }
    trace
}

/// Of a pre-check that made a call and accepted: the chain's limit of
/// calls open one inside another that the run was held to, and each code
/// it called, by its hash.
struct Calls {
    depth_limit: u32,
    called: Vec<crate::claim_memory::Called>,
}

/// C++ `BlockContext::callRun`, its second half: the row's continuation in
/// `rpc` mode with `(id, trace, token)`, on the thread that ran the action.
/// Its trace is returned; what happened reaches the service through the
/// call.
pub fn run_continuation(
    bc: &Rc<BlockContext>,
    row: &RunRow,
    done: ActionResult,
    usage: Option<&crate::usage_meter::UsageHandle>,
) -> TransactionTrace {
    let Some(writer) = bc.writer.clone() else {
        return TransactionTrace {
            action_traces: vec![empty_action_trace()],
            error: None,
            cause: None,
        };
    };
    let ActionResult { trace, token } = done;
    let tc = TransactionContext::new(bc, Rc::new(SignedTransaction::default()), DbMode::rpc());
    let result = (|| -> Result<()> {
        let _session = bc.db.start_write(writer.clone())?;
        let token = token?;
        // Run the continuation
        let action = Action {
            sender: AccountNumber::default(),
            service: row.continuation.service,
            method: row.continuation.method,
            // The continuation is told the outcome whatever the trace is:
            // one it could not be given whole is cut.
            rawData: psibase::pack_with_trace(&trace, |t| (row.id, t, Some(token.to_vec()))),
        };
        tc.exec_non_trx_action(0, action)
    })();
    if let Some(usage) = usage {
        usage.add_time(UsageField::CallbackNs, tc.get_billable_time());
    }
    finish_trace(&tc, &result)
}

/// A row on a worker of the run queue: its action, then its continuation,
/// both in `bc` (the head the worker read when the row came). `usage`: whom
/// the row is charged to (the queue's thread looked it up, [`origin`]). The
/// two traces, for the caller's report.
pub fn run_row(
    bc: &Rc<BlockContext>,
    row: &RunRow,
    proof_timeout: Option<Duration>,
    usage: Option<&crate::usage_meter::UsageHandle>,
) -> (TransactionTrace, TransactionTrace) {
    if let Some(usage) = usage {
        *bc.usage.borrow_mut() = Some(usage.clone());
    }
    count_run(usage, row);
    let done = run_action(bc, row, proof_timeout, usage);
    let action = done.trace.clone();
    let continuation = run_continuation(bc, row, done, usage);
    (action, continuation)
}

/// C++ `BlockContext::callRun`: the row's action in the row's mode, then
/// its continuation with the trace and a token, both on this thread.
/// Nothing is returned: what happened reaches the service through the
/// continuation.
pub fn call_run(
    bc: &Rc<BlockContext>,
    row: &RunRow,
    proof_timeout: Option<Duration>,
    report: &dyn Fn(String, TransactionTrace),
) {
    if bc.writer.is_none() {
        return;
    }
    let usage = run_usage(bc, row, true);
    count_run(usage.as_ref(), row);
    let done = run_action(bc, row, proof_timeout, usage.as_ref());
    report(action_report(row, &done), done.trace.clone());
    deliver(bc, row, done, usage.as_ref(), report);
}

/// The continuation, and what follows if it fails (C++ `callRun`). The
/// continuation is what tells the service that posted the run how it ended,
/// and what takes the row out of the queue. If it fails the row would be
/// met again when the queue comes round and the action run again, for as
/// long as the row is there: for a transaction's trial run, until the
/// transaction expires, with nobody told why (gofractally/psibase#2409). So
/// a continuation is given a second chance with the outcome alone (the
/// token is of the outcome; a trace it could not take is cut). False if it
/// fails again: the node then removes the row itself. Nothing is remembered,
/// and whoever posted the run finds no row (x-run's cancel takes that as
/// cancelled).
pub fn deliver(
    bc: &Rc<BlockContext>,
    row: &RunRow,
    done: ActionResult,
    usage: Option<&crate::usage_meter::UsageHandle>,
    report: &dyn Fn(String, TransactionTrace),
) -> bool {
    let attempt = |done: ActionResult| {
        let continuation = run_continuation(bc, row, done, usage);
        let failed = continuation.error.as_ref().map(|e| e.to_string());
        report(
            format!(
                "async continuation {}::{}{}",
                row.continuation.service,
                row.continuation.method,
                if failed.is_some() {
                    " failed"
                } else {
                    " succeeded"
                }
            ),
            continuation,
        );
        failed
    };
    // (A token that could not be made is the node's failure, not the
    // continuation's: there is no outcome to give. As before, the row
    // stays.)
    let Ok(token) = &done.token else {
        attempt(done);
        return true;
    };
    let token = token.clone();
    let outcome = done.trace.clone();
    let Some(failed) = attempt(done) else {
        return true;
    };
    let cut = outcome.cut(&format!(
        "was refused by the continuation of its run ({failed})"
    ));
    if attempt(ActionResult {
        trace: cut,
        token: Ok(token),
    })
    .is_none()
    {
        return true;
    }
    // "... failed with the outcome alone: the run is removed"
    if let Some(writer) = &bc.writer {
        let removed = bc.system_context.shared_database.kv_remove_subjective(
            writer,
            RunRow::DB,
            &psio::to_key(&nt::run_key(row.id)),
        );
        if let Err(e) = removed {
            report(
                format!("run {} could not be removed: {e}", row.id),
                TransactionTrace {
                    action_traces: vec![empty_action_trace()],
                    error: Some(e.to_string().into()),
                    cause: Some(12),
                },
            );
        }
    }
    false
}

/// C++ `BlockContext::callTimer`.
pub fn call_timer(bc: &Rc<BlockContext>, row: &TimerRow) -> TransactionTrace {
    let tc = TransactionContext::new(bc, Rc::new(SignedTransaction::default()), DbMode::rpc());
    let result = (|| -> Result<()> {
        let writer = bc
            .writer
            .clone()
            .ok_or_else(|| Error::msg("block context has no writer"))?;
        let _session = bc.db.start_write(writer)?;
        let action = Action {
            sender: AccountNumber::default(),
            service: row.service,
            method: row.method,
            rawData: psio::to_pssz(&()),
        };
        tc.exec_non_trx_action(0, action)
    })();
    finish_trace(&tc, &result)
}

/// Rust only (the C++ node has no outlet for marked events,
/// gofractally/psibase#2857): an action the node itself calls on a
/// node-local service, on the head state, in `rpc` mode with a write
/// session and the empty account as its sender: what [`call_timer`] does
/// for the timer's callback, with arguments. `x-notify::marked` is called
/// this way (`psinode-http`, `marked.rs`), on the thread that owns the run
/// queue.
pub fn call_local(
    system: &Rc<SystemContext>,
    writer: &WriterPtr,
    action: Action,
) -> (Option<TransactionTrace>, Result<()>) {
    let bc = match RunQueue::head_context(system, writer) {
        Ok(bc) => bc,
        Err(e) => return (None, Err(e)),
    };
    let tc = TransactionContext::new(&bc, Rc::new(SignedTransaction::default()), DbMode::rpc());
    let result = (|| -> Result<()> {
        let _session = bc.db.start_write(writer.clone())?;
        tc.exec_non_trx_action(0, action)
    })();
    (Some(finish_trace(&tc, &result)), result)
}

/// C++ `BlockContext::execAsyncAction`: an action in `rpc` mode
/// (`x-http::startSession`).
pub fn exec_async_action(bc: &Rc<BlockContext>, action: Action) -> (TransactionTrace, Result<()>) {
    let tc = TransactionContext::new(bc, Rc::new(SignedTransaction::default()), DbMode::rpc());
    let result = tc.exec_non_trx_action(0, action);
    (finish_trace(&tc, &result), result)
}

/// C++ `BlockContext::execAsyncExport`: a socket's message or its end, in
/// `rpc` mode (`x-http::recv`, `x-http::close`). The entry is an entry
/// point of the engine (`TransactionContext::exec_export`), not a name.
pub fn exec_async_export(
    bc: &Rc<BlockContext>,
    entry: psizam::engine::EntryPoint,
    action: Action,
) -> (TransactionTrace, Result<()>) {
    let tc = TransactionContext::new(bc, Rc::new(SignedTransaction::default()), DbMode::rpc());
    let result = tc.exec_export(entry, action);
    (finish_trace(&tc, &result), result)
}
