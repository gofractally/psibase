//! One transaction, or one entry that is not a transaction
//! (`TransactionContext.hpp`, `TransactionContext.cpp`): the execution
//! contexts of the services it touches, the alternate (subjective) contexts,
//! the stack budget, resource deltas, subjective data recorded or replayed,
//! the abort protocol, and the compile policy.
//!
//! The context is shared (`Rc`) with the host objects of its services, which
//! hold it weakly; its state is in cells because a host function runs while
//! the code that entered wasm is still on the stack. It is single-threaded
//! like everything above the storage layer today (`NOTES.md`, "Threads").

use crate::action_context::ActionContext;
use crate::block_context::BlockContext;
use crate::bucket_set::{call_flags, Bucket};
use crate::db_mode::DbMode;
use crate::error::{check, check_as, Cause, Error, Result};
use crate::execution_context::{ExecutionContext, Named, CALLER_SUDO};
use crate::native_functions::vm_options;
use crate::socket::SocketAutoCloseSet;
use crate::vm_engine::set_code;
use crate::watchdog::Watchdog;
use psibase as nt;
use psibase::{
    AccountNumber, Action, ActionTrace, Checksum256, Claim, CodeRow, ConfigRow, GenesisActionData,
    MethodNumber, ProcessTransactionArgs, SignedTransaction, TransactionTrace, VMOptions,
    WasmConfigRow,
};
use psizam::admission::Scope;
use psizam::engine::EntryPoint;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Nanoseconds on a monotonic clock (`steady_clock`), from an arbitrary
/// start. Subjective: only `clockTimeGet` reads it.
pub fn monotonic_nanos() -> u64 {
    use std::sync::OnceLock;
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_nanos() as u64
}

/// What the watchdog's thread shares with the context it watches (C++
/// `TransactionContextImpl::mutex`, `timedOut` and the interrupters of the
/// execution contexts).
#[derive(Default)]
struct TimeoutState {
    /// With a thread budget (`budget.rs`) this is the thread's flag, which
    /// is also the interrupt flag of every instance: `interrupters` stays
    /// empty and its mutex is never taken.
    timed_out: Arc<AtomicBool>,
    interrupters: Mutex<Vec<psizam::engine::Interrupter>>,
}

impl TimeoutState {
    /// C++ `TransactionContextImpl::asyncTimeout`. Called on the watchdog's
    /// thread, possibly more than once.
    fn async_timeout(&self) {
        let interrupters = self.interrupters.lock().unwrap_or_else(|e| e.into_inner());
        self.timed_out.store(true, Ordering::SeqCst);
        for interrupter in interrupters.iter() {
            if !interrupter.fired() {
                interrupter.fire();
            }
        }
    }
}

/// WHAT THE NODE DRAWS FROM A COUNTED RUN OF VERIFY CODE besides what its
/// calls to the node cost (doc/consensus/claims-build.md, 4.1): the
/// chain's `setup` for each code the run calls, the first time the check
/// enters it, and for each 64 KiB page of memory an instance of the check
/// holds, the chain's page (a quarter of the `setup`, rounded down).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClaimDraws {
    pub setup: u64,
    pub page: u64,
}

impl ClaimDraws {
    /// The draws under a chain's pair.
    pub fn of(pair: psibase::claim_gas::Pair) -> ClaimDraws {
        ClaimDraws {
            setup: pair.setup,
            page: psibase::claim_gas::page(pair.setup),
        }
    }

    /// Nothing for a code or a page: a node's own pre-check of a claim,
    /// which has no transaction and so no pair. What it called and how
    /// many pages it held are counted all the same.
    pub const NOTHING: ClaimDraws = ClaimDraws { setup: 0, page: 0 };
}

/// The refusal of a run of verify code that used more than it was given:
/// the engine stopped it, or a draw of the node was more than it had left.
pub fn run_over() -> Error {
    Error::caused(Cause::Gas, psibase::claim_gas::Refusal::RunOver.to_string())
}

/// What an execution is refused with that has no room for one more code,
/// where the limit is not the chain's limit of services in a transaction
/// (`TransactionContext::count_call`, and the node's pool of instances).
pub const NO_ROOM_FOR_CODE: &str = "exceeded maximum number of running services";

/// What [`TransactionContext::exec_export`] refuses an entry point with
/// that is not the entry of a run a socket causes, after the entry
/// point's name. The node's own mistake, and of that class
/// (`Error::Engine`): no code decides it, and it says nothing of a block.
pub const NOT_A_SOCKETS_ENTRY: &str = " is not the entry of a run that a socket causes";

/// How many codes one execution under `limits` may enter where the limit
/// is these limits' own (`ServiceCount::Verify`, `ServiceCount::Node`, a
/// service's call in the run mode `verify`, the other run modes inside a
/// transaction): the row's number, and at most what a node has room for.
fn code_limit_of(limits: &WasmConfigRow) -> u32 {
    limits
        .numExecutionMemories
        .min(WasmConfigRow::MAX_EXECUTION_MEMORIES)
}

/// Whether an execution that has counted `counted` codes and may enter
/// `limit` has room for one it has not counted.
fn has_room(counted: usize, limit: u32) -> bool {
    counted < limit as usize
}

/// ROOM FOR THE CODE A CLAIM NAMES, UNDER THE LIMITS FOR PROOFS
/// (doc/consensus/claims-build.md, 4.3, B2b). The check of a claim is an
/// execution of its own whose count starts at nothing
/// (`TransactionContext::start_service_count`), and the code the claim
/// names is the first it counts (`TransactionContext::count_call`): this
/// is that count's question, of that first code, by the same two
/// functions. Limits with room for no code refuse it, whatever the code
/// is. A block's write of the limits is held to a floor of 1, and so is
/// every other way a row of limits comes into a state a node holds (a row
/// of a state delta, the state of a snapshot file:
/// doc/consensus/claims-build.md, 4.3, "Where limits are held"). So this
/// refuses only a row put into a state by hand: a second guard.
///
/// It reads the limits and a constant of the node, and no byte of any
/// code. It is asked once for a transaction with claims before any code
/// of a claim is looked for (`BlockContext::before_runs`), by every kind
/// of node; where a claim's code is then run its count cannot fail for
/// the code the claim names, and fails only for a code that code calls.
pub fn check_room_for_claimed_code(limits: &WasmConfigRow) -> Result<()> {
    check_as(
        has_room(0, code_limit_of(limits)),
        Cause::Node,
        NO_ROOM_FOR_CODE,
    )
}

/// THE ENTRY POINTS A RUN UNDER THE LIMITS OF A TABLE IS ENTERED BY: the
/// functions through which such a run begins in a code and can end well.
///
/// Under the limits for proofs every run is the check of a claim or a
/// service's question in the run mode `verify`, and enters its code by
/// `called` ([`TransactionContext::exec_verify_proof`],
/// [`TransactionContext::exec_non_trx_action`] of a check,
/// `enter_verify_call`). Under the limits for services a transaction is
/// entered by `processTransaction` (`exec_process_transaction`); an
/// action outside a transaction and every call of a service by `called`;
/// a request by `serve`; a socket's message and its end by `recv` and
/// `close`.
///
/// What the node enters BESIDES the entry of a run does not belong here:
/// the function a module's start section names, its export `start`,
/// `psibase_alloc` for the entry's arguments. A run that enters them
/// still has to enter its entry.
///
/// THE SET IS THE SET OF RUNS BY CONSTRUCTION. A code is entered by an
/// entry point of the engine and by nothing else: every function of the
/// node that begins a run names its `EntryPoint`, none takes the name of
/// an export as text. (The engine has four functions that enter an
/// export by a name, for its own tests and scenarios. They are behind
/// its feature `testing`, which no build of the node has: a call of
/// one here does not compile.) And this is asked of every entry
/// point there is ([`entries_under`] goes over `EntryPoint::ALL`), with
/// no arm for "the rest": an entry point added to the engine does not
/// compile here until it is said what it is to the runs of each table.
fn enters_a_run_under(entry: EntryPoint, table: nt::NativeTable) -> bool {
    match entry {
        // entered besides the entry of a run
        EntryPoint::Start | EntryPoint::Alloc => false,
        // the check of a claim, a question in the run mode `verify`, an
        // action outside a transaction, every call of a service
        EntryPoint::Called => true,
        // a transaction; a request; a socket's message and its end
        EntryPoint::ProcessTransaction
        | EntryPoint::Serve
        | EntryPoint::Recv
        | EntryPoint::Close => table != nt::PROOF_WASM_CONFIG_TABLE,
    }
}

/// The entry points [`enters_a_run_under`] names for `table`.
fn entries_under(table: nt::NativeTable) -> impl Iterator<Item = EntryPoint> {
    EntryPoint::ALL
        .into_iter()
        .filter(move |entry| enters_a_run_under(*entry, table))
}

/// THE FLOOR OF `max_stack_bytes` IN THE LIMITS OF A TABLE
/// (doc/consensus/claims-build.md, 4.3, B2d): the least cost, by the
/// stack rule, of a function a run under the table is entered by and can
/// end well through. A function costs of the stack the fixed part of
/// every function and the bytes of its parameters, locals and operands;
/// an entry point's parameters are the node's, so one costs no less than
/// admission's accounting gives a function of its type with nothing in
/// it (`psizam::admission::least_stack_of_entry`). Under limits with
/// less stack than the least of a table's entries no run under them is
/// entered, whatever the code is: under the limits for proofs no claim
/// is accepted, under the limits for services no transaction runs.
///
/// No figure is written here. With the entry points as they are the
/// floor of the limits for proofs is that of `called`, and the floor of
/// the limits for services that of `processTransaction`, which `serve`,
/// `recv` and `close` share and `called` is above.
pub fn stack_floor(table: nt::NativeTable) -> u32 {
    entries_under(table)
        .map(|entry| {
            // (`the_engines_entry_points_are_admissions`, in the engine)
            psizam::admission::least_stack_of_entry(entry.name())
                .expect("an entry point of the engine is one of admission's")
        })
        .min()
        .expect("a run under a table has an entry")
}

/// WHETHER LIMITS OF A TABLE HOLD THE STACK AN ENTRY UNDER THEM COSTS AT
/// THE LEAST ([`stack_floor`]). The one question, asked in two places,
/// each in its own words: where a row of limits is written, of either
/// table (`native_functions::verify_wasm_config_row`), and of the limits
/// for proofs before any claim of a transaction is looked at
/// ([`check_stack_enters_claimed_code`]).
pub fn check_stack_floor(
    table: nt::NativeTable,
    options: &psibase::VMOptions,
) -> std::result::Result<(), psizam::admission::UnderFloor> {
    vm_options(options).check_stack_floor(stack_floor(table))
}

