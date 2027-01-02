//! What the instance holds for the transaction it runs, and the
//! transaction itself: its header, its record, the checks of authority,
//! what it stored, its settlement.

use crate::tables::*;
use psibase::services::billing::interface::{BillingActions, BillingWrapper};
use psibase::services::billing::{
    BillingInit, TransactionLimits, TransactionStart, TransactionUsage,
};
use psibase::services::transact::auth_interface::{
    AuthWrapper, FIRST_AUTH_FLAG, GATEWAY_FLAG, READ_ONLY_FLAG,
};
use psibase::services::transact::Gateway;
use psibase::services::{accounts, cpu_limit};
use psibase::*;
use psio::PsszView;
use std::collections::BTreeMap;

const TRANSACT: AccountNumber = account!("transact");
/// A transaction that is not sequenced expires at most this long after the
/// block's time
const HASH_WINDOW_SECONDS: i64 = 10;
/// A sequence is at most this far above the block's time in seconds
const MAX_SEQUENCE_AHEAD: u32 = 3600;
/// A sequenced transaction's reference block is at most this old
const SEQUENCED_LIFETIME_BLOCKS: u32 = 120;
/// The expired rows of AppliedTrx a transaction removes at most
const MAX_EXPIRED_REMOVED: usize = 2;
/// The most accounts an event names (psibase/UiEvent.hpp)
pub const MAX_UI_EVENT_AUDIENCE: usize = 64;
// The node's own words for the same thing (`BlockContext::signed_hash_of`):
// whichever check a transaction meets first, a signer reads one refusal.
const NO_BLOCK: &str = psibase::NAMES_NO_BLOCK;

pub fn check(condition: bool, message: &str) {
    if !condition {
        abort_message(message)
    }
}

// ---------------------------------------------------------------------
// The re-entry guard, as the C++ dispatch has it: an action refuses to be
// entered while another of this service runs, unless that one has said it
// may be (`recurse`, for the rest of it).

static mut RUNNING: bool = false;

pub struct Entered;

pub fn enter() -> Entered {
    unsafe {
        check(!RUNNING, "Cannot reenter service");
        RUNNING = true;
    }
    Entered
}

impl Drop for Entered {
    fn drop(&mut self) {
        unsafe { RUNNING = false }
    }
}

pub fn recurse() {
    unsafe { RUNNING = false }
}

// ---------------------------------------------------------------------

pub fn native(mode: KvMode) -> KvHandle {
    KvHandle::new(DbId::Native, &[], mode)
}

pub fn accounts() -> accounts::Actions<ServiceCaller> {
    accounts::Wrapper::call()
}

/// Calls an action as it is, and aborts with it if it does
pub fn call_action(action: &Action) -> Vec<u8> {
    call_or_abort(
        action.sender,
        action.service,
        action.method,
        &action.rawData,
        0,
    )
}

/// A time in microseconds since the epoch
pub fn micros(time: BlockTime) -> i64 {
    psibase::micros_of(time).since_epoch().ticks()
}

fn seconds_as_micros(seconds: i64) -> i64 {
    seconds.wrapping_mul(1_000_000)
}

// Most fields of the status row don't change during a transaction, and none
// during a query: it is read once an instance.
static mut STATUS: Option<Option<StatusRow>> = None;

fn optional_status() -> &'static Option<StatusRow> {
    unsafe {
        if STATUS.is_none() {
            STATUS = Some(kv_get::<StatusRow, _>(&native(KvMode::Read), &status_key()).unwrap());
        }
        STATUS.as_ref().unwrap()
    }
}

pub fn status() -> &'static StatusRow {
    match optional_status() {
        Some(status) => status,
        None => abort_message("missing status record"),
    }
}

// The current block summary, updated in memory if needed; the changed row
// is not written back. Made once an instance.
static mut SUMMARY: Option<BlockSummary> = None;

pub fn block_summary() -> &'static BlockSummary {
    unsafe {
        if let Some(summary) = &SUMMARY {
            return summary;
        }
        let mut summary = BlockSummaryTable::read()
            .get_index_pk()
            .get(&())
            .unwrap_or(BlockSummary { blockNum: 0 });
        // In startBlock and in a query this update has not been done yet;
        // elsewhere it is safe to repeat.
        if let Some(stat) = optional_status() {
            summary.blockNum = stat.current.blockNum;
        }
        SUMMARY = Some(summary);
        SUMMARY.as_ref().unwrap()
    }
}

/// What a signer reads before it signs (`psibase::SigningHead`), from the
/// status row, the node's record of recent blocks and the chain's claim
/// gas record (native table 32; no row is the default record). Before
/// there is a head: the record of no block, usable for the transactions of
/// the genesis block (index 0, nothing named).
///
/// THE PAIR IS THE ONE IN FORCE FOR THE BLOCK THE ANSWER NAMES
/// (`claim_gas::in_force`), which is what a transaction that names that
/// block is held to (doc/consensus/claims-build.md, 4.2): the pair before
/// the last change where the block named is before the block that changed
/// it. That block is not always the head: the newest final block is named
/// while the record of recent blocks holds it.
pub fn signing_head() -> SigningHead {
    let Some(head) = optional_status()
        .as_ref()
        .and_then(|stat| stat.head.as_ref())
    else {
        return SigningHead::default();
    };
    let native = native(KvMode::Read);
    let record = kv_get::<ClaimGasRow, _>(&native, &claim_gas_key())
        .unwrap()
        .unwrap_or_default()
        .record();
    let named = SigningHead::of_chain(
        head.header.blockNum,
        &head.blockId,
        seconds_of(head.header.time),
        head.header.commitNum,
        record.current,
        |slot| {
            kv_get::<RecentBlockRow, _>(&native, &recent_block_key(slot))
                .unwrap()
                .map(|row| row.blockId)
        },
    );
    let pair = claim_gas::in_force(&record, Some(named.refBlockNum));
    SigningHead {
        claimGasLimit: pair.limit,
        claimGasSetup: pair.setup,
        ..named
    }
}

// ---------------------------------------------------------------------
// The service that bills, if one is set (`BillingServiceTable`), as read
// once in this transaction: each reading is a call to open the table,
// which a traced transaction records. Only `setBillingService` changes
// the row, and it sets this.
//
// The calls are the billing interface the library declares
// (`psibase::services::billing`), sent to the account of the row: the same
// calls with the same records whichever account that is.

static mut BILLING_SERVICE: Option<Option<AccountNumber>> = None;

pub fn billing_service() -> Option<AccountNumber> {
    unsafe {
        if BILLING_SERVICE.is_none() {
            let row = BillingServiceTable::read_write().get_index_pk().get(&());
            BILLING_SERVICE = Some(row.map(|row| row.service));
        }
        BILLING_SERVICE.unwrap()
    }
}

// THE TRANSACTION BEING RUN CALLS NO BILLING SERVICE
// (gofractally/psibase#3478). Two transactions are so, each known by its
// form alone:
//
// * the node's own transaction at a block's start (`is_start_block`): a
//   call that fails there gives the block up;
// * the one transaction that names the billing service
//   (`is_set_billing_service`): a billing service that aborts in a call
//   every transaction makes could otherwise never be taken away.
//
// Set when a transaction begins and cleared when it has ended.
static mut UNBILLED: bool = false;

