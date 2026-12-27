//! Sockets, sections with socket changes, the watchdog and the run queue
//! (plan T18), with node-local services written here as text.
//!
//! There is no chain: the store is empty, the services are rows of
//! `nativeSubjective` (as `programs/psinode/init.cpp` writes them), and
//! every entry is one the node makes itself: an `rpc` action, a posted
//! run, the timer.

mod common;
use common::Scratch;
use psibase::{
    AccountNumber, Action, CodeByHashRow, CodeRow, DbId, HttpSocketInfo, MethodNumber, RunMode,
    RunRow, ServiceMethod, SignedTransaction, SocketInfo, SocketRow, TimerRow,
};
use psinode_native::block_context::BlockContext;
use psinode_native::db::{SharedDatabase, Writer, WriterPtr};
use psinode_native::db_mode::DbMode;
use psinode_native::execution_context::Named;
use psinode_native::run_queue::{runs_on_a_worker, ActionResult, Polled, RunQueue, Taken};
use psinode_native::socket::{socket_flags, CloseLock, Socket, SocketBase, Sockets};
use psinode_native::system_context::SystemContext;
use psinode_native::transaction_context::{monotonic_nanos, TransactionContext};
use psinode_native::vm_engine::WasmCache;
use psinode_native::watchdog::WatchdogManager;
use psinode_native::{Error, Result};
use psinode_storage::{DatabaseConfig, OpenMode};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Node {
    _scratch: Scratch,
    system: Rc<SystemContext>,
    sockets: Rc<Sockets>,
    writer: WriterPtr,
}

fn account(name: &str) -> AccountNumber {
    name.parse().unwrap()
}

impl Node {
    fn new(name: &str) -> Node {
        let scratch = Scratch::new(name);
        let shared = SharedDatabase::open(
            &scratch.join("node"),
            &DatabaseConfig::with_sizes(1 << 27),
            OpenMode::CreateNew,
        )
        .unwrap();
        let system = Rc::new(SystemContext::new(
            shared.clone(),
            WasmCache::new(16, None).unwrap(),
        ));
        let sockets = Sockets::new(shared.clone()).unwrap();
        *system.sockets.borrow_mut() = Some(sockets.clone());
        *system.watchdog_manager.borrow_mut() = Some(Arc::new(WatchdogManager::new()));
        let writer = shared.create_writer();
        Node {
            _scratch: scratch,
            system,
            sockets,
            writer,
        }
    }

    /// A node-local service, as `load_local_packages` stores one.
    fn install(&self, name: &str, privileged: bool, wat: &str) {
        let code = wat::parse_str(wat).unwrap();
        let by_hash = CodeByHashRow::of_module(&code, 0, 0);
        let hash = by_hash.codeHash;
        let row = CodeRow {
            codeNum: account(name),
            flags: if privileged {
                CodeRow::IS_PRIVILEGED
            } else {
                0
            },
            codeHash: hash,
            vmType: 0,
            vmVersion: 0,
        };
        let shared = &self.system.shared_database;
        shared
            .kv_put_subjective(
                &self.writer,
                DbId::NativeSubjective,
                &psio::to_key(&row.key()),
                &psio::to_pssz(&row),
            )
            .unwrap();
        shared
            .kv_put_subjective(
                &self.writer,
                DbId::NativeSubjective,
                &psio::to_key(&by_hash.key()),
                &psio::to_pssz(&by_hash),
            )
            .unwrap();
    }

    fn block(&self) -> Rc<BlockContext> {
        let bc = BlockContext::new(
            &self.system,
            self.system.shared_database.get_head(),
            self.writer.clone(),
            true,
        )
        .unwrap();
        bc.start(None, AccountNumber::default(), 0, 0).unwrap();
        bc
    }

    fn rpc(&self, bc: &Rc<BlockContext>) -> Rc<TransactionContext> {
        TransactionContext::new(bc, Rc::new(SignedTransaction::default()), DbMode::rpc())
    }

    fn socket_rows(&self) -> usize {
        let key = psio::to_key(&psibase::socket_prefix());
        let mut rows = 0;
        self.system
            .shared_database
            .kv_scan_subjective(&self.writer, SocketRow::DB, &key, |_, _| rows += 1)
            .unwrap();
        rows
    }
}

fn action(service: &str) -> Action {
    Action {
        sender: AccountNumber::default(),
        service: account(service),
        method: MethodNumber::default(),
        rawData: Vec::new(),
    }
}

/// What happened to a socket, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Event {
    Send(Vec<u8>, u32),
    Close(Option<String>),
    Lock,
}

struct Recorder {
    base: SocketBase,
    events: RefCell<Vec<Event>>,
    locks: RefCell<Vec<CloseLock>>,
}

impl Recorder {
    fn new() -> Rc<Recorder> {
        Rc::new(Recorder {
            base: SocketBase::new(),
            events: RefCell::new(Vec::new()),
            locks: RefCell::new(Vec::new()),
        })
    }
    fn events(&self) -> Vec<Event> {
        self.events.borrow().clone()
    }
}

impl Socket for Recorder {
    fn base(&self) -> &SocketBase {
        &self.base
    }
    fn can_auto_close(&self) -> bool {
        true
    }
    fn send(self: Rc<Self>, _writer: &Writer, data: &[u8], flags: u32) -> Result<()> {
        if flags > 1 {
            return Err(Error::msg(format!("Invalid flags for HttpSocket: {flags}")));
        }
        self.events
            .borrow_mut()
            .push(Event::Send(data.to_vec(), flags));
        Ok(())
    }
    fn info(&self) -> SocketInfo {
        SocketInfo::HttpSocketInfo(HttpSocketInfo {
            endpoint: None,
            tls: None,
        })
    }
    fn on_close(self: Rc<Self>, message: Option<String>) {
        self.events.borrow_mut().push(Event::Close(message));
    }
    fn on_lock(self: Rc<Self>, lock: CloseLock) {
        self.events.borrow_mut().push(Event::Lock);
        self.locks.borrow_mut().push(lock);
    }
}

const LOOP: &str = r#"
(module
  (memory 1)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32) (loop (br 0))))
"#;

const NOTHING: &str = r#"
(module
  (memory 1)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)))
"#;

