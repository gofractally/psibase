//! What the instance holds for the transaction it runs, and the
//! transaction itself: its header, its record, the checks of authority,
//! what it stored, its settlement.

use crate::tables::*;
use psibase::services::transact::auth_interface::{
    AuthWrapper, FIRST_AUTH_FLAG, GATEWAY_FLAG, READ_ONLY_FLAG,
};
use psibase::services::transact::Gateway;
use psibase::services::{accounts, cpu_limit, events, virtual_server};
use psibase::*;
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
// (`psibase::services::virtual_server`), sent to the account of the row:
// the same calls with the same arguments whichever account that is.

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
pub fn billing() -> Option<virtual_server::Actions<ServiceCaller>> {
    if unsafe { UNBILLED } {
        return None;
    }
    billing_service().map(virtual_server::Wrapper::call_to)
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
/// set, may set another limit after this, for the transaction it is told
/// the payer of; the limit set last holds.
fn arm_run_limit() {
    unsafe { native_raw::setMaxCpuTime(run_limit()) }
}

/// What `setBillingService` does once it has taken the row away.
pub fn no_billing_service() {
    unsafe { BILLING_SERVICE = Some(None) }
}

/// What `setBillingService` does once it has written the row that names
/// `service`: THE FIRST CALL of a billing service, and THE READING it is
/// told from.
pub fn start_billing(service: AccountNumber) {
    // (before the call: asked from inside its start who bills, the
    // service is told its own account)
    unsafe { BILLING_SERVICE = Some(Some(service)) }
    // The start action of the billing interface. If it aborts, this
    // action does, and nothing of it is kept: no service is named that
    // did not start.
    virtual_server::Wrapper::call_to(service).startBilling();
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
//            own account: every call made to the billing service there
//            (`prestartTx`, `setBillableAcc`, `useNetSys`), the record of
//            the transaction, and what the billing service brackets
//            itself (`systemWrite`).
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
        if WINDOW.sections > 0 {
            // A span the billing service has open is the system's up to
            // here, and goes on.
            add(&mut WINDOW.system, since(now, WINDOW.section_start));
            WINDOW.section_start = now;
        }
        let user = since(
            since(now, WINDOW.action_start),
            since(WINDOW.system, WINDOW.action_system),
        );
        WINDOW.action_start = now;
        WINDOW.action_system = WINDOW.system;
        user
    }
}

pub fn begin_system_storage() {
    unsafe {
        let first = WINDOW.sections == 0;
        WINDOW.sections = WINDOW.sections.wrapping_add(1);
        if first && WINDOW.open {
            WINDOW.section_start = kv_get_storage_usage();
        }
    }
}

