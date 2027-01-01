//! One block (`BlockContext.hpp`, `BlockContext.cpp`): `start`, the
//! execution of its transactions, the verification of a proof, and
//! `write_revision` (header completion, the update of the auth services,
//! the status row, the block log and the proof).
//!
//! What a block writes, and where:
//!
//! | Database | Written by |
//! |---|---|
//! | `native` | `start` (status row), services through `kvPut`, `write_revision` (status row) |
//! | `service` | services |
//! | `writeOnly` | services (history) |
//! | `blockLog`, `blockProof` | `write_revision` |
//! | `prevAuthServices` | `start` (cleared), `write_revision` (set while two consensus configurations are in force) |
//! | `nativeSubjective` | `write_revision` (`ConsensusChangeRow`), node-local |
//!
//! The production side (plan T23) is `call_start_block`, `push_transaction`,
//! `fits` / `fits_alone`, `call_next_transaction`, `call_preverify` and
//! `verify_proofs`; `callRun` and `callTimer` are in `run_queue.rs`.
//! Not ported: a producer's deferral of a transaction whose code is
//! not compiled yet (this node compiles where it runs). A producer does
//! defer a transaction the block has no room for the events of
//! (`defer_uncompiled_code`, `emit_event`; gofractally/psibase#2423).
//! Events (plan T27): the block keeps the events its transactions
//! emit in a buffer of its own (`events`); the history events are indexed
//! when the block is complete (`event_indexer.rs`) and the fork database
//! hands the buffer to the node's event hub when the block is the head
//! (`ui_events.rs`). The counters of events are kept whether or not the
//! events are, because whether a transaction fits a block is objective.

use crate::db::{ConstRevisionPtr, Database, OwnedSession, WriterPtr};
use crate::db_mode::DbMode;
use crate::error::{check, Cause, Error, Result};
use crate::health::counters::CallbackKind;
use crate::native_functions::NUM_EVENT_KINDS;
use crate::prover::Prover;
use crate::system_context::SystemContext;
use crate::transaction_context::TransactionContext;
use psibase as nt;
use psibase::{
    AccountNumber, Action, Block, BlockHeader, BlockHeaderAuthAccount, BlockHeaderCode,
    BlockHeaderWasmConfig, BlockInfo, BlockNum, BlockSignatureInfo, BlockTime, Checksum256, Claim,
    CodeByHashRow, CodeRow, ConfigRow, Consensus, ConsensusChangeRow, ConsensusData, DbId,
    JointConsensus, MethodNumber, NotifyRow, PendingConsensus, Producer, RunMode,
    SignedTransaction, StatusRow, Tapos, TermNum, TransactionTrace, WasmConfigRow,
};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

pub type CodeByHashKeyType = (nt::NativeTable, nt::NativeIndex, Checksum256, u8, u8);

/// C++ `BlockContext::EventMark`.
pub type EventMark = [u32; NUM_EVENT_KINDS as usize];

/// An event a transaction emitted (Rust only; kept when
/// `SystemContext::keep_events` is set).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmittedEvent {
    pub service: AccountNumber,
    pub kind: u32,
    pub event: Vec<u8>,
}

/// A block's time in microseconds since 1970 (what clocks, logs and the
/// UI's block event count in).
pub fn block_micros(time: BlockTime) -> i64 {
    i64::from(time.ticks()) * 1_000_000
}

/// The refusal of a block's time that 32 bits of seconds cannot hold
/// (gofractally/psibase#2581).
pub const BLOCK_TIME_RANGE: &str = "a block's time must be within 1970 to 2106";

/// The second after `time`: the time of the next block when none is
/// given, and what the status row says of the block after the head.
fn second_after(time: BlockTime) -> Result<BlockTime> {
    match time.ticks().checked_add(1) {
        Some(next) => Ok(BlockTime::from_ticks(next)),
        None => Err(Error::msg(BLOCK_TIME_RANGE)),
    }
}

/// A block's time is at most 2^32 - 2: the status row a block leaves
/// names the second after it, on every node.
fn check_block_time(time: BlockTime) -> Result<()> {
    check(time.ticks() < u32::MAX, BLOCK_TIME_RANGE)
}

/// A `StatusRow` as the C++ default-constructs it.
fn default_status() -> StatusRow {
    StatusRow {
        chainId: [0u8; 32].into(),
        current: BlockHeader::default(),
        head: None,
        consensus: JointConsensus::default(),
        debug: None,
    }
}

fn producers_of(data: &ConsensusData) -> &Vec<Producer> {
    match data {
        ConsensusData::CftConsensus(c) => &c.producers,
        ConsensusData::BftConsensus(c) => &c.producers,
    }
}
fn producers_of_mut(data: &mut ConsensusData) -> &mut Vec<Producer> {
    match data {
        ConsensusData::CftConsensus(c) => &mut c.producers,
        ConsensusData::BftConsensus(c) => &mut c.producers,
    }
}

/// What a block does about attesting delta sets
/// (doc/consensus/delta-set-attestation.md, section 3).
enum DeltaAttest {
    /// A block this node makes: see [`BlockContext::attest_delta_sets`].
    Produce {
        commits: Vec<psibase::DeltaCommit>,
        known: Vec<psibase::DeltaSetRef>,
    },
    /// A block as it came: every commit and the reveal must be valid.
    Receive {
        commits: Option<Vec<psibase::DeltaCommit>>,
        reveal: Option<psibase::DeltaSetRef>,
    },
}

/// C++ `singleProducer(status, producer)`.
impl BlockContext {
    /// Marks every verify service, of the state and of the consensus, as
    /// one this block touched, so that `update_auth_services` compares the
    /// whole state with the consensus. Gives whether they differ now.
    fn note_all_auth_services(&self, status: &StatusRow) -> Result<bool> {
        let current = &status.consensus.current;
        let mut modified = self.modified_auth_accounts.borrow_mut();
        let mut removed = self.removed_code.borrow_mut();
        for service in &current.services {
            modified.insert(service.codeNum);
        }
        removed.extend(nt::get_code_keys(&current.services));
        let prefix = psio::to_key(&nt::code_prefix());
        let mut key = prefix.clone();
        while let Some(row) = self
            .db
            .kv_greater_equal_raw(CodeRow::DB, &key, prefix.len())?
        {
            if let Ok(code) = psio::pssz::try_from_pssz_trusted::<CodeRow>(&row.value) {
                if code.flags & CodeRow::IS_VERIFY != 0 {
                    modified.insert(code.codeNum);
                }
            }
            key = row.key;
            key.push(0);
        }
        auth_services_differ(&self.db, current, &modified, &removed)
    }
}

fn single_producer(status: &StatusRow) -> bool {
    let prods = producers_of(&status.consensus.current.data);
    if prods.len() == 1 {
        status.consensus.next.is_none()
    } else {
        prods.is_empty()
    }
}

/// C++ `VerifyTokenData`: what a verify token is the hash of.
#[derive(psio::PsszPack, psio::PsszUnpack)]
struct VerifyTokenData {
    success: bool,
    mode: RunMode,
    action: Action,
    context: Checksum256,
}

/// THE TOKEN OF A RUN (C++ `VerifyTokenData`, hashed): whether it
/// accepted, the mode it ran in, the action that was run and what of the
/// state its outcome hangs on. The one maker: a posted run's
/// (`run_queue::run_action`), the run of a claim in a transaction's
/// pre-check ([`BlockContext::pre_check_proofs`]) and what a check
/// expects of a token it is handed (`BlockContext::remembered_run`).
pub(crate) fn run_token(
    success: bool,
    mode: RunMode,
    action: &Action,
    context: Checksum256,
) -> Checksum256 {
    psibase::sha256(&psio::to_pssz(&VerifyTokenData {
        success,
        mode,
        action: action.clone(),
        context,
    }))
}

/// WHAT A NODE'S OWN PRE-CHECK OF A PUSHED TRANSACTION MADE
/// ([`BlockContext::pre_check_proofs`]; doc/consensus/claims-build.md,
/// 4.5).
#[derive(Debug, Clone, Default)]
pub struct PreChecked {
    /// The token of each claim's run, in the order of the claims, where
    /// the transaction was accepted; none where it was refused.
    pub tokens: Vec<Checksum256>,
    /// How many claims' code was run.
    pub runs: u64,
    /// The time those runs took, loading and compiling left out
    /// (`TransactionContext::get_billable_time`).
    pub time: std::time::Duration,
}

/// WHETHER A CHECK OF A TRANSACTION'S PROOFS HOLDS THE RUNS TO THE GAS
/// THE TRANSACTION STATES (doc/consensus/claims.md, section 7). The gas a
/// transaction states is the same number on every node: it is what its
/// sender is billed. What a run uses is a node's own count, and decides
/// no block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatedGas {
    /// A node deciding what it takes into a block it builds, into its
    /// queue, or sends on: the runs together use at most what the stated
    /// gas leaves, by this node's count, or the node declines the
    /// transaction.
    Held,
    /// A block that is applied: each claim's code is run to its verdict.
    /// The count decides nothing, and the runs are handed on as runs that
    /// used nothing.
    NotHeld,
}

/// What a run is given where it is not held to the stated gas: more than
/// any run uses.
pub(crate) const GAS_NOT_HELD: u64 = 1 << 62;

/// WHAT THE CHECK OF A TRANSACTION'S PROOFS LEAVES of a transaction it
/// accepted ([`BlockContext::verify_proofs`]; doc/consensus/
/// claims-build.md, 4.3).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProofsChecked {
    /// The transaction's id.
    pub id: Checksum256,
    /// The gas the transaction stated under the pair it is held to: what
    /// its sender is billed, whatever its runs used.
    pub gas: u64,
    /// The transaction's `claimBudget`.
    pub budget: u16,
    /// For each claim in the order of the claims, what its run left: a put
    /// of the transaction that changes the claim gas pair is held to them
    /// (4.2, G6).
    pub runs: Vec<psibase::claim_gas::Run>,
}

/// WHAT A NODE REMEMBERS OF ITS OWN PRE-CHECKS OF CLAIMS
/// (doc/consensus/claims-build.md, 4.5) is in `claim_memory`: for the
/// token of a run that accepted, what the run left, whether it made a
/// call and the codes it called. A check that is handed the token takes
/// the run from there and holds the claim to its budget by it
/// (`BlockContext::remembered_run`); a token the process does not
/// remember stands for nothing, and the claim is run. The node's own
/// matter: nothing of it leaves the process.
///
/// A TEST'S DOOR: remembers what the pre-check that left `token` used, of
/// a run that MADE NO CALL, as if this node had made that run. Behind the
/// crate's feature `testing`, which no build of the node has: a node
/// remembers a run only by making it (`claim_memory::remember_run`).
#[cfg(any(test, feature = "testing"))]
pub fn remember_claim_run(token: &Checksum256, run: psibase::claim_gas::Run) {
    crate::claim_memory::remember(token, run, None);
}

/// WHAT THE RUNS OF CLAIMS' CODE COST THIS THREAD, summed since the thread
/// began: the runs the checks of transactions' proofs made here
/// (`BlockContext::verify_proofs`), and the units those runs used of what
/// they were given (all of it, for a run that was over). A statistic, and
/// what holds the bound of doc/consensus/claims-build.md, 4.3 ("What a
/// check costs a node") in the tests. A claim taken by its token costs no
/// run here: its run was made by the pre-check that left the token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ClaimWork {
    pub runs: u64,
    pub units: u64,
}

thread_local! {
    static CLAIM_WORK: std::cell::Cell<ClaimWork> =
        const { std::cell::Cell::new(ClaimWork { runs: 0, units: 0 }) };
}

/// [`ClaimWork`] of this thread.
pub fn claim_work() -> ClaimWork {
    CLAIM_WORK.with(std::cell::Cell::get)
}

/// THE ONE READER OF A TRANSACTION FOR THE CHECK OF ITS PROOFS
/// (doc/consensus/claims-build.md, 4.3): the serialization library's
/// CHECKED reader, which holds the bytes to their structure and to
/// everything the type declares. Every kind of node reads a transaction
/// by this, at the door of a block and in the check, a node that runs no
/// code of a claim too: the bytes one kind refuses every kind refuses,
/// at the same place and in the same words. It is the reader the library
/// makes the action for a claim's code with (`psibase::make_verify_of`),
/// which therefore can never refuse a transaction the check came to a
/// claim of.
///
/// WHAT THIS IS: the check's own reads agree with each other and with
/// the library's. It is a second line, not what keeps two kinds of node
/// together on a network. A peer's block is read before the check is
/// entered (`ForkDb::insert`, by `psibase::exact_pssz`), and that reader
/// holds each transaction in the block to everything `Transaction`
/// declares: bytes this reader refuses, every kind of node refuses there
/// first, as `block: ...`. This reader decides for a transaction that
/// reaches the check another way: a block handed in as a value
/// (`ForkDb::insert_block`), a producer's own queue, the tester.
///
/// (The trusted reader holds bytes to nothing their type declares. It
/// takes the same bytes for as long as `Transaction` and what it holds
/// declare nothing; with a bound declared there, and a transaction that
/// did not come through the block's reader, a node that checks refused
/// in the library, before any run, what a node that runs none took.)
pub fn read_transaction(transaction: &[u8]) -> Result<psibase::Transaction> {
    psio::from_pssz::<psibase::Transaction>(transaction)
        .map_err(|e| Error::msg(format!("invalid transaction: {e}")))
}

/// What a transaction was found to be by the checks made before any code
/// of a claim is run (`BlockContext::before_runs`).
enum BeforeRuns {
    /// No claim and no proof, and the budget 0: accepted, with nothing to
    /// run.
    NoClaim,
    /// Claims: what their keys signed, the pair the transaction is held
    /// to, the budget it states and what that leaves the runs after the
    /// setups (`R`).
    Claims {
        signed: Checksum256,
        pair: psibase::claim_gas::Pair,
        budget: u16,
        limit: u64,
    },
}

/// B1 (doc/consensus/claims-build.md, 4.3): a transaction with no claim
/// states the budget 0, under whatever pair (the library's `run_limit`
/// for no claim, which looks at no pair).
fn check_no_claim_budget(budget: u16) -> std::result::Result<(), psibase::claim_gas::Refusal> {
    psibase::claim_gas::run_limit(psibase::claim_gas::DEFAULT_PAIR, budget, 0).map(|_| ())
}

/// A TEST'S DOOR: forgets every pre-check this process remembers, which is
/// what a node that is started again remembers. Every claim is then run
/// where it is checked, whatever token comes with it. Behind the crate's
/// feature `testing`, which no build of the node has.
#[cfg(any(test, feature = "testing"))]
pub fn forget_claim_runs() {
    crate::claim_memory::forget();
}

/// What the token of a claim's run that MADE NO CALL is made over besides
/// its action (`called` false): the hash of the claim's code, the hash of
/// the limits for proofs, and that. These are the bytes such a token has
/// always been, and they do not change. `called` true: the value of a run
/// that made a call and did not accept, which no check expects. (A run
/// that made a call and accepted: `claim_memory::calling_context`, a hash
/// of another form.)
fn no_call_context(code: &Checksum256, limits: &Checksum256, called: bool) -> Checksum256 {
    psibase::sha256(&psio::to_pssz(&(*code, *limits, called)))
}

pub struct BlockContext {
    pub system_context: Rc<SystemContext>,
    pub db: Rc<Database>,
    pub writer: Option<WriterPtr>,
    session: RefCell<Option<OwnedSession>>,
    pub current: RefCell<Block>,
    pub is_producing: Cell<bool>,
    pub is_read_only: bool,
    pub is_genesis_block: Cell<bool>,
    /// The root of the deployment tree in the header of the block before
    /// this one (`start`): what the tree's root row names when the end of
    /// this block reads it. For a chain's first block, the root of the
    /// tree with no leaf.
    deployment_previous: Cell<Checksum256>,
    /// In the genesis block: the debug status of the genesis record, once
    /// a genesis action has run.
    pub genesis_debug: Cell<Option<bool>>,
    pub need_genesis_action: Cell<bool>,
    pub started: Cell<bool>,
    pub active: Cell<bool>,
    /// The chain's limit on the transaction bytes in one block (ConfigRow),
    /// as of the start of this block, and how many this block holds so far.
    pub max_block_size: Cell<u32>,
    pub transaction_bytes: Cell<u64>,
    pub start_bytes: Cell<u64>,
    /// The chain's limit for each kind of event as of the start of this
    /// block and how many of each the block has emitted so far. Counted on
    /// every node and in every kind of run, so that all nodes agree on what
    /// fits.
    pub max_events: Cell<EventMark>,
    pub event_count: Cell<EventMark>,
    /// Rust only: the events themselves, if `SystemContext::keep_events`.
    pub events: RefCell<Vec<EmittedEvent>>,

    /// Both of these are supersets of the actual values, as they are not
    /// reverted when a transaction fails.
    pub modified_auth_accounts: RefCell<BTreeSet<AccountNumber>>,
    pub removed_code: RefCell<BTreeSet<CodeByHashKeyType>>,
    /// The block follows the end of a change of consensus, and the verify
    /// services of the state are not the ones of the consensus: the block
    /// announces them, so it announces no change of the producers
    /// (header-v2.md, L5).
    pub services_change_due: Cell<bool>,

    /// The hash of the chain's limits for proofs in this context's state
    /// (`claim_run_context`). Initialized on first use
    proof_limits_id: Cell<Option<Checksum256>>,