/// Sets its own limit to 80 ms, then never returns.
const LIMIT_THEN_LOOP: &str = r#"
(module
  (import "env" "setMaxCpuTime" (func $setMaxCpuTime (param i64)))
  (memory 1)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (call $setMaxCpuTime (i64.const 80000000))
    (loop (br 0))))
"#;

/// Sends "hello" on socket 2.
const SEND: &str = r#"
(module
  (import "env" "socketSend" (func $socketSend (param i32 i32 i32 i32) (result i32)))
  (memory (export "memory") 1)
  (data (i32.const 16) "hello")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (if (call $socketSend (i32.const 2) (i32.const 16) (i32.const 5) (i32.const 0)) (then unreachable))))
"#;

/// Sends on socket 2, then aborts.
const SEND_THEN_ABORT: &str = r#"
(module
  (import "env" "socketSend" (func $socketSend (param i32 i32 i32 i32) (result i32)))
  (import "env" "abortMessage" (func $abortMessage (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 16) "hello")
  (data (i32.const 32) "no")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (drop (call $socketSend (i32.const 2) (i32.const 16) (i32.const 5) (i32.const 0)))
    (call $abortMessage (i32.const 32) (i32.const 2))))
"#;

/// Aborts without sending.
const ABORT: &str = r#"
(module
  (import "env" "abortMessage" (func $abortMessage (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 32) "no")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (call $abortMessage (i32.const 32) (i32.const 2))))
"#;

/// In a section: clears autoClose and sets notifyClose on socket 2 (a
/// deferred reply), `$FLAGS` being (mask, value).
fn set_flags_in_section(mask: u32, value: u32, commit: bool) -> String {
    format!(
        r#"
(module
  (import "env" "socketSetFlags" (func $socketSetFlags (param i32 i32 i32) (result i32)))
  (import "env" "checkoutSubjective" (func $checkout))
  (import "env" "commitSubjective" (func $commit (result i32)))
  (import "env" "abortSubjective" (func $abort))
  (memory (export "memory") 1)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (call $checkout)
    (if (call $socketSetFlags (i32.const 2) (i32.const {mask}) (i32.const {value})) (then unreachable))
    {end}))
"#,
        end = if commit {
            "(if (i32.eqz (call $commit)) (then unreachable))"
        } else {
            "(call $abort)"
        }
    )
}

/// The time it returns is counted from before the context is made: a
/// limit counts from there (`Watchdog::new`), not from where it is set,
/// so a clock read after either can show less than the limit for a run
/// the node interrupted on time.
fn run_action(node: &Node, service: &str, limit: Option<Duration>) -> (Result<()>, Duration) {
    let bc = node.block();
    let started = Instant::now();
    let tc = node.rpc(&bc);
    if let Some(limit) = limit {
        tc.set_watchdog(limit);
    }
    let result = tc.exec_non_trx_action(0, action(service));
    if result.is_err() {
        tc.set_failed();
    }
    (result, started.elapsed())
}

#[test]
fn an_endless_loop_is_interrupted_at_the_limit() {
    let node = Node::new("watchdog-loop");
    node.install("x-loop", true, LOOP);
    let (result, took) = run_action(&node, "x-loop", Some(Duration::from_millis(100)));
    assert_eq!(result, Err(Error::Timeout));
    assert_eq!(Error::Timeout.what(), "transaction timed out");
    assert!(took >= Duration::from_millis(100), "{took:?}");
    assert!(took < Duration::from_secs(5), "{took:?}");
    // The node goes on: the next context is not timed out.
    node.install("x-nothing", false, NOTHING);
    let (result, _) = run_action(&node, "x-nothing", Some(Duration::from_secs(60)));
    assert_eq!(result, Ok(()));
}

#[test]
fn a_service_sets_its_limit_with_set_max_cpu_time() {
    let node = Node::new("watchdog-setmax");
    node.install("x-limit", true, LIMIT_THEN_LOOP);
    let (result, took) = run_action(&node, "x-limit", None);
    assert_eq!(result, Err(Error::Timeout));
    assert!(took >= Duration::from_millis(80), "{took:?}");
    assert!(took < Duration::from_secs(5), "{took:?}");
    // Without privilege the call is refused, and nothing loops.
    node.install("x-nolimit", false, LIMIT_THEN_LOOP);
    let (result, _) = run_action(&node, "x-nolimit", None);
    assert_eq!(result, Err(Error::msg("setMaxCpuTime requires privileges")));
}

#[test]
fn a_timed_out_context_runs_nothing_more() {
    let node = Node::new("watchdog-after");
    node.install("x-loop", true, LOOP);
    node.install("x-nothing", false, NOTHING);
    let bc = node.block();
    let tc = node.rpc(&bc);
    tc.set_watchdog(Duration::from_millis(30));
    assert_eq!(
        tc.exec_non_trx_action(0, action("x-loop")),
        Err(Error::Timeout)
    );
    assert!(tc.timed_out());
    // C++ `getExecutionContext`: `if (impl->timedOut) throw TimeoutException{}`
    assert!(matches!(
        tc.get_execution_context(Named::Account(account("x-nothing"))),
        Err(Error::Timeout)
    ));
    tc.set_failed();
}

