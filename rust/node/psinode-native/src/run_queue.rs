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
//! * `speculative`: a transaction is tried; it runs in `transaction` mode
//!   on empty node-local databases that are thrown away.
//! * `rpc`: an ordinary callback.
//!
//! # Threads
//!
//! The C++ runs these on `--service-threads` threads (`WasmThreadPool`),
//! each with its own system context, woken through a condition variable.
//! Here there is one execution thread: [`RunQueue::run_one`] runs at most
//! one item and says when to look again, and the node's executor calls it
//! between other work. `running` (the ids being executed on other threads)
//! has therefore nothing in it. With thread-capable storage the pool comes
//! back as N executors each calling `run_one` with a shared `next` and
//! `running` behind the mutex the C++ has.
//!
//! [`DatabaseCallbacks::run_queue`]: crate::db::DatabaseCallbacks

use crate::usage::UsageField;
use crate::action_context::empty_action_trace;
use crate::block_context::BlockContext;
use crate::db::{Database, WriterPtr};
use crate::db_mode::DbMode;
use crate::error::{Error, Result};
use crate::system_context::SystemContext;
use crate::transaction_context::{monotonic_nanos, TransactionContext};
use psibase as nt;
use psibase::{
    AccountNumber, Action, Checksum256, RunMode, RunRow, SignedTransaction, TimerRow,
    TransactionTrace,
};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

/// C++ `VerifyTokenData` (`BlockContext.cpp`): what a run token is the hash
/// of.
#[derive(psio::PsszPack, psio::PsszUnpack)]
struct VerifyTokenData {
    success: bool,
    mode: RunMode,
    action: Action,
    context: Checksum256,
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
    timer_running: Cell<bool>,
    /// Operator policy for asynchronous context-free proof admission only.
    proof_timeout: Option<Duration>,
    /// Rust only: given every finished run and continuation.
    pub report: Option<Box<dyn Fn(RunReport)>>,
}

enum Item {
    Run(RunRow),
    Timer(TimerRow),
}

impl RunQueue {
    pub fn new(proof_timeout: Option<Duration>) -> RunQueue {
        RunQueue {
            next: Cell::new(0),
            timer_running: Cell::new(false),
            proof_timeout,
            report: None,
        }
    }

    /// C++ `Impl::pop_impl`.
    fn pop_run(&self, db: &Database) -> Result<Option<RunRow>> {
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
                return Ok(None);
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
            self.next.set(row.id.wrapping_add(1));
            return Ok(Some(row));
        }
    }

    /// C++ `Impl::popTimer`.
    fn pop_timer(&self, db: &Database, next_expiration: &mut Option<i64>) -> Result<Option<TimerRow>> {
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

    fn pop(&self, system: &SystemContext, writer: &WriterPtr) -> Result<(Option<Item>, Option<i64>)> {
        let db = Database::new(
            system.shared_database.clone(),
            system.shared_database.empty_revision(),
        );
        let _session = db.start_write(writer.clone())?;
        let mut next_expiration = None;
        if let Some(timer) = self.pop_timer(&db, &mut next_expiration)? {
            return Ok((Some(Item::Timer(timer)), None));
        }
        Ok((self.pop_run(&db)?.map(Item::Run), next_expiration))
    }

    /// Runs at most one item (C++ `WasmThreadPool::Impl::run`, one turn of
    /// its loop).
    pub fn run_one(&self, system: &Rc<SystemContext>, writer: &WriterPtr) -> Result<Polled> {
        let (item, timer_at_micros) = self.pop(system, writer)?;
        let Some(item) = item else {
            return Ok(Polled::Idle { timer_at_micros });
        };
        let revision = system.shared_database.get_head();
        let bc = BlockContext::new(system, revision, writer.clone(), true)?;
        bc.start(None, AccountNumber::default(), 0, 0)?;
        let report = |what: String, trace: TransactionTrace| {
            if let Some(report) = &self.report {
                report(RunReport { what, trace });
            }
        };
        match item {
            Item::Run(row) => call_run(&bc, &row, self.proof_timeout, &report),
            Item::Timer(row) => {
                self.timer_running.set(true);
                let trace = call_timer(&bc, &row);
                self.timer_running.set(false);
                report(format!("timer callback {}::{}", row.service, row.method), trace);
            }
        }
        Ok(Polled::Ran)
    }
}

fn finish_trace(tc: &TransactionContext, result: &Result<()>) -> TransactionTrace {
    if result.is_err() {
        tc.set_failed();
    }
    let mut trace = tc.take_trace();
    if trace.action_traces.is_empty() {
        // (C++: the action's trace is made before anything can fail)
        trace.action_traces.push(empty_action_trace());
    }
    if let Err(e) = result {
        trace.error = Some(e.what().into());
    }
    trace
}