pub fn end_system_storage() {
    unsafe {
        check(WINDOW.sections > 0, "no system write is active");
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
// stored in it, and the reading it closed at. A span the billing service
// left open is closed with it.
fn close_storage_window() -> (StorageUsage, StorageUsage) {
    unsafe {
        let now = kv_get_storage_usage();
        if WINDOW.sections > 0 {
            add(&mut WINDOW.system, since(now, WINDOW.section_start));
        }
        let system = WINDOW.system;
        WINDOW = CLOSED;
        (system, now)
    }
}

// ---------------------------------------------------------------------
// THE BYTES OF BLOCKS' STARTS (gofractally/psibase#3478; see
// `StartBytesTable`). No billing service is called in the node's own
// transaction at a block's start, so what that transaction stored is kept
// in a row and handed on with the settlement of the next transaction that
// is settled.

/// KEEPS what the node's own transaction stored, at its very end:
/// `opened` is the reading the transaction began at. Only where a billing
/// service is named, and only where something was stored net.
///
/// THE ROW'S OWN BYTES ARE IN WHAT IT HOLDS. Where this makes the row, the
/// row is counted like any other, and that is read and written into it
/// (the second write is of a row that is there and keeps its size, so
/// nothing follows it). The settlement that takes the row away counts its
/// removal, so the two meet and the service is told what the starts
/// stored, to the byte.
fn keep_start_bytes(opened: StorageUsage) {
    if billing_service().is_none() {
        return;
    }
    let stored = since(kv_get_storage_usage(), opened);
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

/// HANDS ON what the row holds, and takes the row away: for the
/// settlement of the transaction being run, before the reading that
/// settlement is given (the removal of the row is in that reading).
/// Nothing where no row is.
fn take_start_bytes() -> StorageUsage {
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
pub fn drop_start_bytes() {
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
static mut TRX_DATA: Option<Vec<u8>> = None;

pub fn transaction_bytes() -> Option<&'static [u8]> {
    unsafe { TRX_DATA.as_deref() }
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

// The senders of the top-level actions of the transaction being processed,
// one entry per action in action order (an account as often as it sent),
// and the transaction's id
static mut APPLIED_SENDERS: Vec<AccountNumber> = Vec::new();
static mut APPLIED_ID: Checksum256 = [0; 32];

pub fn take_applied() -> (Vec<AccountNumber>, Checksum256) {
    unsafe { (std::mem::take(&mut APPLIED_SENDERS), APPLIED_ID) }
}

// ---------------------------------------------------------------------

fn is_start_block(trx: &Transaction) -> bool {
    trx.actions.len() == 1
        && trx.actions[0].sender.value == 0
        && trx.actions[0].service == TRANSACT
        && trx.actions[0].method == MethodNumber::from("startBlock")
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
fn is_set_billing_service(trx: &Transaction) -> bool {
    trx.actions.len() == 1
        && trx.actions[0].sender == TRANSACT
        && trx.actions[0].service == TRANSACT
        && trx.actions[0].method == MethodNumber::from("setBillingService")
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
    let expiration = tapos.expiration.since_epoch().ticks();

    check(
        tapos.flags & !Tapos::VALID_FLAGS == 0,
        "unsupported flags on transaction",
    );
    let sequenced = tapos.flags & Tapos::SEQUENCED_FLAG != 0;
    // Not sequenced: `expiration` is a time, and it has not passed.
    if !sequenced {
        check(
            now < seconds_as_micros(expiration),
            "transaction has expired",
        );
    }
    let mut transact_status = status_table.get_index_pk().get(&());

    let summary: Option<BlockSummary> = if speculative {
        Some(block_summary().clone()) // startBlock() might not have run
    } else {
        summary_table.get_index_pk().get(&())
    };

    let too_early =
        seconds_as_micros(expiration) > now.wrapping_add(seconds_as_micros(HASH_WINDOW_SECONDS));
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
    let auth_service = known_auth_service.unwrap_or_else(|| accounts().getAuthOf(act.sender));
    let mut flags = 0;
    if first && !read_only {
        flags |= FIRST_AUTH_FLAG;
        if let Some(billing) = billing() {
            // The system's own: the payer's fuel escrow may be taken here
            // and its credit row made. The check of authority below is
            // not: it runs code the account chose.
            let _system = SystemStorage::begin();
            billing.setBillableAcc(act.sender);
        }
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

// Asks the event indexer for the merkle root of the events and writes it
// into the status row. THE SYSTEM'S OWN WRITE, after the transaction was
// settled: nobody is charged for it.
#[inline(never)]
fn save_event_merkle_root(indexer: AccountNumber) {
    let root = events::Wrapper::call_to(indexer).saveMerkle();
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
/// which reads no row). The record is read here, at the end of the
/// transaction, and the node read it before the transaction ran: the two
/// agree, because a transaction of the block that changes the pair names
/// an earlier block and is held to the pair before by both (4.2).
///
/// A transaction with no claim states nothing: 0, and no row is read for
/// it. (A node refuses one that states a budget: `claims.md`, section 7.)
fn stated_proof_gas(trx: &Transaction) -> u64 {
    if trx.claims.is_empty() {
        return 0;
    }
    // (`check_tapos` has refused a transaction that names no block)
    let named = status()
        .head
        .as_ref()
        .and_then(|head| psibase::named_block(head.header.blockNum, trx.tapos.refBlockIndex));
    let Some(named) = named else {
        abort_message(NO_BLOCK)
    };
    let record = kv_get::<ClaimGasRow, _>(&native(KvMode::Read), &claim_gas_key())
        .unwrap()
        .unwrap_or_default()
        .record();
    claim_gas::gas(
        claim_gas::in_force(&record, Some(named)).limit,
        trx.tapos.claimBudget,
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
    let Ok(trx) = exact_pssz::<Transaction>(bytes) else {
        abort_message("transaction has invalid format")
    };
    unsafe {
        TRX_DATA = Some(bytes.to_vec());
        // A reading kept from an earlier transaction is not this one's
        BILLING_SERVICE = None;
    }
    // FIRST READING of what the execution has stored: before anything of
    // this transaction has run or written.
    let opened = open_storage_window();
    let id = sha256(bytes);

    check(!trx.actions.is_empty(), "transaction has no actions");
    let trx_sender = trx.actions[0].sender;
    let tapos = &trx.tapos;
    let claims = &trx.claims;

    let start_block = is_start_block(&trx);
    // (from here to the end of the transaction `billing()` answers none
    // for these two)
    unsafe { UNBILLED = start_block || is_set_billing_service(&trx) }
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
            // The system's own, like every call of the interface made
            // inside the window: what a billing service stores in one is
            // no account's. (It may bring its figures up to the block
            // being built here, in the first call a block makes of it.)
            let _system = SystemStorage::begin();
            billing.prestartTx(trx_sender);
        }
    }

    for (index, act) in trx.actions.iter().enumerate() {
        if enforce_auth {
            let first = index == 0;
            check_auth(
                act,
                claims,
                first,
                false,
                if first { first_auth_service } else { None },
                gateway,
            );

            // Anything that could be billed should be done after first
            // auth, because first auth may set a billable subaccount on
            // the billing service.
            if first {
                if let Some(billing) = billing() {
                    // The system's own (an escrow may be taken here too)
                    let _system = SystemStorage::begin();
                    billing.useNetSys(act.sender, bytes.len() as u64);
                }
            }
        }

        let result = call_action(act);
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
        results.resize(trx.actions.len(), Vec::new());
    }

    // The last action has returned: the window is closed. The record of
    // the transaction below, the callbacks and settlement are the
    // system's.
    let (mut system_stored, closed_at) = close_storage_window();
    let mut window_end = closed_at;

    // Who is told it was applied: see announce_applied
    unsafe {
        APPLIED_ID = id;
        APPLIED_SENDERS.clear();
        for act in &trx.actions {
            if act.sender.value != 0 {
                APPLIED_SENDERS.push(act.sender);
            }
        }
    }

    // (onTransaction: 0)
    if let Some(callbacks) = CallbacksTable::read_write().get_index_pk().get(&0u32) {
        for act in &callbacks.actions {
            call_action(act);
        }
    }

    // (read here and not before: an action of the transaction may have
    // set the service, or another, or none)
    if let Some(billing) = billing() {
        // What blocks' starts stored since a transaction was last settled
        // (`StartBytesTable`): handed on here, with the system's bytes.
        // The row is taken away before the reading, which so holds its
        // removal.
        let of_starts = take_start_bytes();
        // What the system stored after the window, up to here: on the
        // capacity curve, and nobody's charge.
        window_end = kv_get_storage_usage();
        add(&mut system_stored, since(window_end, closed_at));
        add(&mut system_stored, of_starts);
        if enforce_auth {
            // (worked out first: reading it is part of the time billed)
            let proof_gas = stated_proof_gas(&trx);
            let cpu = cpu_limit::Wrapper::rpc().getCpuTime();
            billing.useCpuSys(trx.actions[0].sender, cpu.ticks() as u64, proof_gas);
        }
        // ONE settlement of the transaction, storage included.
        let by_action = unsafe { STORED_BY_ACTION.clone() };
        billing.finishTx(by_action, system_stored);
    }

    if let Some(indexer) = EventIndexerTable::read_write().get_index_pk().get(&()) {
        // One more sync of the event indexer, for the events settlement
        // emitted.
        save_event_merkle_root(indexer.service);
    }

    // What was stored after the reading settlement was given. Nobody's
    // charge; told to the billing service only when there is a net.
    if let Some(billing) = billing() {
        let tail = since(kv_get_storage_usage(), window_end);
        if tail.objectiveAdded != tail.objectiveRemoved {
            billing.sysStored(tail);
        }
    }

    // The node's own transaction at a block's start told no billing
    // service anything: what it stored is kept for the next settlement.
    if start_block {
        keep_start_bytes(opened);
    }

    unsafe {
        TRX_DATA = None;
        UNBILLED = false;
        if let Some(account) = REMAINING_WORK.first() {
            abort_message(&format!("Work not completed: {}", account));
        }
    }
    results
}