#[test]
fn a_posted_run_is_limited_and_its_continuation_runs() {
    let node = Node::new("run-queue");
    node.install("x-loop", true, LOOP);
    node.install("x-cont", true, NOTHING);
    let shared = &node.system.shared_database;
    let put = |row: &RunRow| {
        shared
            .kv_put_subjective(
                &node.writer,
                RunRow::DB,
                &psio::to_key(&row.key()),
                &psio::to_pssz(row),
            )
            .unwrap()
    };
    let row = |id: u64, service: &str, micros: i64| RunRow {
        id,
        mode: RunMode::RPC,
        maxTime: psibase::MicroSeconds::from_ticks(micros),
        action: action(service),
        continuation: ServiceMethod::new(account("x-cont"), MethodNumber::from("done")),
    };
    put(&row(7, "x-loop", 60_000));
    put(&row(3, "x-cont", 5_000_000));

    let reports = Rc::new(RefCell::new(Vec::new()));
    let mut queue = RunQueue::new(None);
    queue.report = Some(Box::new({
        let reports = reports.clone();
        move |report| {
            reports
                .borrow_mut()
                .push((report.what, report.trace.error.map(|e| e.to_string())))
        }
    }));
    // Lowest id first; the rows stay (their continuation removes them, and
    // these do not), so the queue goes round.
    let started = Instant::now();
    assert_eq!(
        queue.run_one(&node.system, &node.writer).unwrap(),
        Polled::Ran
    );
    assert_eq!(
        queue.run_one(&node.system, &node.writer).unwrap(),
        Polled::Ran
    );
    assert!(started.elapsed() >= Duration::from_millis(60));
    assert!(started.elapsed() < Duration::from_secs(10));
    assert_eq!(
        *reports.borrow(),
        vec![
            ("async x-cont:: succeeded".to_string(), None),
            (
                "async continuation x-cont::done succeeded".to_string(),
                None
            ),
            (
                "async x-loop:: failed".to_string(),
                Some("transaction timed out".to_string())
            ),
            (
                "async continuation x-cont::done succeeded".to_string(),
                None
            ),
        ]
    );
    // Round again: 3 is the lowest once more.
    reports.borrow_mut().clear();
    assert_eq!(
        queue.run_one(&node.system, &node.writer).unwrap(),
        Polled::Ran
    );
    assert_eq!(reports.borrow()[0].0, "async x-cont:: succeeded");
    // Without rows the queue is idle.
    for id in [3u64, 7] {
        shared
            .kv_remove_subjective(
                &node.writer,
                RunRow::DB,
                &psio::to_key(&psibase::run_key(id)),
            )
            .unwrap();
    }
    assert_eq!(
        queue.run_one(&node.system, &node.writer).unwrap(),
        Polled::Idle {
            timer_at_micros: None
        }
    );
}

/// A continuation that fails is final for its row (gofractally/psibase#2409):
/// the action is run once, the continuation is tried once more with the
/// outcome alone (a cut trace), and then the node removes the row, which
/// only its continuation would have. Nothing is remembered: the same id
/// posted again (as x-run's cancel puts a row back) runs. Before, the row
/// stayed and was run again every time the queue came round.
#[test]
fn a_run_whose_continuation_fails_is_run_once_and_removed() {
    let node = Node::new("run-final");
    node.install("x-cont", true, NOTHING);
    let shared = &node.system.shared_database;
    let put = |row: &RunRow| {
        shared
            .kv_put_subjective(
                &node.writer,
                RunRow::DB,
                &psio::to_key(&row.key()),
                &psio::to_pssz(row),
            )
            .unwrap()
    };
    let there = |id: u64| {
        shared
            .kv_get_subjective(
                &node.writer,
                RunRow::DB,
                &psio::to_key(&psibase::run_key(id)),
            )
            .unwrap()
            .is_some()
    };
    let row = |id: u64, continuation: &str| RunRow {
        id,
        mode: RunMode::RPC,
        maxTime: psibase::MicroSeconds::from_ticks(5_000_000),
        action: action("x-cont"),
        continuation: ServiceMethod::new(account(continuation), MethodNumber::from("done")),
    };
    // Its continuation is a service that does not exist.
    put(&row(5, "x-absent"));
    let reports = Rc::new(RefCell::new(Vec::new()));
    let mut queue = RunQueue::new(None);
    queue.report = Some(Box::new({
        let reports = reports.clone();
        move |report| {
            reports
                .borrow_mut()
                .push((report.what, report.trace.error.is_some()))
        }
    }));
    assert_eq!(
        queue.run_one(&node.system, &node.writer).unwrap(),
        Polled::Ran
    );
    assert_eq!(
        *reports.borrow(),
        vec![
            ("async x-cont:: succeeded".to_string(), false),
            ("async continuation x-absent::done failed".to_string(), true),
            ("async continuation x-absent::done failed".to_string(), true),
        ]
    );
    // The row is gone and the queue is idle.
    assert!(!there(5));
    reports.borrow_mut().clear();
    for _ in 0..3 {
        assert_eq!(
            queue.run_one(&node.system, &node.writer).unwrap(),
            Polled::Idle {
                timer_at_micros: None
            }
        );
    }
    assert!(reports.borrow().is_empty());
    assert_eq!(queue.running(), 0);

    // The same id again, as a cancel writes it: it runs, and with a
    // continuation that works the row is its continuation's to remove.
    put(&row(5, "x-cont"));
    assert_eq!(
        queue.run_one(&node.system, &node.writer).unwrap(),
        Polled::Ran
    );
    assert_eq!(
        *reports.borrow(),
        vec![
            ("async x-cont:: succeeded".to_string(), false),
            (
                "async continuation x-cont::done succeeded".to_string(),
                false
            ),
        ]
    );
    assert!(there(5));
    // And again with the failing one: removed again, nothing was kept
    // about the id.
    put(&row(5, "x-absent"));
    reports.borrow_mut().clear();
    assert_eq!(
        queue.run_one(&node.system, &node.writer).unwrap(),
        Polled::Ran
    );
    assert_eq!(reports.borrow().len(), 3);
    assert!(!there(5));
}