/// The billing service to call for the transaction being run: the one that
/// is set, and none for a transaction that calls no billing service.
pub fn billing() -> Option<BillingActions<ServiceCaller>> {
    if unsafe { UNBILLED } {
        return None;
    }
    billing_service().map(BillingWrapper::call_to)
}

// ---------------------------------------------------------------------
// THE ONE CALL BACK of a billing service: `setTransactionLimits`. It is
// taken from the service the transaction being run was STARTED WITH, and
// only in THE STRETCH between the return of that service's
// `startTransaction` and the call of `endTransaction`.

// The service `startTransaction` was sent to in this transaction, from
// when the call is made. None before it; none in a transaction that makes
// no such call (a boot's, a block's start, the one that names the billing
// service); and none again once `setBillingService` has named another
// service or none: nobody sets a limit for the rest of that transaction.
static mut STARTED_WITH: Option<AccountNumber> = None;
// From the return of `startTransaction` to the call of `endTransaction`
static mut IN_STRETCH: bool = false;

pub const NO_TRANSACTION_STARTED: &str = "no transaction was started";

/// The service the transaction being run was started with, if any.
pub fn started_with() -> Option<AccountNumber> {
    unsafe { STARTED_WITH }
}

/// THE LIMITS OF THE TRANSACTION BEING RUN, set by the billing service it
/// was started with (the caller has checked the sender): an absent `runNs`
/// is the default run limit again. No value is refused, and the answer is
/// what is in force after the call.
pub fn set_transaction_limits(limits: &TransactionLimits) -> TransactionLimits {
    check(unsafe { IN_STRETCH }, NO_TRANSACTION_STARTED);
    let run_ns = limits.runNs.unwrap_or_else(run_limit);
    unsafe { native_raw::setMaxCpuTime(run_ns) }
    TransactionLimits {
        runNs: Some(run_ns),
    }
}

// The billing service is another one, or none, from here on
// (`setBillingService`): the stretch of the one this transaction was
// started with is over.
fn end_stretch() {
    unsafe {
        STARTED_WITH = None;
        IN_STRETCH = false;
    }
}

// ---------------------------------------------------------------------
// THE DEFAULT RUN LIMIT (gofractally/psibase#3471): the time the run of a
// transaction is given, with or without a billing service.
//
// THE LIMIT ACTS ONLY WHERE A BLOCK IS BEING PRODUCED, AND IS NO RULE OF
// BLOCKS. It is handed to the node with the host call `setMaxCpuTime`
// (the node's `set_max_cpu_time`), which ends a run that is over it only
// on a node that is producing the block (or running a trial or a query);
// a node that applies a block applies no limit, whatever the block's
// transactions took where it was made.
//
// THIS SERVICE MAKES THE HOST CALL ITSELF (it is privileged) and asks no
// service for it. A call of `cpu-limit` is a call in another run mode,
// and the answer of every such call is recorded in the block
// (doc/consensus/block-sections.md, section 1): the default would then be
// one more call and one more recorded item for every transaction of every
// chain. So it costs a block nothing, and no trace shows it.

/// The limit where the row is absent: 200 ms.
pub const DEFAULT_RUN_LIMIT_NS: u64 = 200_000_000;
/// The least the row may be set to: 50 ms.
pub const LEAST_RUN_LIMIT_NS: u64 = 50_000_000;
pub const RUN_LIMIT_UNDER_THE_LEAST: &str = "the default run limit is at least 50 ms";

/// The default run limit, in nanoseconds: the row's, or the starting
/// value. One row read.
pub fn run_limit() -> u64 {
    RunLimitTable::read()
        .get_index_pk()
        .get(&())
        .map_or(DEFAULT_RUN_LIMIT_NS, |row| row.nanoseconds)
}

/// ARMS THE DEFAULT for the transaction being run. For every transaction
/// whose authority is checked, before that check. NOT for the
/// transactions of a chain's first block, where an install may be long,
/// and NOT for the node's own transaction at the start of a block: the
/// authority of neither is checked. The billing service, where one is
/// set, may set another limit after this: in its answer to
/// `startTransaction`, and with `setTransactionLimits` while the
/// transaction's actions run. The limit set last holds.
fn arm_run_limit() {
    unsafe { native_raw::setMaxCpuTime(run_limit()) }
}

/// What `setBillingService` does once it has taken the row away.
pub fn no_billing_service() {
    unsafe { BILLING_SERVICE = Some(None) }
    end_stretch();
}

/// What `setBillingService` does once it has written the row that names
/// `service`: THE FIRST CALL of a billing service, and THE READING it is
/// told from.
pub fn start_billing(service: AccountNumber) {
    // (before the call: asked from inside its start who bills, the
    // service is told its own account)
    unsafe { BILLING_SERVICE = Some(Some(service)) }
    end_stretch();
    // The start action of the billing interface, with the block it is
    // started in. If it aborts, this action does, and nothing of it is
    // kept: no service is named that did not start.
    let current = &status().current;
    BillingWrapper::call_to(service).startBilling(BillingInit {
        blockNum: current.blockNum,
        blockTime: current.time,
    });
    unsafe {
        // The service is told from HERE on, the return of its start
        // action: what the transaction stored up to here is not told at
        // its settlement, nor what the root actions before this one
        // stored. A service that counts what the chain holds counts it in
        // its start, with the row that names it and the rows it writes
        // there itself. So its count and what it is told meet at this
        // reading, wherever an installer cuts its list into transactions.
        if WINDOW.open {
            let sections = WINDOW.sections;
            let start = kv_get_storage_usage();
            WINDOW = StorageWindow {
                open: true,
                start,
                system: ZERO,
                section_start: start,
                sections,
                action_start: start,
                action_system: ZERO,
            };
            STORED_BY_ACTION.clear();
        }
    }
}

// ---------------------------------------------------------------------
// WHAT A TRANSACTION STORED. The node counts the bytes every write of an
// execution adds and removes; this service reads the counters and
// subtracts:
//   window   from the start of the transaction to the return of its last
//            action;
//   system   the spans inside the window in which the system works on its
//            own account: the record of the transaction, and the call
//            that starts it with the billing service
//            (`startTransaction`). Both are before the first action's
//            authority is checked, and no span is open while an action
//            runs: a billing service marks nothing as the system's.
// The user's is the window less the system's, told root action by root
// action. Everything after the window is the system's.

const ZERO: StorageUsage = StorageUsage {
    objectiveAdded: 0,
    objectiveRemoved: 0,
    writeOnlyAdded: 0,
    writeOnlyRemoved: 0,
};