    /// Set by a block producer around a transaction it took from its queue
    /// (`ForkDb::push_transaction`): such a transaction is put off to a
    /// later block instead of failed where the C++ says so. The name is
    /// the C++ member's; of its two reasons this node has one, a block
    /// with no room left for the transaction's events (`emit_event`).
    pub defer_uncompiled_code: Cell<bool>,
    /// Why the transaction being executed was deferred, once that is
    /// decided: `exec` tells a deferral from a failure by this and not by
    /// the error that arrives.
    pub deferral: RefCell<Option<String>>,

    /// Rust only: the trace of every transaction `exec_all_in_block` ran,
    /// the failing one included (the C++ makes each and logs it).
    pub transaction_traces: RefCell<Vec<TransactionTrace>>,
    /// C++ `usage`: the identity whose request, message or run this context
    /// is executing; runs it posts are charged to the same record.
    pub usage: RefCell<Option<crate::usage_meter::UsageHandle>>,
    /// C++ `keepUiEvents`: a block of the chain (one the fork database
    /// builds or applies), whose events are kept: its history events are
    /// indexed when it is complete. Set before `start`. Node-local: what
    /// the block is, and whether a transaction fits it, does not depend on
    /// it.
    pub keep_ui_events: Cell<bool>,
    /// Rust only (gofractally/psibase#2389, gap 11): each transaction's
    /// events are handed to the node's hub when the transaction is applied
    /// (`ui_event_stream.rs`), not only the block's when it is the head.
    /// Set by the fork database for the block a producer builds and for a
    /// received block that is published as the head as soon as it is
    /// executed.
    pub stream_ui_events: Cell<bool>,
    /// How many of `events` were handed over already
    events_streamed: Cell<usize>,
    /// Says, when this context goes without the block having been handed
    /// over as the head, that what was sent of it is taken back
    /// (`ui_event_stream::StreamedBlock`). There from the first hand-over.
    ui_stream: RefCell<Option<crate::ui_event_stream::StreamedBlock>>,
    /// How many transactions were applied (the next one's index)
    transactions_applied: Cell<u32>,
    /// What the header holds of the body, the tree of its transactions
    /// and the hash of its proofs, fed by each transaction when it joins
    /// the block ([`Self::append`]) and by nothing else: a transaction
    /// that failed or was deferred was never in them, and finishing the
    /// block hashes only the few nodes of the root. Made when the block
    /// is started ([`Self::start`]): every node of the tree is mixed
    /// with the header's `previous`, which is known then.
    hashes: RefCell<Option<psibase::BlockHashes>>,
    /// The block was received (`start_block`): its `proofHash` is the
    /// sender's and is held to the proofs, where they are there.
    received: Cell<bool>,
    /// The received block's body was held to this `trxHash` before it was
    /// given here ([`Self::body_was_checked`]): the hashes are not fed.
    checked_trx_hash: Cell<Option<Checksum256>>,
    /// C++ `indexing`: the block's history events are indexed when it is
    /// complete (`begin_indexing`).
    indexing: Cell<bool>,
    /// Rust only: whether `write_revision` stores the block's state under
    /// its id (true, always, but for a block `ForkDb` executes in catch-up:
    /// `fork_db`, "Catch-up").
    pub store_revision: Cell<bool>,
    /// C++ `indexerFinished`: set by `eventsWait` in the context the
    /// indexer's service runs in, once it has been given every event.
    pub indexer_finished: Cell<bool>,
    /// What names the state delta of the block before this one: the
    /// header's `previousDelta` ([`BlockContext::make_state_delta`]).
    pub previous_delta: Cell<Option<psibase::StateDeltaRef>>,
    /// What this block does about attesting delta sets
    /// ([`BlockContext::attest_delta_sets`]), taken by `start`.
    delta_attest: RefCell<Option<DeltaAttest>>,
    /// This block's own delta, while the block is executed.
    pending_delta: RefCell<Option<crate::state_deltas::PendingDelta>>,
    /// Index requests (`indexEvent`; `index_threads.rs`,
    /// `../INDEX-THREADS.md`). How many the block has made: the next
    /// one's event number. Counted on every node and in every kind of
    /// run, like the other events, whether or not anything indexes them.
    pub index_event_count: Cell<u32>,
    /// What `index_event_count` was when the transaction being executed
    /// began.
    index_tx_start: Cell<u32>,
    /// The block's index requests so far to the thread of the services
    /// that cannot fail, what that was when the transaction being
    /// executed began, and the most a block and a transaction may make
    /// (`ConfigRow`, as the block before left it).
    /// The sum of the gas stated in the index requests of the transaction
    /// being executed (`indexGasStated`): what it is billed for them.
    pub index_gas_stated: Cell<u64>,
    /// Rust only: the limit that a run under this block context armed for
    /// itself, where a block is being produced: what the last call of the
    /// host function `setMaxCpuTime` gave, until it is taken. Kept whether
    /// or not this node ends a run at it (`SystemContext::cut_runs`) and
    /// read by nothing of the node: the value is not visible to wasm and
    /// is no rule of blocks. A test takes it after a run, to see what that
    /// run was given.
    pub armed_run_limit: Cell<Option<std::time::Duration>>,
    /// `getSequence`: how many numbers this block has given out under
    /// this context's database root. Only in memory: a node that applies
    /// the block makes the same calls in the same order. Put back when a
    /// transaction (on an index thread: an event) is not kept.
    pub sequence_count: Cell<u32>,
    /// On an index thread: the time in seconds of the block whose events
    /// are indexed, and the
    /// thread's root number (the number of its `events`
    /// database, from 1). `None` on the
    /// main state, where the time is that of the block being executed and
    /// the root is 0.
    pub sequence_root: Cell<Option<(u32, u8)>>,
    cannot_fail_count: Cell<u32>,
    cannot_fail_tx_start: Cell<u32>,
    /// Which services were index services that cannot fail when the
    /// block began, as far as this block has asked.
    cannot_fail_services: RefCell<std::collections::BTreeMap<AccountNumber, bool>>,
    /// `Some`: this block is a trial run, and the index requests made in
    /// it are kept here to be run by [`BlockContext::run_trial_index`].
    pub trial_index: RefCell<Option<Vec<(usize, crate::index_threads::IndexRequest)>>>,
    max_cannot_fail: Cell<[u32; 2]>,
    /// The block's index work, where the node has index threads and the
    /// block is one of the chain's (`keep_ui_events`).
    index: RefCell<Option<crate::index_threads::BlockIndex>>,
    /// History events go to index thread 0 while the block is built, not
    /// to `events` and `SystemContext::event_indexer` when it is complete.
    history_threaded: Cell<bool>,
    /// On a node that follows: the count in the block's record of failed
    /// events (the record is the last subjective entry of the block's
    /// first transaction).
    index_record_count: Cell<Option<u32>>,
    /// What the join gave: the root for the header (on a chain with a
    /// root service) and how long this thread waited. `None` for a block
    /// without index threads, or before `write_revision`.
    pub index_result: RefCell<Option<(Option<Checksum256>, std::time::Duration)>>,
    /// In the context an index thread runs its services in: the root the
    /// thread's cannot-fail service reported for the block
    /// (`indexSetRoot`), and whether the service running now cannot fail.
    pub index_root: Cell<Option<Checksum256>>,
    /// In the context an index thread runs its services in: the chain's
    /// root service, the only one whose `indexSetRoot` counts. In a
    /// block's own context: the same, as the state said when the block
    /// began (`IndexConfigRow::eventRootService`).
    pub index_root_service: Cell<Option<AccountNumber>>,
    pub index_cannot_fail: Cell<bool>,
    this: Weak<BlockContext>,
}

/// What the log calls the callbacks of a notify row.
fn callback_kind(notify_type: u32) -> CallbackKind {
    match notify_type {
        nt::notify_type::ACCEPT_BLOCK => CallbackKind::OnBlock,
        nt::notify_type::ACCEPT_TRANSACTION | nt::notify_type::REJECT_TRANSACTION => {
            CallbackKind::OnTransaction
        }
        _ => CallbackKind::Other,
    }
}

/// The line logged for a callback that failed (`BlockContext::notify`).
/// A service reads its argument into its own memory, so an argument as
/// large as the memory the service may have cannot be read: the service
/// fails in its allocator, and all the node is told is a trap. That case
/// is said in words, ahead of the error. `memory_limit`: the bytes of
/// memory a service of the callback may have (`VMOptions::max_pages` of
/// the transaction table's row). Only callbacks are worded here; an action of
/// a transaction keeps the error it has, which is in its trace.
fn callback_failure(
    what: &str,
    service: AccountNumber,
    argument_bytes: u64,
    memory_limit: u64,
    error: &Error,
) -> String {
    if memory_limit != 0 && argument_bytes >= memory_limit {
        format!(
            "{what} failed: its argument of {argument_bytes} bytes does not fit in the memory \
             of service {service} (limit {memory_limit} bytes): {error}"
        )
    } else {
        format!("{what} failed: {error}")
    }
}

impl BlockContext {
    /// A context that executes a block on top of `revision`.
    pub fn new(
        system_context: &Rc<SystemContext>,
        revision: ConstRevisionPtr,
        writer: WriterPtr,
        is_producing: bool,
    ) -> Result<Rc<BlockContext>> {
        let db = Rc::new(Database::new(
            system_context.shared_database.clone(),
            revision,
        ));
        let session = db.start_write_owned(writer.clone())?;
        Ok(Self::make(
            system_context,
            db,
            Some(writer),
            session,
            is_producing,
            false,
        ))
    }

    /// Read-only mode: for verifying signatures against a revision.
    pub fn new_read_only(
        system_context: &Rc<SystemContext>,
        revision: ConstRevisionPtr,
    ) -> Result<Rc<BlockContext>> {
        let db = Rc::new(Database::new(
            system_context.shared_database.clone(),
            revision,
        ));
        let session = db.start_read_owned()?;
        // a read_only block is never replayed
        Ok(Self::make(system_context, db, None, session, true, true))
    }

    fn make(
        system_context: &Rc<SystemContext>,
        db: Rc<Database>,
        writer: Option<WriterPtr>,
        session: OwnedSession,
        is_producing: bool,
        is_read_only: bool,
    ) -> Rc<BlockContext> {
        Rc::new_cyclic(|this| BlockContext {
            system_context: system_context.clone(),
            db,
            writer,
            session: RefCell::new(Some(session)),
            current: RefCell::new(Block::default()),
            is_producing: Cell::new(is_producing),
            is_read_only,
            is_genesis_block: Cell::new(false),
            deployment_previous: Cell::new(psibase::deployments::empty()),
            genesis_debug: Cell::new(None),
            need_genesis_action: Cell::new(false),
            started: Cell::new(false),
            active: Cell::new(false),
            max_block_size: Cell::new(0),
            transaction_bytes: Cell::new(0),
            start_bytes: Cell::new(0),
            max_events: Cell::new([0; NUM_EVENT_KINDS as usize]),
            event_count: Cell::new([0; NUM_EVENT_KINDS as usize]),
            events: RefCell::new(Vec::new()),
            modified_auth_accounts: RefCell::new(BTreeSet::new()),
            removed_code: RefCell::new(BTreeSet::new()),
            services_change_due: Cell::new(false),
            proof_limits_id: Cell::new(None),
            defer_uncompiled_code: Cell::new(false),
            deferral: RefCell::new(None),
            transaction_traces: RefCell::new(Vec::new()),
            usage: RefCell::new(None),
            keep_ui_events: Cell::new(false),
            stream_ui_events: Cell::new(false),
            events_streamed: Cell::new(0),
            ui_stream: RefCell::new(None),
            transactions_applied: Cell::new(0),
            hashes: RefCell::new(None),
            received: Cell::new(false),
            checked_trx_hash: Cell::new(None),
            indexing: Cell::new(false),
            store_revision: Cell::new(true),
            indexer_finished: Cell::new(false),
            previous_delta: Cell::new(None),
            delta_attest: RefCell::new(None),
            pending_delta: RefCell::new(None),
            index_event_count: Cell::new(0),
            index_tx_start: Cell::new(0),
            index_gas_stated: Cell::new(0),
            armed_run_limit: Cell::new(None),
            sequence_count: Cell::new(0),
            sequence_root: Cell::new(None),
            cannot_fail_count: Cell::new(0),
            cannot_fail_tx_start: Cell::new(0),
            cannot_fail_services: RefCell::default(),
            trial_index: RefCell::new(None),
            max_cannot_fail: Cell::new([
                psibase::IndexConfigRow::DEFAULT_CANNOT_FAIL_EVENTS_PER_BLOCK,
                psibase::IndexConfigRow::DEFAULT_CANNOT_FAIL_EVENTS_PER_TRANSACTION,
            ]),
            index: RefCell::new(None),
            history_threaded: Cell::new(false),
            index_record_count: Cell::new(None),
            index_result: RefCell::new(None),
            index_root: Cell::new(None),
            index_root_service: Cell::new(None),
            index_cannot_fail: Cell::new(false),
            this: this.clone(),
        })
    }

    /// What the block this node makes may include of attesting delta
    /// sets (doc/consensus/delta-set-attestation.md): the commits the node
    /// holds, of which the block takes those that are valid in it (at
    /// most one of a producer), and the sets the node knows the id of,
    /// of which the block reveals the newest that its state lets it (C6).
    /// Before `start`. A block made without this includes nothing.
    pub fn attest_delta_sets(
        &self,
        commits: Vec<psibase::DeltaCommit>,
        known: Vec<psibase::DeltaSetRef>,
    ) -> Result<()> {
        check(!self.started.get(), "block has already been started")?;
        *self.delta_attest.borrow_mut() = Some(DeltaAttest::Produce { commits, known });
        Ok(())
    }

    /// The attesting of delta sets in this block, in `start`, before its
    /// first transaction: C9's record, the commits, the reveal
    /// (`crate::delta_attest`). `pending_before`: the state before this
    /// block has a change of the producers pending.
    fn apply_delta_attest(
        &self,
        status: &StatusRow,
        current: &mut Block,
        pending_before: bool,
    ) -> Result<()> {
        use crate::delta_attest as attest;
        let input = self.delta_attest.borrow_mut().take();
        if self.is_read_only {
            return Ok(());
        }
        let rows: &dyn attest::Rows = &*self.db;
        attest::note_block(
            rows,
            current.header.blockNum,
            current.header.commitNum,
            pending_before,
        )?;
        let names = |data: &ConsensusData| {
            producers_of(data)
                .iter()
                .map(|p| p.name)
                .collect::<Vec<_>>()
        };
        let current_producers = names(&status.consensus.current.data);
        let next_producers = status
            .consensus
            .next
            .as_ref()
            .map(|next| names(&next.consensus.data));
        let producers = attest::Producers {
            current: &current_producers,
            next: next_producers.as_deref(),
        };
        let irreversible = current.header.commitNum;
        match input {
            None => {}
            Some(DeltaAttest::Receive { commits, reveal }) => {
                attest::apply_received(
                    rows,
                    current.header.blockNum,
                    irreversible,
                    &producers,
                    commits.as_deref(),
                    reveal.as_ref(),
                )?;
                current.deltaCommits = commits;
                current.header.deltaSet = reveal;
            }
            Some(DeltaAttest::Produce { commits, known }) => {
                let taken = attest::take_commits(rows, irreversible, &producers, commits)?;
                let reveal = attest::newest_revealable(rows, &producers, &known)?;
                if let Some(set) = &reveal {
                    attest::apply_reveal(rows, current.header.blockNum, &producers, set)?;
                }
                current.deltaCommits = (!taken.is_empty()).then_some(taken);
                current.header.deltaSet = reveal;
            }
        }
        Ok(())
    }

    /// This is a block of the chain on a node that has state deltas
    /// (`SystemContext::state_deltas`): its delta is made, and its header
    /// names the delta of the block before it (`previous`; `None` for the
    /// first block of a chain). Before `start`.
    pub fn make_state_delta(&self, previous: Option<psibase::StateDeltaRef>) -> Result<()> {
        check(!self.started.get(), "block has already been started")?;
        self.previous_delta.set(previous);
        let deltas = self.system_context.state_deltas.borrow().clone();
        if let Some(deltas) = deltas {
            *self.pending_delta.borrow_mut() =
                Some(deltas.begin(&self.db, self.db.get_base_revision())?);
        }
        Ok(())
    }

    fn rc(&self) -> Rc<BlockContext> {
        self.this.upgrade().expect("in use")
    }

    fn writer(&self) -> Result<WriterPtr> {
        self.writer
            .clone()
            .ok_or_else(|| Error::msg("block context has no writer"))
    }

    pub fn check_active(&self) -> Result<()> {
        check(self.active.get(), "block is not active")
    }

    /// The head block as a service running in this context sees it (the
    /// status row of this context's state). For a query or a posted run
    /// that is the block the state was read from; for a block being built,
    /// the one before it, until the block is complete (onBlock sees the
    /// block itself). `None` before the chain has a block.
    pub fn head_stamp(&self) -> Option<crate::socket::BlockStamp> {
        let head = self.status().ok()??.head?;
        Some(crate::socket::BlockStamp {
            block_num: head.header.blockNum,
            block_id: head.blockId,
        })
    }

    fn status(&self) -> Result<Option<StatusRow>> {
        // A database of a node from before a change of the row's form
        // (the last: a block's time in 32 bits, gofractally/psibase#2581)
        // is not read and not converted: the node says so and stops.
        match self
            .db
            .kv_get_raw(StatusRow::DB, &psio::to_key(&nt::status_key()))?
        {
            None => Ok(None),
            Some(bytes) => psio::from_pssz(&bytes).map(Some).map_err(|e| {
                Error::msg(format!(
                    "the status row of this database cannot be read ({e}): it was not written by a node of this version"
                ))
            }),
        }
    }