/// THE STACK THE ENTRY OF A CLAIM'S CODE COSTS AT THE LEAST, UNDER THE
/// LIMITS FOR PROOFS (doc/consensus/claims-build.md, 4.3, B2d). The node
/// enters the code a claim names by `called`, with the parameters it
/// fixes. Where the limits for proofs hold less stack than a function of
/// that type costs with nothing in it, the run of every claim ends where
/// its entry is entered at the latest, as a stack overflow. That is said
/// here in those words, from the limits and no byte of any code. Limits
/// with exactly that much pass: what a code's own functions cost is the
/// code's, and its run says it.
///
/// The check that the code makes where a function is entered is in the
/// code the engine compiles, with the cost admission's accounting gave
/// the function: no function of the node asks it, so this asks the same
/// accounting. A block's write of the limits is held to the same floor
/// by the same function ([`check_stack_floor`]), and so is every other
/// way a row of limits comes into a state a node holds (a row of a state
/// delta, the state of a snapshot file: 4.3, "Where limits are held"). So
/// this refuses only a row put into a state by hand: a second guard.
///
/// It is asked once for a transaction with claims before any code of a
/// claim is looked for (`BlockContext::before_runs`), by every kind of
/// node.
pub fn check_stack_enters_claimed_code(limits: &WasmConfigRow) -> Result<()> {
    check_stack_floor(nt::PROOF_WASM_CONFIG_TABLE, &limits.vmOptions)
        .map_err(|_| Error::caused(Cause::Stack, psizam::engine::STACK_OVERFLOW))
}

/// WHAT THE NODE KNOWS OF THE PROOFS OF THE TRANSACTION A CONTEXT RUNS,
/// for the one rule that asks (doc/consensus/claims-build.md, 4.2, G6: a
/// put that changes the claim gas pair is held to the proofs of the
/// transaction that makes it).
#[derive(Debug, Clone, Default)]
pub enum ProofsOf {
    /// No transaction whose proofs this node checked is being run: the
    /// block's start, a callback, a query, anything a node runs for
    /// itself. Such a run changes no pair.
    #[default]
    Unchecked,
    /// The transaction being run, accepted by the check of its proofs
    /// (`BlockContext::verify_proofs`): its budget and what each claim's
    /// run left.
    Checked(Rc<crate::block_context::ProofsChecked>),
    /// A transaction of a block that a node executes without running the
    /// code of its claims: a node that takes the producers' word for
    /// proofs (4.3, "A node that runs no code of a claim"). What it knows
    /// of the transaction with no run, the budget it states and how many
    /// claims it has, is held to the two parts of the rule that need no
    /// more; the two that need what the runs left are the producers' word.
    NotRun { budget: u16, claims: usize },
    /// The rule is not this run's to ask: a node's trial run of a
    /// transaction decides no block, and has no check of its proofs in
    /// hand.
    NotJudged,
}

/// C++ `TransactionContextImpl`.
struct TransactionContextImpl {
    wasm_config: RefCell<WasmConfigRow>,
    /// One instance for each code this execution entered, by what names
    /// the code ([`Named`]): never one for two.
    execution_contexts: RefCell<BTreeMap<Named, Rc<ExecutionContext>>>,
    /// Alt execution contexts are used when executing in a different run
    /// mode. They are always run in a subjective mode, and may be reset when
    /// not currently executing.
    alt_mode: Cell<bool>,
    alt_exec_contexts: RefCell<BTreeMap<Named, Rc<ExecutionContext>>>,
    /// doc/consensus/service-count.md: the names this execution has called,
    /// and those called inside calls in another run mode (which a node
    /// applying a block does not make as the producer did: theirs is the
    /// producer's own bound and never a consensus outcome). How many each
    /// may hold is set where the execution starts.
    called_services: RefCell<std::collections::BTreeSet<Named>>,
    alt_called_services: RefCell<std::collections::BTreeSet<Named>>,
    service_limit: Cell<u32>,
    alt_service_limit: Cell<u32>,
    /// The limit is the chain's, on a transaction: its message names it.
    service_limit_is_chains: Cell<bool>,
    /// The codes this execution ran for a service's calls in the run mode
    /// `verify` (doc/consensus/claims-build.md, 3.5), each by its hash:
    /// the code that was asked and every code it called. They are counted
    /// with the names of the group of the service that asked, once for
    /// each code, and stay counted when the call ends.
    asked_codes: RefCell<std::collections::BTreeSet<Named>>,
    alt_asked_codes: RefCell<std::collections::BTreeSet<Named>>,
    /// The call in the run mode `verify` that is open, if one is (never
    /// one inside another: verify code may not ask).
    verify_call: RefCell<Option<VerifyCallCount>>,
    /// The time since the context was made, where there is no watchdog.
    started: Instant,
    /// The time `unbilled` took out of this context's limit: loading and
    /// compiling the services it ran.
    unbilled_time: Cell<Duration>,
    timeout: Arc<TimeoutState>,
    /// `None` where the system context has no watchdog manager (a tool
    /// that only applies blocks).
    watchdog: Option<Watchdog>,
    /// The budget of the thread (`budget.rs`), where it has one.
    budget: Option<Arc<crate::budget::ThreadBudget>>,
    /// On a thread with a budget: the limit the budget counts for this
    /// context's run, where the context was given it before the budget
    /// began ([`TransactionContext::set_watchdog`]). `None`: it was given
    /// none then, and whatever the budget counts is not its to move.
    budget_limit: Cell<Option<Duration>>,
}

pub struct TransactionContext {
    pub block_context: Rc<BlockContext>,
    pub signed_transaction: Rc<SignedTransaction>,
    pub transaction_trace: RefCell<TransactionTrace>,
    pub config: RefCell<ConfigRow>,
    /// What this execution's writes added to and removed from the billed
    /// databases (doc/consensus/storage-billing.md): zero when it starts,
    /// never decreased, changed only by `kvPut` and `kvRemove`.
    pub storage_usage: Cell<psibase::StorageUsage>,
    pub remaining_stack: Cell<u32>,
    /// How many calls are open below the action the node started
    /// (`ConfigRow::maxCallDepth`, gofractally/psibase#2409).
    pub call_depth: Cell<u32>,
    /// How many numbers this execution took from `getSequence`
    /// (`native_functions::SEQUENCE_SHARE`, gofractally/psibase#2655).
    pub sequence_taken: Cell<u32>,
    /// Calls of `merkleSet` and of `merkleEvent`
    pub merkle_entries: Cell<[u32; 2]>,
    pub db_mode: Cell<DbMode>,
    /// The code a transaction's claim names asked the node for a call,
    /// whatever came of it: the outcome of the run then hangs on
    /// more of the chain's state than its own code and the limits.
    pub verify_made_call: Cell<bool>,
    pub subjective_data: RefCell<Vec<Vec<u8>>>,
    pub next_subjective_read: Cell<usize>,

    pub imported_handles: RefCell<Vec<Bucket>>,
    pub exported_handles: RefCell<Vec<Bucket>>,

    /// Sockets that will be closed when the transaction context finishes.
    pub owned_sockets: SocketAutoCloseSet,

    /// What the block had emitted when this context began. If the context
    /// ends by a failure, what it emitted is forgotten, like its writes.
    pub event_start: [u32; 2],
    event_log_start: usize,

    /// On an index thread: the gas the action in hand has left (its
    /// instance is given it when it is entered and gives back what is
    /// left). `None` everywhere else: nothing is counted.
    pub fuel: Cell<Option<u64>>,
    /// A RUN OF VERIFY CODE THAT IS COUNTED (the code of a transaction's
    /// claim, or of a service's question): what the
    /// node draws from `fuel` for it ([`ClaimDraws`]). Set with the gas
    /// ([`TransactionContext::count_claim`]).
    pub claim_draws: Cell<Option<ClaimDraws>>,
    /// In that run: what it was given, how many codes the code that was
    /// entered called (each drew one `setup`), and how many pages of
    /// memory its instances held, its own and theirs (each drew one
    /// page).
    pub claim_given: Cell<u64>,
    pub claim_called: Cell<u64>,
    pub claim_pages: Cell<u64>,
    /// In that run: each code it called, where the check first entered
    /// it, by its hash. What a node's own
    /// pre-check of a claim remembers of a run that made a call, and what
    /// its token is made over (`claim_memory`; claims-build.md, 4.5).
    pub claim_called_codes: RefCell<Vec<crate::claim_memory::Called>>,
    /// IN THE LISTED MODE: the list the check was handed with the state it
    /// runs on (doc/consensus/claims-build.md, 5.3, "Where P1's list comes
    /// from"). The code of a producer's claim, and every code it calls, is
    /// asked of it before the state is ([`TransactionContext::lists`]). A
    /// context that was handed none lists nothing.
    listed: Rc<[psibase::BlockHeaderAuthAccount]>,
    /// The proofs of the transaction this context runs ([`ProofsOf`]).
    pub proofs: RefCell<ProofsOf>,
    /// Time this context spent making instances, and running their start
    /// function and `start` export (measurements: `index_threads.rs`).
    pub instantiate_time: Cell<Duration>,
    pub start_time: Cell<Duration>,

    /// Whether this context keeps a trace (`SystemContext::trace`).
    pub tracing: bool,
    /// Whether the failure of a run names where it began: the message of
    /// the first service that aborted, when a caller replaced it with its
    /// own (`SystemContext::trace`). This is the node's setting and not
    /// `tracing`: a run that keeps no trace (`untraced`) still answers
    /// with the reason, which is the text of an error and no copy of an
    /// argument.
    pub origin_shown: bool,
    /// Set by `abortMessage` as it fails: the failure in flight is a
    /// service's abort and not a failure of the node (a limit, a timeout, a
    /// trap), which is never given to a caller.
    pub service_abort: Cell<bool>,
    /// What the service that aborted last passed to `abortMessage`.
    pub abort_error: RefCell<Vec<u8>>,
    /// A service has aborted and a caller was told. The transaction is
    /// failed whatever happens next.
    pub aborting: Cell<bool>,
    /// The first abort, as the transaction's error reads today.
    pub first_abort: RefCell<Option<String>>,

    /// C++ `std::uncaught_exceptions() > uncaughtAtStart` in the
    /// destructor: whoever used the context says that it failed.
    failed: Cell<bool>,
    imp: TransactionContextImpl,
    this: Weak<TransactionContext>,
}