fn since(now: StorageUsage, earlier: StorageUsage) -> StorageUsage {
    StorageUsage {
        objectiveAdded: now.objectiveAdded.wrapping_sub(earlier.objectiveAdded),
        objectiveRemoved: now.objectiveRemoved.wrapping_sub(earlier.objectiveRemoved),
        writeOnlyAdded: now.writeOnlyAdded.wrapping_sub(earlier.writeOnlyAdded),
        writeOnlyRemoved: now.writeOnlyRemoved.wrapping_sub(earlier.writeOnlyRemoved),
    }
}

fn add(total: &mut StorageUsage, part: StorageUsage) {
    total.objectiveAdded = total.objectiveAdded.wrapping_add(part.objectiveAdded);
    total.objectiveRemoved = total.objectiveRemoved.wrapping_add(part.objectiveRemoved);
    total.writeOnlyAdded = total.writeOnlyAdded.wrapping_add(part.writeOnlyAdded);
    total.writeOnlyRemoved = total.writeOnlyRemoved.wrapping_add(part.writeOnlyRemoved);
}

#[derive(Clone, Copy)]
struct StorageWindow {
    open: bool,
    start: StorageUsage,         // the reading the window opened at
    system: StorageUsage,        // the system's spans closed so far
    section_start: StorageUsage, // the reading the open span began at
    sections: u32,               // spans open, one inside another
    action_start: StorageUsage,  // the reading the running root action began at
    action_system: StorageUsage, // `system` as it was then
}

const CLOSED: StorageWindow = StorageWindow {
    open: false,
    start: ZERO,
    system: ZERO,
    section_start: ZERO,
    sections: 0,
    action_start: ZERO,
    action_system: ZERO,
};

static mut WINDOW: StorageWindow = CLOSED;
// What each root action of the running transaction stored, in order
static mut STORED_BY_ACTION: Vec<StorageUsage> = Vec::new();

// (returns the reading it opened at)
fn open_storage_window() -> StorageUsage {
    unsafe {
        WINDOW = CLOSED;
        WINDOW.open = true;
        WINDOW.start = kv_get_storage_usage();
        WINDOW.action_start = WINDOW.start;
        STORED_BY_ACTION.clear();
        WINDOW.start
    }
}

// A root action has returned: what it stored, less the system's spans
// inside it. The next root action begins at this reading.
fn close_root_action() -> StorageUsage {
    unsafe {
        let now = kv_get_storage_usage();
        let user = since(
            since(now, WINDOW.action_start),
            since(WINDOW.system, WINDOW.action_system),
        );
        WINDOW.action_start = now;
        WINDOW.action_system = WINDOW.system;
        user
    }
}

fn begin_system_storage() {
    unsafe {
        let first = WINDOW.sections == 0;
        WINDOW.sections = WINDOW.sections.wrapping_add(1);
        if first && WINDOW.open {
            WINDOW.section_start = kv_get_storage_usage();
        }
    }
}

fn end_system_storage() {
    unsafe {
        WINDOW.sections -= 1;
        if WINDOW.sections == 0 && WINDOW.open {
            add(
                &mut WINDOW.system,
                since(kv_get_storage_usage(), WINDOW.section_start),
            );
        }
    }
}

// A span of the system's own writes inside the window
struct SystemStorage;

impl SystemStorage {
    fn begin() -> SystemStorage {
        begin_system_storage();
        SystemStorage
    }
}

impl Drop for SystemStorage {
    fn drop(&mut self) {
        end_system_storage();
    }
}

// Closes the window, at the return of the last action: what the system
// stored in it, and the reading it closed at.
fn close_storage_window() -> (StorageUsage, StorageUsage) {
    unsafe {
        let now = kv_get_storage_usage();
        let system = WINDOW.system;
        WINDOW = CLOSED;
        (system, now)
    }
}

// ---------------------------------------------------------------------
// THE BYTES NOBODY WAS TOLD OF YET (gofractally/psibase#3478; see
// `StartBytesTable`). Two things are stored where no billing service is
// called, and are kept in one row and handed on with the end of the next
// transaction that is ended with the billing service:
//
// * what the node's own transaction at a block's start stored: no billing
//   service is called in it;
// * what a transaction stored AFTER THE LAST READING ITS BILLING SERVICE
//   WAS TOLD, which is the reading taken before its end is called. A
//   transaction has exactly two calls of its billing service: nothing is
//   read and nobody is called when the end has returned. So what the end
//   itself stored (a row a settlement made) is here, and what the save of
//   the event tree's root stored: the root is saved last, after
//   everything of the billing service has run, so that a billing service
//   can emit an event of the proven kind while it settles (the tree's row
//   grows in a transaction that emitted such an event, and a block's
//   start empties it again). Both are told with the next end, as the
//   system's, and once: that end takes the row away.
//
// An ordinary transaction stores nothing net after its last reading, and
// writes no row for it.

/// KEEPS what was stored since the reading `from`, at the very end of a
/// transaction: for the node's own transaction, the reading it began at;
/// for a transaction that was ended with the billing service, the last
/// reading that service was told. Only where a billing service is named,
/// and only where something was stored net.
///
/// THE ROW'S OWN BYTES ARE IN WHAT IT HOLDS. Where this makes the row, the
/// row is counted like any other, and that is read and written into it
/// (the second write is of a row that is there and keeps its size, so
/// nothing follows it). The end that takes the row away counts its
/// removal, so the two meet and the service is told what was stored, to
/// the byte.
fn keep_untold(from: StorageUsage) {
    if billing_service().is_none() {
        return;
    }
    let stored = since(kv_get_storage_usage(), from);
    if stored.objectiveAdded == stored.objectiveRemoved {
        return;
    }
    let table = StartBytesTable::read_write();
    let mut row = table.get_index_pk().get(&()).unwrap_or(StartBytes {
        added: 0,
        removed: 0,
    });
    row.added = row.added.wrapping_add(stored.objectiveAdded);
    row.removed = row.removed.wrapping_add(stored.objectiveRemoved);
    let before = kv_get_storage_usage();
    table.put(&row).unwrap();
    let own = since(kv_get_storage_usage(), before);
    if own.objectiveAdded != own.objectiveRemoved {
        row.added = row.added.wrapping_add(own.objectiveAdded);
        row.removed = row.removed.wrapping_add(own.objectiveRemoved);
        table.put(&row).unwrap();
    }
}

/// HANDS ON what the row holds, and takes the row away: for the end of
/// the transaction being run, before the reading that end is given (the
/// removal of the row is in that reading). Nothing where no row is.
fn take_untold() -> StorageUsage {
    let table = StartBytesTable::read_write();
    let mut held = ZERO;
    if let Some(row) = table.get_index_pk().get(&()) {
        held.objectiveAdded = row.added;
        held.objectiveRemoved = row.removed;
        table.erase(&());
    }
    held
}

/// What `setBillingService` does with the row where the service that
/// bills changes: nobody is told of it.
pub fn drop_untold() {
    StartBytesTable::read_write().erase(&());
}

// ---------------------------------------------------------------------

static mut REMAINING_WORK: Vec<AccountNumber> = Vec::new();