/// The two halves of a posted run (`run_queue.rs`, "Threads"): the node
/// thread takes the rows, another thread with a system context of its own
/// runs the actions of `verify` rows under its time budget, and the node
/// thread runs the continuations with what came back.
#[test]
fn a_rows_action_runs_on_another_thread_and_its_continuation_here() {
    let node = Node::new("run-queue-halves");
    node.install("x-loop", true, LOOP);
    node.install("x-cont", true, NOTHING);
    node.install("x-send", true, SEND);
    let shared = &node.system.shared_database;
    // (A row in the mode `verify` names code by its hash: here a hash that
    // no stored code has, one for each name. Its action has `service` 0,
    // so the node's report of the run names the code by its whole hash,
    // written as the node's other lines write a code's hash.)
    let row = |id: u64, mode: RunMode, service: &str, micros: i64| RunRow {
        id,
        mode,
        maxTime: psibase::MicroSeconds::from_ticks(micros),
        action: if mode == RunMode::VERIFY {
            psibase::action_by_hash(
                &psibase::sha256(service.as_bytes()),
                MethodNumber::from(service.replace('-', "").as_str()),
                &[],
            )
        } else {
            action(service)
        },
        continuation: ServiceMethod::new(account("x-cont"), MethodNumber::from("done")),
    };
    for row in [
        row(3, RunMode::VERIFY, "x-cont", 5_000_000),
        row(7, RunMode::VERIFY, "x-loop", 60_000),
        row(9, RunMode::RPC, "x-cont", 5_000_000),
    ] {
        shared
            .kv_put_subjective(
                &node.writer,
                RunRow::DB,
                &psio::to_key(&row.key()),
                &psio::to_pssz(&row),
            )
            .unwrap();
    }
    let reports = Rc::new(RefCell::new(Vec::new()));
    let mut queue = RunQueue::new(None);
    queue.report = Some(Box::new({
        let reports = reports.clone();
        move |report| {
            reports
                .borrow_mut()
                .push((report.what, report.trace.error.map(|e| e.to_string())))
        }
    }));

    // No worker is free: the row for a worker stays where it is.
    let taken = queue
        .take(&node.system, &node.writer, &runs_on_a_worker)
        .unwrap();
    assert!(matches!(
        taken,
        Taken::Held {
            timer_at_micros: None
        }
    ));
    assert_eq!(queue.running(), 0);
    // Taken rows are marked running and are not taken again; the `rpc` row
    // behind them is not one for a worker.
    let mut rows = Vec::new();
    for id in [3u64, 7, 9] {
        match queue.take(&node.system, &node.writer, &|_| false).unwrap() {
            Taken::Run(row) => {
                assert_eq!(row.id, id);
                assert_eq!(runs_on_a_worker(&row), id != 9);
                rows.push(row);
            }
            _ => panic!("row {id} was not taken"),
        }
    }
    assert_eq!(queue.running(), 3);
    assert!(matches!(
        queue.take(&node.system, &node.writer, &|_| false).unwrap(),
        Taken::Idle {
            timer_at_micros: None
        }
    ));
    // The `rpc` row runs here, whole.
    let rpc = rows.pop().unwrap();
    assert_eq!(
        queue
            .run_taken(&node.system, &node.writer, Taken::Run(rpc))
            .unwrap(),
        Polled::Ran
    );
    assert_eq!(queue.running(), 2);

    // What the node thread itself gets for the two rows. (A proof runs
    // the code its claim names by its hash, and this store has no chain: both
    // fail, the same way wherever they run.)
    let reference: Vec<ActionResult> = rows
        .iter()
        .map(|row| psinode_native::run_queue::run_action(&node.block(), row, None, None))
        .collect();
    assert_eq!(
        reference[1].trace.error.clone().map(|e| e.to_string()),
        Some("the claim names code this chain does not hold".to_string())
    );

    // The worker: attached to the store, its own module cache and budget.
    let database = shared.share();
    let work = rows.clone();
    let limited = row(11, RunMode::RPC, "x-loop", 60_000);
    // A node-local service sends on a socket that is not the worker's (and
    // is nobody's: this store's threads have no sockets): the service gets
    // the errno it gets on the node thread. Only an `rpc` run can get that
    // far (and `rpc` rows are never given to a worker): a speculative run
    // does not find a node-local service at all.
    let forbidden = row(12, RunMode::RPC, "x-send", 5_000_000);
    let forbidden_here =
        psinode_native::run_queue::run_action(&node.block(), &forbidden, None, None);
    let speculative = row(13, RunMode::SPECULATIVE, "x-send", 5_000_000);
    assert_eq!(
        psinode_native::run_queue::run_action(&node.block(), &speculative, None, None)
            .trace
            .error
            .map(|e| e.to_string()),
        Some("unknown service account: x-send".to_string())
    );
    let before = shared.subjective_stats();
    let started = Instant::now();
    let (results, cut_off, refused, worker_stats) = std::thread::spawn(move || {
        let clock = psinode_native::budget::BudgetClock::new(Duration::from_millis(1));
        let system = Rc::new(SystemContext::new(
            database.attach().unwrap(),
            WasmCache::new(16, None).unwrap(),
        ));
        let budget = clock.register();
        *system.thread_budget.borrow_mut() = Some(budget.clone());
        *system.sockets.borrow_mut() = Some(Sockets::new_thread(
            system.shared_database.clone(),
            psinode_native::socket::thread_socket_base(1),
        ));
        let writer = system.shared_database.create_writer();
        let run = |row: &RunRow| {
            let bc = BlockContext::new(
                &system,
                system.shared_database.get_head(),
                writer.clone(),
                true,
            )
            .unwrap();
            bc.start(None, AccountNumber::default(), 0, 0).unwrap();
            let result = psinode_native::run_queue::run_action(&bc, row, None, None);
            // The flag is down again: the next run is not cut off by this
            // one's limit.
            assert!(!budget.fired());
            result
        };
        let results: Vec<ActionResult> = work.iter().map(run).collect();
        assert_eq!(budget.cut(), 0);
        // The row's limit is the thread's budget: an endless loop is cut
        // off by the clock (this thread's context has no watchdog).
        let cut_off = run(&limited);
        assert_eq!(budget.cut(), 1);
        // And the thread runs on.
        assert_eq!(run(&work[0]).trace.error, results[0].trace.error);
        // The speculative run fails here as on the node thread.
        let same = run(&speculative);
        assert_eq!(
            same.trace.error.clone().map(|e| e.to_string()),
            Some("unknown service account: x-send".to_string())
        );
        // The send to a socket that does not exist ends as it does on the
        // node thread; nothing asks for the run to be made again anywhere.
        let refused = run(&forbidden);
        // And the next run starts clean.
        assert_eq!(run(&work[0]).trace.error, results[0].trace.error);
        (
            results,
            cut_off,
            refused,
            system.shared_database.subjective_stats(),
        )
    })
    .join()
    .unwrap();
    assert!(started.elapsed() >= Duration::from_millis(60));
    assert!(started.elapsed() < Duration::from_secs(10));
    assert_eq!(
        cut_off.trace.error.clone().map(|e| e.to_string()),
        Some("transaction timed out".to_string())
    );
    let refusal = forbidden_here.trace.error.clone().map(|e| e.to_string());
    assert_eq!(refused.trace.error.clone().map(|e| e.to_string()), refusal);
    assert_eq!(refused.token, forbidden_here.token);
    // Its continuation gets the result, like any run's.
    let forbidden = row(12, RunMode::RPC, "x-send", 5_000_000);
    reports.borrow_mut().clear();
    queue
        .finish(&node.system, &node.writer, &forbidden, Some(refused))
        .unwrap();
    assert_eq!(
        *reports.borrow(),
        vec![
            (
                format!(
                    "async x-send::{}",
                    if refusal.is_some() {
                        " failed"
                    } else {
                        " succeeded"
                    }
                ),
                refusal
            ),
            (
                "async continuation x-cont::done succeeded".to_string(),
                None
            ),
        ]
    );
    reports.borrow_mut().clear();
    // The worker took no lock of the node-local databases, published
    // nothing and wrote nothing; and nothing happened on this thread.
    assert_eq!(
        (
            worker_stats.locked_sections,
            worker_stats.published_sections,
            worker_stats.direct_writes
        ),
        (0, 0, 0)
    );
    assert_eq!(
        shared.subjective_stats().published_sections,
        before.published_sections
    );
    // The same trace and the same token as on the node thread.
    for (worker, here) in results.iter().zip(&reference) {
        assert_eq!(worker.trace.error, here.trace.error);
        assert_eq!(worker.token, here.token);
        assert!(worker.token.is_ok());
    }
    assert_ne!(results[0].token, results[1].token);
    // Nothing was reported for the workers' rows yet: the reports are the
    // node thread's, made when the result is used.
    assert_eq!(reports.borrow().len(), 0);

    // The continuations, in the order the results arrive (the later row
    // first).
    reports.borrow_mut().clear();
    for (row, result) in rows.iter().zip(results).rev() {
        queue
            .finish(&node.system, &node.writer, row, Some(result))
            .unwrap();
    }
    assert_eq!(queue.running(), 0);
    assert_eq!(
        *reports.borrow(),
        vec![
            (
                // (the SHA-256 of the name `x-loop`)
                "async A03AB078A28705145EF7254AD3383E2F36067CFFDBDE50F46900F9B6622F4741::xloop failed"
                    .to_string(),
                Some("the claim names code this chain does not hold".to_string())
            ),
            (
                "async continuation x-cont::done succeeded".to_string(),
                None
            ),
            (
                // (the SHA-256 of the name `x-cont`)
                "async 4B3984967C49F496D9E7917B86381439DA1B9AE1D564B33E54E4BD6EB673A171::xcont failed"
                    .to_string(),
                Some("the claim names code this chain does not hold".to_string())
            ),
            (
                "async continuation x-cont::done succeeded".to_string(),
                None
            ),
        ]
    );
    // The rows stay (these continuations do not remove them): the queue
    // comes round to the lowest again.
    assert!(matches!(
        queue.take(&node.system, &node.writer, &|_| false).unwrap(),
        Taken::Run(row) if row.id == 3
    ));
    // A row that was taken and is not going to be run is given up.
    queue.release(3);
    assert_eq!(queue.running(), 0);
}