/// WHAT CODE NAMED BY ITS HASH IS HANDED AS ITS ACTION
/// (doc/consensus/claims-build.md, H.5, "What a trace records, and what
/// the code is handed"): no sender, no name of its own, the method, and
/// as data the arguments alone, the bytes after the 32 of the hash, which
/// `psibase::code_named` gave. The trace keeps the action as it was
/// entered (`ActionContext::entered_by_hash`).
fn handed_by_hash(method: MethodNumber, arguments: &[u8]) -> Action {
    Action {
        sender: AccountNumber::default(),
        service: AccountNumber::default(),
        method,
        rawData: arguments.to_vec(),
    }
}

fn empty_trace() -> TransactionTrace {
    TransactionTrace {
        action_traces: Vec::new(),
        error: None,
        cause: None,
    }
}

impl TransactionContext {
    pub fn new(
        block_context: &Rc<BlockContext>,
        signed_transaction: Rc<SignedTransaction>,
        db_mode: DbMode,
    ) -> Rc<TransactionContext> {
        let tracing = block_context.system_context.trace;
        Self::make(block_context, signed_transaction, db_mode, tracing, None)
    }

    /// A CONTEXT THAT CHECKS A PRODUCER'S CLAIM: the listed mode, on the
    /// state of `block_context` and with the list that state stands for
    /// (doc/consensus/claims-build.md, 5.3). The mode and the list come
    /// together and in no other way: a context made in the listed mode by
    /// [`TransactionContext::new`] has no list, and finds no code.
    pub fn listed(
        block_context: &Rc<BlockContext>,
        list: Rc<[psibase::BlockHeaderAuthAccount]>,
    ) -> Rc<TransactionContext> {
        let tracing = block_context.system_context.trace;
        Self::make(
            block_context,
            Rc::new(SignedTransaction::default()),
            DbMode::verify_listed(),
            tracing,
            Some(list),
        )
    }

    /// A context that keeps no trace: no copy is made of an action's
    /// arguments, of what it returned or of what it wrote to the console,
    /// for any call of the run. For runs whose trace nobody is given (the
    /// HTTP server's: a request, a reply to a request a service sent, a
    /// WebSocket message). What a local service passes to another there
    /// may be a secret of the node's vault, and what is never copied
    /// cannot be shown by a later reader of traces.
    pub fn untraced(
        block_context: &Rc<BlockContext>,
        signed_transaction: Rc<SignedTransaction>,
        db_mode: DbMode,
    ) -> Rc<TransactionContext> {
        Self::make(block_context, signed_transaction, db_mode, false, None)
    }

    fn make(
        block_context: &Rc<BlockContext>,
        signed_transaction: Rc<SignedTransaction>,
        db_mode: DbMode,
        tracing: bool,
        listed: Option<Rc<[psibase::BlockHeaderAuthAccount]>>,
    ) -> Rc<TransactionContext> {
        debug_assert!(block_context.writer.is_some() || db_mode.is_read_only());
        let system = &block_context.system_context;
        let budget = system.thread_budget.borrow().clone();
        let timeout = Arc::new(match &budget {
            Some(budget) => TimeoutState {
                timed_out: budget.flag().clone(),
                interrupters: Mutex::new(Vec::new()),
            },
            None => TimeoutState::default(),
        });
        let watchdog = match &budget {
            // The thread's budget limits the run; no watchdog besides.
            Some(_) => None,
            None => system.watchdog_manager.borrow().as_ref().map(|manager| {
                let timeout = timeout.clone();
                Watchdog::new(manager, Box::new(move || timeout.async_timeout()))
            }),
        };
        Rc::new_cyclic(|this| TransactionContext {
            block_context: block_context.clone(),
            signed_transaction,
            transaction_trace: RefCell::new(empty_trace()),
            config: RefCell::new(ConfigRow::default()),
            storage_usage: Cell::new(Default::default()),
            remaining_stack: Cell::new(0),
            call_depth: Cell::new(0),
            sequence_taken: Cell::new(0),
            merkle_entries: Cell::new([0; 2]),
            db_mode: Cell::new(db_mode),
            verify_made_call: Cell::new(false),
            subjective_data: RefCell::new(Vec::new()),
            next_subjective_read: Cell::new(0),
            imported_handles: RefCell::new(Vec::new()),
            exported_handles: RefCell::new(Vec::new()),
            owned_sockets: SocketAutoCloseSet::new(),
            event_start: block_context.event_count.get(),
            event_log_start: block_context.events.borrow().len(),
            fuel: Cell::new(None),
            claim_draws: Cell::new(None),
            claim_given: Cell::new(0),
            claim_called: Cell::new(0),
            claim_pages: Cell::new(0),
            claim_called_codes: RefCell::new(Vec::new()),
            listed: listed.unwrap_or_else(|| Rc::from(Vec::new())),
            proofs: RefCell::new(ProofsOf::Unchecked),
            instantiate_time: Cell::new(Duration::ZERO),
            start_time: Cell::new(Duration::ZERO),
            tracing,
            origin_shown: block_context.system_context.trace,
            service_abort: Cell::new(false),
            abort_error: RefCell::new(Vec::new()),
            aborting: Cell::new(false),
            first_abort: RefCell::new(None),
            failed: Cell::new(false),
            imp: TransactionContextImpl {
                wasm_config: RefCell::new(WasmConfigRow::default()),
                execution_contexts: RefCell::new(BTreeMap::new()),
                alt_mode: Cell::new(false),
                alt_exec_contexts: RefCell::new(BTreeMap::new()),
                called_services: RefCell::default(),
                alt_called_services: RefCell::default(),
                service_limit: Cell::new(0),
                alt_service_limit: Cell::new(0),
                service_limit_is_chains: Cell::new(false),
                asked_codes: RefCell::default(),
                alt_asked_codes: RefCell::default(),
                verify_call: RefCell::new(None),
                started: Instant::now(),
                unbilled_time: Cell::new(Duration::ZERO),
                timeout,
                watchdog,
                budget,
                budget_limit: Cell::new(None),
            },
            this: this.clone(),
        })
    }

    /// THE NEXT RUN OF VERIFY CODE THIS CONTEXT MAKES IS COUNTED: it has
    /// `gas` and no more, across every code it enters, and the node draws
    /// from the same gas by `draws` (doc/consensus/claims-build.md, 4.1,
    /// 4.4). What is left afterwards is in `fuel`: nothing left is a run
    /// over what it was given. A run of the code of a transaction's claim
    /// that is not told this has no gas and ends at once.
    pub fn count_claim(&self, gas: u64, draws: ClaimDraws) {
        self.fuel.set(Some(gas));
        self.claim_draws.set(Some(draws));
        self.claim_given.set(gas);
        self.claim_called.set(0);
        self.claim_pages.set(0);
        self.claim_called_codes.borrow_mut().clear();
    }

    /// A NODE'S OWN PRE-CHECK OF A CLAIM IS COUNTED LIKE ANY RUN OF A
    /// CLAIM'S CODE (doc/consensus/claims-build.md, 4.5). It has the
    /// claim's action and no transaction, so no budget and no pair: it is
    /// given the larger `limit` of the record's two pairs, which no
    /// transaction can give one run more than, and the node draws nothing
    /// for a code or a page (what those cost hangs on the pair). What it
    /// used is held to a budget where the claim's transaction is checked.
    pub fn count_pre_check(&self) -> Result<()> {
        let record = crate::native_functions::claim_gas_record(&self.block_context.db)?;
        let most = record.current.limit.max(record.previous.limit);
        self.count_claim(most.saturating_add(1), ClaimDraws::NOTHING);
        Ok(())
    }

    /// What a counted run that has ended left, apart from the pair it was
    /// made under. `None`: the run is not counted, or it is OVER what it
    /// was given (doc/consensus/claims-build.md, 4.4): the engine stopped
    /// it for gas, a draw of the node was more than it had left, or it
    /// ended, in whatever way, with nothing left. Given one more than a
    /// limit, each of the three is so exactly where the run used more
    /// than the limit.
    pub fn claim_run(&self) -> Option<psibase::claim_gas::Run> {
        let draws = self.claim_draws.get()?;
        let left = self.fuel.get().filter(|left| *left > 0)?;
        let (called, pages) = (self.claim_called.get(), self.claim_pages.get());
        Some(psibase::claim_gas::Run {
            // (what the node drew for the codes and the pages is in what
            // the run used: it is kept apart, by their numbers)
            counted: (self.claim_given.get() - left) - called * draws.setup - pages * draws.page,
            called,
            pages,
        })
    }

    /// Draws `amount` from what a counted run has left, between two
    /// entries of its code (while an instance runs the gas is the
    /// instance's). A run that has less has none from here on, and is
    /// refused as a run over its budget is: this is the node's refusal and
    /// no abort of a service.
    pub fn draw(&self, amount: u128) -> Result<()> {
        let Some(left) = self.fuel.get() else {
            return Ok(());
        };
        if u128::from(left) < amount {
            self.fuel.set(Some(0));
            self.service_abort.set(false);
            return Err(run_over());
        }
        self.fuel.set(Some(left - amount as u64));
        Ok(())
    }

    /// Says that what this context was made for failed: when it goes, what
    /// it emitted is forgotten (the C++ destructor sees the exception in
    /// flight).
    pub fn set_failed(&self) {
        self.failed.set(true);
    }

    /// Takes the trace out (C++: the caller's `TransactionTrace&`).
    pub fn take_trace(&self) -> TransactionTrace {
        let mut trace = std::mem::replace(&mut *self.transaction_trace.borrow_mut(), empty_trace());
        // For `error::fail_trace`: the failure, if there is one, is a
        // service's own abort
        let failed = trace
            .action_traces
            .iter()
            .any(|action| action.error.is_some());
        trace.cause = (failed && self.service_abort.get()).then_some(0);
        trace
    }

    fn rc(&self) -> Rc<TransactionContext> {
        self.this.upgrade().expect("in use")
    }

    /// The node's own failure for a service that goes on after `call` told
    /// it of an abort: it made a host call other than `abortMessage` or a
    /// user interface event, or it returned. No caller runs after this.
    pub fn fail_if_told(&self) -> Result<()> {
        if self.aborting.get() {
            const CAUSE: &str = "a service went on after it was told of an abort";
            // A developer (the node traces) also sees where it began
            let first = self.first_abort.borrow();
            return Err(Error::caused(
                Cause::Refused,
                match (&*first, self.origin_shown) {
                    (Some(first), true) => format!("{CAUSE}: {first}"),
                    _ => CAUSE.to_string(),
                },
            ));
        }
        Ok(())
    }

    /// Takes what the context knows of aborts out of it, for a run whose
    /// aborts are not the transaction's: `service_abort`, `abort_error`,
    /// `aborting` and `first_abort` are left as in a context that has seen
    /// no abort. [`Self::put_back_abort_marks`] ends the run.
    fn take_abort_marks(&self) -> AbortMarks {
        AbortMarks {
            service_abort: self.service_abort.replace(false),
            abort_error: self.abort_error.take(),
            aborting: self.aborting.replace(false),
            first_abort: self.first_abort.take(),
        }
    }