pub fn set_work(sender: AccountNumber, work: bool) {
    unsafe {
        if work {
            if !REMAINING_WORK.contains(&sender) {
                REMAINING_WORK.push(sender);
            }
        } else {
            REMAINING_WORK.retain(|account| *account != sender);
        }
    }
}

// The transaction being run, as it was given
static mut TRX_DATA: Option<&'static [u8]> = None;

pub fn transaction_bytes() -> Option<&'static [u8]> {
    unsafe { TRX_DATA }
}

pub fn in_transaction() -> bool {
    transaction_bytes().is_some()
}

// The consents of runAs in force: (the account acted as, the service that
// may act as it, the service and the method it may call) and how many
// times. An entry stays when its count returns to 0.
static mut RUN_AS: BTreeMap<(u64, u64, u64, u64), u32> = BTreeMap::new();

pub fn run_as_matches(
    sender: AccountNumber,
    requester: AccountNumber,
    service: AccountNumber,
    method: MethodNumber,
) -> bool {
    unsafe {
        RUN_AS
            .range((sender.value, requester.value, 0, 0)..)
            .take_while(|(key, _)| key.0 == sender.value && key.1 == requester.value)
            .any(|(key, count)| {
                *count != 0
                    && (key.2 == 0 || key.2 == service.value)
                    && (key.3 == 0 || key.3 == method.value)
            })
    }
}

pub fn run_as_count(
    sender: AccountNumber,
    authorized: AccountNumber,
    allowed: &ServiceMethod,
    by: i32,
) {
    unsafe {
        let count = RUN_AS
            .entry((
                sender.value,
                authorized.value,
                allowed.service.value,
                allowed.method.value,
            ))
            .or_insert(0);
        *count = count.wrapping_add(by as u32);
    }
}

#[derive(Clone, Copy)]
pub struct Frame {
    pub service: AccountNumber,
    pub owner: Option<AccountNumber>,
}

static mut FRAME: Option<Frame> = None;

pub fn frame() -> Option<Frame> {
    unsafe { FRAME }
}

pub fn set_frame(frame: Option<Frame>) -> Option<Frame> {
    unsafe { std::mem::replace(&mut FRAME, frame) }
}

// SAFETY OF THE OWNER'S ENTRY: the owner's claim is checked for the actions
// a transaction lists and for no call. This is set only where such an
// action is `asOwner`, right before it is called, and `asOwner` takes it
// as it begins: a call of `asOwner` from anywhere else finds it unset.
static mut OWNER_ENTRY: bool = false;

pub fn take_owner_entry() -> bool {
    unsafe { std::mem::take(&mut OWNER_ENTRY) }
}

fn is_owner_entry(act: &Action) -> bool {
    act.service == TRANSACT && act.method == MethodNumber::from("asOwner")
}

// The senders of the top-level actions of the transaction being processed,
// one entry per action in action order (an account as often as it sent),
// and the transaction's id
static mut APPLIED_SENDERS: Vec<AccountNumber> = Vec::new();
static mut APPLIED_ID: Checksum256 = Checksum256([0; 32]);

pub fn take_applied() -> (Vec<AccountNumber>, Checksum256) {
    unsafe { (std::mem::take(&mut APPLIED_SENDERS), APPLIED_ID) }
}

// ---------------------------------------------------------------------

fn sender_of(act: PsszView<'_, Action>) -> AccountNumber {
    AccountNumber::new(act.sender().value().get())
}

fn without_data(act: PsszView<'_, Action>) -> Action {
    Action {
        sender: sender_of(act),
        service: AccountNumber::new(act.service().value().get()),
        method: MethodNumber::new(act.method().value().get()),
        rawData: Vec::new(),
    }
}

fn is_only_action(trx: PsszView<'_, Transaction>, sender: AccountNumber, method: &str) -> bool {
    let actions = trx.actions();
    if actions.len() != 1 {
        return false;
    }
    let act = without_data(actions.get(0));
    act.sender == sender && act.service == TRANSACT && act.method == MethodNumber::from(method)
}

fn is_start_block(trx: PsszView<'_, Transaction>) -> bool {
    is_only_action(trx, AccountNumber::new(0), "startBlock")
}

/// THE ONE TRANSACTION THAT NAMES THE BILLING SERVICE
/// (gofractally/psibase#3478): exactly one action, `setBillingService` of
/// this service, sent by this service's account. It makes none of a
/// transaction's calls to a billing service, to the one that is named or
/// to the one it names, so a billing service that aborts in those calls can
/// be taken away. In everything else it is a transaction like any other:
/// its authority is checked, the default run limit is armed for it, it is
/// recorded as applied, and the service it names is started. Whoever sends
/// it must pass as `transact`; the same action from another sender, or
/// beside another action, is an ordinary transaction.
fn is_set_billing_service(trx: PsszView<'_, Transaction>) -> bool {
    is_only_action(trx, TRANSACT, "setBillingService")
}

fn id_text(id: &Checksum256) -> String {
    psio::json::encode::<psio::json::IJson, _>(id)
}