    // TODO (C++): (or elsewhere) graceful shutdown when db size hits threshold
    pub fn start(
        &self,
        time: Option<BlockTime>,
        producer: AccountNumber,
        term: TermNum,
        irreversible: BlockNum,
    ) -> Result<StatusRow> {
        check(!self.started.get(), "block has already been started")?;
        let mut status = self.status()?.unwrap_or_else(default_status);

        let mut current = self.current.borrow_mut();
        // A block made here has all three sections.
        current.proofs = Some(Vec::new());
        current.header.producer = producer;
        current.header.term = term;
        current.header.previousDelta = self.previous_delta.get();
        if let Some(head) = &status.head {
            current.header.previous = head.blockId;
            current.header.blockNum = head.header.blockNum + 1;
            if let Some(time) = time {
                check(time > head.header.time, "block is in the past")?;
                check_block_time(time)?;
                current.header.time = time;
            } else {
                let time = second_after(head.header.time)?;
                check_block_time(time)?;
                current.header.time = time;
            }
        } else {
            self.is_genesis_block.set(true);
            self.need_genesis_action.set(true);
            current.header.blockNum = 2;
            if let Some(time) = time {
                check_block_time(time)?;
                current.header.time = time;
            }
        }
        // The tree of the block's transactions is that of the block after
        // `previous` (zero in a chain's first block), from its first leaf.
        *self.hashes.borrow_mut() = Some(psibase::BlockHashes::new(current.header.previous));
        // (The C++ reads `status->head` here without a check; `next` is
        // never set without a head, plan R10.)
        let pending_before = status.head.is_some() && status.consensus.next.is_some();
        let promote = match (&status.consensus.next, &status.head) {
            (Some(next), Some(head)) => next.blockNum <= head.header.commitNum,
            _ => false,
        };
        if promote {
            let next = status.consensus.next.take().expect("checked");
            status.consensus.current = next.consensus;
            if !self.is_read_only {
                self.db.set_prev_auth_services(None)?;
                // What the state did to its verify services while the
                // change was pending was not announced: this block is
                // the first that can.
                self.services_change_due
                    .set(self.note_all_auth_services(&status)?);
            }
        }
        if single_producer(&status) {
            // This will be updated to the current block in writeRevision
            // unless the block sets new producers.
            current.header.commitNum = current.header.blockNum - 1;
        } else {
            current.header.commitNum = irreversible;
        }
        self.apply_delta_attest(&status, &mut current, pending_before)?;
        if status.head.is_none() {
            status.consensus.next = Some(PendingConsensus {
                consensus: Consensus::default(),
                blockNum: current.header.blockNum,
            });
        }
        // The deployment tree this block's end starts from: the one the
        // head's header names, and for a chain's first block the tree with
        // no leaf. Every chain has the tree from its first block; nothing
        // of this node's settings is asked. A head without a root is in no
        // state this node made or took: a store that is opened is asked
        // (`ForkDb::new`, `fork_db::check_own_deployment_head`) and so is
        // a snapshot (`fork_db::check_deployment_head`). So it is this
        // node's state that is wrong, and no block's.
        self.deployment_previous.set(match &status.head {
            Some(head) => head.header.deploymentRoot.ok_or_else(|| {
                Error::Storage(
                    "deployment tree: the head of this node's state has no deploymentRoot".into(),
                )
            })?,
            None => psibase::deployments::empty(),
        });
        status.current = current.header.clone();
        if !self.is_read_only {
            self.db.kv_put(StatusRow::DB, &nt::status_key(), &status)?;
        }
        // A change to the limit takes effect with the block after the one
        // that makes it.
        {
            let config = self
                .db
                .kv_get_or_default::<ConfigRow, _>(ConfigRow::DB, &nt::config_key())?;
            self.max_block_size.set(config.maxBlockSize);
            self.max_events
                .set([config.maxUiEvents, config.maxHistoryEvents]);
            self.event_count.set([0; NUM_EVENT_KINDS as usize]);
            self.events.borrow_mut().clear();
            self.events_streamed.set(0);
            self.ui_stream.borrow_mut().take();
            self.transactions_applied.set(0);
            self.index_event_count.set(0);
            self.index_tx_start.set(0);
            self.sequence_count.set(0);
            self.cannot_fail_count.set(0);
            self.cannot_fail_tx_start.set(0);
            self.cannot_fail_services.borrow_mut().clear();
            // The index threads' settings are a row of their own
            // (`IndexConfigRow`); absent, the defaults.
            let index_config = self.db.kv_get_or_default::<psibase::IndexConfigRow, _>(
                psibase::IndexConfigRow::DB,
                &nt::index_config_key(),
            )?;
            self.max_cannot_fail.set([
                index_config.maxCannotFailEventsPerBlock,
                index_config.maxCannotFailEventsPerTransaction,
            ]);
            self.index_record_count.set(None);
            self.history_threaded.set(false);
            // (read before the block's first transaction: what the block
            // before left)
            self.index_root_service.set(index_config.root_service());
            // The block's index work begins with the block: the threads
            // are given events as transactions are applied, and read
            // their `events` databases as the block before left them.
            *self.index.borrow_mut() = None;
            if self.keep_ui_events.get() && !self.is_read_only {
                let threads = self.system_context.index_threads.borrow().clone();
                // (a thread that only tries transactions does trial runs
                // and has no index threads of its own)
                if let Some(threads) = threads.filter(|threads| !threads.trial_only()) {
                    *self.index.borrow_mut() = Some(crate::index_threads::BlockIndex::begin(
                        &threads,
                        current.header.blockNum,
                        current.header.time,
                        self.db.get_base_revision(),
                        self.is_producing.get(),
                        index_config.root_service(),
                    ));
                }
            }
            if self.keep_ui_events.get() {
                self.begin_indexing();
            }
        }
        self.transaction_bytes.set(0);
        self.start_bytes.set(0);
        self.started.set(true);
        self.active.set(true);

        Ok(status)
    }

    /// C++ `start(Block&&)`: a received block.
    pub fn start_block(&self, src: Block) -> Result<()> {
        // A block whose header has no root of the deployment tree is
        // refused before anything of it is applied, whoever hands it in.
        // (Which root it must have is not asked here: the end of the
        // block computes it, and the block's id is of the header with it.)
        crate::header_validation::deployment_root(&src.header)?;
        // What the block says of attesting delta sets is held to the
        // rules in `start`, before anything else of the block is applied.
        *self.delta_attest.borrow_mut() = Some(DeltaAttest::Receive {
            commits: src.deltaCommits.clone(),
            reveal: src.header.deltaSet,
        });
        let status = self.start(
            Some(src.header.time),
            src.header.producer,
            src.header.term,
            src.header.commitNum,
        )?;
        self.active.set(false);
        {
            let mut current = self.current.borrow_mut();
            check(
                src.header.previous == current.header.previous,
                "block previous does not match expected",
            )?;
            check(
                src.header.blockNum == current.header.blockNum,
                "block num does not match expected",
            )?;
            src.check_sections()
                .map_err(|e| Error::msg(e.to_string()))?;
            // The sections wait here, whole, until `exec_all_in_block`
            // takes them apart: nothing of the body is in the hashes yet.
            current.transactions = src.transactions;
            current.subjectiveData = src.subjectiveData;
            current.proofs = src.proofs;
            // The block's record of failed events is a section of its own
            // (doc/consensus/header-v2.md, section 10): read here, before
            // the block's first transaction, and held to at the join.
            current.failedEvents = src.failedEvents;
            if let Some(record) = &current.failedEvents {
                let (count, words) = crate::index_threads::unpack_record(record)?;
                self.index_record_count.set(Some(count));
                if let Some(index) = self.index.borrow_mut().as_mut() {
                    index.follow(&words);
                }
            }
            // What stands for the proofs section where it is absent. (Of
            // a block with the section the hash is computed here.)
            current.proofHash = src.proofHash;
            self.received.set(true);
            let mut bytes = self.transaction_bytes.get();
            for trx in &current.transactions {
                bytes += trx.len() as u64;
            }
            // (A block without its proofs section is measured without
            // them: the node that takes such blocks leaves the limit to
            // the nodes that have the section.)
            for proof in current.proofs.iter().flatten().flatten() {
                bytes += proof.len() as u64;
            }
            self.transaction_bytes.set(bytes);
        }
        self.check_block_size()?;
        self.db.kv_put(StatusRow::DB, &nt::status_key(), &status)?;
        self.active.set(true);
        Ok(())
    }

    /// The first transaction of every block but the genesis block, which a
    /// producer synthesizes and stores in the block like any other.
    pub fn call_start_block(&self) -> Result<TransactionTrace> {
        let header = self.current.borrow().header.clone();
        if header.blockNum == 2 {
            return Ok(TransactionTrace {
                action_traces: Vec::new(),
                error: None,
                cause: None,
            });
        }
        let transaction = psibase::Transaction {
            tapos: Tapos {
                expiration: psibase::TimePointSec::from_ticks(i64::from(header.time.ticks()) + 1),
                ..Default::default()
            },
            actions: vec![Action {
                sender: AccountNumber::default(),
                service: psibase::TRANSACTION_SERVICE,
                method: MethodNumber::from("startBlock"),
                rawData: psio::to_pssz(&()),
            }],
            claims: Vec::new(),
        };
        let trx = SignedTransaction {
            transaction: psio::pssz::Nested::new(&transaction)
                .map_err(|e| Error::msg(e.to_string()))?,
            proofs: Vec::new(),
            subjectiveData: None,
        };
        // Failure here aborts the block since Transact relies on startBlock
        // functioning correctly.
        let (trace, result) = self.push_transaction(trx, false, true);
        result?;
        self.start_bytes.set(self.transaction_bytes.get());
        Ok(trace)
    }

    /// Runs the actions of a notification row of a chain database in
    /// `callback` mode, each in a nested session that is kept only if the
    /// action succeeds; errors are ignored. `make_action`: the action for
    /// one entry of the row, or `None` to skip it.
    fn notify(
        &self,
        notify_type: u32,
        mut make_action: impl FnMut(&Action) -> Option<Action>,
    ) -> Result<()> {
        let key = psio::to_key(&nt::notify_key(notify_type));
        let Some(data) = self.db.kv_get_raw(NotifyRow::DB, &key)? else {
            return Ok(());
        };
        if psio::validate_pssz::<NotifyRow>(&data).is_err() {
            return Ok(());
        }
        let row: NotifyRow = psio::from_pssz_trusted(&data);

        let old_is_producing = self.is_producing.replace(true);
        let this = self.rc();
        for entry in &row.actions {
            let Some(action) = make_action(entry) else {
                continue;
            };
            let service = action.service;
            let argument_bytes = action.rawData.len() as u64;
            let tc = TransactionContext::new(
                &this,
                Rc::new(SignedTransaction::default()),
                DbMode::callback(),
            );
            let result = (|| -> Result<()> {
                let session = self.db.start_write(self.writer()?)?;
                tc.exec_non_trx_action(0, action)?;
                session.commit()?;
                Ok(())
            })();
            if let Err(e) = &result {
                tc.set_failed();
                // Nothing else sees the outcome (C++ `PSIBASE_LOG(trxLogger,
                // warning) << "onBlock failed: "` and the like).
                let kind = callback_kind(notify_type);
                crate::health::counters::callback_failures().failed(kind);
                let what = kind.name();
                let memory_limit = u64::from(tc.vm_options().max_pages) * 65536;
                log::warn!(
                    target: "transaction",
                    "{}",
                    callback_failure(what, service, argument_bytes, memory_limit, e)
                );
            }
        }
        self.is_producing.set(old_is_producing);
        Ok(())
    }

    pub fn call_on_block(&self) -> Result<()> {
        self.notify(nt::notify_type::ACCEPT_BLOCK, |action| {
            (action.sender == AccountNumber::default()).then(|| action.clone())
        })
    }

    pub fn call_on_transaction(&self, id: &Checksum256, trace: &TransactionTrace) -> Result<()> {
        let notify_type = if trace.error.is_some() {
            nt::notify_type::REJECT_TRANSACTION
        } else {
            nt::notify_type::ACCEPT_TRANSACTION
        };
        let raw_data = std::cell::OnceCell::new();
        let result = self.notify(notify_type, |a| {
            if a.sender != AccountNumber::default() || !a.rawData.is_empty() {
                // "Invalid onTransaction callback"
                return None;
            }
            Some(Action {
                sender: AccountNumber::default(),
                service: a.service,
                method: a.method,
                rawData: raw_data
                    // A trace without an encoding goes to the callbacks
                    // cut: they are told the outcome whatever the trace is.
                    .get_or_init(|| psibase::pack_with_trace(trace, |t| (*id, t)))
                    .clone(),
            })
        });
        result
    }

    /// WHAT A TOKEN OF A CLAIM'S RUN STANDS FOR besides the action that was
    /// run (doc/consensus/claims-build.md, 3.2, "A node's own shortcut"):
    /// everything of the chain's state that the outcome of the run hangs
    /// on, as a hash. That is the code the claim names (its hash, where
    /// the chain holds a row of it that it runs) and
    /// the chain's limits for proofs, FOR A RUN THAT MADE NO CALL
    /// (`called` false): the bytes such a token has always been.
    ///
    /// A run that made a call hangs on more, which this does not name:
    /// where it accepted, its token is made over
    /// [`claim_calling_context`](Self::claim_calling_context). `called`
    /// true is the value of a run that made a call and did NOT accept,
    /// which no check of a claim ever expects.
    ///
    /// `None`: the chain does not hold the code (V1, V3).
    pub fn claim_run_context(
        &self,
        named: &Checksum256,
        called: bool,
    ) -> Result<Option<Checksum256>> {
        Ok(self
            .claim_code_and_limits(named)?
            .map(|(code, limits)| no_call_context(&code, &limits, called)))
    }

    /// WHAT THE TOKEN OF A RUN THAT MADE A CALL AND ACCEPTED STANDS FOR
    /// besides its action (3.2, 4.5): the code the claim names and the
    /// limits for proofs, as for any run, and the two things more that
    /// such a run's outcome hangs on. `depth_limit`: the chain's limit
    /// of calls open one inside another. `called`: each code the run
    /// called, by its hash (`claim_memory::calling_context` has the
    /// form).
    ///
    /// A pre-check makes it from what its run read; a check makes it from
    /// what the state it checks on gives (`remembered_run`).
    ///
    /// `None`: the chain does not hold the claim's code (V1, V3).
    pub fn claim_calling_context(
        &self,
        named: &Checksum256,
        depth_limit: u32,
        called: &[crate::claim_memory::Called],
    ) -> Result<Option<Checksum256>> {
        Ok(self.claim_code_and_limits(named)?.map(|(code, limits)| {
            crate::claim_memory::calling_context(&code, &limits, depth_limit, called)
        }))
    }

    /// What every token of a claim's run is made over: the hash the claim
    /// names, where the chain holds a row of that code which it runs, and
    /// the hash of the chain's limits for proofs as they are stored.
    /// `None`: the chain does not hold the code (the lookup of H.3:
    /// `execution_context::code_of_hash`), or the hash names none.
    fn claim_code_and_limits(
        &self,
        named: &Checksum256,
    ) -> Result<Option<(Checksum256, Checksum256)>> {
        check(
            self.current.borrow().transactions.is_empty(),
            "Internal error: a block context used to verify signatures should not have any \
             transactions applied.",
        )?;
        let code_hash = *named;
        if code_hash == [0u8; 32]
            || crate::execution_context::code_of_hash(&self.db, &code_hash)?.is_none()
        {
            return Ok(None);
        }
        let limits = match self.proof_limits_id.get() {
            Some(limits) => limits,
            None => {
                // The row as it is stored; none is the default limits.
                let row = self
                    .db
                    .kv_get_raw(
                        WasmConfigRow::DB,
                        &psio::to_key(&WasmConfigRow::key(nt::PROOF_WASM_CONFIG_TABLE)),
                    )?
                    .map(|row| row.to_vec());
                let limits = psibase::sha256(&psio::to_pssz(&row));
                self.proof_limits_id.set(Some(limits));
                limits
            }
        };
        Ok(Some((code_hash, limits)))
    }