    /// The four are again what they were when `marks` was taken: nothing
    /// is left of an abort made since.
    fn put_back_abort_marks(&self, marks: AbortMarks) {
        self.service_abort.set(marks.service_abort);
        *self.abort_error.borrow_mut() = marks.abort_error;
        self.aborting.set(marks.aborting);
        *self.first_abort.borrow_mut() = marks.first_abort;
    }

    /// One more call is open until what this returns is dropped. Fails, in
    /// the caller, if that is deeper than the chain allows: before the call
    /// has a trace, so that no trace is deeper than the limit. (C++
    /// `TransactionContext::enterCall`.)
    pub fn enter_call(&self) -> Result<CallOpen<'_>> {
        let limit = self.config.borrow().call_depth_limit();
        if self.call_depth.get() >= limit {
            return Err(Error::caused(
                Cause::Stack,
                format!("call depth exceeded: at most {limit} nested calls"),
            ));
        }
        self.call_depth.set(self.call_depth.get() + 1);
        Ok(CallOpen(&self.call_depth))
    }

    /// Whether the list this context was handed has code of `hash`: the
    /// library's one answer (`Consensus::listed_in`), asked for the code
    /// of a producer's claim and for every code it calls.
    pub fn lists(&self, hash: &Checksum256) -> bool {
        psibase::Consensus::listed_in(&self.listed, hash).is_some()
    }

    /// C++ `countCall`: the code `service` names receives a call, counted
    /// as doc/consensus/service-count.md defines. Fails, before anything is
    /// looked up or instantiated, if it is code this execution has not
    /// called and the execution may call no more. It is counted by what
    /// names it ([`Named`]): an account, or the hash of code named by its
    /// hash.
    ///
    /// While a service's call in the run mode `verify` is open (3.5 of
    /// claims-build.md) the code is named by its hash, and it is counted
    /// twice over. In the call's own count, which starts at nothing with
    /// each such call and is held to the limits for proofs, as the count
    /// of the check of a transaction's claim is. And among what the group
    /// of the service that asked has counted: a group's names and the
    /// codes run for it are together at most the group's limit, a code is
    /// counted there once in an execution however often it is run, and
    /// nothing is given back when a call ends. So no call has more instances than the
    /// group has room left, and a group's instances and those of its open
    /// call are never more than its limit.
    pub fn count_call(&self, service: Named) -> Result<()> {
        let imp = &self.imp;
        let mut open = imp.verify_call.borrow_mut();
        let alt = match &*open {
            Some(call) => call.alt,
            None => imp.alt_mode.get(),
        };
        let (called, asked, limit) = if alt {
            (
                &imp.alt_called_services,
                &imp.alt_asked_codes,
                imp.alt_service_limit.get(),
            )
        } else {
            (
                &imp.called_services,
                &imp.asked_codes,
                imp.service_limit.get(),
            )
        };
        let mut called = called.borrow_mut();
        let mut asked = asked.borrow_mut();
        // The group has no room: its words, whichever kind is refused
        let no_room = || {
            if !alt && imp.service_limit_is_chains.get() {
                Error::caused(
                    Cause::Limit,
                    format!("service limit exceeded: at most {limit} services in one transaction"),
                )
            } else {
                Error::caused(Cause::Node, NO_ROOM_FOR_CODE)
            }
        };
        match &mut *open {
            None => {
                if called.contains(&service) {
                    return Ok(());
                }
                if !has_room(called.len() + asked.len(), limit) {
                    return Err(no_room());
                }
                called.insert(service);
            }
            Some(call) => {
                if call.codes.contains(&service) {
                    return Ok(());
                }
                // The call's own count is asked first, with 3.2's words
                if !has_room(call.codes.len(), call.limit) {
                    return Err(Error::caused(Cause::Node, NO_ROOM_FOR_CODE));
                }
                if !asked.contains(&service) {
                    if !has_room(called.len() + asked.len(), limit) {
                        return Err(no_room());
                    }
                    asked.insert(service);
                }
                call.codes.insert(service);
            }
        }
        Ok(())
    }

    /// WHAT `getCalledServices` TELLS (doc/consensus/service-count.md,
    /// "What a privileged service is told"): the accounts this execution
    /// has counted so far in its own run mode, 8 bytes each with the low
    /// byte first, the lowest number first. One walk of the names in
    /// their order, made when a service asks: nothing is kept for it, and
    /// a call between services does nothing more than it did.
    ///
    /// Not the names of calls in another run mode (theirs is the
    /// producer's own count, which a node that applies the block does not
    /// make), and not code named by its hash: the code a service asked,
    /// which is counted beside the names, and the codes of a verify
    /// execution, which has no account at all.
    pub fn called_services(&self) -> Vec<u8> {
        let called = self.imp.called_services.borrow();
        let mut names = Vec::with_capacity(called.len() * 8);
        for named in called.iter() {
            if let Named::Account(account) = named {
                names.extend_from_slice(&account.value.to_le_bytes());
            }
        }
        names
    }

    /// C++ `isStartOfBlock`: the node's own transaction at the start of a
    /// block (`BlockContext::call_start_block`), known by its form, so that
    /// the node that produces a block and every node that applies it know
    /// the same transaction: exactly one action, from no account, to the
    /// transaction service's `startBlock`.
    fn is_start_of_block(&self) -> bool {
        let Ok(trx) = psio::pssz::try_from_pssz_trusted::<psibase::Transaction>(
            self.signed_transaction.transaction.bytes(),
        ) else {
            return false;
        };
        trx.actions.len() == 1
            && trx.actions[0].sender == AccountNumber::default()
            && trx.actions[0].service == psibase::TRANSACTION_SERVICE
            && trx.actions[0].method == MethodNumber::from("startBlock")
    }

    /// C++ `startServiceCount`.
    fn start_service_count(&self, kind: ServiceCount) {
        self.imp.called_services.borrow_mut().clear();
        self.imp.alt_called_services.borrow_mut().clear();
        self.imp.asked_codes.borrow_mut().clear();
        self.imp.alt_asked_codes.borrow_mut().clear();
        self.imp.service_limit_is_chains.set(false);
        // Calls in another run mode inside a transaction, and executions
        // that are the node's own (queries, callbacks to node-local
        // services, its run queue): the node's bound.
        //
        // No limit set here is above what the checks of the rows accept
        // (`verify_config_row`; `native_functions::check_limits`): each
        // is taken at its ceiling at the most, whatever a row says. A row
        // of limits comes into a state a node runs under in three places,
        // and each asks that one function: a service's write of the row,
        // a header that changes the limits for proofs, when the node
        // makes the state of the header, and the state a snapshot file
        // gives. The pool has `WasmConfigRow::EXECUTION_MEMORY_SLOTS`
        // slots, which is room for the execution's own services and those
        // of the other run modes.
        let node_bound = code_limit_of(&self.imp.wasm_config.borrow());
        self.imp.alt_service_limit.set(node_bound);
        match kind {
            ServiceCount::Transaction => {
                self.imp.service_limit.set(
                    self.config
                        .borrow()
                        .services_limit()
                        .min(ConfigRow::SERVICES_PER_TRANSACTION_CEILING),
                );
                self.imp.service_limit_is_chains.set(true);
            }
            // The node's own transaction at the start of a block is not held
            // to a number the producers set: no setting may stop it.
            ServiceCount::StartOfBlock => self
                .imp
                .service_limit
                .set(ConfigRow::SERVICES_PER_TRANSACTION_CEILING),
            // The chain's limit for proofs (the proof wasm configuration),
            // and the node's bound
            ServiceCount::Verify | ServiceCount::Node => self.imp.service_limit.set(node_bound),
        }
    }

    /// The preparation every entry but `exec_called_action` starts with.
    fn prepare(&self, wasm_config_table: nt::NativeTable, kind: ServiceCount) -> Result<()> {
        let db = &self.block_context.db;
        *self.config.borrow_mut() =
            db.kv_get_or_default::<ConfigRow, _>(ConfigRow::DB, &nt::config_key())?;
        self.load_wasm_config(wasm_config_table)?;
        self.start_service_count(kind);
        self.remaining_stack
            .set(self.imp.wasm_config.borrow().vmOptions.max_stack_bytes);
        Ok(())
    }

    fn load_wasm_config(&self, table: nt::NativeTable) -> Result<()> {
        let db = &self.block_context.db;
        // (no row: the default of the table, which is not the same for
        // the two tables)
        let wasm_config = crate::native_functions::wasm_config_of(db, table)?;
        *self.imp.wasm_config.borrow_mut() = wasm_config;
        Ok(())
    }

    /// Caution: each call to exec*(), except exec_called_action(), must be
    /// in a fresh TransactionContext instance.
    pub fn exec_transaction(&self) -> Result<()> {
        // Prepare for execution
        let kind = if !self.block_context.need_genesis_action.get() && self.is_start_of_block() {
            ServiceCount::StartOfBlock
        } else {
            ServiceCount::Transaction
        };
        self.prepare(nt::TRANSACTION_WASM_CONFIG_TABLE, kind)?;

        if self.block_context.need_genesis_action.get() {
            // The C++ reads the transaction through an unchecked view.
            let trx = psio::pssz::try_from_pssz_trusted::<psibase::Transaction>(
                self.signed_transaction.transaction.bytes(),
            )
            .map_err(|e| Error::msg(format!("invalid transaction: {e}")))?;
            check(
                trx.actions.len() == 1,
                "genesis transaction must have exactly 1 action",
            )?;
            let action = trx.actions.into_iter().next().expect("one");
            self.exec_genesis_action(action)?;
            self.block_context.need_genesis_action.set(false);
        } else {
            self.exec_process_transaction()?;
        }

        // (Nothing is done here for a transaction that changed the limits:
        // they were read when it started and it was held to those; the rows
        // it wrote were checked when it wrote them, so the next execution
        // reads values this node can honour, and the pool has room for the
        // largest of them from the start.)
        Ok(())
    }

    fn exec_genesis_action(&self, action: Action) -> Result<()> {
        let mut atrace = crate::action_context::empty_action_trace();
        if self.tracing {
            atrace.action = action.clone();
        }
        let result = (|| -> Result<()> {
            let db = &self.block_context.db;
            check(
                psio::pssz::validate_strict::<psio::pssz::Pssz, GenesisActionData>(&action.rawData)
                    .is_ok(),
                "invalid genesis action data",
            )?;
            let data: GenesisActionData = psio::from_pssz_trusted(&action.rawData);
            // The chain's debug status is the genesis record's: admission
            // in this block reads it from here, and the status row gets
            // the node's copy.
            let debug = data.debug == Some(true);
            match self.block_context.genesis_debug.get() {
                Some(first) => check(first == debug, "the genesis records differ in debug")?,
                None => {
                    self.block_context.genesis_debug.set(Some(debug));
                    if let Some(mut status) = db.kv_get::<psibase::StatusRow, _>(
                        psibase::StatusRow::DB,
                        &nt::status_key(),
                    )? {
                        status.debug = debug.then_some(true);
                        db.kv_put(psibase::StatusRow::DB, &nt::status_key(), &status)?;
                    }
                }
            }
            for service in &data.services {
                // An account whose primary is 0 is no account: the
                // numbers 0 to 255 (`native_functions::CODE_ROW_OF_NO_ACCOUNT`).
                check(
                    service.service.base().value != 0,
                    "an account whose primary is 0 is no account",
                )?;
                check(
                    db.kv_get::<CodeRow, _>(CodeRow::DB, &nt::code_key(service.service))?
                        .is_none(),
                    "account already created",
                )?;
                // Verify code is stored without tail calls, in the first
                // block as in every other. (Before the code is looked at:
                // a flagged service of a version the node does not know
                // is refused by this rule.)
                crate::native_functions::check_verify_code_version(
                    service.flags,
                    service.vmVersion,
                )?;
                let account = CodeRow {
                    codeNum: service.service,
                    flags: service.flags,
                    codeHash: [0u8; 32].into(),
                    vmType: 0,
                    vmVersion: 0,
                };
                db.kv_put(CodeRow::DB, &account.key(), &account)?;
                if service.flags & CodeRow::IS_VERIFY != 0 {
                    self.block_context
                        .modified_auth_accounts
                        .borrow_mut()
                        .insert(service.service);
                }
                // The first block's code is held to the checks of any
                // stored code: one stream, the stated size, admission.
                let module = crate::native_functions::stored_code_module(
                    &service.code,
                    service.inflatedSize,
                )?;
                if service.vmType == 0 {
                    self.admit_code(
                        &psibase::sha256(&service.code),
                        &module,
                        service.vmVersion,
                        false,
                    )?;
                }
                set_code(
                    db,
                    service.service,
                    service.vmType,
                    service.vmVersion,
                    service.inflatedSize,
                    &service.code,
                )?;
            }
            Ok(())
        })();
        if let Err(e) = &result {
            atrace.error = Some(e.what().into());
        }
        self.transaction_trace
            .borrow_mut()
            .action_traces
            .push(atrace);
        result
    }

    // TODO (C++): eliminate extra copies
    fn exec_process_transaction(&self) -> Result<()> {
        let args = ProcessTransactionArgs {
            transaction: self.signed_transaction.transaction.clone(),
        };
        let action = Action {
            sender: AccountNumber::default(),
            service: psibase::TRANSACTION_SERVICE,
            method: MethodNumber::default(),
            rawData: psio::to_pssz(&args),
        };
        let db = &self.block_context.db;
        let ac = ActionContext::new(db, action, self.tracing);
        let (ac, result) = match self
            .count_call(Named::Account(psibase::TRANSACTION_SERVICE))
            .and_then(|()| self.get_execution_context(Named::Account(psibase::TRANSACTION_SERVICE)))
        {
            Ok(ec) => {
                let (ac, result) = ec.exec_process_transaction(self, ac);
                // The root returned although a service below it aborted
                (ac, result.and_then(|()| self.fail_if_told()))
            }
            Err(e) => (ac, Err(e)),
        };
        self.finish_root(ac, result)
    }

    /// The end of a root action: its trace, with its error, joins the
    /// transaction's (C++: `atrace.error = e.what(); reportError(...)`).
    fn finish_root(&self, ac: ActionContext, result: Result<()>) -> Result<()> {
        let mut atrace = ac.finish(&self.block_context.db);
        if let Err(e) = &result {
            atrace.error = Some(e.what().into());
            // C++ `reportError`: the sockets the context owns are closed
            // with the error.
            self.close_owned_sockets(Some(&e.what()));
        }
        self.transaction_trace
            .borrow_mut()
            .action_traces
            .push(atrace);
        result
    }

    /// The check of one claim, entered as every door enters a claim's code:
    /// by the action the library's one place forms (`psibase::make_verify`:
    /// claims-build.md, H.5).
    pub fn exec_verify_proof(&self, id: &Checksum256, claim: Claim, proof: Vec<u8>) -> Result<()> {
        self.prepare(nt::PROOF_WASM_CONFIG_TABLE, ServiceCount::Verify)?;
        self.exec_root_called(0, psibase::make_verify(id, &claim, &proof))
    }

    /// A root action entered through `called`.
    ///
    /// THE ROOT OF A VERIFY RUN IS AN ACTION BY HASH, whichever door led
    /// here (claims-build.md, H.5, "The root has a rule"): its `service` is
    /// 0, its `sender` is 0 and its data begins with the 32 bytes of the
    /// code's hash, each refused in its own words before anything is
    /// counted or loaded. The rule is the library's
    /// (`psibase::verify_run_names`). The trace records the action as it
    /// was entered; the code is handed it without the 32 bytes.
    ///
    /// For the code of a transaction's claim V1 and V3 follow, with the
    /// claim's texts, before the code is counted or loaded (H.3). For a
    /// producer's claim the list is asked where the code is looked for
    /// (P1: `execution_context::get_code`).
    ///
    /// In both verify modes the root is the code of a claim, a
    /// transaction's or a producer's, and it accepts by returning the one
    /// byte 01. That is asked here and nowhere else, so that no entry
    /// which leads here goes round it.
    fn exec_root_called(&self, caller_flags: u64, action: Action) -> Result<()> {
        let db = &self.block_context.db;
        let mode = self.db_mode.get();
        let (named, ac) = if mode.verify_only {
            match psibase::verify_run_names(&action) {
                Ok((hash, arguments)) => {
                    let handed = handed_by_hash(action.method, arguments);
                    (
                        Ok(Named::Hash(hash)),
                        ActionContext::entered_by_hash(db, action, handed, self.tracing),
                    )
                }
                Err(refusal) => (
                    Err(Error::caused(Cause::Argument, refusal)),
                    ActionContext::new(db, action, self.tracing),
                ),
            }
        } else {
            let named = Named::Account(action.service);
            (Ok(named), ActionContext::new(db, action, self.tracing))
        };
        let claimed = named.and_then(|named| {
            if let (Named::Hash(hash), true) = (&named, mode.verify_by_hash()) {
                crate::execution_context::check_claimed_code(db, hash)?;
            }
            Ok(named)
        });
        let (ac, result) = match claimed.and_then(|named| {
            self.count_call(named)?;
            self.get_execution_context(named)
        }) {
            Ok(ec) => {
                let (ac, result) = ec.exec_called(self, caller_flags, ac);
                let result = result.and_then(|()| self.fail_if_told());
                // The code a claim names accepts by returning the one
                // byte 01 and in no other way: a transaction's claim
                // (claims-build.md, H.3, V5) and a producer's (5.3, P4).
                let result = result.and_then(|()| {
                    check_as(
                        !self.db_mode.get().verify_only || ac.action_trace.raw_retval == [1],
                        Cause::Refused,
                        crate::execution_context::CLAIM_NOT_ACCEPTED,
                    )
                });
                (ac, result)
            }
            Err(e) => (ac, Err(e)),
        };
        self.finish_root(ac, result)
    }

    /// The action's trace is the last of the transaction trace's when this
    /// returns (C++: the `ActionTrace&` the caller made there).
    pub fn exec_non_trx_action(&self, caller_flags: u64, action: Action) -> Result<()> {
        let table = if self.db_mode.get().verify_only {
            nt::PROOF_WASM_CONFIG_TABLE
        } else {
            nt::TRANSACTION_WASM_CONFIG_TABLE
        };
        // A trial run of a transaction is counted as the transaction is.
        let mode = self.db_mode.get();
        let kind = if mode.verify_only {
            ServiceCount::Verify
        } else if mode.is_subjective {
            ServiceCount::Node
        } else {
            ServiceCount::Transaction
        };
        self.prepare(table, kind)?;
        self.exec_root_called(caller_flags, action)
    }

    /// A service calls a service. The trace comes back whether or not the
    /// call failed; if it failed its `error` is set.
    pub fn exec_called_action(
        &self,
        caller_flags: u64,
        action: Action,
    ) -> (ActionTrace, Result<()>) {
        let db = &self.block_context.db;
        // A CALL BY VERIFY CODE NAMES ITS CALLEE BY HASH (claims-build.md,
        // H.5, place 2): `service` 0 and the 32 bytes before the
        // arguments, each refused in its own words, by the library's one
        // function. The trace has the action as the caller wrote it; the
        // callee is handed it without the 32 bytes, and told nothing of
        // its caller (whose own number is 0: the rule of every call held
        // the sender to it).
        let (named, ac) = if self.db_mode.get().verify_only {
            match psibase::code_named(&action) {
                Ok((hash, arguments)) => {
                    let handed = handed_by_hash(action.method, arguments);
                    (
                        Ok(Named::Hash(hash)),
                        ActionContext::entered_by_hash(db, action, handed, self.tracing),
                    )
                }
                Err(refusal) => (
                    Err(Error::caused(Cause::Argument, refusal)),
                    ActionContext::new(db, action, self.tracing),
                ),
            }
        } else {
            let named = Named::Account(action.service);
            (Ok(named), ActionContext::new(db, action, self.tracing))
        };
        let (ac, result) = match named.and_then(|named| {
            self.count_call(named)?;
            self.get_execution_context(named)
        }) {
            Ok(ec) => ec.exec_called(self, caller_flags, ac),
            Err(e) => (ac, Err(e)),
        };
        let mut atrace = ac.finish(db);
        if let Err(e) = &result {
            atrace.error = Some(e.what().into());
        }
        (atrace, result)
    }

    /// Whether what runs is a call a transaction made in another run mode
    /// (subjective or callback).
    pub fn in_changed_mode(&self) -> bool {
        self.imp.alt_mode.get()
    }

    /// C++ `execCalledAction(callerFlags, action, atrace, flags)`: a call
    /// that may change the run mode (plan 2.4, "Subjective calls inside a
    /// transaction").
    pub fn exec_called_action_with_flags(
        &self,
        mut caller_flags: u64,
        action: Action,
        flags: u64,
    ) -> (ActionTrace, Result<()>) {
        if flags == call_flags::NONE {
            return self.exec_called_action(caller_flags, action);
        }
        if flags == call_flags::RUN_MODE_VERIFY {
            // (the caller's flags do not reach the callee: no account
            // calls it)
            return self.exec_verify_call(action);
        }
        // Only a service whose code row allows the mode is called in it,
        // whoever the caller is (gofractally/psibase#2416). This call, which
        // changes the run mode, is the only one checked: a plain call made
        // from inside it reaches a service in this mode whatever its flags.
        // The chain's row
        // decides, not the code that will run (a node may run its own in
        // place of it), and it is asked before anything else so that a node
        // that makes the call and one that only reads its recorded result
        // refuse the same transactions.
        {
            let (allow, refusal) = if flags == call_flags::RUN_MODE_CALLBACK {
                (
                    CodeRow::ALLOW_CALLBACK_MODE,
                    "service may not be called in callback mode",
                )
            } else {
                (
                    CodeRow::ALLOW_SUBJECTIVE_MODE,
                    "service may not be called in subjective mode",
                )
            };
            let allowed = match self
                .block_context
                .db
                .kv_get::<CodeRow, _>(CodeRow::DB, &nt::code_key(action.service))
            {
                Ok(callee) => callee.is_some_and(|callee| callee.flags & allow != 0),
                Err(e) => return (crate::action_context::empty_action_trace(), Err(e.into())),
            };
            if !allowed {
                return (
                    crate::action_context::empty_action_trace(),
                    Err(Error::caused(Cause::Refused, refusal)),
                );
            }
        }
        caller_flags |= CALLER_SUDO;
        // C++ `scopedChangeMode`.
        let in_changed_mode = |action: Action| {
            debug_assert!(!self.imp.alt_mode.get());
            let saved = self.db_mode.get();
            debug_assert!(saved.is_sync && !saved.is_subjective);
            self.imp.alt_mode.set(true);
            self.db_mode.set(DbMode {
                is_sync: flags == call_flags::RUN_MODE_CALLBACK,
                is_subjective: true,
                ..saved
            });
            let result = self.exec_called_action(caller_flags, action);
            self.imp.alt_mode.set(false);
            self.db_mode.set(DbMode {
                is_sync: true,
                is_subjective: false,
                ..saved
            });
            result
        };

        self.exported_handles.borrow_mut().clear();
        let mut atrace;
        if self.block_context.is_producing.get() {
            let (trace, result) = in_changed_mode(action);
            atrace = trace;
            if let Err(e) = result {
                return (atrace, Err(e));
            }
            self.subjective_data
                .borrow_mut()
                .push(atrace.raw_retval.clone());
        } else {
            atrace = crate::action_context::empty_action_trace();
            if flags == call_flags::RUN_MODE_CALLBACK {
                // What this node's run of the call does is the node's own
                // business: it may run code of its own in place of the
                // chain's, and the transaction is answered what the block
                // recorded. So the run leaves no mark of an abort on the
                // transaction (gofractally/psibase#3326): what the context
                // knows of aborts is set aside for the run and put back
                // when the run has ended, however it ended. Left in place,
                // a dropped abort of which a callee had been told kept the
                // transaction aborting; and any dropped abort made the
                // node's next failure pass for a service's own, so that
                // its caller was told of an abort, with the dropped one's
                // bytes, and a later abort was named by the dropped one.
                let marks = self.take_abort_marks();
                let (trace, result) = in_changed_mode(action);
                atrace = trace;
                // A service that was told of an abort inside the run and
                // returned went on: the run's failure, dropped like the
                // others. (Seen here, while the run's marks are still in
                // place: the caller's `call` looks only after this.)
                let result = result.and_then(|()| self.fail_if_told());
                if let (Err(e), None) = (&result, &atrace.error) {
                    atrace.error = Some(e.what().into());
                }
                self.put_back_abort_marks(marks);
                if result.is_err() {
                    // These can be cleared safely, because none of them are
                    // currently running. (C++ `catch (...)`: every failure
                    // is swallowed; a timeout comes back out of the clear,
                    // and there is none here.)
                    self.clear_alt_execution_contexts();
                    if matches!(result, Err(Error::Timeout)) || self.timed_out() {
                        return (atrace, Err(Error::Timeout));
                    }
                }
            }
            let subjective = &self.signed_transaction.subjectiveData;
            let next = self.next_subjective_read.get();
            match subjective {
                Some(subjective) if next < subjective.len() => {
                    atrace.raw_retval = subjective[next].clone();
                    self.next_subjective_read.set(next + 1);
                }
                _ => return (atrace, Err(Error::msg("missing subjective data"))),
            }
        }
        self.imported_handles.borrow_mut().clear();
        (atrace, Ok(()))
    }

    /// A SERVICE HAS A CLAIM CHECKED (doc/consensus/claims-build.md, 3.5):
    /// `call` with the flag value 3. The action is an action by hash
    /// (H.5, place 3): `service` 0 and the 32 bytes of the code's hash
    /// before the arguments, each refused in its own words. The node runs
    /// that code as it runs the code a transaction's claim names (3.2):
    /// found by V1 and V3 on the state as it is at the call, loaded under
    /// the limits for proofs as that state has them (V4), entered with no
    /// sender and no name, in the mode of a transaction's claim, with
    /// instances of its own that are let go when the call ends. The
    /// asker wrote its own account as the sender, as the rule of every
    /// call asks; the node hands on none of it and records none of it.
    ///
    /// What the code returned is the caller's to read: the node decides
    /// nothing (there is no V5 here) and records nothing, so a node that
    /// applies a block makes the call as the producer did.
    ///
    /// An abort made by the code is an answer too (`call_impl` tells the
    /// caller and does not end its run). Whatever else ends the call is
    /// the node's and ends the run of the service that asked.
    fn exec_verify_call(&self, mut action: Action) -> (ActionTrace, Result<()>) {
        let db = &self.block_context.db;
        // Entered as a claim's code is: by nobody
        action.sender = AccountNumber::default();
        let (named, ac) = match psibase::code_named(&action) {
            Ok((hash, arguments)) => {
                let handed = handed_by_hash(action.method, arguments);
                (
                    Ok(hash),
                    ActionContext::entered_by_hash(db, action, handed, self.tracing),
                )
            }
            Err(refusal) => (
                Err(Error::caused(Cause::Argument, refusal)),
                ActionContext::new(db, action, self.tracing),
            ),
        };
        // V1 and V3, with the claim's texts; then the limits for proofs
        // and the claim gas pair, read from the state at this call
        let limits = named.and_then(|hash| {
            crate::execution_context::check_claimed_code(db, &hash)?;
            let limits = crate::native_functions::wasm_config_of(db, nt::PROOF_WASM_CONFIG_TABLE)?;
            // THE BUDGET OF THE CALL (claims-build.md, 4.3, "A service's
            // question"). The code is counted as a transaction's claim
            // is, by the same table and the same draws, under the pair in
            // force for no block (the caller names none). It may use what
            // the one claim of a transaction that states the whole limit
            // may: the limit less one setup. No call can be given more by
            // any transaction, so code that answers a claim within its
            // budget answers a service too.
            let pair =
                psibase::claim_gas::in_force(&crate::native_functions::claim_gas_record(db)?, None);
            let most = pair.limit.checked_sub(pair.setup).ok_or_else(|| {
                Error::caused(
                    Cause::Gas,
                    psibase::claim_gas::Refusal::UnderSetup.to_string(),
                )
            })?;
            // The count is this node's own (claims.md, section 7): a node
            // holds the call to it where it builds the block, and a block
            // that is applied makes the call to its answer.
            if self.block_context.is_producing.get() {
                Ok((Named::Hash(hash), limits, most, ClaimDraws::of(pair)))
            } else {
                Ok((
                    Named::Hash(hash),
                    limits,
                    crate::block_context::GAS_NOT_HELD,
                    ClaimDraws::NOTHING,
                ))
            }
        });
        let (ac, result) = match limits {
            Err(e) => (ac, Err(e)),
            Ok((service, limits, most, draws)) => {
                // (the caller's context comes back when this is dropped,
                // however the call ends)
                let _open = self.enter_verify_call(limits);
                // One more than the limit, so that the limit is held to
                // the unit: over is nothing left (4.4).
                self.count_claim(most.saturating_add(1), draws);
                // The count, then V4 (the code is admitted and compiled
                // under the limits for proofs where it is first loaded)
                let (ac, result) = match self
                    .count_call(service)
                    .and_then(|()| self.get_execution_context(service))
                {
                    Ok(ec) => {
                        let (ac, result) = ec.exec_called(self, 0, ac);
                        // The code returned although code it called had
                        // aborted: the node's refusal, as for any service
                        // that goes on. It is asked here because what the
                        // call was told of aborts is forgotten with it.
                        (ac, result.and_then(|()| self.fail_if_told()))
                    }
                    Err(e) => (ac, Err(e)),
                };
                // OVER THE BUDGET, whatever else the code did (returned,
                // aborted): the node's refusal, which ends the run of the
                // service that asked and is no answer to it.
                let result = match result {
                    Err(Error::Timeout) => Err(Error::Timeout),
                    _ if self.claim_run().is_none() => {
                        self.service_abort.set(false);
                        Err(run_over())
                    }
                    other => other,
                };
                (ac, result)
            }
        };
        let mut atrace = ac.finish(db);
        if let Err(e) = &result {
            atrace.error = Some(e.what().into());
        }
        (atrace, result)
    }

    /// The context becomes what the check of a transaction's claim has
    /// (`exec_verify_proof`) for as long as a service's call in the run
    /// mode `verify` is open: the mode of a transaction's claim, the limits for proofs, a
    /// count of its own that starts at nothing, no instance, and no abort
    /// that anything was told of. What the caller had is in what this
    /// returns, which gives it back when it is dropped. Such a call is
    /// never open inside another: verify code may not ask.
    fn enter_verify_call(&self, limits: WasmConfigRow) -> VerifyCallOpen<'_> {
        let imp = &self.imp;
        // The stack: what the caller has left after this call's charge,
        // and no more than the limits for proofs give a claim's code.
        // (The host function `call` gives the caller its stack back, as
        // after any call.)
        let stack = self.remaining_stack.get();
        self.remaining_stack
            .set(stack.min(limits.vmOptions.max_stack_bytes));
        let count = code_limit_of(&limits);
        // (with a thread budget the watchdog's list is empty and its
        // mutex is not taken)
        let interrupters = match &imp.budget {
            Some(_) => 0,
            None => imp
                .timeout
                .interrupters
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .len(),
        };
        // What the caller exported for its next call is not for this one:
        // the callee imports no handle.
        self.exported_handles.borrow_mut().clear();
        // (the instances of both of the caller's groups are kept aside:
        // nothing in this call reaches them or lets them go)
        let alt_mode = imp.alt_mode.replace(false);
        let execution_contexts = imp.execution_contexts.take();
        let alt_exec_contexts = imp.alt_exec_contexts.take();
        // The call's own count; what it runs is counted in the group of
        // the service that asks as well (`count_call`).
        *imp.verify_call.borrow_mut() = Some(VerifyCallCount {
            codes: Default::default(),
            limit: count,
            alt: alt_mode,
            aside: execution_contexts.len() + alt_exec_contexts.len(),
        });
        VerifyCallOpen {
            context: self,
            db_mode: self.db_mode.replace(DbMode::verify()),
            verify_made_call: self.verify_made_call.get(),
            wasm_config: imp.wasm_config.replace(limits),
            alt_mode,
            execution_contexts,
            alt_exec_contexts,
            interrupters,
            // An abort inside the call is the call's: the caller was told
            // of none when it made the call (a service that was told
            // makes no call), and is told of this one as of an answer.
            aborting: self.aborting.replace(false),
            first_abort: self.first_abort.take(),
            // The call's own gas and draws (`count_claim`); the caller's
            // run is not counted this way, and has what it had again
            // when the call ends.
            fuel: self.fuel.take(),
            claim_draws: self.claim_draws.take(),
            claim_given: self.claim_given.take(),
            claim_called: self.claim_called.take(),
            claim_pages: self.claim_pages.take(),
            claim_called_codes: self.claim_called_codes.take(),
        }
    }

    // TODO (C++): different wasmConfig, controlled by config file
    pub fn exec_serve(&self, action: Action) -> Result<()> {
        self.prepare(nt::TRANSACTION_WASM_CONFIG_TABLE, ServiceCount::Node)?;
        let db = &self.block_context.db;
        let service = Named::Account(action.service);
        let ac = ActionContext::new(db, action, self.tracing);
        let (ac, result) = match self
            .count_call(service)
            .and_then(|()| self.get_execution_context(service))
        {
            Ok(ec) => {
                let (ac, result) = ec.exec_serve(self, ac);
                (ac, result.and_then(|()| self.fail_if_told()))
            }
            Err(e) => (ac, Err(e)),
        };
        self.finish_root(ac, result)
    }

    /// A RUN THAT A SOCKET CAUSES: its message (`recv`) or its end
    /// (`close`), in the service the action names. The entry is an entry
    /// point of the engine, not the name of an export: a code is entered
    /// by nothing else, so the entries the floor of the stack is taken
    /// over are the entries of every run ([`stack_floor`]). The other
    /// entry points each have a function of their own and are refused
    /// here ([`NOT_A_SOCKETS_ENTRY`]), before anything is prepared.
    pub fn exec_export(&self, entry: EntryPoint, action: Action) -> Result<()> {
        match entry {
            EntryPoint::Recv | EntryPoint::Close => {}
            EntryPoint::Start
            | EntryPoint::Called
            | EntryPoint::Serve
            | EntryPoint::ProcessTransaction
            | EntryPoint::Alloc => {
                return Err(Error::Engine(format!(
                    "{}{NOT_A_SOCKETS_ENTRY}",
                    entry.name()
                )));
            }
        }
        self.prepare(nt::TRANSACTION_WASM_CONFIG_TABLE, ServiceCount::Node)?;
        let db = &self.block_context.db;
        let service = Named::Account(action.service);
        let ac = ActionContext::new(db, action, self.tracing);
        let (ac, result) = match self
            .count_call(service)
            .and_then(|()| self.get_execution_context(service))
        {
            Ok(ec) => {
                let (ac, result) = ec.exec_export(self, ac, entry);
                (ac, result.and_then(|()| self.fail_if_told()))
            }
            Err(e) => (ac, Err(e)),
        };
        self.finish_root(ac, result)
    }

    fn clear_alt_execution_contexts(&self) {
        self.imp.alt_exec_contexts.borrow_mut().clear();
    }

    /// Releases the close locks of this context (C++ `ownedSockets.close`).
    fn close_owned_sockets(&self, message: Option<&str>) {
        if let (Some(writer), Some(sockets)) = (
            &self.block_context.writer,
            self.block_context.system_context.sockets(),
        ) {
            self.owned_sockets.close(writer, &sockets, message);
        } else {
            self.owned_sockets.sockets.borrow_mut().clear();
        }
    }

    /// Whether the watchdog has cancelled this context (C++ `timedOut`).
    pub fn timed_out(&self) -> bool {
        self.imp.timeout.timed_out.load(Ordering::SeqCst)
    }

    /// An instance of this context was made: the watchdog stops it too
    /// (C++ `ExecutionContextImpl::interrupter`, fired at once if the
    /// context has timed out already).
    pub fn watch_instance(
        &self,
        instance: &mut psizam::engine::Instance<crate::native_functions::NativeFunctions>,
    ) {
        match &self.imp.budget {
            // The thread's flag stops the instance: nothing is registered.
            Some(budget) => instance.set_interrupt_flag(budget.flag().clone()),
            None => self.add_interrupter(instance.interrupter()),
        }
    }

    fn add_interrupter(&self, interrupter: psizam::engine::Interrupter) {
        let mut interrupters = self
            .imp
            .timeout
            .interrupters
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if self.imp.timeout.timed_out.load(Ordering::SeqCst) {
            interrupter.fire();
        }
        interrupters.push(interrupter);
    }

    /// Set watchdog timer; it will expire at startTime + serviceLoadTime +
    /// watchdogLimit. Nothing where there is no watchdog manager and the
    /// thread has no budget.
    ///
    /// ON A THREAD WITH A BUDGET (`budget.rs`) the budget is the run's
    /// limit and the context has no watchdog. The one that makes a run
    /// there gives the context the run's limit and then begins the budget
    /// with it (`run_queue::run_action`: a row on a worker of the run
    /// queue, the trial of a transaction among them). A limit the context
    /// is given after that, by a service (`setMaxCpuTime`), moves the
    /// budget's deadline: the run is cut off that long after the budget
    /// began, loading left out as before, sooner or later than it was
    /// going to be (gofractally/psibase#3445). A run that was cut off
    /// already stays cut off.
    ///
    /// A context that was given no limit before its thread's budget
    /// counted one moves nothing: the limits of a query on a thread of
    /// its own are the thread's (`LocalExec::run` in `psinode-http`,
    /// which moves them itself), and the context does not know what the
    /// budget began with.
    pub fn set_watchdog(&self, limit: Duration) {
        if let Some(watchdog) = &self.imp.watchdog {
            watchdog.set_limit(limit);
            return;
        }
        let Some(budget) = &self.imp.budget else {
            return;
        };
        match self.imp.budget_limit.get() {
            Some(first) => {
                // (`false`: cut off already, and nothing was moved)
                if budget.extend(first, Some(limit)) {
                    self.imp.budget_limit.set(Some(limit));
                }
            }
            None => {
                // Whether the budget counts a limit already is asked the
                // way `unbilled` takes a run off the clock and puts it
                // back. With nothing on the clock the budget has not
                // begun: it begins with this limit.
                let counted = budget.pause();
                if counted.is_none() {
                    self.imp.budget_limit.set(Some(limit));
                }
                budget.resume(counted);
            }
        }
    }

    /// One more root action in a context that is kept, with the instance
    /// its service has from the actions before (an index service's events
    /// of one block, `index_threads.rs`). `gas`: what the action may use,
    /// counted by the engine ([`TransactionContext::fuel`]). The caller
    /// drops the context if this fails.
    pub fn exec_again(&self, gas: u64, action: Action) -> Result<()> {
        *self.transaction_trace.borrow_mut() = empty_trace();
        self.storage_usage.set(Default::default());
        self.call_depth.set(0);
        self.imported_handles.borrow_mut().clear();
        self.exported_handles.borrow_mut().clear();
        self.fuel.set(Some(gas));
        let result = self.exec_non_trx_action(0, action);
        if result.is_err() {
            self.set_failed();
        }
        result
    }

    /// C++ `BillingPause`: `f` (loading or compiling a service) is not
    /// measured against the limit.
    pub fn unbilled<R>(&self, f: impl FnOnce() -> R) -> R {
        let begin = Instant::now();
        let result = self.unbilled_inner(f);
        self.imp
            .unbilled_time
            .set(self.imp.unbilled_time.get() + begin.elapsed());
        result
    }

    /// What `unbilled` took in this context so far. The usage meter charges
    /// it to whoever pushed a transaction (C++ `startedCompileTime`, which
    /// is the compiles the run started; here a service's module is loaded
    /// or compiled where it first runs, and the two are not told apart).
    pub fn unbilled_time(&self) -> Duration {
        self.imp.unbilled_time.get()
    }

    fn unbilled_inner<R>(&self, f: impl FnOnce() -> R) -> R {
        if let Some(budget) = &self.imp.budget {
            let remaining = budget.pause();
            let result = f();
            budget.resume(remaining);
            return result;
        }
        match &self.imp.watchdog {
            Some(watchdog) => {
                watchdog.pause();
                let result = f();
                watchdog.resume();
                result
            }
            None => f(),
        }
    }

    /// The service's execution context in this transaction, made at its
    /// first use. How many services an execution may call is counted at the
    /// call ([`TransactionContext::count_call`]).
    pub fn get_execution_context(&self, service: Named) -> Result<Rc<ExecutionContext>> {
        if self.timed_out() {
            return Err(Error::Timeout);
        }
        let alt_mode = self.imp.alt_mode.get();
        let execution_contexts = if alt_mode {
            &self.imp.alt_exec_contexts
        } else {
            &self.imp.execution_contexts
        };
        if let Some(ec) = execution_contexts.borrow().get(&service) {
            return Ok(ec.clone());
        }
        // How many services an execution calls is counted at the call
        // (`count_call`), not here. The pool has room for the largest
        // limits a chain can have (`WasmConfigRow::EXECUTION_MEMORY_SLOTS`),
        // so neither check below is one an execution can fail. They stay
        // because the count starts again with each execution and a context
        // is not forbidden to run more than one: instances would then
        // outnumber the names counted.
        //
        // While a service's call in the run mode `verify` is open the two
        // maps are the call's, and the caller's instances are kept aside:
        // they are counted here all the same, so that the number is of
        // every instance the context has.
        let memories = self.block_context.system_context.execution_memories;
        let aside = self
            .imp
            .verify_call
            .borrow()
            .as_ref()
            .map_or(0, |call| call.aside);
        check_as(
            self.imp.execution_contexts.borrow().len() < memories,
            Cause::Node,
            NO_ROOM_FOR_CODE,
        )?;
        if self.imp.execution_contexts.borrow().len()
            + self.imp.alt_exec_contexts.borrow().len()
            + aside
            >= memories
        {
            if
            // It's only on replay that we need to suppress subjective
            // errors. Don't bother in speculative or block producing mode.
            !self.block_context.is_producing.get()
                // If we are running in altMode, it isn't safe to clear
                // them, because some alt contexts might be running. We also
                // don't need to handle it here, because the exception will
                // be caught when exiting altMode, if it's needed.
                && !alt_mode
                // If there are no alt contexts, clearing them won't help.
                && !self.imp.alt_exec_contexts.borrow().is_empty()
            {
                self.clear_alt_execution_contexts();
            } else {
                return Err(Error::caused(Cause::Node, NO_ROOM_FOR_CODE));
            }
        }
        let options = self.imp.wasm_config.borrow().vmOptions.clone();
        // In a verify run the first code a check enters is the one that
        // was named; every other is code it called (for a transaction's
        // claim it draws its `setup` from the run; for a producer's it
        // is asked of the list in other words: `ExecutionContext::new`).
        let called = self.db_mode.get().verify_only && !execution_contexts.borrow().is_empty();
        let ec = ExecutionContext::new(&self.rc(), &options, service, called)?;
        execution_contexts.borrow_mut().insert(service, ec.clone());
        Ok(ec)
    }

    /// Service code is about to be stored (a `CodeByHashRow` with vmType 0,
    /// or a genesis service). Runs the chain's admission rule under this
    /// context's VM limits and fails with its error if the code is not
    /// admissible, which aborts the transaction.
    ///
    /// When the code is compiled is the node's rule (C++ `prepareCode`,
    /// `WasmCache`). A node applying a block compiles in the background at
    /// the write and waits at the first execution; this node has no compile
    /// threads and compiles at the first execution. Whether a compile
    /// succeeds never decides the write.
    /// The chain's debug status (host-api.md, section 6): the genesis
    /// record's in the genesis block, the status row's after it.
    pub fn chain_debug(&self) -> Result<bool> {
        let bc = &self.block_context;
        if bc.is_genesis_block.get() {
            return Ok(bc.genesis_debug.get() == Some(true));
        }
        Ok(bc
            .db
            .kv_get::<psibase::StatusRow, _>(psibase::StatusRow::DB, &nt::status_key())?
            .is_some_and(|status| status.is_debug()))
    }

    pub fn admit_code(
        &self,
        _hash: &Checksum256,
        code: &[u8],
        vm_version: u8,
        local: bool,
    ) -> Result<()> {
        let options = vm_options(&self.imp.wasm_config.borrow().vmOptions);
        let scope = if local {
            Scope::Local
        } else if self.chain_debug()? {
            Scope::DebugChain
        } else {
            Scope::Chain
        };
        psizam::admission::admit_with(code, &options, vm_version, scope)
            .map(|_| ())
            .map_err(|refusal| Error::caused(Cause::Code, refusal.to_string()))
    }

    /// Rust only: compiles the module of code that is about to be stored
    /// and executed by [`TransactionContext::exec_serve`], under the limits
    /// that entry runs it with, so that its first execution finds it in the
    /// cache. For a caller that is about to become the writer of the
    /// node-local root (the installation of the node-local services):
    /// nothing slow runs while the root is held. On a thread that does not
    /// load modules it does nothing.
    pub fn precompile_for_serve(
        &self,
        hash: &Checksum256,
        vm_version: u8,
        code: &[u8],
    ) -> Result<()> {
        // (as exec_serve prepares: the node's own bound, not a consensus count)
        self.prepare(nt::TRANSACTION_WASM_CONFIG_TABLE, ServiceCount::Node)?;
        let options = vm_options(&self.imp.wasm_config.borrow().vmOptions);
        let key = psizam::engine::CodeKey::new((*hash).into(), &options, vm_version);
        let cache = &self.block_context.system_context.wasm_cache;
        if cache.get(&key).is_some() || cache.defers() {
            // (`defers` marks the run as one for another thread; this is
            // not a run)
            cache.take_deferred();
            return Ok(());
        }
        let compiled = cache
            .obtain(&key, &options, Scope::Local, || -> Result<Vec<u8>> {
                Ok(code.to_vec())
            })
            .map_err(|e| match e {
                psizam::engine::ObtainError::Code(error) => error,
                other => Error::caused(Cause::Code, other.to_string()),
            })?;
        cache.add(&key, &compiled);
        Ok(())
    }

    /// For the engine adapter: this context is about to execute code the
    /// engine has not compiled, in memory or stored. If it returns, the
    /// adapter compiles it; if this run must not go on it fails. (C++
    /// `codeNotCompiled` → `prepareCode(written = false)`: a speculative run
    /// waits for a bounded compile and a producer defers; neither is this
    /// node. Applying a block, and everything else, compiles here.)
    pub fn code_not_compiled(&self, _hash: &Checksum256, _vm_version: u8) -> Result<()> {
        Ok(())
    }

    /// C++ `getBillableTime`: the watchdog's elapsed time, which is paused
    /// while a service's module is loaded or compiled. Without a watchdog
    /// (a thread with a budget has none) it is the time since the context
    /// was made, less what [`TransactionContext::unbilled`] took: the same
    /// time on either kind of thread. It is what a service reads as its
    /// CPU clock, and so what a transaction is charged for.
    pub fn get_billable_time(&self) -> std::time::Duration {
        match &self.imp.watchdog {
            Some(watchdog) => watchdog.elapsed(),
            None => self
                .imp
                .started
                .elapsed()
                .saturating_sub(self.imp.unbilled_time.get()),
        }
    }

    /// The VM limits this context executes services under.
    pub fn vm_options(&self) -> VMOptions {
        self.imp.wasm_config.borrow().vmOptions.clone()
    }

    pub fn get_wasm_config(&self) -> WasmConfigRow {
        self.imp.wasm_config.borrow().clone()
    }
}