#[test]
fn the_timer_runs_when_it_expires() {
    let node = Node::new("timer");
    node.install("x-tick", true, NOTHING);
    let shared = &node.system.shared_database;
    let now = (monotonic_nanos() / 1000) as i64;
    let set = |at: i64| {
        let row = TimerRow {
            expiration: psibase::MonotonicTimePointUSec::from_ticks(at),
            service: account("x-tick"),
            method: MethodNumber::from("tick"),
        };
        shared
            .kv_put_subjective(
                &node.writer,
                TimerRow::DB,
                &psio::to_key(&row.key()),
                &psio::to_pssz(&row),
            )
            .unwrap();
    };
    let reports = Rc::new(RefCell::new(Vec::new()));
    let mut queue = RunQueue::new(None);
    queue.report = Some(Box::new({
        let reports = reports.clone();
        move |report| reports.borrow_mut().push(report.what)
    }));
    // Not yet: the queue says when.
    let at = now + 60_000_000;
    set(at);
    assert_eq!(
        queue.run_one(&node.system, &node.writer).unwrap(),
        Polled::Idle {
            timer_at_micros: Some(at)
        }
    );
    assert!(reports.borrow().is_empty());
    // Due: it runs (the service is what moves or removes the row).
    set(now - 1);
    assert_eq!(
        queue.run_one(&node.system, &node.writer).unwrap(),
        Polled::Ran
    );
    assert_eq!(
        *reports.borrow(),
        vec!["timer callback x-tick::tick".to_string()]
    );
}

/// A socket served by a context, as `handle_request` serves a request.
fn serve(node: &Node, service: &str) -> (Rc<Recorder>, Result<()>) {
    let socket = Recorder::new();
    let bc = node.block();
    let tc = node.rpc(&bc);
    let dyn_socket: Rc<dyn Socket> = socket.clone();
    node.sockets
        .add(&node.writer, &dyn_socket, Some(&tc.owned_sockets), None)
        .unwrap();
    assert_eq!(socket.base().id.get(), SocketRow::UNRESERVED_START);
    assert_eq!(node.socket_rows(), 1);
    let result = tc.exec_non_trx_action(0, action(service));
    if result.is_err() {
        tc.set_failed();
    }
    (socket, result)
}

/// What a closed socket's owner does (C++ `callClose` without a notify).
fn remove(node: &Node, socket: &Rc<Recorder>) {
    node.sockets.remove_socket(&node.writer, &**socket).unwrap();
    assert_eq!(node.socket_rows(), 0);
    assert_eq!(node.sockets.count(), 0);
}

#[test]
fn a_reply_is_sent_and_the_socket_closes_with_its_context() {
    let node = Node::new("socket-send");
    node.install("x-send", true, SEND);
    let (socket, result) = serve(&node, "x-send");
    assert_eq!(result, Ok(()));
    assert_eq!(
        socket.events(),
        vec![Event::Send(b"hello".to_vec(), 0), Event::Close(None)]
    );
    assert!(socket.base().closed.get());
    remove(&node, &socket);
    // The number is free again.
    let (socket, _) = serve(&node, "x-send");
    remove(&node, &socket);
}