    /// Asks the node-local `preverifyTransaction` callback for verify
    /// tokens. The result has one entry for each proof; an entry that could
    /// not be filled is zero. (Plan R8: a subjective service gates an
    /// objective check. A node without local services has no such row and
    /// verifies everything.)
    ///
    /// WHAT THE CALLBACK ANSWERS is a list of what the node's own runs
    /// gave their continuations, which the service kept as it got them.
    /// Each entry is the tokens of one or more claims, 32 bytes each, in
    /// the order of the claims, and the entries follow each other in that
    /// order: the one token of a transaction's pre-check holds the tokens
    /// of all its claims (`run_queue::check_transaction`). An entry that
    /// is none, or whose bytes are no such tokens, stands for one claim
    /// with no token.
    ///
    /// IT IS ASKED BY THE CHECK OF A TRANSACTION'S PROOFS AND NOT BEFORE
    /// IT: a door gives this as the question of
    /// [`verify_proofs_asking`](Self::verify_proofs_asking), which asks
    /// it only of a transaction that every check before any run let by.
    /// What the callback's own run fails with is not this function's
    /// error (it then left nothing); what fails here is the node's (it
    /// has no writer, or its store failed).
    ///
    /// The callback is a service's: it is given a `SignedTransaction`, and
    /// this is where one is made of the two parts for it (a copy of each,
    /// and only in a node that has the callback).
    pub fn call_preverify(
        &self,
        transaction: &psio::pssz::Nested<psibase::Transaction>,
        proofs: &[Vec<u8>],
    ) -> Result<Vec<Checksum256>> {
        let mut tokens = vec![Checksum256::default(); proofs.len()];
        let writer = self.writer()?;
        let key = psio::to_key(&nt::notify_key(nt::notify_type::PREVERIFY_TRANSACTION));
        let Some(data) = self.system_context.shared_database.kv_get_subjective(
            &writer,
            DbId::NativeSubjective,
            &key,
        )?
        else {
            return Ok(tokens);
        };
        if psio::validate_pssz::<NotifyRow>(&data).is_err() {
            return Ok(tokens);
        }
        let row: NotifyRow = psio::from_pssz_trusted(&data);
        let old_is_producing = self.is_producing.replace(true);
        let this = self.rc();
        let raw_data = psio::to_pssz(&(SignedTransaction {
            transaction: transaction.clone(),
            proofs: proofs.to_vec(),
            subjectiveData: None,
        },));
        for a in &row.actions {
            if a.sender != AccountNumber::default() || !a.rawData.is_empty() {
                continue;
            }
            let action = Action {
                sender: AccountNumber::default(),
                service: a.service,
                method: a.method,
                rawData: raw_data.clone(),
            };
            let tc = TransactionContext::new(
                &this,
                Rc::new(SignedTransaction::default()),
                DbMode::callback(),
            );
            let result = (|| -> Result<Vec<u8>> {
                let session = self.db.start_write(writer.clone())?;
                tc.exec_non_trx_action(0, action)?;
                session.commit()?;
                Ok(tc
                    .transaction_trace
                    .borrow()
                    .action_traces
                    .last()
                    .map(|t| t.raw_retval.clone())
                    .unwrap_or_default())
            })();
            match result {
                Err(_) => tc.set_failed(),
                Ok(retval) => {
                    type Tokens = Option<Vec<Option<psibase::RunToken>>>;
                    if psio::validate_pssz::<Tokens>(&retval).is_ok() {
                        let result: Tokens = psio::from_pssz_trusted(&retval);
                        if let Some(result) = result {
                            tokens.fill([0u8; 32].into());
                            // The claim the next entry begins at
                            let mut claim = 0usize;
                            for token in result {
                                match token {
                                    Some(token) if !token.is_empty() && token.len() % 32 == 0 => {
                                        for token in token.chunks_exact(32) {
                                            if let Some(slot) = tokens.get_mut(claim) {
                                                slot.copy_from_slice(token);
                                            }
                                            claim += 1;
                                        }
                                    }
                                    // (none, or bytes that are no token)
                                    _ => claim += 1,
                                }
                            }
                            break;
                        }
                    }
                }
            }
        }
        self.is_producing.set(old_is_producing);
        Ok(tokens)
    }

    /// T23. C++ `BlockContext::callNextTransaction`: asks the node-local
    /// `nextTransaction` callback (the transaction queue, `r-transact`) for
    /// the next transaction a producer should apply. The caller holds a
    /// write session on the block's database (`ForkDb::next_transaction`).
    pub fn call_next_transaction(&self) -> Result<Option<SignedTransaction>> {
        let writer = self.writer()?;
        let key = psio::to_key(&nt::notify_key(nt::notify_type::NEXT_TRANSACTION));
        let Some(data) = self.system_context.shared_database.kv_get_subjective(
            &writer,
            DbId::NativeSubjective,
            &key,
        )?
        else {
            // "nextTransaction not set"
            return Ok(None);
        };
        if psio::validate_pssz::<NotifyRow>(&data).is_err() {
            log::warn!(target: "transaction", "invalid nextTransaction row");
            return Ok(None);
        }
        let row: NotifyRow = psio::from_pssz_trusted(&data);
        let old_is_producing = self.is_producing.replace(true);
        let this = self.rc();
        let mut found = None;
        for a in &row.actions {
            if a.sender != AccountNumber::default() || !a.rawData.is_empty() {
                log::warn!(target: "transaction", "Invalid nextTransaction callback");
                continue;
            }
            let action = Action {
                sender: AccountNumber::default(),
                service: a.service,
                method: a.method,
                rawData: psio::to_pssz(&()),
            };
            let tc = TransactionContext::new(
                &this,
                Rc::new(SignedTransaction::default()),
                DbMode::callback(),
            );
            let result = (|| -> Result<Vec<u8>> {
                let session = self.db.start_write(writer.clone())?;
                tc.exec_non_trx_action(0, action)?;
                session.commit()?;
                Ok(tc
                    .transaction_trace
                    .borrow()
                    .action_traces
                    .last()
                    .map(|t| t.raw_retval.clone())
                    .unwrap_or_default())
            })();
            match result {
                Err(e) => {
                    tc.set_failed();
                    log::warn!(target: "transaction", "nextTransaction failed: {e}");
                }
                Ok(retval) => {
                    if psio::validate_pssz::<Option<SignedTransaction>>(&retval).is_ok() {
                        let result: Option<SignedTransaction> = psio::from_pssz_trusted(&retval);
                        if result.is_some() {
                            found = result;
                            break;
                        }
                    } else {
                        log::warn!(target: "transaction",
                            "failed to deserialize result of {}::{}", a.service, a.method);
                    }
                }
            }
        }
        self.is_producing.set(old_is_producing);
        Ok(found)
    }

    /// Completes the header, writes the status row, the block and its proof,
    /// and stores the state as the revision of the block's id.
    pub fn write_revision(
        &self,
        prover: &dyn Prover,
        claim: &Claim,
        prev_auth_services: Option<&ConstRevisionPtr>,
    ) -> Result<(ConstRevisionPtr, Checksum256)> {
        self.check_active()?;
        check(
            !self.need_genesis_action.get(),
            "missing genesis action in block",
        )?;
        self.active.set(false);

        // The join (events.md PB-E6, index-billing.md PB-I3): before
        // anything of the header is decided, this thread waits until
        // every index thread has finished the block's events, and takes
        // from each its `events` tree, the events that failed and its
        // root.
        let index_count = self.index_event_count.get();
        let joined = match self.index.borrow_mut().take() {
            Some(index) => {
                // A block removes erased rows of the tables of failed
                // events (consensus), so a thread whose table has one in
                // the state of the block before works in this block even
                // without an event. Read here, from that state.
                let now = self.current.borrow().header.time;
                let mut removes = [false; crate::index_threads::NUM_INDEX_THREADS];
                for (thread, removes) in removes.iter_mut().enumerate().skip(1) {
                    *removes = crate::index_threads::has_erased(&self.db, thread, now)?;
                }
                Some(index.join(index_count, removes)?)
            }
            None => None,
        };
        if let Some(joined) = &joined {
            log::debug!(target: "psinode",
                "Index threads joined in {} us ({index_count} index requests)",
                joined.waited.as_micros());
            // The threads' writes to `events1` to `events3` enter the
            // block's write log here: after the join, before the delta
            // is closed (doc/consensus/state-deltas.md, section 14).
            for records in &joined.logs {
                self.db.append_write_log(records);
            }
        }

        let Some(mut status) = self.status()? else {
            return Err(Error::msg("missing status record"));
        };

        let mut current = self.current.borrow_mut();
        // The record of failed events (PB-E9) is a section of the block
        // (`Block::failedEvents`; doc/consensus/header-v2.md, section 10),
        // written here, at the join, and covered by its leaf of the tree.
        // Present exactly when an index request of the block failed.
        // (Where nothing indexes, a tool, no event is marked and a
        // block's section is taken as it came.)
        if self.is_producing.get() {
            current.failedEvents = joined.as_ref().and_then(|joined| joined.record.clone());
        } else {
            check(
                match self.index_record_count.get() {
                    Some(count) => count == index_count,
                    // No section: no index request of the block failed.
                    // (The threads refuse a failure the section does not
                    // mark; here, that the block has none.)
                    None => current.failedEvents.is_none(),
                },
                "the block's record of failed events does not match its index requests",
            )?;
        }
        // A change of consensus changes one thing (header-v2.md, L5):
        // with a change pending, or with a change of the producers
        // asked for in this block, the verify services of the state are
        // not announced. The first block after the change has ended
        // announces them (`note_all_auth_services`). The genesis block
        // sets both.
        if self.is_genesis_block.get() || status.consensus.next.is_none() {
            update_auth_services(
                &self.db,
                &mut status,
                &mut current,
                &self.modified_auth_accounts.borrow(),
                &self.removed_code.borrow(),
            )?;
        }

        if let Some(next) = &mut status.consensus.next {
            if next.blockNum == status.current.blockNum {
                let prods = producers_of_mut(&mut next.consensus.data);
                // Special case: If no producers are specified, use the
                // producers of the current block
                if prods.is_empty() {
                    prods.push(Producer {
                        name: current.header.producer,
                        auth: Claim::default(),
                        finality: None,
                    });
                }
                if !self.is_genesis_block.get() {
                    crate::header_validation::check_consensus_change(
                        &status.consensus.current,
                        &next.consensus,
                    )?;
                }
                current.header.newConsensus = Some(next.consensus.clone());
                status.current.newConsensus = Some(next.consensus.clone());
            }
        }

        if single_producer(&status) {
            // If singleProducer is true here, then it must have been true
            // at the start of the block as well, unless an existing
            // newConsensus was modified, which is not permitted.
            check(
                current.header.commitNum == current.header.blockNum - 1,
                "Forbidden consensus update",
            )?;
            current.header.commitNum = current.header.blockNum;
            status.current.commitNum = current.header.blockNum;
        }

        if let Some(next) = &status.consensus.next {
            if next.blockNum <= current.header.commitNum {
                let change_row = ConsensusChangeRow {
                    start: next.blockNum,
                    commit: current.header.commitNum,
                    end: current.header.blockNum,
                };
                self.system_context.shared_database.kv_put_subjective(
                    &self.writer()?,
                    ConsensusChangeRow::DB,
                    &psio::to_key(&nt::consensus_change_key(change_row.start)),
                    &psio::to_pssz(&change_row),
                )?;
            }
        }

        if status.consensus.next.is_some() {
            if let Some(prev) = prev_auth_services {
                self.db.set_prev_auth_services(Some(prev))?;
            } else if !status.consensus.current.services.is_empty()
                && self.db.get_prev_auth_services()?.is_none()
            {
                // What the previous block's light tree holds for its newest
                // consensus, which had no successor yet: these producers'.
                let base = self.db.get_base_auth_services()?;
                self.db.set_prev_auth_services(base.as_ref())?;
            }
        } else {
            check(
                self.db.get_prev_auth_services()?.is_none(),
                "prevAuthServices should not be set outside joint consensus",
            )?;
        }

        let consensus_state = psibase::sha256(&psio::to_pssz(&status.consensus));
        current.header.consensusState = consensus_state;
        status.current.consensusState = consensus_state;
        // Nothing of the body is hashed here: the tree and the hash of
        // the proofs were fed as each transaction joined the block. What
        // is hashed is the nodes from the last leaf to the root, and the
        // root with `proofHash`.
        current
            .check_sections()
            .map_err(|e| Error::msg(e.to_string()))?;
        let trx_hash = if let Some(checked) = self.checked_trx_hash.get() {
            // The sections were hashed when the block arrived, and are
            // the ones that were executed here: `proofHash` is the
            // block's and `trxHash` the header's.
            checked
        } else {
            let hashes = self.hashes.borrow();
            let hashes = hashes
                .as_ref()
                .ok_or_else(|| Error::msg("block has not been started"))?;
            if current.proofs.is_some() {
                let proof_hash = hashes.proof_hash();
                // A received block says what the hash of its proofs is:
                // it goes on to peers as it came, and to those that take
                // it without the section that member is all they get.
                check(
                    !self.received.get() || current.proofHash == proof_hash,
                    "proofHash is not the hash of the proofs section",
                )?;
                current.proofHash = proof_hash;
            }
            // (Without the section, `proofHash` is the one the block came
            // with: if it is not the hash the producer made the header
            // with, the id below is not the block's.)
            // The leaf of the section of failed events comes after the
            // last transaction's, and only now is the section known (the
            // join is above). That of the commits to delta sets comes
            // after it.
            let execution_root = if current.failedEvents.is_some() || current.deltaCommits.is_some()
            {
                let mut with_sections = hashes.clone();
                if let Some(record) = &current.failedEvents {
                    with_sections.push_failed_events(record);
                }
                if let Some(commits) = &current.deltaCommits {
                    with_sections.push_delta_commits(&psio::to_pssz(commits));
                }
                with_sections.execution_root()
            } else {
                hashes.execution_root()
            };
            psibase::trx_hash_of(execution_root.as_ref(), &current.proofHash)
        };
        current.header.trxHash = trx_hash;
        status.current.trxHash = trx_hash;
        current.header.eventMerkleRoot = status.current.eventMerkleRoot;
        // On a chain that names a root service
        // (`IndexConfigRow::eventRootService`) the header's event root is the
        // last root that service reported in this block, read after the
        // join (PB-E5, PB-E6); zero when it reported none. On a chain
        // without one the root is the status row's, as before.
        if let Some(root) = joined.as_ref().and_then(|joined| joined.root) {
            current.header.eventMerkleRoot = root;
            status.current.eventMerkleRoot = root;
        }

        // Kept in this revision and its delta before hashing/signing. The
        // received value is never copied: the executor recomputes the ID.
        current.header.deploymentRoot = Some(crate::deployments::finish(
            &self.db,
            self.deployment_previous.get(),
            &self.db.take_deployment_candidates(),
        )?);
        status.current.deploymentRoot = current.header.deploymentRoot;
        // Also calculates blockId
        let mut head = BlockInfo::new(current.header.clone());
        // authCode can be loaded from the database. We don't need an extra
        // copy in the status table.
        head.header.authCode = None;
        let block_id = head.blockId;
        if self.is_genesis_block.get() {
            status.chainId = block_id;
            // (A service of the genesis block that puts the row is asked
            // the row's debug status at the put, as in any block
            // (`native_functions::verify_status_change`), and here the
            // row the block ends with is held to the genesis record's.)
            check(
                status.is_debug() == (self.genesis_debug.get() == Some(true)),
                "the status row's debug is not the genesis record's",
            )?;
        }

        // These values will be replaced at the start of the next block.
        // Changing them here gives services running in RPC mode the
        // illusion that they're running during the production of a new
        // block.
        status.current.previous = block_id;
        status.current.blockNum = head.header.blockNum + 1;
        status.current.time = second_after(head.header.time)?;
        status.head = Some(head);

        self.db.kv_put(StatusRow::DB, &nt::status_key(), &status)?;

        // The record of recent blocks (doc/consensus/claims-build.md, 2.2):
        // the new head's id in each slot its number writes. A transaction
        // of a later block names it by its slot (`Tapos::refBlockIndex`).
        if let Some(head) = &status.head {
            let (recent, old) = psibase::recent_block_slots(head.header.blockNum);
            for slot in std::iter::once(recent).chain(old) {
                let row = nt::RecentBlockRow {
                    slot,
                    blockId: head.blockId,
                };
                self.db.kv_put(nt::RecentBlockRow::DB, &row.key(), &row)?;
            }
        }

        // The block log holds the block in its stored form, written here
        // with every part as it is: this thread does not compress. The
        // worker does, afterwards, and rows it has finished are replaced
        // here, in this block's commit (`block_compressor`).
        // A block that came in compressed parts, or that a peer's sender
        // had compressed already, has its row: it is written once, as it
        // is kept (the same bytes that are sent on).
        let stored = std::time::Instant::now();
        let kept = self
            .system_context
            .block_compressor
            .borrow()
            .as_ref()
            .and_then(|compressor| compressor.row(&block_id))
            .filter(|row| {
                psibase::stored_parts(row).is_ok_and(|parts| {
                    (parts[2].0 != psibase::PART_ABSENT) == current.proofs.is_some()
                }) && psibase::stored_header(row).is_ok_and(|header| header == current.header)
            });
        let was_kept = kept.is_some();
        // P: a block that was received and has no kept row is stored as
        // the bytes that came (the fork database made the row of them):
        // its header and parts are not packed again.
        let received = || {
            self.system_context
                .received_row
                .borrow()
                .as_ref()
                .filter(|(id, row)| {
                    *id == block_id
                        && psibase::stored_parts(row).is_ok_and(|parts| {
                            (parts[2].0 != psibase::PART_ABSENT) == current.proofs.is_some()
                        })
                        && psibase::stored_block_id(row).is_ok_and(|id| id == block_id)
                })
                .map(|(_, row)| row.clone())
        };
        let row = kept
            .or_else(received)
            .unwrap_or_else(|| std::sync::Arc::new(psibase::to_stored_with(&current, None)));
        self.db.kv_put_raw(
            DbId::BlockLog,
            &psio::to_key(&current.header.blockNum),
            &row,
        )?;
        if was_kept {
            crate::block_store_stats::written_as_kept(stored.elapsed(), row.len());
        } else {
            crate::block_store_stats::written(stored.elapsed(), row.len());
        }
        self.replace_compressed_rows(current.header.blockNum)?;
        let proof = prover.prove(&BlockSignatureInfo::new(&block_id).data, claim)?;
        self.db
            .kv_put(DbId::BlockProof, &current.header.blockNum, &proof)?;
        let block_num = current.header.blockNum;
        drop(current);

        // What onBlock answers ("in this block") waits until the block is
        // the head: `ForkDb::release_block_hold`.
        let sockets = self.system_context.sockets();
        if let Some(sockets) = &sockets {
            sockets.hold_for_block(block_num, block_id);
        }
        let called = self.call_on_block();
        if let Some(sockets) = &sockets {
            sockets.end_block_hold();
        }
        called?;

        // The trees the index threads built become the block's. Only
        // now: everything the block ran, its onBlock callbacks included,
        // read the `events` databases as the block before left them.
        if let Some(joined) = joined {
            for thread in 1..crate::index_threads::NUM_INDEX_THREADS {
                if let Some(revision) = &joined.revisions[thread] {
                    self.db.adopt_events(thread as u32, revision)?;
                }
            }
            if self.history_threaded.replace(false) {
                // (What this context wrote to `writeOnly` itself goes on
                // top of the tree thread 0 built, as before.)
                if let Some(revision) = &joined.revisions[0] {
                    self.db.adopt_root(DbId::WriteOnly, revision)?;
                }
            }
            *self.index_result.borrow_mut() = Some((joined.root, joined.waited));
        }

        // Without index threads: the block waits for its history index
        // and stores the tree the indexer built beside the state. What
        // this context wrote to that database itself goes on top of it.
        if self.indexing.replace(false) {
            let indexer = self.system_context.event_indexer.borrow().clone();
            if let Some(indexer) = indexer {
                let events: Vec<_> = self
                    .events
                    .borrow()
                    .iter()
                    .filter(|e| e.kind == crate::event_indexer::EVENT_KIND_HISTORY)
                    .map(|e| (e.service, e.event.clone()))
                    .collect();
                // (Rust only: a block without history events is not given
                // to the service at all. The service would store nothing,
                // and the tree it would return is the base's, which is
                // what this session has.)
                if !events.is_empty() {
                    if let Some(index) =
                        indexer.index_block(block_num, self.db.get_base_revision(), events)
                    {
                        self.db.adopt_root(DbId::WriteOnly, &index)?;
                    }
                }
            }
        }

        let Some(session) = self.session.borrow_mut().take() else {
            return Err(Error::msg("Session ended; can not create revision"));
        };
        let revision_started = std::time::Instant::now();
        let revision = if self.store_revision.get() {
            session.write_revision(&block_id)?
        } else {
            session.finish_revision(&block_id)?
        };
        // The block is written: its row goes to the worker (the buffer is
        // shared with it, not copied).
        if let Some(compressor) = &*self.system_context.block_compressor.borrow() {
            if compressor.rows && !was_kept && crate::block_compressor::wants_compressing(&row) {
                compressor.submit(block_num, block_id, row);
            }
        }
        crate::fork_db::BLOCK_PHASES.with(|phases| {
            // (a measurement; a received block's close, phase 4, includes it)
            let mut all = phases.get();
            all[5] += revision_started.elapsed();
            phases.set(all);
        });
        // The block is closed: the delta thread has the last of its
        // writes and is told its id. Nothing is waited for.
        if let Some(delta) = self.pending_delta.borrow_mut().take() {
            delta.close(&block_id);
        }
        Ok((revision, block_id))
    }