/// C++ `BlockContext::callRun`: the row's action in the row's mode, then
/// its continuation with the trace and a token. Nothing is returned: what
/// happened reaches the service through the continuation.
pub fn call_run(
    bc: &Rc<BlockContext>,
    row: &RunRow,
    proof_timeout: Option<Duration>,
    report: &dyn Fn(String, TransactionTrace),
) {
    let action = row.action.clone();
    let mode = match row.mode {
        RunMode::VERIFY => DbMode::verify(),
        RunMode::SPECULATIVE => DbMode::transaction(),
        // (C++ default: "Wrong run mode should be caught earlier")
        _ => DbMode::rpc(),
    };
    let Some(writer) = bc.writer.clone() else {
        return;
    };
    // Usage metering: the run, and its continuation, are charged to the
    // identity that posted the run; whatever they post in turn inherits it.
    let usage = bc.system_context.usage_meter().and_then(|meter| {
        let usage = meter.run_origin(row.id);
        meter.enforce_quota(usage.as_ref());
        usage
    });
    if let Some(usage) = &usage {
        *bc.usage.borrow_mut() = Some(usage.clone());
        if row.mode == RunMode::SPECULATIVE {
            usage.add(UsageField::TrxPushed, 1);
        } else if row.mode == RunMode::VERIFY {
            usage.add(UsageField::VerifyRuns, 1);
        }
    }

    let trace = {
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
            if row.mode == RunMode::SPECULATIVE {
                // The limit measures the transaction's own execution:
                // compiling what it needs is outside it.
                bc.db.checkout_empty_subjective()?;
                let result = tc.exec_non_trx_action(0, action.clone());
                let _ = bc.db.abort_subjective();
                result
            } else {
                tc.exec_non_trx_action(0, action.clone())
            }
        })();
        if let Some(usage) = &usage {
            // The time the action ran: elapsed time, so that a stall on
            // cold data is charged (gofractally/psibase#2253), with loading
            // and compiling services taken out. For a pushed transaction
            // that part is charged too, as its own counter (C++
            // `reportSpeculativeCompile`, gofractally/psibase#2256).
            let time = tc.get_billable_time();
            if row.mode == RunMode::SPECULATIVE {
                usage.add(if result.is_err() { UsageField::TrialFailed } else { UsageField::TrialOk }, 1);
                usage.add_time(UsageField::TrialNs, time);
                usage.add_time(UsageField::CompileNs, tc.unbilled_time());
            } else if row.mode == RunMode::VERIFY {
                usage.add_time(UsageField::VerifyNs, time);
            } else {
                usage.add_time(UsageField::CallbackNs, time);
            }
        }
        finish_trace(&tc, &result)
    };
    let failed = trace.error.is_some();
    report(
        format!(
            "async {}::{}{}",
            action.service,
            action.method,
            if failed { " failed" } else { " succeeded" }
        ),
        trace.clone(),
    );

    let continuation = {
        let tc = TransactionContext::new(bc, Rc::new(SignedTransaction::default()), DbMode::rpc());
        let result = (|| -> Result<()> {
            let _session = bc.db.start_write(writer.clone())?;
            let context = if row.mode == RunMode::VERIFY {
                bc.get_verify_context_id()?
            } else {
                [0u8; 32]
            };
            let token = psibase::sha256(&psio::to_pssz(&VerifyTokenData {
                success: !failed,
                mode: row.mode,
                action: action.clone(),
                context,
            }));
            // Run the continuation
            let action = Action {
                sender: AccountNumber::default(),
                service: row.continuation.service,
                method: row.continuation.method,
                rawData: psio::to_pssz(&(row.id, trace, Some(token.to_vec()))),
            };
            tc.exec_non_trx_action(0, action)
        })();
        if let Some(usage) = &usage {
            usage.add_time(UsageField::CallbackNs, tc.get_billable_time());
        }
        finish_trace(&tc, &result)
    };
    report(
        format!(
            "async continuation {}::{}{}",
            row.continuation.service,
            row.continuation.method,
            if continuation.error.is_some() { " failed" } else { " succeeded" }
        ),
        continuation,
    );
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

/// C++ `BlockContext::execAsyncAction`: an action in `rpc` mode
/// (`x-http::startSession`).
pub fn exec_async_action(bc: &Rc<BlockContext>, action: Action) -> (TransactionTrace, Result<()>) {
    let tc = TransactionContext::new(bc, Rc::new(SignedTransaction::default()), DbMode::rpc());
    let result = tc.exec_non_trx_action(0, action);
    (finish_trace(&tc, &result), result)
}

/// C++ `BlockContext::execAsyncExport`: an export other than the entry
/// points, in `rpc` mode (`x-http::close`).
pub fn exec_async_export(
    bc: &Rc<BlockContext>,
    name: &str,
    action: Action,
) -> (TransactionTrace, Result<()>) {
    let tc = TransactionContext::new(bc, Rc::new(SignedTransaction::default()), DbMode::rpc());
    let result = tc.exec_export(name, action);
    (finish_trace(&tc, &result), result)
}