/// THE HEADER OF A TRANSACTION: its flags, its time or its sequence's
/// bound, its reference block. Nothing is written here but the list of
/// boot transactions. Returns whether authority is checked.
///
/// What is NOT checked here: that a sequence is above its account's last
/// (the accounts service, with the write), and that a transaction which
/// is not sequenced was not applied before (`record_applied`).
pub fn check_tapos(id: &Checksum256, tapos: &Tapos, speculative: bool, start_block: bool) -> bool {
    let status_table = if speculative {
        TransactStatusTable::read()
    } else {
        TransactStatusTable::read_write()
    };
    let summary_table = BlockSummaryTable::read();

    let stat = status();
    let now = micros(stat.current.time);
    let now_seconds = now / 1_000_000;
    let expiration = tapos.expiration.since_epoch().ticks();

    check(
        tapos.flags & !Tapos::VALID_FLAGS == 0,
        "unsupported flags on transaction",
    );
    let sequenced = tapos.flags & Tapos::SEQUENCED_FLAG != 0;
    // Not sequenced: `expiration` is a time, and it has not passed.
    if !sequenced {
        check(now_seconds < expiration, "transaction has expired");
    }
    let mut transact_status = status_table.get_index_pk().get(&());

    let summary: Option<BlockSummary> = if speculative {
        Some(block_summary().clone()) // startBlock() might not have run
    } else {
        summary_table.get_index_pk().get(&())
    };

    let too_early = expiration > now_seconds + HASH_WINDOW_SECONDS;
    if start_block {
        // The node's own transaction: flags 0, a time one second ahead, no
        // reference block.
        check(!sequenced, "startBlock is not a sequenced transaction");
        check(!too_early, "transaction was submitted too early");
        if let Some(summary) = &summary {
            check(
                summary.blockNum.wrapping_add(1) >= stat.current.blockNum,
                "startBlock was not run in the previous block",
            );
            check(
                summary.blockNum.wrapping_add(1) == stat.current.blockNum,
                "startBlock has already been run",
            );
        }
        check(
            tapos.refBlockIndex == 0,
            "tapos must be zero for startBlock",
        );
        return false;
    }
    match &summary {
        None => check(stat.head.is_none(), "startBlock has not been run"),
        Some(summary) => check(
            summary.blockNum == stat.current.blockNum,
            "startBlock has not been run",
        ),
    }
    // BOOT: the transactions of the first block, which has no block before
    // it, and those the boot named for the blocks after it. There is no
    // block for them to name. They are not sequenced, and their expiration
    // is not held to the hash window.
    let boot_listed = transact_status
        .as_ref()
        .is_some_and(|status| status.bootTransactions.is_some());
    let boot = boot_listed || summary.is_none();
    if sequenced {
        check(
            !boot,
            "a sequenced transaction must name a reference block: there is none during boot",
        );
        check(expiration > 0, "transaction sequence must be above 0");
        if expiration
            > now
                .div_euclid(1_000_000)
                .wrapping_add(MAX_SEQUENCE_AHEAD as i64)
        {
            abort_message(&format!(
                "transaction sequence is more than {} above the block's time in seconds",
                MAX_SEQUENCE_AHEAD
            ));
        }
    } else if !boot && too_early {
        abort_message(&format!(
            "transaction was submitted too early: it may expire at most {} seconds after the block's time",
            HASH_WINDOW_SECONDS
        ));
    }
    if boot_listed {
        let transact_status = transact_status.as_mut().unwrap();
        let boot_transactions = transact_status.bootTransactions.as_mut().unwrap();
        check(
            !boot_transactions.is_empty(),
            "fatal error: All boot transactions have been pushed, but finishBoot was not run.",
        );
        check(tapos.refBlockIndex == 0, NO_BLOCK);
        if !speculative {
            if *id != boot_transactions[0] {
                abort_message(&format!(
                    "Wrong transaction during boot {} != {}",
                    id_text(id),
                    id_text(&boot_transactions[0])
                ));
            }
            boot_transactions.remove(0);
            status_table.put(transact_status).unwrap();
        } else if !boot_transactions.contains(id) {
            abort_message(&format!("Wrong transaction during boot {}", id_text(id)));
        }
    } else if summary.is_some() {
        let Some(head) = &stat.head else {
            abort_message(NO_BLOCK)
        };
        let head_num = head.header.blockNum;
        // The index names a block of this chain (`psibase::named_block`,
        // doc/consensus/claims.md section 4): a slot never written names
        // nothing. WHICH block it is, by its whole id, is in what the keys
        // signed: the node checks that, not this service.
        let Some(named) = psibase::named_block(head_num, tapos.refBlockIndex) else {
            abort_message(NO_BLOCK)
        };

        // A sequenced transaction that names one of the last 128 blocks
        // lives as long as that block is recent. One that names a multiple
        // of 8,192 lives while its index names that block.
        if sequenced
            && tapos.refBlockIndex & 0x80 == 0
            && head_num - named > SEQUENCED_LIFETIME_BLOCKS
        {
            abort_message(&format!(
                "transaction's reference block is more than {} blocks old",
                SEQUENCED_LIFETIME_BLOCKS
            ));
        }
    } else {
        check(tapos.refBlockIndex == 0, NO_BLOCK);
    }
    // (No status row: no check of authority.)
    transact_status.is_some_and(|status| status.enforceAuth)
}

// A TRANSACTION THAT IS NOT SEQUENCED IS RECORDED, before anything of it
// runs: up to MAX_EXPIRED_REMOVED rows whose expiration has passed are
// removed, oldest first; its key present, it is refused; its row is
// written. The system's own write: the caller has a span open.
#[inline(never)]
fn record_applied(id: &Checksum256, tapos: &Tapos) {
    let seconds = tapos.expiration.since_epoch().ticks();
    // (Only a boot transaction can be this far ahead.)
    check(seconds <= 0xffff_ffff, "transaction expires too far ahead");
    let table = AppliedTrxTable::read_write();
    let index = table.get_index_pk();
    let now = micros(status().current.time);
    for _ in 0..MAX_EXPIRED_REMOVED {
        let Some(oldest) = index.iter().next() else {
            break;
        };
        if seconds_as_micros(oldest.expiration as i64) > now {
            break;
        }
        table.remove(&oldest);
    }
    let row = AppliedTrx {
        expiration: seconds as u32,
        id: u64::from_be_bytes(id[..8].try_into().unwrap()),
    };
    check(
        index.get(&(row.expiration, row.id)).is_none(),
        "duplicate transaction",
    );
    table.put(&row).unwrap();
}

/// `known_auth_service`: the sender's, if the caller has it already (the
/// sender of the first action of a sequenced transaction: the call that
/// checks its sequence returns it).
///
/// `gateway`: what a node's gateway told of the transaction, where the
/// caller of `checkFirstAuth` or `execTrx` named one. The auth service is
/// then asked with the bit that says so and with the gateway's sign-in,
/// which may be nobody's. With none it is asked as before: no bit, and no
/// sign-in named.
pub fn check_auth(
    act: &Action,
    claims: &[Claim],
    first: bool,
    read_only: bool,
    known_auth_service: Option<AccountNumber>,
    gateway: Option<&Gateway>,
) {
    if is_owner_entry(act) {
        accounts().ownerAuth(act.sender, claims.to_vec());
        return;
    }
    let auth_service = known_auth_service.unwrap_or_else(|| accounts().decider(act.sender));
    let mut flags = 0;
    if first && !read_only {
        flags |= FIRST_AUTH_FLAG;
    }
    if read_only {
        flags |= READ_ONLY_FLAG;
    }
    if gateway.is_some() {
        flags |= GATEWAY_FLAG;
    }
    // This can execute user defined code, so we must set the timer first
    if !AuthWrapper::call_to(auth_service).checkAuthSys(
        flags,
        act.sender,
        ServiceMethod {
            service: act.service,
            method: act.method,
        },
        claims.to_vec(),
        gateway.and_then(|gateway| gateway.signedIn),
    ) {
        abort_message(&format!(
            "Authorization for {} -> {}::{} failed",
            act.sender, act.service, act.method
        ));
    }
}

/// What an action is refused with where its sender, a sub-account, is not
/// the account that its decider was asked about, or acts as a primary
/// account that is not the one it was ([`check_sender`])
const AUTHORITY_CHANGED: &str = "subaccount authority changed";
/// ... where its sender, a sub-account, acts as its primary, and the
/// primary account has no row or is held
const NOT_AVAILABLE: &str = "delegation unavailable";
/// ... where its sender, a sub-account, acts as its primary, and the action
/// is one of the accounts service or of a service that can itself act as
/// another account
const NOT_THIS_SERVICE: &str =
    "a sub-account that acts as its primary cannot call accounts or a service that can act as any account";
/// ... where its sender, a sub-account, acts as its primary, and who
/// decides for the primary says that the primary's own word is not enough
/// for the action
const NOT_BY_ITS_OWN_WORD: &str =
    "the primary's auth service does not let a sub-account do this as the primary";