    /// Replaces, in the revision being written, the rows the worker has
    /// finished: each only if the row at its number here is that block's,
    /// still as it was written (`block_compressor::replace`). Never waits.
    fn replace_compressed_rows(&self, now: BlockNum) -> Result<()> {
        use crate::block_compressor::{replace, Replace};
        use crate::block_store_stats as stats;
        let compressor = self.system_context.block_compressor.borrow();
        let Some(compressor) = &*compressor else {
            return Ok(());
        };
        while let Some(done) = compressor.finished() {
            let started = std::time::Instant::now();
            let key = psio::to_key(&done.num);
            let existing = self.db.kv_get_raw(DbId::BlockLog, &key)?;
            match replace(existing.as_deref(), &done) {
                Replace::Yes => {
                    let row = done.row.as_ref().expect("a row to store");
                    self.db.kv_put_raw(DbId::BlockLog, &key, &row[..])?;
                    stats::replaced(
                        done.before,
                        row.len(),
                        now.saturating_sub(done.num),
                        started.elapsed(),
                    );
                }
                Replace::NotShrunk => stats::not_shrunk(),
                Replace::AlreadyCompressed => {}
                Replace::Missing | Replace::AnotherBlock => stats::dropped(stats::Dropped::Fork),
            }
        }
        Ok(())
    }

    /// C++ `beginIndexing` (a tester calls it itself, once the block is
    /// started): the history events of this block are indexed when the
    /// block is complete. Does nothing without an indexer
    /// (`SystemContext::event_indexer`). The fork database asks for it
    /// with `keep_ui_events`, for every block it builds or applies.
    pub fn begin_indexing(&self) {
        if self.indexing.get() || self.history_threaded.get() || self.is_read_only {
            return;
        }
        // With index threads the history index is thread 0's, fed while
        // the block is built.
        let threaded = self
            .system_context
            .index_threads
            .borrow()
            .as_ref()
            .is_some_and(|threads| threads.threaded());
        if threaded {
            if let Some(index) = self.index.borrow_mut().as_mut() {
                if self.db.defer_fold(DbId::WriteOnly).is_ok() {
                    index.history_threaded = true;
                    self.history_threaded.set(true);
                }
                return;
            }
        }
        if self.system_context.event_indexer.borrow().is_none() {
            return;
        }
        // This context's own changes to the history database stay aside
        // until the indexer's tree is there to put them on. (Not possible
        // once something was written to it: then the block is not indexed.)
        if self.db.defer_fold(DbId::WriteOnly).is_err() {
            return;
        }
        self.indexing.set(true);
    }

    /// C++ `execIndexerAction`: one call of the indexer's service, in the
    /// context made for it. Returns whether the service was given every
    /// event of the block.
    pub fn exec_indexer_action(&self, action: Action) -> Result<bool> {
        let tc = TransactionContext::new(
            &self.rc(),
            Rc::new(SignedTransaction::default()),
            DbMode::callback(),
        );
        self.indexer_finished.set(false);
        let result = tc.exec_non_trx_action(0, action);
        // Nothing is written into the instance's memory once the call is
        // over, however it ended.
        if let Some(port) = &*self.system_context.indexer_port.borrow() {
            port.release_region();
        }
        if result.is_err() {
            tc.set_failed();
        }
        result?;
        Ok(self.indexer_finished.get())
    }

    /// C++ `blockContext.session.writeRevision(blockId)`, which `psitest`'s
    /// `commitState` calls on a context that executes no block: what was
    /// written through this context's database becomes the revision of
    /// `block_id`. Nothing in a node calls this.
    pub fn write_session_revision(&self, block_id: &Checksum256) -> Result<ConstRevisionPtr> {
        let Some(session) = self.session.borrow_mut().take() else {
            return Err(Error::msg("Session ended; can not create revision"));
        };
        Ok(session.write_revision(block_id)?)
    }

    /// The id of the block a transaction names and what its keys signed
    /// (C++ `BlockContext::signedHashOf`): not its id but the hash over
    /// the id of the block it names and its id ([`psibase::signed_hash`]).
    /// The block's id is the row of the record of recent blocks at the
    /// slot `tapos.refBlockIndex`, read from the state this check runs on.
    /// No row there: the transaction names no block of this chain.
    fn named_block_of(
        &self,
        ref_block_index: u8,
        id: &Checksum256,
    ) -> Result<(Checksum256, Checksum256)> {
        let Some(row) = self.db.kv_get::<nt::RecentBlockRow, _>(
            nt::RecentBlockRow::DB,
            &nt::recent_block_key(ref_block_index),
        )?
        else {
            return Err(Error::msg(psibase::NAMES_NO_BLOCK));
        };
        Ok((row.blockId, psibase::signed_hash(&row.blockId, id)))
    }

    /// What the keys of the packed `transaction` signed
    /// ([`named_block_of`](Self::named_block_of)).
    pub fn signed_hash_of(&self, transaction: &[u8], id: &Checksum256) -> Result<Checksum256> {
        let slot = psio::pssz::try_from_pssz_trusted::<psibase::Transaction>(transaction)
            .map_err(|e| Error::msg(format!("invalid transaction: {e}")))?
            .tapos
            .refBlockIndex;
        Ok(self.named_block_of(slot, id)?.1)
    }

    /// WHAT 4.3 ASKS OF A TRANSACTION BEFORE ANY CODE OF A CLAIM IS RUN
    /// (doc/consensus/claims-build.md, 4.3), in its order: that this
    /// context is one a check is made on and the transaction decodes; B1
    /// of a transaction with no claim and no proof; of every other B0,
    /// B0a, B2 and B2a to B2d. They read the transaction and the chain's
    /// state and no proof, so EVERY node asks them of every transaction of
    /// a block it executes, a node that runs no code of a claim too
    /// ([`check_before_runs`](Self::check_before_runs)).
    ///
    /// THIS IS THE ONE PLACE THAT DECIDES THEIR ORDER AND THEIR WORDS. No
    /// door asks any of them before it enters here: not a block that is
    /// applied (`fork_db::validate_transaction_signatures`), not a
    /// producer's queue (`ForkDb::push_transaction`), not the replay
    /// tool's trial of a transaction. So a transaction that fails two of
    /// them is refused for the same one at every door.
    ///
    /// `proofs`: how many proofs the transaction came with. `None` where
    /// its block came without its proofs section, which only a node that
    /// asked for such blocks takes: it has nothing to count, so a
    /// transaction with no claim is one with no proof, and B0a is not
    /// asked.
    ///
    /// B2a to B2d are of the chain's limits for proofs: the refusals of
    /// the path that loads and runs a claim's code that READ only those
    /// limits. B2a to B2c are asked here by the functions that path asks
    /// with; B2d, which that path asks in the code the engine compiles,
    /// by the accounting that code's figure comes from. 4.3 lists every
    /// refusal of that path up to the first instruction of a claim's
    /// code ("What a node that checks can refuse before a claim's code
    /// runs"): one that reads only the transaction and the chain's rows
    /// and is not asked here or by V1 to V3 is a fault, since a node that
    /// loads no code of a claim then takes a block that a node that
    /// checks refuses.
    fn before_runs(
        &self,
        transaction: &[u8],
        id: &Checksum256,
        proofs: Option<usize>,
    ) -> Result<BeforeRuns> {
        use psibase::claim_gas;
        self.check_active()?;
        let body = read_transaction(transaction)?;
        let budget = body.tapos.claimBudget;
        let claims = body.claims.len();
        let refused = |refusal: claim_gas::Refusal| Error::caused(Cause::Gas, refusal.to_string());
        // B1, and nothing more of a transaction with no claim and no
        // proof
        if claims == 0 && proofs.is_none_or(|proofs| proofs == 0) {
            check_no_claim_budget(budget).map_err(refused)?;
            return Ok(BeforeRuns::NoClaim);
        }
        // B0
        let (named, signed) = self.named_block_of(body.tapos.refBlockIndex, id)?;
        // B0a
        check(
            proofs.is_none_or(|proofs| proofs == claims),
            "proofs and claims must have same size",
        )?;
        // The pair the transaction is held to: the one in force at the
        // block it names, whose number is the first 4 bytes of its id.
        let named = u32::from_be_bytes([named[0], named[1], named[2], named[3]]);
        let record = crate::native_functions::claim_gas_record(&self.db)?;
        let pair = claim_gas::in_force(&record, Some(named));
        // B2
        let limit = claim_gas::run_limit(pair, budget, claims).map_err(refused)?;
        // B2a: the stack setting of the limits a claim's code is run
        // under, which is what loading the first such code would ask
        // first (`ExecutionContext::new`). One row and constants of the
        // engine: asked here, so that a node that loads no code of a
        // claim asks it too.
        let limits =
            crate::native_functions::wasm_config_of(&self.db, nt::PROOF_WASM_CONFIG_TABLE)?;
        crate::execution_context::check_stack_setting(&limits.vmOptions)?;
        // B2b: room for the code a claim names under those limits, which
        // is what the run of a claim asks where it counts that code,
        // before it loads anything (`TransactionContext::count_call`).
        // The same row and a constant of the node: asked here for the
        // same reason.
        crate::transaction_context::check_room_for_claimed_code(&limits)?;
        // B2c: what the first stage of admission says of those limits,
        // which is the first thing admission asks where a claim's code is
        // loaded, before it reads a byte of the module
        // (`psizam::admission::check_configuration`). The same row and
        // constants of the engine: asked here for the same reason.
        crate::execution_context::check_limits_admit_code_by_hash(&limits.vmOptions)?;
        // B2d: the stack the entry of a claim's code costs at the least,
        // which is what the run of every claim comes to where its entry
        // is entered, whatever the code (the check is in the code the
        // engine compiles, with the cost admission's accounting gave the
        // function). The same row and that accounting: asked here for
        // the same reason.
        crate::transaction_context::check_stack_enters_claimed_code(&limits)?;
        Ok(BeforeRuns::Claims {
            signed,
            pair,
            budget,
            limit,
        })
    }

    /// THE CHECK OF A TRANSACTION BY A NODE THAT RUNS NO CODE OF A CLAIM
    /// (4.3, "A node that runs no code of a claim"): a node that takes
    /// the producers' word for the proofs of the blocks it executes
    /// (`SystemContext::trust_producers_for_transaction_proofs`). THE
    /// RULE IS BY WHAT SUCH A NODE READS: IT LOADS NO CODE OF A CLAIM AND
    /// RUNS NONE, and it asks every rule of
    /// [`verify_proofs`](Self::verify_proofs) that reads only the
    /// transaction and the chain's rows, by the same functions, so in the
    /// same order and the same words:
    ///
    /// * everything that is asked before the first run
    ///   ([`before_runs`](Self::before_runs));
    /// * then of each claim, in the order of the claims, V1 to V3 (3.2:
    ///   the claim names code, and code this chain holds), which the full
    ///   check asks where it comes to the claim, before it counts or
    ///   loads the code.
    ///
    /// A node that checks asks V1 to V3 of a claim after the runs of the
    /// claims before it, so a block one of those runs refuses is refused
    /// there in the run's words, and here, where the claim after it fails
    /// V1 to V3, in theirs: both refuse it.
    ///
    /// NOT ASKED HERE, and so the producers' word on such a node: what
    /// loading a claim's code says with nothing of it run
    /// (`ExecutionContext::new`: V4, which is the inflating of the stored
    /// bytes and their admission under the limits for proofs and by the
    /// rules of code version 0, a tail call among them; the draw of the
    /// pages the code is made with, by which a code made with more pages
    /// than its budget leaves is over it), and what a run of it says. A
    /// node that checks refuses a block for each of these, and this one
    /// executes it: the declared difference between the two. (What the
    /// path that loads and enters a code refuses by reading the limits
    /// for proofs alone is no such thing, though it is that path which
    /// asks: the stack setting, the room for the code a claim names, the
    /// first stage of admission and the stack of the entry read a row
    /// and no code, and are B2a to B2d, asked in `before_runs`. 4.3 has
    /// the whole list, each with what it reads.)
    ///
    /// It is made on a context at the state of the start of the block.
    /// `proofs` as for [`before_runs`](Self::before_runs).
    pub fn check_before_runs(&self, transaction: &[u8], proofs: Option<usize>) -> Result<()> {
        let id = psibase::sha256(transaction);
        if let BeforeRuns::NoClaim = self.before_runs(transaction, &id, proofs)? {
            return Ok(());
        }
        // (read by `before_runs` a moment ago, by the same reader)
        let body = read_transaction(transaction)?;
        for claim in &body.claims {
            crate::execution_context::check_claimed_code(&self.db, &claim.verifier)?;
        }
        Ok(())
    }