#[test]
fn a_failed_context_closes_its_socket_with_the_error() {
    let node = Node::new("socket-abort");
    node.install("x-abort", true, ABORT);
    node.install("x-sendab", true, SEND_THEN_ABORT);
    let (socket, result) = serve(&node, "x-abort");
    let text = "no";
    assert_eq!(result, Err(Error::msg(text)));
    assert_eq!(socket.events(), vec![Event::Close(Some(text.to_string()))]);
    remove(&node, &socket);
    // What was sent before the failure stays sent (the reply is the
    // service's; the error only closes).
    let (socket, result) = serve(&node, "x-sendab");
    let text = "no";
    assert_eq!(result, Err(Error::msg(text)));
    assert_eq!(
        socket.events(),
        vec![
            Event::Send(b"hello".to_vec(), 0),
            Event::Close(Some(text.to_string()))
        ]
    );
    remove(&node, &socket);
}

#[test]
fn socket_functions_need_a_privileged_local_service() {
    let node = Node::new("socket-unprivileged");
    node.install("x-plain", false, SEND);
    let (socket, result) = serve(&node, "x-plain");
    assert_eq!(
        result,
        Err(Error::msg("Service is not allowed to write to socket"))
    );
    assert_eq!(
        socket.events(),
        vec![Event::Close(Some(
            "Service is not allowed to write to socket".to_string()
        ))]
    );
    remove(&node, &socket);
}

#[test]
fn a_section_defers_a_reply_and_the_host_closes_later() {
    use socket_flags::*;
    let node = Node::new("socket-defer");
    node.install(
        "x-defer",
        true,
        &set_flags_in_section(AUTO_CLOSE | NOTIFY_CLOSE, NOTIFY_CLOSE, true),
    );
    let (socket, result) = serve(&node, "x-defer");
    assert_eq!(result, Ok(()));
    // Not closed: the service keeps it.
    assert_eq!(socket.events(), vec![]);
    assert!(!socket.base().closed.get());
    assert!(!socket.base().auto_closing.get());
    assert!(socket.base().notify_close.get());
    assert_eq!(socket.base().close_locks.get(), 0);
    assert_eq!(node.socket_rows(), 1);
    // A later context answers it.
    {
        let bc = node.block();
        let _tc = node.rpc(&bc);
        assert_eq!(
            node.sockets
                .send(&node.writer, 2, b"late", 0, None)
                .unwrap(),
            0
        );
    }
    // The connection goes away: the host closes it.
    let dyn_socket: Rc<dyn Socket> = socket.clone();
    node.sockets.async_close(&dyn_socket);
    assert_eq!(
        socket.events(),
        vec![Event::Send(b"late".to_vec(), 0), Event::Close(None)]
    );
    // Closing twice is closing once.
    node.sockets.async_close(&dyn_socket);
    assert_eq!(socket.events().len(), 2);
    // A closing socket takes no flags.
    let closing = psinode_native::socket::SocketAutoCloseSet::new();
    assert_eq!(
        node.sockets.set_flags(2, AUTO_CLOSE, 0, &closing, None),
        psinode_native::socket::WASI_ERRNO_ACCES
    );
    remove(&node, &socket);
    assert_eq!(
        node.sockets.send(&node.writer, 2, b"x", 0, None).unwrap(),
        psinode_native::socket::WASI_ERRNO_BADF
    );
}

#[test]
fn an_aborted_section_changes_no_socket() {
    use socket_flags::*;
    let node = Node::new("socket-section-abort");
    node.install(
        "x-undo",
        true,
        &set_flags_in_section(AUTO_CLOSE | NOTIFY_CLOSE, NOTIFY_CLOSE, false),
    );
    let (socket, result) = serve(&node, "x-undo");
    assert_eq!(result, Ok(()));
    // autoClose was still set when the context ended.
    assert_eq!(socket.events(), vec![Event::Close(None)]);
    assert!(!socket.base().notify_close.get());
    remove(&node, &socket);
}

#[test]
fn the_recv_flag_hands_out_one_message_at_a_time() {
    use socket_flags::*;
    let node = Node::new("socket-recv");
    node.install(
        "x-recv",
        true,
        &set_flags_in_section(AUTO_CLOSE | RECV, RECV, true),
    );
    let (socket, result) = serve(&node, "x-recv");
    assert_eq!(result, Ok(()));
    assert!(socket.base().receiving.get());
    // A message is there: the lock is given at once, and recv is spent.
    let lock = node.sockets.lock_recv(&*socket);
    assert!(lock.is_held());
    assert!(!socket.base().receiving.get());
    assert_eq!(socket.base().close_locks.get(), 1);
    // The peer goes away while the message is handled: not closed yet.
    let dyn_socket: Rc<dyn Socket> = socket.clone();
    node.sockets.async_close(&dyn_socket);
    assert_eq!(socket.events(), vec![]);
    drop(lock);
    assert_eq!(socket.events(), vec![Event::Close(None)]);
    remove(&node, &socket);

    // The other order: the message waits until the service asks.
    let (socket, _) = serve(&node, "x-recv");
    let lock = node.sockets.lock_recv(&*socket);
    assert!(lock.is_held());
    drop(lock);
    let lock = node.sockets.lock_recv(&*socket);
    assert!(!lock.is_held(), "recv was not set again");
    assert!(socket.base().pending_recv.get());
    let closing = psinode_native::socket::SocketAutoCloseSet::new();
    assert_eq!(node.sockets.set_flags(2, RECV, RECV, &closing, None), 0);
    assert_eq!(socket.events(), vec![Event::Lock]);
    assert_eq!(socket.base().close_locks.get(), 1);
    socket.locks.borrow_mut().clear();
    assert_eq!(socket.base().close_locks.get(), 0);
    let dyn_socket: Rc<dyn Socket> = socket.clone();
    node.sockets.async_close(&dyn_socket);
    remove(&node, &socket);
}