impl Drop for TransactionContext {
    fn drop(&mut self) {
        // The instances go first (C++ `~TransactionContextImpl`).
        self.imp.alt_exec_contexts.borrow_mut().clear();
        self.imp.execution_contexts.borrow_mut().clear();
        if self.failed.get() {
            self.block_context
                .rollback_events(&self.event_start, self.event_log_start);
        }
        if self.block_context.writer.is_some() {
            self.close_owned_sockets(None);
            let _ = self.block_context.db.clear_temporary();
        } else {
            self.owned_sockets.sockets.borrow_mut().clear();
        }
    }
}

/// The count of a service's call in the run mode `verify` that is open
/// (`TransactionContext::count_call`).
struct VerifyCallCount {
    /// The codes this call has run, each by its hash
    codes: std::collections::BTreeSet<Named>,
    /// How many it may run: the limits for proofs, as read at the call
    limit: u32,
    /// The service that asked is in another run mode of a transaction:
    /// its group is the one the codes are counted in
    alt: bool,
    /// How many instances of the caller's are kept aside
    aside: usize,
}

/// A service's call in the run mode `verify` that is open
/// (`TransactionContext::enter_verify_call`). It holds everything that is
/// the caller's and not the callee's, and gives it back when it is
/// dropped: however the call ends, and wherever a later change lets it
/// end.
struct VerifyCallOpen<'a> {
    context: &'a TransactionContext,
    db_mode: DbMode,
    verify_made_call: bool,
    wasm_config: WasmConfigRow,
    alt_mode: bool,
    execution_contexts: BTreeMap<Named, Rc<ExecutionContext>>,
    alt_exec_contexts: BTreeMap<Named, Rc<ExecutionContext>>,
    /// How many instances the watchdog knew when the call began
    interrupters: usize,
    aborting: bool,
    first_abort: Option<String>,
    fuel: Option<u64>,
    claim_draws: Option<ClaimDraws>,
    claim_given: u64,
    claim_called: u64,
    claim_pages: u64,
    claim_called_codes: Vec<crate::claim_memory::Called>,
}