    /// THE CHECK OF ALL THE PROOFS OF ONE TRANSACTION, UNDER ITS BUDGET
    /// (doc/consensus/claims-build.md, 4.3): the one function every node
    /// path that runs a claim's code asks, for every transaction, also
    /// one with no claim. It is made on a context at the state of the
    /// start of the block. In this order, the first that fails refusing
    /// the transaction:
    ///
    /// * B1: with no claim and no proof it states the budget 0, and is
    ///   accepted here. Nothing else is asked of it: no key signed it for
    ///   a block and no run of it is held to a pair, so the block it names
    ///   is not looked up (whether it names one is the rule of the service
    ///   that runs it, and the first transactions of a chain name none);
    /// * B0: for every other, the block the transaction names is held;
    /// * B0a: it has as many proofs as claims;
    /// * B2: the gas it states, under the pair in force at the block it
    ///   names, covers one `setup` for each claim;
    /// * B2a to B2d: the chain's limits for proofs hold a stack the engine
    ///   allows, room for the code a claim names, a configuration the
    ///   first stage of admission takes, and the stack the entry of a
    ///   claim's code costs at the least (a second guard: they fail only
    ///   on a row of limits put into a state by hand, since every way a
    ///   row comes into a state a node holds asks the same; 4.3, "Where
    ///   limits are held");
    /// * B3 and B4: each claim's run uses at most what the budget leaves
    ///   after the setups, `R`, and the runs together use at most `R`.
    ///
    /// THE WORK DONE HERE FOR ONE TRANSACTION IS WITHIN THE BUDGET IT
    /// STATES (4.3, "What a check costs a node"). B3 and B4 are asked claim
    /// by claim, in the order of the claims: a claim's code is found and
    /// run (3.2), GIVEN WHAT THE RUNS BEFORE IT LEFT OF `R`, and one more,
    /// so that it is held to the unit (a run that ends with nothing left
    /// is over, whatever else it did). The first run that cannot end in
    /// what is left ends the check, and the claims after it are not run.
    /// So the runs of one check use `R + 1` units at most, however many
    /// claims the transaction has. The verdict is that of running every
    /// claim under `R` and adding up afterwards: the transaction is
    /// accepted exactly where the runs together use at most `R`. A run
    /// that is over what is left is refused as a run over the budget
    /// where it had the whole of `R`, and otherwise as the runs together
    /// being over it: whether it is over `R` by itself too is not found
    /// out.
    ///
    /// Each run is counted on the engines that count a claim's gas, and
    /// the node draws from the same gas what its calls cost, the `setup`
    /// of each code it calls and the page of each 64 KiB of memory its
    /// instances hold (4.1). The texts of B1, B2, B4 and of a run over are
    /// the library's (`claim_gas::Refusal`).
    ///
    /// `tokens`: for each claim what a pre-check of this node left, zeros
    /// for none, WHERE THE CALLER HAS THEM AT HAND (every caller of this
    /// has no pre-check and gives none: the tester's door, the replay
    /// tool, the door of a chain's first block). A door that has to ASK
    /// a pre-check of the node for them asks through
    /// [`verify_proofs_asking`](Self::verify_proofs_asking), which is this
    /// check with the tokens as a question. A token that stands for the
    /// run (3.2, 4.5) and whose run this process remembers is held to the
    /// budget by what that run used, and the code is not run again.
    /// `watchdog_limit`: a producer's own time limit for one proof
    /// (`proof-timeout-ms`), which decides no block.
    ///
    /// The traces are of the claims whose code was run, in their order;
    /// where the transaction is refused the last has the error.
    pub fn verify_proofs(
        &self,
        transaction: &[u8],
        proofs: &[Vec<u8>],
        watchdog_limit: Option<std::time::Duration>,
        error_context: Option<&BlockContext>,
        tokens: &[Checksum256],
        stated: StatedGas,
    ) -> (Vec<TransactionTrace>, Result<ProofsChecked>) {
        let at_hand = || Ok(tokens.to_vec());
        match self.verify_proofs_asking(
            transaction,
            proofs,
            watchdog_limit,
            error_context,
            at_hand,
            stated,
        ) {
            Ok(answer) => answer,
            // (cannot be: the question above has its answer)
            Err(e) => (Vec::new(), Err(e)),
        }
    }

    /// [`verify_proofs`](Self::verify_proofs) WITH THE TOKENS AS A
    /// QUESTION, for a door that asks a pre-check of this node for them: a
    /// block that is applied (`fork_db::validate_transaction_signatures`)
    /// and a producer's queue (`ForkDb::push_transaction`), which both
    /// give `call_preverify` of the block they build. A pre-check is a
    /// service of the node, and it is RUN for the transaction it is asked
    /// about.
    ///
    /// THE QUESTION IS ASKED ONCE, AFTER EVERYTHING THE CHECK ASKS BEFORE
    /// ANY RUN HAS PASSED (B0, B0a, B2 and B2a to B2d), and before the
    /// first claim is looked at. It is NOT asked of a transaction that one
    /// of those refuses, nor of one with no claim (B1). Two reasons:
    ///
    /// 1. Nothing is asked or run for a transaction that a count refuses.
    ///    No door asks anything of a transaction before the check does
    ///    (`before_runs`); a callback run before the count would be the
    ///    same fault one step along.
    /// 2. A failure of the question is THIS NODE'S OWN, not the
    ///    transaction's, and at a producer's queue a failure of the node
    ///    ends the making of blocks. A transaction that is refused anyway
    ///    must not be able to reach a path that can fail so: asked first,
    ///    the callback would be reached by junk.
    ///
    /// A FAILURE OF THE QUESTION IS THIS FUNCTION'S ERROR (the outer
    /// `Err`). The transaction was not refused: no trace is made of it,
    /// nobody is told it was (`error_context`), and the caller answers as
    /// for any failure of the node. Otherwise the answer is that of
    /// `verify_proofs`: the traces, and the transaction's verdict.
    pub fn verify_proofs_asking(
        &self,
        transaction: &[u8],
        proofs: &[Vec<u8>],
        watchdog_limit: Option<std::time::Duration>,
        error_context: Option<&BlockContext>,
        tokens: impl FnOnce() -> Result<Vec<Checksum256>>,
        stated: StatedGas,
    ) -> Result<(Vec<TransactionTrace>, Result<ProofsChecked>)> {
        self.check_proofs(
            transaction,
            proofs,
            watchdog_limit,
            error_context,
            tokens,
            None,
            stated,
        )
    }

    /// A NODE'S OWN PRE-CHECK OF A PUSHED TRANSACTION'S CLAIMS IS HELD TO
    /// THE BUDGET THE TRANSACTION STATES (doc/consensus/claims-build.md,
    /// 4.5). It is the check of [`verify_proofs`](Self::verify_proofs),
    /// by the same function, made on the head: everything that check asks
    /// before any run, then the claims in their order, each given what
    /// the runs before it left and one more, the first that fails ending
    /// it. So a transaction with more claims than the gas it states pays
    /// setups for is refused with nothing run, no claim is run after one
    /// that failed, and the runs together use `R + 1` units at most. The
    /// words of a refusal are the check's.
    ///
    /// It decides no block: what it refuses, this node does not queue or
    /// send on. It is handed no token and takes none, so every claim it
    /// comes to is run.
    ///
    /// `limit`: the node's own time limit of each claim's run, if it has
    /// one. On a thread with a time budget (`budget.rs`: a worker of the
    /// run queue) the budget counts it; elsewhere the context's watchdog.
    ///
    /// What it leaves: the traces of the claims that were run, in their
    /// order, the last with the error where the transaction was refused;
    /// the verdict; and, of a transaction it accepted, the token of each
    /// claim's run, which the node remembers with what the run used
    /// (`claim_memory`). A check of the transaction that is handed the
    /// tokens takes the runs by them.
    pub fn pre_check_proofs(
        &self,
        transaction: &[u8],
        proofs: &[Vec<u8>],
        limit: Option<std::time::Duration>,
    ) -> (Vec<TransactionTrace>, Result<ProofsChecked>, PreChecked) {
        let mut made = PreChecked::default();
        let none_at_hand = || Ok(Vec::new());
        let (traces, result) = match self.check_proofs(
            transaction,
            proofs,
            limit,
            None,
            none_at_hand,
            Some(&mut made),
            StatedGas::Held,
        ) {
            Ok(answer) => answer,
            // (cannot be: the question above has its answer)
            Err(e) => (Vec::new(), Err(e)),
        };
        if result.is_err() {
            // The tokens are of the transaction: a refused one has none.
            // (A run that accepted before the refusal stays in the node's
            // memory, as any run of a claim that accepted does; nobody
            // is handed its token.)
            made.tokens.clear();
        }
        (traces, result, made)
    }

    /// The check of [`verify_proofs`](Self::verify_proofs), for the door
    /// of a block (`pre_check` none) and for a node's own pre-check of a
    /// pushed transaction ([`pre_check_proofs`](Self::pre_check_proofs)).
    /// ONE FUNCTION, so the budget rules, their order and their words are
    /// the same at both. What differs is the node's own and decides
    /// nothing of the verdict: a pre-check counts its runs as a worker's
    /// (`claim_memory`), makes the token of each run that accepted and
    /// remembers the run under it.
    fn check_proofs(
        &self,
        transaction: &[u8],
        proofs: &[Vec<u8>],
        watchdog_limit: Option<std::time::Duration>,
        error_context: Option<&BlockContext>,
        tokens: impl FnOnce() -> Result<Vec<Checksum256>>,
        mut pre_check: Option<&mut PreChecked>,
        stated: StatedGas,
    ) -> Result<(Vec<TransactionTrace>, Result<ProofsChecked>)> {
        use psibase::claim_gas;
        let id = psibase::sha256(transaction);
        let mut traces = Vec::new();
        // Whether the failure is in the last trace already (a claim's run)
        let mut traced = false;
        // B1, or B0, B0a, B2 and B2a to B2d
        let before = self.before_runs(transaction, &id, Some(proofs.len()));
        // THE QUESTION, of a transaction with claims that all of those let
        // by and of no other. Its failure is the node's own and leaves
        // here: no trace, and nobody told.
        let tokens = match &before {
            Ok(BeforeRuns::Claims { .. }) => tokens()?,
            _ => Vec::new(),
        };
        let result = before.and_then(|before| -> Result<ProofsChecked> {
            let refused =
                |refusal: claim_gas::Refusal| Error::caused(Cause::Gas, refusal.to_string());
            let BeforeRuns::Claims {
                signed,
                pair,
                budget,
                limit,
            } = before
            else {
                // No claim and no proof: the budget it states is 0 (B1)
                return Ok(ProofsChecked {
                    id,
                    gas: 0,
                    budget: 0,
                    runs: Vec::new(),
                });
            };
            let mut checked = ProofsChecked {
                id,
                gas: claim_gas::gas(pair.limit, budget),
                budget,
                runs: Vec::with_capacity(proofs.len()),
            };
            let held = stated == StatedGas::Held;
            let draws = if held {
                crate::transaction_context::ClaimDraws::of(pair)
            } else {
                crate::transaction_context::ClaimDraws::NOTHING
            };
            // B3 and B4, claim by claim, where the runs are held: what
            // the runs so far have left of `R`
            let mut left = if held { limit } else { GAS_NOT_HELD };
            for i in 0..proofs.len() {
                let Some(act) = psibase::make_verify_of(transaction, proofs, &signed, i) else {
                    // AN ERROR THAT CANNOT HAPPEN. The library answers
                    // nothing for bytes its checked reader refuses, for a
                    // count of proofs that is not the count of claims, and
                    // for a claim the transaction has not: `before_runs`
                    // read these bytes with that reader and asked the
                    // count (B0a), and `i` is under it.
                    return Err(Error::msg("proofs and claims must have same size"));
                };
                // What a run that is over what is left is refused as: a
                // run that had the whole of `R` is over by itself (B3);
                // after runs that used some of it, the runs together are
                // over (B4).
                let over = if left == limit {
                    claim_gas::Refusal::RunOver
                } else {
                    claim_gas::Refusal::TogetherOver
                };
                let token = tokens.get(i).copied().unwrap_or_default();
                let run = match self.remembered_run(&act, &token)? {
                    Some(run) => run,
                    None => {
                        let (trace, run) = self.run_claim(
                            act,
                            left,
                            over,
                            draws,
                            watchdog_limit,
                            pre_check.as_deref_mut(),
                        );
                        traces.push(trace);
                        traced = run.is_err();
                        run?
                    }
                };
                if !held {
                    checked.runs.push(claim_gas::Run::default());
                    continue;
                }
                // (a run made here that used more was refused where it
                // was made: this is a remembered run's refusal)
                let used = match u64::try_from(run.used(pair)) {
                    Ok(used) if used <= left => used,
                    _ => return Err(refused(over)),
                };
                left -= used;
                checked.runs.push(run);
            }
            Ok(checked)
        });
        if let Err(e) = &result {
            if !traced {
                let mut trace = TransactionTrace {
                    action_traces: Vec::new(),
                    error: None,
                    cause: None,
                };
                crate::error::fail_trace(&mut trace, e);
                traces.push(trace);
            }
            if let (Some(error_context), Some(trace)) = (error_context, traces.last()) {
                let _ = error_context.call_on_transaction(&id, trace);
            }
        }
        Ok((traces, result))
    }

    /// THE RUN A TOKEN STANDS FOR, where it stands for one on THIS state
    /// and this process remembers the run (claims-build.md, 3.2 and 4.5).
    /// `None`: the claim is to be RUN. Nothing is accepted or refused here
    /// by what the process remembers: the memory says which run the token
    /// may stand for and which codes that run called, and every hash the
    /// token is then held to is read from this state.
    ///
    /// V1 and V3 are made whatever the token is, with the claim's texts
    /// (the hash is taken out of the action by the library's one
    /// function; an action that is none stands for no run, and the run's
    /// root refuses it in its own words). Then, in this order:
    ///
    /// 1. The process remembers no run under the token (it was started
    ///    again, the memory started over, the pre-check did not accept,
    ///    the token is another node's or nobody's): `None`.
    /// 2. The remembered run made a call: each code it called is looked
    ///    for on this state by the lookup a run makes for a code it enters
    ///    (a copy of that code is held: `claim_memory::held_copy`). One
    ///    that is not held here: `None`.
    /// 3. What the token must equal is made from this state: the hash the
    ///    claim names, held here, and this state's limits for proofs; and
    ///    for a run that made a call this state's limit of calls open one
    ///    inside another and the hashes step 2 asked for. Not the token
    ///    that was handed: `None`.
    /// 4. The run, which is then priced as a run made here is, under the
    ///    pair the transaction is held to (`verify_proofs_asking`).
    ///
    /// THE LOOKUP OF STEP 2 IS WHAT THE VERDICT HANGS ON. It may not be
    /// left out, nor answered by the hash the memory holds: of a called
    /// code whose last copy is gone the memory still has the hash, and
    /// the token made from the remembered hash is the token handed, so
    /// the run would be taken and a claim accepted that a node which
    /// runs it refuses.
    fn remembered_run(
        &self,
        act: &Action,
        token: &Checksum256,
    ) -> Result<Option<psibase::claim_gas::Run>> {
        if *token == [0u8; 32] {
            return Ok(None);
        }
        let Ok((named, _arguments)) = psibase::code_named(act) else {
            return Ok(None);
        };
        crate::execution_context::check_claimed_code(&self.db, &named)?;
        let Some((code, limits)) = self.claim_code_and_limits(&named)? else {
            return Ok(None);
        };
        let held = |hash: &Checksum256| crate::claim_memory::held_copy(&self.db, hash);
        let Some(remembered) = crate::claim_memory::recall(token, held)? else {
            return Ok(None);
        };
        let context = match &remembered.called {
            // A run that made no call: the bytes its token has always
            // been made over
            None => no_call_context(&code, &limits, false),
            Some(called) => {
                let depth_limit = self
                    .db
                    .kv_get_or_default::<ConfigRow, _>(ConfigRow::DB, &nt::config_key())?
                    .call_depth_limit();
                crate::claim_memory::calling_context(&code, &limits, depth_limit, called)
            }
        };
        let expected = run_token(true, RunMode::VERIFY, act, context);
        if expected != *token {
            return Ok(None);
        }
        // The run is not made again: this node made it, with these
        // arguments, on this code under these limits, and where it made
        // a call under this limit of open calls and through these codes.
        crate::claim_memory::count_taken();
        Ok(Some(remembered.run))
    }

    /// One claim's code run under the budget: given `left`, what the runs
    /// before it left of the budget, and one more, in a context of its
    /// own in the mode of a transaction's claim. Its trace, and what the run left or the
    /// claim's refusal: `over` where it could not end in `left`.
    ///
    /// `pre_check`: the run is one of a node's own pre-check
    /// ([`pre_check_proofs`](Self::pre_check_proofs)), which is told of
    /// the run and, where it accepted, given its token.
    fn run_claim(
        &self,
        act: Action,
        left: u64,
        over: psibase::claim_gas::Refusal,
        draws: crate::transaction_context::ClaimDraws,
        watchdog_limit: Option<std::time::Duration>,
        pre_check: Option<&mut PreChecked>,
    ) -> (TransactionTrace, Result<psibase::claim_gas::Run>) {
        let t = TransactionContext::new(
            &self.rc(),
            Rc::new(SignedTransaction::default()),
            DbMode::verify(),
        );
        if let Some(limit) = watchdog_limit {
            t.set_watchdog(limit);
        }
        // A pre-check may be on a thread with a time budget, which is
        // then what counts the limit the context was given a line above
        // (`TransactionContext::set_watchdog`); it is begun for this run
        // and ended with it. (A token is made over the action that was
        // run, which the run takes.)
        let budget = match &pre_check {
            Some(_) => self.system_context.thread_budget.borrow().clone(),
            None => None,
        };
        let kept = pre_check.is_some().then(|| act.clone());
        if let Some(budget) = &budget {
            budget.begin(watchdog_limit);
        }
        // (`left` itself where one more does not fit 64 bits)
        let given = left.saturating_add(1);
        t.count_claim(given, draws);
        let mut result = t.exec_non_trx_action(0, act);
        if let Some(budget) = &budget {
            // The flag is down for whatever this thread runs next. (The
            // failure, if the run was cut off, is `Error::Timeout`
            // already.)
            budget.end();
        }
        CLAIM_WORK.with(|work| {
            let so_far = work.get();
            work.set(ClaimWork {
                runs: so_far.runs + 1,
                units: so_far.units + (given - t.fuel.get().unwrap_or(0)),
            });
        });
        match &pre_check {
            Some(_) => crate::claim_memory::count_on_worker(),
            None => crate::claim_memory::count_at_block(),
        }
        if result.is_ok() && !t.subjective_data.borrow().is_empty() {
            result = Err(Error::msg("proof called a subjective service"));
        }
        // OVER (4.4, `claim_run`), whatever else the run did. A node's
        // own time limit is told apart: it declines the transaction and
        // says nothing of the budget.
        let run = t.claim_run();
        if run.is_none() && !matches!(result, Err(Error::Timeout)) {
            result = Err(Error::caused(Cause::Gas, over.to_string()));
        }
        let mut result = result.map(|()| run.expect("a run that is not over"));
        if let (Some(made), Some(act)) = (pre_check, kept) {
            made.runs += 1;
            made.time += t.get_billable_time();
            if let Some(run) = result.as_ref().ok().copied() {
                match self.remember_claim_run_of(&t, &act, run) {
                    Ok(token) => made.tokens.push(token),
                    Err(e) => result = Err(e),
                }
            }
        }
        if result.is_err() {
            t.set_failed();
        }
        let mut trace = t.take_trace();
        if let Err(e) = &result {
            crate::error::fail_trace(&mut trace, e);
        }
        (trace, result)
    }