// Whether two readings of an account's row are of the same account for a
// question of authority: its auth service, its `authSequence` and its
// `state`. No row is nobody. (The accounts service changes an auth
// service, and bit 1 of `state`, only with the number. Bit 0, the hold,
// changes without it. `freeze` and `unfreeze` are sent by the accounts
// service alone, and no auth service of the tree has it send them while
// it is asked; but code that holds the privilege sends as any account,
// and `staged-tx` runs a staged hold that was accepted for whoever has
// it execute it. So a hold can come while a decider is asked, and the
// `state` is what shows it: a hold of the primary that comes while its
// own decider is asked changes nothing of the sub-account's row, and the
// second reading of the primary's row in [`check_sender`] is all that
// refuses the action.)
fn same_authority(before: &Option<accounts::Account>, after: &Option<accounts::Account>) -> bool {
    match (before, after) {
        (Some(before), Some(after)) => {
            before.authService == after.authService
                && before.authSequence == after.authSequence
                && before.state == after.state
        }
        _ => false,
    }
}

/// THE CHECK OF THE SENDER OF AN ACTION OF A TRANSACTION, and the account
/// the action is then run as. For a primary account it is the one question
/// to who decides for it ([`check_auth`]), and the action is run as it.
///
/// A SUB-ACCOUNT IS HELD TO THE ACCOUNT IT WAS WHEN THE QUESTION WAS
/// ASKED. Who decides for a sub-account is code somebody chose for it, and
/// that code runs while it is asked: it can give the account another auth
/// service, move its `authSequence` or have its code changed, and then say
/// yes. So the account's row is read; who decides for it is asked of the
/// accounts service (`decider`: `accounts` itself while the account is
/// held, which refuses; never the auth service of the row by itself) and
/// is asked the question; and the row is read again. Where the auth
/// service, the `authSequence` or the `state` of the row is not what it
/// was, the action is refused: a decider that changes the account while it
/// is asked has decided nothing about the account that is there now.
///
/// A SUB-ACCOUNT THAT ACTS AS ITS PRIMARY (bit 1 of `state`, which the
/// primary sets: `accounts::setActAs`) HAS THE ACTION RUN WITH THE PRIMARY
/// ACCOUNT AS ITS SENDER. Whoever decides for the sub-account then does
/// what the primary may do, so the action is run only where all of this
/// holds. THE ORDER is the order of the list; the first that does not hold
/// is the refusal:
///
/// 1. the primary has a row and is not held. A hold of the primary stops
///    what is sent as it, by a sub-account too (not code it runs);
/// 2. the action is not one of the `accounts` service, nor of a service
///    that can itself act as another account ([`can_act_as_any_account`]:
///    its code holds the privilege, as that of `setcode`, of `staged-tx`
///    and of this service does). AN ACTION SENT BY A SUB-ACCOUNT AS ITS
///    PRIMARY NEVER REACHES A SERVICE THAT CAN ITSELF ACT AS ANOTHER
///    ACCOUNT, NOR THE ACCOUNTS SERVICE. Such a service would do as the
///    primary what is refused here: `staged-tx` takes its sender's word
///    as the primary's acceptance and then runs, as the primary, each
///    staged action the primary's auth service lets the primary's own
///    word do (the question of 4, asked by `staged-tx` about the staged
///    action; `setcode::setCode` is among what `auth-sig` lets it do),
///    `setcode` gives the primary code that runs as it. So a
///    sub-account acting as its primary can never give the primary
///    code: every action to a privileged service is refused. This rule
///    is what keeps it from that, and it rests on no auth service's
///    list of actions. The floor is said by what a service can do, by
///    no list of names: a service that is given the privilege later is
///    under it from then on. Nobody is asked about these;
/// 3. who decides for the sub-account says yes to the action, asked about
///    the sub-account ([`check_auth`]);
/// 4. who decides for THE PRIMARY (`decider` again: never the auth service
///    of the primary's row by itself; and asked for now, after 3, so that
///    a primary that came to be held while the sub-account's decider was
///    asked has `accounts` answer, which says no) says that the primary's own word is
///    enough for the action: `isAuthSys(primary, [primary], the action's
///    service and method)`, which is what the acceptance of a staged
///    transaction asks: the account itself stands behind this, by a route
///    that does not say with which key. Each auth service has that one
///    statement of what its account may do with no key shown: `auth-sig`
///    and `auth-multi` say no to each action of their lists of control
///    actions (`is_control_pattern` in each), and `auth-sig` to
///    everything while the account is paused or frozen; `auth-delg` asks
///    who decides for the owner; `auth-none` says no to everything. No
///    list of such actions is kept here. WHAT THE QUESTION ALONE STOPS
///    is every action of those lists that takes its sender's word where
///    the primary stands: `auth-delg`'s `setOwner`; `auth-sig`'s
///    `setKeys` for a primary that is not under `auth-sig` (a shared
///    account, or an owned account whose owner is under `auth-sig`);
///    `auth-multi`'s `setRecord` for a primary that is not under
///    `auth-multi`, and its `setDefiner` for such a primary once it has
///    a record there (`auth-multi` asks its control rule only where the
///    record is in force); `auth-dyn`'s `set_mgmt`, which names an
///    account's first manager on the account's own word; and
///    `setDefiner` and `set_mgmt` for ANOTHER account, whose definer or
///    manager the primary is. By no list, it alone stops every action of
///    a primary under `auth-delg` whose owner is paused or frozen, and
///    every action of a primary under `auth-none`. (A pause or a freeze
///    of the primary itself moves its number, and `accounts` then takes
///    the bit from its sub-accounts: the question stands behind that.)
///    WHAT IS REFUSED WITHOUT IT TOO: the actions of `accounts` and of
///    this service on the lists (`setAuthServ`, `setActAs`,
///    `claimOwner`, `runAs`), by 2; `setKeys` for a primary under
///    `auth-sig`, which the action refuses to an account under that
///    service; and the actions by which an account changes a record that
///    is in force for it (the seven other actions of `auth-sig`'s own on
///    its list; `setRecord`, `setDefiner` and `inviteMembers` of
///    `auth-multi` for a primary under it), by the service when it runs
///    them: each looks for its sender's keys among the claims of the
///    transaction, and a sub-account's transaction has none of the
///    primary's unless a key of the primary signs it too;
/// 5. BOTH rows, the sub-account's and the primary's, are what they were
///    before the first question, read again after BOTH questions: a
///    service that changes an account while it is asked has decided
///    nothing, whichever of the two it is and whichever account it changed.
///
/// What the sub-account's decider is asked about is the sub-account, and
/// what the primary's is asked about is the primary. Everything else of
/// the transaction stays with the account that sent: who pays, the
/// sequence, who is told that it was applied, the transaction as a service
/// reads it (so the claims are those of the sub-account's transaction).
///
/// ONLY HERE. An action that `runAs` runs, an action another service
/// calls (a staged transaction's among them), a callback and a question
/// (`checkFirstAuth`) name the sub-account and are of the sub-account:
/// nobody is asked about the primary there. So the question can be
/// answered yes for a transaction that is then refused when it is applied.
///
/// `known`: as for [`check_auth`], and used for a primary account only. A
/// sub-account's decider is asked for here, between the two readings.
fn check_sender(
    act: &Action,
    claims: &[Claim],
    first: bool,
    known: Option<AccountNumber>,
    gateway: Option<&Gateway>,
) -> AccountNumber {
    if !act.sender.is_subaccount() {
        check_auth(act, claims, first, false, known, gateway);
        return act.sender;
    }
    let before = accounts().getAccount(act.sender);
    // (An account with no row: the accounts service refuses here, in its
    // own words.)
    let decider = accounts().decider(act.sender);
    let primary = act.sender.base();
    let acts = before
        .as_ref()
        .is_some_and(|row| row.state & accounts::ACTS_AS_PRIMARY != 0);
    let mut owner = None;
    if acts {
        owner = accounts().getAccount(primary);
        check(
            owner
                .as_ref()
                .is_some_and(|row| row.state & accounts::HELD == 0),
            NOT_AVAILABLE,
        );
        check(
            act.service != accounts::SERVICE && !can_act_as_any_account(act.service),
            NOT_THIS_SERVICE,
        );
    }
    check_auth(act, claims, first, false, Some(decider), gateway);
    if acts {
        // (the call the walk of `runAs` and the acceptance of a staged
        // transaction make: three members, the last the action's service
        // and method; a service that declares two reads the first two)
        let method = ServiceMethod {
            service: act.service,
            method: act.method,
        };
        check(
            AuthWrapper::call_to(accounts().decider(primary)).isAuthSys(
                primary,
                vec![primary],
                Some(method),
            ),
            NOT_BY_ITS_OWN_WORD,
        );
    }
    check(
        same_authority(&before, &accounts().getAccount(act.sender)),
        AUTHORITY_CHANGED,
    );
    if !acts {
        return act.sender;
    }
    check(
        same_authority(&owner, &accounts().getAccount(primary)),
        AUTHORITY_CHANGED,
    );
    primary
}