#[test]
fn reserved_numbers_and_shutdown() {
    let node = Node::new("socket-reserved");
    let log = psinode_native::log_socket::make_log_socket(Box::new(|_| {}));
    node.sockets
        .set(&node.writer, SocketRow::LOG, &log)
        .unwrap();
    assert_eq!(node.socket_rows(), 1);
    let other = Recorder::new();
    let dyn_other: Rc<dyn Socket> = other.clone();
    assert!(node.sockets.set(&node.writer, 5, &dyn_other).is_err());
    // A log record.
    let record = psibase::LogMessage {
        severity: psibase::LogMessage::WARNING,
        message: "hello".into(),
        service: Some(account("x-test")),
    };
    assert_eq!(
        node.sockets
            .send(&node.writer, 1, &psio::to_pssz(&record), 0, None)
            .unwrap(),
        0
    );
    let bad = psibase::LogMessage {
        severity: 9,
        ..record
    };
    assert!(node
        .sockets
        .send(&node.writer, 1, &psio::to_pssz(&bad), 0, None)
        .is_err());
    // The log socket cannot be closed by a service.
    let closing = psinode_native::socket::SocketAutoCloseSet::new();
    assert_eq!(
        node.sockets.set_flags(
            1,
            socket_flags::AUTO_CLOSE,
            socket_flags::AUTO_CLOSE,
            &closing,
            None
        ),
        psinode_native::socket::WASI_ERRNO_NOTSUP
    );
    node.sockets
        .add(&node.writer, &dyn_other, None, None)
        .unwrap();
    assert_eq!(other.base().id.get(), 2);
    node.sockets.shutdown();
    assert_eq!(node.sockets.count(), 0);
    let third = Recorder::new();
    let dyn_third: Rc<dyn Socket> = third;
    assert!(node
        .sockets
        .add(&node.writer, &dyn_third, None, None)
        .is_err());
    // A new process starts with an empty socket table.
    assert!(Sockets::new(node.system.shared_database.clone()).is_err());
}

/// A socket belongs to one thread's set; a service of another thread that
/// names it has the operation posted to the owner (`SocketRouter`), and
/// gets the errno it got when every socket was one thread's: `EBADF` for a
/// number that is no socket, `EACCES` for a change of flags of one that is
/// closing. An operation that was made on a socket whose number has since
/// been given to another is not done to the other (the serial).
#[test]
fn a_socket_of_another_thread_is_reached_by_message() {
    use psinode_native::socket::{
        thread_socket_base, Foreign, SocketAutoCloseSet, SocketRouter, WASI_ERRNO_ACCES,
        WASI_ERRNO_BADF,
    };
    use std::sync::mpsc;
    let node = Node::new("socket-router");
    let router = SocketRouter::new();
    node.sockets.attach_router(router.clone());
    let (post, inbox) = mpsc::channel::<Foreign>();
    router
        .register(1, Box::new(move |op| post.send(op).is_ok()))
        .unwrap();
    assert!(router.register(1, Box::new(|_| true)).is_err());
    let share = node.system.shared_database.share();
    let (go, steps) = mpsc::channel::<()>();
    let (said, heard) = mpsc::channel::<i32>();
    let owner = std::thread::spawn({
        let router = router.clone();
        move || {
            let shared = share.attach().unwrap();
            let writer = shared.create_writer();
            let sockets = Sockets::new_thread(shared.clone(), thread_socket_base(1));
            sockets.attach_router(router);
            // What the owner does with an operation that is posted to it.
            let apply = |op: Foreign| -> bool {
                if sockets.serial_of(op.fd()) != Some(op.serial()) {
                    return false;
                }
                match op {
                    Foreign::Send {
                        fd, data, flags, ..
                    } => {
                        assert_eq!(sockets.send(&writer, fd, &data, flags, None).unwrap(), 0);
                    }
                    Foreign::Flags {
                        fd,
                        mask,
                        value,
                        message,
                        ..
                    } => {
                        let held = SocketAutoCloseSet::new();
                        let lock = socket_flags::LOCK_CLOSE;
                        assert_eq!(
                            sockets.set_flags(fd, mask | lock, value | lock, &held, None),
                            0
                        );
                        held.close(&writer, &sockets, message.as_deref());
                    }
                }
                true
            };
            let first = Recorder::new();
            let dyn_first: Rc<dyn Socket> = first.clone();
            sockets.add(&writer, &dyn_first, None, None).unwrap();
            let fd = first.base().id.get();
            said.send(fd).unwrap();
            // The first send arrives and is done here.
            steps.recv().unwrap();
            assert!(apply(inbox.recv().unwrap()));
            assert_eq!(first.events(), vec![Event::Send(b"hello".to_vec(), 0)]);
            // The socket goes and another gets its number before the
            // second send, which was made on the first, is looked at.
            sockets.remove_socket(&writer, &*first).unwrap();
            let second = Recorder::new();
            let dyn_second: Rc<dyn Socket> = second.clone();
            sockets.add(&writer, &dyn_second, None, None).unwrap();
            assert_eq!(second.base().id.get(), fd);
            assert!(!apply(inbox.recv().unwrap()));
            assert_eq!(second.events(), vec![]);
            said.send(fd).unwrap();
            // autoClose under the sender's lock: the socket closes when the
            // sender's context lets go, which is when the flags arrive.
            steps.recv().unwrap();
            assert!(apply(inbox.recv().unwrap()));
            assert_eq!(second.events(), vec![Event::Close(None)]);
            said.send(fd).unwrap();
            // Its close has run: the socket leaves the set.
            steps.recv().unwrap();
            sockets.remove_socket(&writer, &*second).unwrap();
            said.send(fd).unwrap();
            steps.recv().unwrap();
            assert!(inbox.try_recv().is_err());
            sockets.shutdown();
        }
    });
    let closing = SocketAutoCloseSet::new();
    let auto = socket_flags::AUTO_CLOSE;
    let fd = heard.recv().unwrap();
    assert_eq!(fd, thread_socket_base(1) + SocketRow::UNRESERVED_START);
    assert!(node.sockets.is_foreign(fd));
    // Sent: the owner does it.
    assert_eq!(
        node.sockets
            .send(&node.writer, fd, b"hello", 0, None)
            .unwrap(),
        0
    );
    assert_eq!(
        node.sockets
            .send(&node.writer, fd, b"late", 0, None)
            .unwrap(),
        0
    );
    // A number of that thread that is no socket, and a thread that has no
    // sockets: no such socket.
    assert_eq!(
        node.sockets
            .send(&node.writer, fd + 1, b"x", 0, None)
            .unwrap(),
        WASI_ERRNO_BADF
    );
    assert_eq!(
        node.sockets.set_flags(fd + 1, auto, auto, &closing, None),
        WASI_ERRNO_BADF
    );
    assert_eq!(
        node.sockets
            .send(&node.writer, thread_socket_base(9) + 7, b"x", 0, None)
            .unwrap(),
        WASI_ERRNO_BADF
    );
    go.send(()).unwrap();
    assert_eq!(heard.recv().unwrap(), fd);
    // The flags of a context that holds the socket with lockClose go to
    // the owner when the context lets go.
    let both = auto | socket_flags::LOCK_CLOSE;
    assert_eq!(node.sockets.set_flags(fd, both, both, &closing, None), 0);
    closing.close(&node.writer, &node.sockets, None);
    go.send(()).unwrap();
    assert_eq!(heard.recv().unwrap(), fd);
    // Closing: its flags cannot be changed any more; a send is still taken
    // (the owner's socket decides what a send after its close is).
    assert_eq!(
        node.sockets.set_flags(fd, auto, 0, &closing, None),
        WASI_ERRNO_ACCES
    );
    go.send(()).unwrap();
    assert_eq!(heard.recv().unwrap(), fd);
    // Gone: no such socket.
    assert_eq!(
        node.sockets.send(&node.writer, fd, b"x", 0, None).unwrap(),
        WASI_ERRNO_BADF
    );
    assert_eq!(
        node.sockets.set_flags(fd, auto, auto, &closing, None),
        WASI_ERRNO_BADF
    );
    go.send(()).unwrap();
    owner.join().unwrap();
}