    /// THE TOKEN OF A PRE-CHECK'S RUN THAT ACCEPTED, REMEMBERED WITH WHAT
    /// THE RUN USED (4.5; `claim_memory`). `t`: the context the run was
    /// made in; `act`: the action that was run. The token is made over
    /// the action and, of this state, the claim's code and the limits for
    /// proofs; of a run that made a call, over the limit of open calls it
    /// was held to and each code it called too
    /// ([`claim_calling_context`](Self::claim_calling_context)).
    ///
    /// WHETHER THE RUN MADE A CALL is asked of the run, and not of how
    /// many codes it called: code that calls its own hash enters no other
    /// code and draws the `setup` of none, and its outcome hangs on the
    /// limit of open calls all the same (3.2).
    pub(crate) fn remember_claim_run_of(
        &self,
        t: &TransactionContext,
        act: &Action,
        run: psibase::claim_gas::Run,
    ) -> Result<Checksum256> {
        // (the hash is taken out of the action by the library's one
        // function; the run found its code by it)
        let (named, _arguments) = psibase::code_named(act).map_err(Error::msg)?;
        let called = t
            .verify_made_call
            .get()
            .then(|| t.claim_called_codes.take());
        let context = match &called {
            Some(called) => {
                self.claim_calling_context(&named, t.config.borrow().call_depth_limit(), called)?
            }
            None => self.claim_run_context(&named, false)?,
        };
        // (the chain held the code a moment ago: the run entered it)
        let token = run_token(
            true,
            RunMode::VERIFY,
            act,
            context.unwrap_or([0u8; 32].into()),
        );
        crate::claim_memory::remember_run(&token, run, called.as_deref());
        Ok(token)
    }

    /// What is known of the proofs of the transaction this context runs
    /// next, which states `budget` and has `claims` claims.
    ///
    /// `checked` is WHAT THE CHECK OF ITS PROOFS LEFT
    /// ([`verify_proofs`](Self::verify_proofs), on a context at the state
    /// of the start of this block), where the caller of the run made that
    /// check: the transaction's when it runs, for the put that changes
    /// the claim gas pair (4.2, G6). A transaction that comes with none
    /// runs as one whose proofs were not checked, and changes no pair.
    ///
    /// IT COMES WITH THE CALL THAT RUNS THE TRANSACTION AND IS KEPT
    /// NOWHERE. A transaction's id is the hash of its body, and the same
    /// body can come with other proofs: what a check left, kept under the
    /// id, would be taken by whichever transaction of that id ran next.
    fn proofs_of(
        &self,
        checked: Option<ProofsChecked>,
        budget: u16,
        claims: usize,
    ) -> crate::transaction_context::ProofsOf {
        use crate::transaction_context::ProofsOf;
        if let Some(checked) = checked {
            return ProofsOf::Checked(Rc::new(checked));
        }
        if self.received.get() && !self.system_context.verifies_transaction_proofs() {
            // A node that takes the producers' word for the proofs of the
            // blocks it executes: it made no run, and knows of the
            // transaction what needs none
            return ProofsOf::NotRun { budget, claims };
        }
        ProofsOf::Unchecked
    }

    /// A producer adds a transaction to the block it is building.
    pub fn push_transaction(
        &self,
        trx: SignedTransaction,
        enable_undo: bool,
        commit: bool,
    ) -> (TransactionTrace, Result<()>) {
        let (trace, result, _) = self.push_shared(Rc::new(trx), None, enable_undo, commit);
        (trace, result)
    }

    /// [`Self::push_transaction`] with what the check of the
    /// transaction's proofs left (`proofs_of`).
    pub fn push_transaction_checked(
        &self,
        trx: SignedTransaction,
        checked: ProofsChecked,
        enable_undo: bool,
        commit: bool,
    ) -> (TransactionTrace, Result<()>) {
        let (trace, result, _) = self.push_shared(Rc::new(trx), Some(checked), enable_undo, commit);
        (trace, result)
    }

    /// [`Self::push_transaction`] for a transaction the caller shares with
    /// the verification of its proofs, with what that check left where it
    /// was made (`proofs_of`). Nothing of the transaction is copied: it
    /// is executed where it is and, applied, taken apart into the block's
    /// sections. If it did not join the block it comes back.
    pub fn push_shared(
        &self,
        trx: Rc<SignedTransaction>,
        checked: Option<ProofsChecked>,
        enable_undo: bool,
        commit: bool,
    ) -> (TransactionTrace, Result<()>, Option<Rc<SignedTransaction>>) {
        if trx.subjectiveData.is_some() {
            return (
                TransactionTrace {
                    action_traces: Vec::new(),
                    error: None,
                    cause: None,
                },
                Err(Error::msg(
                    "Subjective data should be set by the block producer",
                )),
                Some(trx),
            );
        }
        let (id, trace, result) = self.exec_with_id(&trx, checked, enable_undo, commit);
        match result {
            Ok(subjective_data) => {
                // The execution has let go of it; a caller that kept a
                // share pays for a copy.
                let mut trx = Rc::try_unwrap(trx).unwrap_or_else(|shared| (*shared).clone());
                trx.subjectiveData = Some(subjective_data);
                self.transaction_bytes
                    .set(self.transaction_bytes.get() + Self::block_bytes(&trx));
                self.append(trx, &id);
                (trace, Ok(()), None)
            }
            Err(e) => (trace, Err(e), Some(trx)),
        }
    }

    /// The one place a transaction joins the block: its three parts are
    /// moved to the ends of the three sections and fed to the tree of
    /// the block's transactions and the hash of its proofs. Called when
    /// the transaction has been applied, so what failed, was deferred or
    /// was undone is in neither. `id` is the transaction's, which its
    /// execution computed ([`Self::exec_with_id`]): the transaction is
    /// not hashed again for its leaf.
    fn append(&self, trx: SignedTransaction, id: &Checksum256) {
        let mut current = self.current.borrow_mut();
        if self.checked_trx_hash.get().is_none() {
            let mut hashes = self.hashes.borrow_mut();
            let hashes = hashes
                .as_mut()
                .expect("a transaction was applied, so the block was started");
            hashes.push_transaction_id(id, trx.subjectiveData.as_deref().unwrap_or_default());
            if current.proofs.is_some() {
                hashes.push_proofs(&trx.proofs);
            }
        }
        current.push(trx);
    }

    /// For a received block (`start_block`) whose sections the caller has
    /// held to the header's `trxHash` already, with `proofHash` and the
    /// proofs section (`psibase::body_matches_header`): executing it
    /// hashes nothing of the body a second time. Every transaction of the
    /// sections is executed or the block fails, so the body in the block
    /// that is written is the body that was checked.
    pub fn body_was_checked(&self, trx_hash: Checksum256) {
        debug_assert!(self.received.get());
        self.checked_trx_hash.set(Some(trx_hash));
    }

    /// What a transaction counts for against maxBlockSize: its packed size
    /// plus its proofs.
    pub fn block_bytes(trx: &SignedTransaction) -> u64 {
        let mut result = trx.transaction.len() as u64;
        for proof in &trx.proofs {
            result += proof.len() as u64;
        }
        result
    }

    /// The rule a received block must satisfy.
    pub fn check_block_size(&self) -> Result<()> {
        check(
            self.is_genesis_block.get()
                || self.current.borrow().transactions.len() <= 1
                || self.transaction_bytes.get() <= u64::from(self.max_block_size.get()),
            "block exceeds maxBlockSize",
        )
    }

    pub fn fits(&self, trx: &SignedTransaction) -> bool {
        self.current.borrow().transactions.is_empty()
            || self.transaction_bytes.get() + Self::block_bytes(trx)
                <= u64::from(self.max_block_size.get())
    }

    pub fn fits_alone(&self, trx: &SignedTransaction) -> bool {
        self.start_bytes.get() + Self::block_bytes(trx) <= u64::from(self.max_block_size.get())
    }

    /// A transaction that comes with its subjective data is run as it
    /// was recorded. `checked`: what the check of its proofs left, where
    /// the caller made it (`proofs_of`).
    pub fn replay_transaction(
        &self,
        trx: SignedTransaction,
        checked: Option<ProofsChecked>,
    ) -> (TransactionTrace, Result<()>) {
        debug_assert!(!self.is_producing.get());
        if trx.subjectiveData.is_none() {
            return (
                TransactionTrace {
                    action_traces: Vec::new(),
                    error: None,
                    cause: None,
                },
                Err(Error::msg("Missing subjective data")),
            );
        }
        let shared = Rc::new(trx);
        let (id, trace, result) = self.exec_with_id(&shared, checked, false, true);
        if result.is_ok() {
            self.append(
                Rc::try_unwrap(shared).unwrap_or_else(|shared| (*shared).clone()),
                &id,
            );
        }
        (trace, result.map(|_| ()))
    }

    /// Executes the transactions of a received block (`start_block`). The
    /// sections are taken apart, each transaction is executed where it is,
    /// and applied it goes back into the sections and, by its id, into
    /// the tree: the bytes of the body are read once, by SHA-256, and
    /// copied nowhere.
    ///
    /// `checked` is what the check of the proofs of each of the block's
    /// transactions left, in the block's order, where the caller made
    /// those checks (`fork_db::validate_transaction_signatures`): each is
    /// handed to the run of the transaction at its place (`proofs_of`).
    // TODO (C++): call callStartBlock() here? caller's responsibility?
    // TODO (C++): caller needs to verify proofs
    pub fn exec_all_in_block(&self, checked: Option<Vec<ProofsChecked>>) -> Result<()> {
        let transactions: Vec<SignedTransaction> =
            self.current.borrow_mut().take_transactions().collect();
        if let Some(checked) = &checked {
            check(
                checked.len() == transactions.len(),
                "the checks of a block's proofs are not one for each of its transactions",
            )?;
        }
        let mut checked = checked.map(Vec::into_iter);
        for trx in transactions {
            let shared = Rc::new(trx);
            let of_this = checked.as_mut().and_then(|checks| checks.next());
            let (id, trace, result) = self.exec_with_id(&shared, of_this, false, true);
            self.transaction_traces.borrow_mut().push(trace);
            result?;
            self.append(
                Rc::try_unwrap(shared).unwrap_or_else(|shared| (*shared).clone()),
                &id,
            );
        }
        Ok(())
    }

    /// Executes one transaction of the block. On success the result is the
    /// subjective data it recorded (a producer) and, with `commit`, its
    /// changes are part of the block. The trace comes back either way.
    /// `checked`: what the check of its proofs left, where the caller
    /// made it (`proofs_of`).
    pub fn exec(
        &self,
        trx: &Rc<SignedTransaction>,
        checked: Option<ProofsChecked>,
        enable_undo: bool,
        commit: bool,
    ) -> (TransactionTrace, Result<Vec<Vec<u8>>>) {
        let (_, trace, result) = self.exec_with_id(trx, checked, enable_undo, commit);
        (trace, result)
    }

    /// [`Self::exec`], and the transaction's id with it: the SHA-256 of
    /// its packed bytes, computed once here for the services that are
    /// told of the transaction and for its leaf in the block's tree.
    fn exec_with_id(
        &self,
        trx: &Rc<SignedTransaction>,
        mut checked: Option<ProofsChecked>,
        enable_undo: bool,
        commit: bool,
    ) -> (Checksum256, TransactionTrace, Result<Vec<Vec<u8>>>) {
        let id = psibase::sha256(trx.transaction.bytes());
        let mut trace = TransactionTrace {
            action_traces: Vec::new(),
            error: None,
            cause: None,
        };
        let mut reached_commit = false;
        // (Rust only) What the block's buffer of events held before this
        // transaction: the buffer is cut back to it unless the transaction
        // is committed.
        let events_before = self.events.borrow().len();
        let index_before = self.index_event_count.get();
        let index_mark = self.index.borrow().as_ref().map(|index| index.mark());
        self.index_tx_start.set(index_before);
        self.index_gas_stated.set(0);
        let sequence_before = self.sequence_count.get();
        let cannot_fail_before = self.cannot_fail_count.get();
        self.cannot_fail_tx_start.set(cannot_fail_before);
        let result = (|| -> Result<Vec<Vec<u8>>> {
            self.check_active()?;
            *self.deferral.borrow_mut() = None;
            check(enable_undo || commit, "neither enableUndo or commit is set")?;

            // TODO (C++): verify the PSSZ encoding, allow new fields.
            // (The C++ reads the flags through an unchecked view.)
            let (tapos_flags, budget, claims) = {
                let body = psio::pssz::try_from_pssz_trusted::<psibase::Transaction>(
                    trx.transaction.bytes(),
                )
                .map_err(|e| Error::msg(format!("invalid transaction: {e}")))?;
                (body.tapos.flags, body.tapos.claimBudget, body.claims.len())
            };
            check(
                !commit || (tapos_flags & Tapos::DO_NOT_BROADCAST_FLAG) == 0,
                "cannot commit a do_not_broadcast transaction",
            )?;

            // if !enableUndo then BlockContext becomes unusable if
            // transaction fails.
            self.active.set(enable_undo);

            let session = if enable_undo {
                Some(self.db.start_write(self.writer()?)?)
            } else {
                None
            };

            let result = {
                let t = TransactionContext::new(&self.rc(), trx.clone(), DbMode::transaction());
                *t.proofs.borrow_mut() = self.proofs_of(checked.take(), budget, claims);
                let outcome = (|| -> Result<Vec<Vec<u8>>> {
                    t.exec_transaction()?;
                    // It ran to the end although it was deferred:
                    // discarded like one that stopped there.
                    if let Some(why) = self.deferral.borrow().clone() {
                        return Err(Error::Deferred(why));
                    }
                    if !self.is_producing.get() {
                        let recorded = trx.subjectiveData.as_ref().map_or(0, |s| s.len());
                        check(
                            t.next_subjective_read.get() == recorded,
                            "transaction has unread subjective data",
                        )?;
                    }
                    Ok(std::mem::take(&mut *t.subjective_data.borrow_mut()))
                })();
                if outcome.is_err() {
                    t.set_failed();
                }
                trace = t.take_trace();
                outcome?
            };

            if !commit {
                // Rust only: an execution that is not committed leaves no
                // event in the block's buffer, whether or not it succeeded
                // (a failed one took its own back already). Nothing that
                // reads the buffer (the hub, the indexer, a tool) is given
                // an event of a transaction that is not in the block. The
                // counters are as they were: they are what the C++ has.
                self.events.borrow_mut().truncate(events_before);
            }
            if commit {
                if let Some(session) = session {
                    session.commit()?;
                }
                reached_commit = true;
                // Its index requests and history events are the index
                // threads' from here: one store per log that grew.
                if let Some(index) = self.index.borrow_mut().as_mut() {
                    index.publish()?;
                }
                // The transaction is applied: its events are known. THE
                // one call of the event stream on this thread: a push onto
                // a channel (`ui_event_stream.rs`).
                self.publish_transaction_events(&id);
                self.call_on_transaction(&id, &trace)?;
                self.active.set(true);
            }
            Ok(result)
        })();
        if !reached_commit {
            // Not in the block: its index requests are forgotten and
            // their numbers are the next transaction's.
            self.index_event_count.set(index_before);
            // (and the numbers `getSequence` gave it: a node that applies
            // the block never runs it)
            self.sequence_count.set(sequence_before);
            self.cannot_fail_count.set(cannot_fail_before);
            if let (Some(index), Some(mark)) = (self.index.borrow_mut().as_mut(), &index_mark) {
                index.rollback(mark);
            }
        }
        if result.is_err() {
            if let Some(why) = self.deferral.borrow_mut().take() {
                // Not a result of the transaction: no error in the trace,
                // no report. Only asked for with enable_undo, so the block
                // goes on. (The producer logs it: `ForkDb::push_transaction`.)
                return (id, trace, Err(Error::Deferred(why)));
            }
        }
        if let Err(e) = &result {
            // (A failure of the success notification itself is the C++
            // exception leaving `exec` too: the trace gets the error and the
            // rejection is notified.)
            let _ = reached_commit;
            crate::error::fail_trace(&mut trace, &e);
            // Node-local: for the log's activity line
            // (gofractally/psibase#2401), where the C++ counts it.
            crate::health::counters::node().transaction_failed();
            let _ = self.call_on_transaction(&id, &trace);
        }
        (id, trace, result)
    }