// Whether this service can itself act as another account: its code holds
// the privilege, the flag of its code row (`CodeRow::IS_PRIVILEGED`) by
// which the node lets a service call another as any sender. One read of
// that row, which the node holds to run the service. A service with no
// code row runs nothing. (This service has the flag wherever it runs a
// transaction: it calls each action as its sender.)
fn can_act_as_any_account(service: AccountNumber) -> bool {
    kv_get::<CodeRow, _>(&native(KvMode::Read), &code_key(service))
        .unwrap()
        .is_some_and(|row| row.flags & CodeRow::IS_PRIVILEGED != 0)
}

// Whether an account runs code: its code row names some.
pub fn has_code(service: AccountNumber) -> bool {
    kv_get::<CodeRow, _>(&native(KvMode::Read), &code_key(service))
        .unwrap()
        .is_some_and(|row| row.codeHash != Checksum256::default())
}

// Asks the event indexer for the merkle root of the events and writes it
// into the status row. THE SYSTEM'S OWN WRITE, and the last thing of a
// transaction: nothing of a billing service runs after it, so no code of
// one can emit an event the saved root does not cover. Nobody is charged
// for it (see `keep_untold`).
#[inline(never)]
fn save_event_merkle_root(indexer: AccountNumber) {
    let root = crate::event_indexer::EventIndexerWrapper::call_to(indexer).saveMerkle();
    let native = native(KvMode::ReadWrite);
    let mut status = kv_get::<StatusRow, _>(&native, &status_key())
        .unwrap()
        .unwrap();
    status.current.eventMerkleRoot = root;
    kv_put(&native, &status_key(), &status);
}

/// THE GAS A TRANSACTION STATES FOR THE CHECKS OF ITS CLAIMS, in the units
/// a run is counted in: what its sender is billed for them, whatever the
/// checks used (doc/consensus/claims-build.md, 4.7). It is the library's
/// reading of the header's 16 bits (`claim_gas::gas`) under the pair the
/// node held the transaction to, the one in force at the block it names
/// (`claim_gas::in_force`, by that block's number: `psibase::named_block`,
/// which reads no row). The record is read here BEFORE THE TRANSACTION'S
/// ACTIONS RUN (the figure is handed in `startTransaction`), as the node
/// read it before the transaction ran: the two agree, and an action of
/// the transaction that changes the pair changes neither reading.
///
/// A transaction with no claim states nothing: 0, and no row is read for
/// it. (A node refuses one that states a budget: `claims.md`, section 7.)
fn stated_proof_gas(tapos: &Tapos, claims: &[Claim]) -> u64 {
    if claims.is_empty() {
        return 0;
    }
    // (`check_tapos` has refused a transaction that names no block)
    let named = status()
        .head
        .as_ref()
        .and_then(|head| psibase::named_block(head.header.blockNum, tapos.refBlockIndex));
    let Some(named) = named else {
        abort_message(NO_BLOCK)
    };
    let record = kv_get::<ClaimGasRow, _>(&native(KvMode::Read), &claim_gas_key())
        .unwrap()
        .unwrap_or_default()
        .record();
    claim_gas::gas(
        claim_gas::in_force(&record, Some(named)).limit,
        tapos.claimBudget,
    )
}