impl Drop for VerifyCallOpen<'_> {
    fn drop(&mut self) {
        let tc = self.context;
        let imp = &tc.imp;
        // New instances for each such call: these go.
        drop(
            imp.execution_contexts
                .replace(std::mem::take(&mut self.execution_contexts)),
        );
        drop(
            imp.alt_exec_contexts
                .replace(std::mem::take(&mut self.alt_exec_contexts)),
        );
        // (and the watchdog forgets them: every instance made since the
        // call began was the call's)
        if imp.budget.is_none() {
            imp.timeout
                .interrupters
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .truncate(self.interrupters);
        }
        // The call's own count goes; what it counted in the caller's
        // group stays counted there.
        *imp.verify_call.borrow_mut() = None;
        imp.alt_mode.set(self.alt_mode);
        *imp.wasm_config.borrow_mut() = std::mem::take(&mut self.wasm_config);
        tc.db_mode.set(self.db_mode);
        tc.verify_made_call.set(self.verify_made_call);
        tc.fuel.set(self.fuel);
        tc.claim_draws.set(self.claim_draws);
        tc.claim_given.set(self.claim_given);
        tc.claim_called.set(self.claim_called);
        tc.claim_pages.set(self.claim_pages);
        *tc.claim_called_codes.borrow_mut() = std::mem::take(&mut self.claim_called_codes);
        // What the call was told of aborts is forgotten with it. (The
        // bytes of the abort that ended it, if one did, are in
        // `abort_error` for the caller, which is told of it: `call_impl`.)
        tc.aborting.set(self.aborting);
        *tc.first_abort.borrow_mut() = self.first_abort.take();
        // No handle comes back from verify code.
        tc.imported_handles.borrow_mut().clear();
        tc.exported_handles.borrow_mut().clear();
    }
}

/// What a context knows of aborts, as it was at one moment
/// (`TransactionContext::take_abort_marks`): the four fields of the same
/// names.
struct AbortMarks {
    service_abort: bool,
    abort_error: Vec<u8>,
    aborting: bool,
    first_abort: Option<String>,
}

/// An open call (`TransactionContext::enter_call`): closed when dropped.
pub struct CallOpen<'a>(&'a Cell<u32>);

impl Drop for CallOpen<'_> {
    fn drop(&mut self) {
        self.0.set(self.0.get() - 1);
    }
}

/// Which limit an execution's service count is held to (C++
/// `TransactionContext::ServiceCount`).
#[derive(Clone, Copy)]
enum ServiceCount {
    /// `ConfigRow::maxServicesPerTransaction`
    Transaction,
    /// The node's own transaction at the start of a block: the constant
    StartOfBlock,
    /// The proof wasm configuration's `numExecutionMemories`
    Verify,
    /// Not consensus: the node's bound
    Node,
}