    /// One event of the transaction that began at `transaction_start`.
    /// Fails if the block cannot take it.
    pub fn emit_event(
        &self,
        service: AccountNumber,
        kind: u32,
        event: &[u8],
        transaction_start: &EventMark,
    ) -> Result<()> {
        let k = kind as usize;
        let mut count = self.event_count.get();
        // The limit is checked the same way everywhere. Nothing else here
        // may depend on whether this node keeps the events.
        if count[k] >= self.max_events.get()[k] {
            // A producer that took the transaction from its queue offers it
            // again in a later block, unless the transaction is over the
            // limit by itself: then no block has room for it.
            if self.defer_uncompiled_code.get()
                && count[k] - transaction_start[k] < self.max_events.get()[k]
            {
                let why = "the block has no room for the transaction's events";
                *self.deferral.borrow_mut() = Some(why.into());
                return Err(Error::Deferred(why.into()));
            }
            return Err(Error::caused(
                Cause::Limit,
                "transaction exceeds the events a block may emit",
            ));
        }
        count[k] += 1;
        self.event_count.set(count);
        // To index thread 0, if the history index is built there.
        if kind == crate::event_indexer::EVENT_KIND_HISTORY && self.history_threaded.get() {
            if let Some(index) = self.index.borrow_mut().as_mut() {
                index.emit_history(service, event);
            }
        }
        // One copy, into the block's buffer, if a reader wants it: a tool
        // that prints events, the history indexer, the node's hub.
        if self.system_context.keep_events
            || self.indexing.get()
            || (self.keep_ui_events.get() && self.system_context.ui_events.borrow().is_some())
        {
            self.events.borrow_mut().push(EmittedEvent {
                service,
                kind,
                event: event.to_vec(),
            });
        }
        Ok(())
    }

    /// How many of the block's index requests index thread `thread` has
    /// finished so far, by the number after its last one (0: none; `None`:
    /// the node has no index threads). The thread works while the block is
    /// built; nothing waits for it before the join.
    pub fn index_progress(&self, thread: usize) -> Option<u32> {
        self.index
            .borrow()
            .as_ref()
            .map(|index| index.progress(thread))
    }

    /// When the block being produced must be closed: from now on a
    /// transaction from the queue is put off if an index thread cannot be
    /// expected to finish its requests in time (`BlockIndex::emit`).
    pub fn set_index_deadline(&self, deadline: std::time::Instant) {
        if let Some(index) = self.index.borrow_mut().as_mut() {
            index.deadline = Some(deadline);
        }
    }

    /// The time allowed for what index thread `thread` was given in this
    /// block and has not finished (`BlockIndex::backlog_ns`).
    pub fn index_backlog_ns(&self, thread: usize) -> Option<u64> {
        self.index
            .borrow_mut()
            .as_mut()
            .map(|index| index.backlog_ns(thread))
    }

    /// The trial run of the index requests made since
    /// [`BlockContext::trial_index`] was set, by this thread's
    /// `IndexThreads` (`IndexThreads::trial`). Nothing where this context
    /// has none, or none were made.
    pub fn run_trial_index(&self) -> Result<Vec<crate::index_threads::Sample>> {
        let requests = self.trial_index.borrow_mut().take().unwrap_or_default();
        let threads = self.system_context.index_threads.borrow().clone();
        let (Some(threads), false) = (threads, requests.is_empty()) else {
            return Ok(Vec::new());
        };
        let current = self.current.borrow();
        threads.trial(
            self.db.get_base_revision(),
            current.header.blockNum,
            current.header.time,
            &requests,
        )
    }

    /// For a test of a node that follows: this block is built as by a
    /// producer that holds itself to other limits than the chain's.
    #[doc(hidden)]
    pub fn max_cannot_fail_for_test(&self, per_block: u32, per_transaction: u32) {
        self.max_cannot_fail.set([per_block, per_transaction]);
    }

    /// For the test of `tests/data/index-refusal-vectors.txt`: the block
    /// is taken to hold `events` index requests, `events_by_transaction`
    /// of them made by the transaction being executed, and of those
    /// `cannot_fail` and `cannot_fail_by_transaction` to the thread of the
    /// services that cannot fail.
    #[doc(hidden)]
    pub fn index_counts_for_test(
        &self,
        events: u32,
        events_by_transaction: u32,
        cannot_fail: u32,
        cannot_fail_by_transaction: u32,
    ) {
        self.index_event_count.set(events);
        self.index_tx_start.set(events - events_by_transaction);
        self.cannot_fail_count.set(cannot_fail);
        self.cannot_fail_tx_start
            .set(cannot_fail - cannot_fail_by_transaction);
    }

    /// An index request of the transaction being executed (`indexEvent`):
    /// numbers it and logs it for its index thread. Returns the event's
    /// number in the block. Fails if the block cannot take it.
    #[allow(clippy::too_many_arguments)]
    pub fn emit_index_event(
        &self,
        emitter: AccountNumber,
        gas: u64,
        thread: u32,
        service: AccountNumber,
        key: &[u8],
        value: Option<&[u8]>,
    ) -> Result<u32> {
        let count = self.index_event_count.get();
        if count >= crate::index_threads::MAX_BLOCK_INDEX_EVENTS {
            // As for the other events: a producer offers the transaction
            // again in a later block unless it is over the limit alone.
            if self.defer_uncompiled_code.get()
                && count - self.index_tx_start.get() < crate::index_threads::MAX_BLOCK_INDEX_EVENTS
            {
                let why = "the block has no room for the transaction's index requests";
                *self.deferral.borrow_mut() = Some(why.into());
                return Err(Error::Deferred(why.into()));
            }
            return Err(Error::caused(
                Cause::Limit,
                "transaction exceeds the index requests a block may hold",
            ));
        }
        // One thread is for the services that cannot fail, and they are
        // indexed nowhere else. What a service is, is what it was when
        // the block began: the state its index thread reads its code
        // from. So a flag set or taken away in a block holds from the
        // next block on, like the code itself.
        let known = self.cannot_fail_services.borrow().get(&service).copied();
        let trusted = match known {
            Some(trusted) => trusted,
            None => {
                let parent = Database::new(
                    self.system_context.shared_database.clone(),
                    self.db.get_base_revision(),
                );
                let trusted = {
                    let _session = parent.start_read()?;
                    parent
                        .kv_get::<CodeRow, _>(CodeRow::DB, &nt::code_key(service))?
                        .is_some_and(|row| row.flags & CodeRow::INDEX_CANNOT_FAIL != 0)
                };
                self.cannot_fail_services
                    .borrow_mut()
                    .insert(service, trusted);
                trusted
            }
        };
        if thread == psibase::IndexConfigRow::CANNOT_FAIL_INDEX_THREAD {
            check(
                trusted,
                "only an index service that cannot fail is indexed on the thread of the services that cannot fail",
            )?;
            let [per_block, per_transaction] = self.max_cannot_fail.get();
            let made = self.cannot_fail_count.get();
            let by_transaction = made - self.cannot_fail_tx_start.get();
            if by_transaction >= per_transaction {
                return Err(Error::caused(Cause::Limit, format!(
                    "transaction exceeds maxCannotFailEventsPerTransaction ({per_transaction}): the index requests a transaction may make to the services that cannot fail"
                )));
            }
            if made >= per_block {
                // As above: a producer offers it again in a later block,
                // unless it is over the limit alone.
                if self.defer_uncompiled_code.get() && by_transaction < per_block {
                    let why = "the block has no room for the transaction's index requests to the services that cannot fail";
                    *self.deferral.borrow_mut() = Some(why.into());
                    return Err(Error::Deferred(why.into()));
                }
                return Err(Error::caused(Cause::Limit, format!(
                    "block exceeds maxCannotFailEventsPerBlock ({per_block}): the index requests a block may make to the services that cannot fail"
                )));
            }
            self.cannot_fail_count.set(made + 1);
        } else {
            check(
                !trusted,
                "an index service that cannot fail is indexed on the thread of the services that cannot fail only",
            )?;
        }
        let request = || crate::index_threads::IndexRequest {
            event_num: count,
            trx_num: self.transactions_applied.get(),
            emitter,
            service,
            gas,
            key: key.to_vec(),
            value: value.map(<[u8]>::to_vec),
        };
        if let Some(index) = self.index.borrow_mut().as_mut() {
            if let Err(e) = index.emit(thread as usize, request(), self.defer_uncompiled_code.get())
            {
                if let Error::Deferred(why) = &e {
                    *self.deferral.borrow_mut() = Some(why.clone());
                }
                return Err(e);
            }
        } else if let Some(trial) = self.trial_index.borrow_mut().as_mut() {
            trial.push((thread as usize, request()));
        }
        self.index_event_count.set(count + 1);
        // (thread 1 states none: `gas` is 0 there)
        self.index_gas_stated
            .set(self.index_gas_stated.get().saturating_add(gas));
        Ok(count)
    }

    /// Hands the events emitted since the last transaction that was handed
    /// over to the node's hub (Rust only; gap 11). Does nothing for a
    /// block that is not streamed: a trial run, a verification, a block of
    /// a catch-up run, a tool's block.
    ///
    /// (A trial run's events are not delivered at all. The hook for them
    /// would be here, for an `exec` without `commit`.)
    fn publish_transaction_events(&self, id: &Checksum256) {
        let index = self.transactions_applied.get();
        self.transactions_applied.set(index + 1);
        if !self.stream_ui_events.get() {
            return;
        }
        let events = self.events.borrow();
        let from = self.events_streamed.get();
        if events.len() <= from {
            return;
        }
        let hub = self.system_context.ui_events.borrow();
        let Some(hub) = hub.as_ref() else {
            return;
        };
        let (block_num, block_time) = {
            let current = self.current.borrow();
            (current.header.blockNum, current.header.time.ticks())
        };
        // With nobody subscribed this is one check and nothing more (no
        // copy, no allocation); the events stay for the next call.
        if !hub.publish_transaction(block_num, block_time, index, *id, &events[from..]) {
            return;
        }
        self.events_streamed.set(events.len());
        let mut stream = self.ui_stream.borrow_mut();
        if stream.is_none() {
            *stream = Some(crate::ui_event_stream::StreamedBlock::new(
                hub.clone(),
                block_num,
            ));
        }
    }

    /// What says that this block's events were sent in part, if they were:
    /// taken by whoever hands the block over as the head, and told then
    /// (`StreamedBlock::published`). Left here, it says "abandoned" when
    /// the context goes.
    pub fn take_ui_stream(&self) -> Option<crate::ui_event_stream::StreamedBlock> {
        self.ui_stream.borrow_mut().take()
    }

    /// Forgets what was emitted since the mark: the transaction failed.
    pub fn rollback_events(&self, mark: &EventMark, kept: usize) {
        self.events.borrow_mut().truncate(kept);
        self.event_count.set(*mark);
    }

    pub fn get_head_block_time(&self) -> Result<BlockTime> {
        Ok(match self.status()?.and_then(|s| s.head) {
            Some(head) => head.header.time,
            None => BlockTime::default(),
        })
    }
}

/// The verify services of the state against those of `consensus`, with
/// nothing known of what changed: whether they differ.
fn auth_services_differ(
    db: &Database,
    consensus: &Consensus,
    modified_auth_accounts: &BTreeSet<AccountNumber>,
    removed_code: &BTreeSet<CodeByHashKeyType>,
) -> Result<bool> {
    let mut status = StatusRow {
        consensus: JointConsensus {
            current: consensus.clone(),
            next: None,
        },
        ..default_status()
    };
    let mut block = Block::default();
    update_auth_services(
        db,
        &mut status,
        &mut block,
        modified_auth_accounts,
        removed_code,
    )?;
    Ok(status.consensus.next.is_some())
}

/// C++ `updateAuthServices`: computes the list of verify services from the
/// previous list and the accounts this block touched; may start joint
/// consensus if the set of services, or the wasm configuration of proofs,
/// changed. `modified_auth_accounts` and `removed_code` are supersets; the
/// algorithm gives the same result either way and is ported as written.
fn update_auth_services(
    db: &Database,
    status: &mut StatusRow,
    current: &mut Block,
    modified_auth_accounts: &BTreeSet<AccountNumber>,
    removed_code: &BTreeSet<CodeByHashKeyType>,
) -> Result<()> {
    let current_auth_services: Vec<BlockHeaderAuthAccount> = match &status.consensus.next {
        Some(next) => next.consensus.services.clone(),
        None => status.consensus.current.services.clone(),
    };

    let mut modified_auth_services: Vec<BlockHeaderAuthAccount> = Vec::new();
    let mut auth_code: Vec<BlockHeaderCode> = Vec::new();
    // Tracking of CodeByHashRows
    let orig_code_keys = nt::get_code_keys(&current_auth_services);
    let mut visited_code_keys: BTreeMap<CodeByHashKeyType, bool> = BTreeMap::new();
    let mut has_code = |account: &BlockHeaderAuthAccount, mut existing: bool| -> Result<bool> {
        let key = nt::code_by_hash_key(&account.codeHash, account.vmType, account.vmVersion);
        if let Some(known) = visited_code_keys.get(&key) {
            return Ok(*known);
        }
        let mut found = false;
        existing = existing || orig_code_keys.binary_search(&key).is_ok();
        if existing && !removed_code.contains(&key) {
            found = true;
        }
        if !found {
            if let Some(code) = db.kv_get::<CodeByHashRow, _>(CodeByHashRow::DB, &key)? {
                if !existing {
                    auth_code.push(BlockHeaderCode {
                        vmType: code.vmType,
                        vmVersion: code.vmVersion,
                        code: code.code,
                    });
                }
                found = true;
            }
        }
        visited_code_keys.insert(key, found);
        Ok(found)
    };

    // Used for set-union of modified and current accounts
    let mut current_iter = current_auth_services.iter().peekable();
    for account in modified_auth_accounts {
        // Copy elements of currentAuthServices that were not touched
        let mut existing: Option<&BlockHeaderAuthAccount> = None;
        while let Some(item) = current_iter.peek().copied() {
            if item.codeNum < *account {
                if has_code(item, true)? {
                    modified_auth_services.push(item.clone());
                }
                current_iter.next();
            } else {
                if item.codeNum == *account {
                    existing = Some(item);
                    current_iter.next();
                }
                break;
            }
        }
        // look up the account
        if let Some(row) = db.kv_get::<CodeRow, _>(CodeRow::DB, &nt::code_key(*account))? {
            if row.flags & CodeRow::IS_VERIFY != 0 {
                let item = BlockHeaderAuthAccount {
                    codeNum: row.codeNum,
                    codeHash: row.codeHash,
                    vmType: row.vmType,
                    vmVersion: row.vmVersion,
                };
                if has_code(&item, existing == Some(&item))? {
                    modified_auth_services.push(item);
                }
            }
        }
    }
    // Copy any trailing elements
    for item in current_iter {
        if has_code(item, true)? {
            modified_auth_services.push(item.clone());
        }
    }

    let old_wasm_config = match &status.consensus.next {
        Some(next) => next.consensus.wasmConfig.clone(),
        None => status.consensus.current.wasmConfig.clone(),
    };
    // (a chain that holds no row is held to the default of the proofs'
    // table, and its headers say that)
    let proof_wasm_config =
        crate::native_functions::wasm_config_of(db, nt::PROOF_WASM_CONFIG_TABLE)?;
    let new_wasm_config = BlockHeaderWasmConfig {
        numExecutionMemories: proof_wasm_config.numExecutionMemories,
        vmOptions: proof_wasm_config.vmOptions,
    };

    // Check for changes and update the consensus field. (A consensus is
    // pending here in the genesis block alone: `write_revision`.)
    if modified_auth_services != current_auth_services || old_wasm_config != new_wasm_config {
        current.header.authCode = Some(auth_code);
        match &mut status.consensus.next {
            None => {
                status.consensus.next = Some(PendingConsensus {
                    consensus: Consensus {
                        data: status.consensus.current.data.clone(),
                        services: modified_auth_services,
                        wasmConfig: new_wasm_config,
                        aggregateFinality: status.consensus.current.aggregateFinality,
                    },
                    blockNum: status.current.blockNum,
                });
            }
            Some(next) => {
                next.consensus.services = modified_auth_services;
                next.consensus.wasmConfig = new_wasm_config;
                next.blockNum = status.current.blockNum;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_notify_row_has_its_kind_of_callback() {
        use nt::notify_type::*;
        assert_eq!(callback_kind(ACCEPT_BLOCK), CallbackKind::OnBlock);
        assert_eq!(
            callback_kind(ACCEPT_TRANSACTION),
            CallbackKind::OnTransaction
        );
        assert_eq!(
            callback_kind(REJECT_TRANSACTION),
            CallbackKind::OnTransaction
        );
        assert_eq!(callback_kind(NEXT_TRANSACTION), CallbackKind::Other);
    }

    #[test]
    fn a_callback_whose_argument_cannot_fit_its_service_is_said_in_words() {
        let service = "r-transact".parse::<AccountNumber>().unwrap();
        let trap = Error::msg("wasm trap: unreachable");
        let limit = 512 * 65536;
        // An argument that fits: the error as it is.
        assert_eq!(
            callback_failure("onTransaction", service, limit - 1, limit, &trap),
            "onTransaction failed: wasm trap: unreachable"
        );
        // One as large as the memory, or larger.
        assert_eq!(
            callback_failure("onTransaction", service, limit, limit, &trap),
            "onTransaction failed: its argument of 33554432 bytes does not fit in the memory of \
             service r-transact (limit 33554432 bytes): wasm trap: unreachable"
        );
        assert_eq!(
            callback_failure("onBlock", service, 40_000_000, limit, &trap),
            "onBlock failed: its argument of 40000000 bytes does not fit in the memory of \
             service r-transact (limit 33554432 bytes): wasm trap: unreachable"
        );
        // No limit known.
        assert_eq!(
            callback_failure("callback", service, 40_000_000, 0, &trap),
            "callback failed: wasm trap: unreachable"
        );
    }
}