/// Runs a transaction: `bytes` is the packed transaction. What its actions
/// returned, one entry per action in order; empty if none of them returned
/// anything.
///
/// `gateway`: what a node's gateway told of it (see [`check_auth`]); none
/// for a transaction of a block.
pub fn process_transaction(
    bytes: &[u8],
    speculative: bool,
    gateway: Option<&Gateway>,
) -> Vec<Vec<u8>> {
    let mut results: Vec<Vec<u8>> = Vec::new();
    // Canonical, and no members this build does not know: they would be
    // part of the transaction's id and ignored by its execution.
    let Ok(trx) = PsszView::<Transaction>::new_strict(bytes) else {
        abort_message("transaction has invalid format")
    };
    unsafe {
        // SAFETY: the caller holds `bytes` until this function returns, and
        // this function takes the reference away before it does. An abort
        // ends the instance.
        TRX_DATA = Some(std::slice::from_raw_parts(bytes.as_ptr(), bytes.len()));
        // A reading kept from an earlier transaction is not this one's
        BILLING_SERVICE = None;
        STARTED_WITH = None;
        IN_STRETCH = false;
    }
    // FIRST READING of what the execution has stored: before anything of
    // this transaction has run or written.
    let opened = open_storage_window();
    let id = sha256(bytes);

    let actions = trx.actions();
    check(!actions.is_empty(), "transaction has no actions");
    let trx_sender = sender_of(actions.get(0));
    let tapos = &psio::from_pssz_trusted::<Tapos>(trx.tapos().bytes());
    let claims = &psio::from_pssz_trusted::<Vec<Claim>>(trx.claims().bytes());

    let start_block = is_start_block(trx);
    // (from here to the end of the transaction `billing()` answers none
    // for these two)
    unsafe { UNBILLED = start_block || is_set_billing_service(trx) }
    let enforce_auth = check_tapos(&id, tapos, speculative, start_block);

    // NO TRANSACTION IS APPLIED TWICE, and that is settled HERE, check and
    // write, before anything of the transaction runs. A transaction that
    // fails takes both writes with it. The node's own start-of-block
    // transaction is neither: nothing can repeat it.
    let sequenced = tapos.flags & Tapos::SEQUENCED_FLAG != 0;
    // The sequenced transaction's first sender's auth service
    let mut first_auth_service: Option<AccountNumber> = None;
    if sequenced {
        // ONE CALL of the accounts service: it checks the sequence, stores
        // it, and answers with the auth service.
        let _system = SystemStorage::begin();
        first_auth_service =
            Some(accounts().useTxSeq(trx_sender, tapos.expiration.since_epoch().ticks() as u32));
    } else if !start_block {
        let _system = SystemStorage::begin();
        record_applied(&id, tapos);
    }

    if enforce_auth {
        arm_run_limit();
        if let Some(billing) = billing() {
            // THE START (`startTransaction`): who pays, the size, the gas
            // stated for the claims, and the block. Under the default run
            // limit, and before any code an account chose has run.
            //
            // The system's own: what a billing service stores in it is no
            // account's. (It may take the payer's fuel escrow here, and
            // bring its figures up to the block being built: it is told
            // of no block's start, and learns the block from this call.)
            let _system = SystemStorage::begin();
            let current = &status().current;
            let start = TransactionStart {
                payer: trx_sender,
                actor: trx_sender,
                netBytes: bytes.len() as u32,
                claimGas: stated_proof_gas(tapos, claims),
                blockNum: current.blockNum,
                blockTime: current.time,
            };
            unsafe { STARTED_WITH = billing_service() }
            // An answer that cannot be read fails the transaction here,
            // in the library's words: it is never taken for "no limit".
            let limits = billing.startTransaction(start);
            // THE ANSWER IS APPLIED AT ONCE: a limit it names replaces
            // the default; none leaves the default armed.
            if let Some(run_ns) = limits.runNs {
                unsafe { native_raw::setMaxCpuTime(run_ns) }
            }
            // From here to the call of `endTransaction` the service may
            // set other limits (`setTransactionLimits`).
            unsafe { IN_STRETCH = true }
        }
    }

    for (index, act) in actions.iter().enumerate() {
        let named = without_data(act);
        // (Where authority is not checked, in the node's own start of a
        // block and at a chain's boot, the action is run as the account
        // that sent it.)
        let run_as = if enforce_auth {
            let first = index == 0;
            check_sender(
                &named,
                claims,
                first,
                if first { first_auth_service } else { None },
                gateway,
            )
        } else {
            named.sender
        };

        set_frame(Some(Frame {
            service: named.service,
            owner: None,
        }));
        unsafe { OWNER_ENTRY = is_owner_entry(&named) }
        let result = call_or_abort(
            run_as,
            named.service,
            named.method,
            act.rawData().bytes(),
            0,
        );
        set_frame(None);
        if !result.is_empty() {
            results.resize(index + 1, Vec::new());
            results[index] = result;
        }
        // A READING AFTER EACH ROOT ACTION: what it stored is settled for
        // its own net.
        let stored = close_root_action();
        unsafe { STORED_BY_ACTION.push(stored) };
    }
    if !results.is_empty() {
        results.resize(actions.len(), Vec::new());
    }

    // The last action has returned: the window is closed. The callbacks
    // below and the end of the transaction are the system's.
    let (mut system_stored, closed_at) = close_storage_window();

    // Who is told it was applied: see announce_applied
    unsafe {
        APPLIED_ID = id;
        APPLIED_SENDERS.clear();
        for act in actions.iter() {
            let sender = sender_of(act);
            if sender.value != 0 {
                APPLIED_SENDERS.push(sender);
            }
        }
    }

    // (onTransaction: 0)
    if let Some(callbacks) = CallbacksTable::read_write().get_index_pk().get(&0u32) {
        for act in &callbacks.actions {
            call_action(act);
        }
    }

    // THE END (`endTransaction`), with the billing service that is named
    // NOW: an action of the transaction may have set the service, or
    // another, or none. A boot's transaction is ended too, though it was
    // never started. `told` is the last reading that service is told of:
    // the one taken before its end is called.
    let mut told: Option<StorageUsage> = None;
    if let Some(billing) = billing() {
        // What nobody was told of yet (`StartBytesTable`): handed on
        // here, with the system's bytes. The row is taken away before the
        // reading, which so holds its removal.
        let untold = take_untold();
        // THE LAST READING BEFORE THE END. What the system stored after
        // the window, up to here: on the capacity curve, and nobody's
        // charge.
        let reading = kv_get_storage_usage();
        add(&mut system_stored, since(reading, closed_at));
        add(&mut system_stored, untold);
        // THE SERVICES THAT RAN: the node's own count of the accounts
        // this execution has called so far (gofractally/psibase#3275),
        // asked ONCE a transaction and only here, where a billing service
        // is named. Nothing is written for it and nothing is kept. (Each
        // service whose code ran in the transaction's own run mode, once:
        // this one, the auth services and the billing service's start
        // among them. What the end itself calls is not in it.)
        let called = get_called_services();
        // THE CLOCK, only where this same service was started in this
        // transaction: where it was not, nobody is billed for the run,
        // the clock is not read, and no answer of it is recorded in the
        // block. (Read last: what is above is part of the time billed.)
        let started = started_with().is_some() && started_with() == billing_service();
        let cpu_ns = if started {
            cpu_limit::Wrapper::rpc().getCpuTime().ticks() as u64
        } else {
            0
        };
        // The stretch of `setTransactionLimits` ends with this call.
        unsafe { IN_STRETCH = false }
        billing.endTransaction(TransactionUsage {
            cpuNs: cpu_ns,
            systemStored: system_stored,
            storedByAction: unsafe { STORED_BY_ACTION.clone() },
            calledServices: called,
        });
        // THE END IS THE LAST CALL OF A TRANSACTION: no reading follows it
        // and nobody is called. What the end itself stored is nobody's
        // charge, and is told with the next end (below).
        told = Some(reading);
    }

    // THE ROOT OF THE EVENT TREE IS SAVED LAST: after the end, so that an
    // event of the proven kind a billing service emitted while it settled
    // is under the root, and after everything of the billing service, so
    // that none of its code can run into the refusal of an event emitted
    // after the save.
    if let Some(indexer) = EventIndexerTable::read_write().get_index_pk().get(&()) {
        save_event_merkle_root(indexer.service);
    }

    // What was stored after the last reading the billing service was
    // told (what its end stored, and the save): kept for the next end,
    // which hands it on in `systemStored`. And all of the node's own
    // transaction at a block's start, which told no billing service
    // anything.
    if let Some(told) = told {
        keep_untold(told);
    } else if start_block {
        keep_untold(opened);
    }

    unsafe {
        TRX_DATA = None;
        UNBILLED = false;
        STARTED_WITH = None;
        IN_STRETCH = false;
        if let Some(account) = REMAINING_WORK.first() {
            abort_message(&format!("Work not completed: {}", account));
        }
    }
    results
}