/// Asks for the storage use of its execution and fails unless the answer
/// is 32 bytes.
const STORAGE_USAGE: &str = r#"
(module
  (import "env" "kvGetStorageUsage" (func $usage (param i32 i32) (result i64)))
  (memory 1)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (if (i64.ne (call $usage (i32.const 2048) (i32.const 64)) (i64.const 32)) (then unreachable))))
"#;

/// Storage billing (gofractally/psibase#2437): any service may import
/// `kvGetStorageUsage`, and only a privileged one may call it.
#[test]
fn the_storage_use_is_read_by_a_privileged_service_only() {
    let node = Node::new("storage-usage");
    node.install("x-usage", true, STORAGE_USAGE);
    let (result, _) = run_action(&node, "x-usage", None);
    assert_eq!(result, Ok(()));
    node.install("x-nousage", false, STORAGE_USAGE);
    let (result, _) = run_action(&node, "x-nousage", None);
    assert_eq!(
        result,
        Err(Error::msg("kvGetStorageUsage requires privileges"))
    );
}

/// What a block's `onBlock` sends to a socket of another thread waits
/// until the block is the head (gofractally/psibase#2419): it is sent, in
/// order, when the head is published on the block's chain; it is replaced
/// by the node's own answer, once for each socket, when the head passes
/// the block's number on another chain; and it stays while the head is
/// below the block.
#[test]
fn what_on_block_sends_waits_for_the_head() {
    use psinode_native::socket::{thread_socket_base, Foreign, SocketRouter};
    use std::sync::mpsc;
    let node = Node::new("socket-block-hold");
    let router = SocketRouter::new();
    node.sockets.attach_router(router.clone());
    let (post, inbox) = mpsc::channel::<Foreign>();
    router
        .register(1, Box::new(move |op| post.send(op).is_ok()))
        .unwrap();
    let share = node.system.shared_database.share();
    let (go, steps) = mpsc::channel::<()>();
    let (said, heard) = mpsc::channel::<i32>();
    let owner = std::thread::spawn({
        let router = router.clone();
        move || {
            let shared = share.attach().unwrap();
            let writer = shared.create_writer();
            let sockets = Sockets::new_thread(shared.clone(), thread_socket_base(1));
            sockets.attach_router(router);
            let socket = Recorder::new();
            let dyn_socket: Rc<dyn Socket> = socket.clone();
            sockets.add(&writer, &dyn_socket, None, None).unwrap();
            said.send(socket.base().id.get()).unwrap();
            steps.recv().unwrap();
            sockets.remove_socket(&writer, &*socket).unwrap();
            sockets.shutdown();
        }
    });
    let fd = heard.recv().unwrap();
    let id = |n: u8| psibase::Checksum256::from([n; 32]);
    let sent = |inbox: &mpsc::Receiver<Foreign>| -> Vec<Vec<u8>> {
        inbox
            .try_iter()
            .map(|op| match op {
                Foreign::Send { data, .. } => data,
                Foreign::Flags { .. } => b"flags".to_vec(),
            })
            .collect()
    };
    let lost = || b"lost".to_vec();
    // Outside a block's onBlock: at once.
    assert_eq!(
        node.sockets
            .send(&node.writer, fd, b"now", 0, None)
            .unwrap(),
        0
    );
    assert_eq!(sent(&inbox), vec![b"now".to_vec()]);
    for (num, texts) in [
        (5u32, vec!["five"]),
        (6, vec!["six", "six again"]),
        (7, vec!["seven"]),
    ] {
        node.sockets.hold_for_block(num, id(num as u8));
        for text in texts {
            assert_eq!(
                node.sockets
                    .send(&node.writer, fd, text.as_bytes(), 0, None)
                    .unwrap(),
                0
            );
        }
        node.sockets.end_block_hold();
    }
    assert_eq!(sent(&inbox), Vec::<Vec<u8>>::new());
    assert_eq!(node.sockets.block_hold_len(), 4);
    // The head is below all of them: nothing.
    node.sockets.release_block_hold(4, &|_| Some(id(0)), &lost);
    assert_eq!(sent(&inbox), Vec::<Vec<u8>>::new());
    // The head is a block 6 that is not the one that answered, on 5.
    node.sockets
        .release_block_hold(6, &|num| Some(if num == 5 { id(5) } else { id(60) }), &lost);
    assert_eq!(sent(&inbox), vec![b"five".to_vec(), b"lost".to_vec()]);
    assert_eq!(node.sockets.block_hold_len(), 1);
    node.sockets
        .release_block_hold(7, &|num| Some(id(num as u8)), &lost);
    assert_eq!(sent(&inbox), vec![b"seven".to_vec()]);
    assert_eq!(node.sockets.block_hold_len(), 0);
    go.send(()).unwrap();
    owner.join().unwrap();
}
