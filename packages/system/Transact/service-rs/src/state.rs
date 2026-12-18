//! What the instance holds for the transaction it runs, and the
//! transaction itself: its header, its record, the checks of authority,
//! what it stored, its settlement.

use crate::tables::*;
use psibase::services::transact::auth_interface::{
    AuthWrapper, FIRST_AUTH_FLAG, OWNER_FLAG, READ_ONLY_FLAG,
};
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
const MAX_UI_EVENT_AUDIENCE: usize = 64;
const NO_BLOCK: &str = "transaction references non-existing block";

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

fn vserver() -> virtual_server::Actions<ServiceCaller> {
    virtual_server::Wrapper::call()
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
        let mut summary =
            BlockSummaryTable::read()
                .get_index_pk()
                .get(&())
                .unwrap_or(BlockSummary {
                    blockSuffixes: [0; 256],
                    blockNum: 0,
                });
        // In startBlock and in a query this update has not been done yet;
        // elsewhere it is safe to repeat.
        let stat = optional_status();
        if let Some(head) = stat.as_ref().and_then(|stat| stat.head.as_ref()) {
            let id = &head.blockId;
            let suffix = u32::from_le_bytes([id[28], id[29], id[30], id[31]]);
            let block_num = head.header.blockNum;
            summary.blockSuffixes[(block_num & 0x7f) as usize] = suffix;
            if block_num & 0x1fff == 0 {
                summary.blockSuffixes[(((block_num >> 13) | 0x80) & 0xff) as usize] = suffix;
            }
        }
        if let Some(stat) = stat {
            summary.blockNum = stat.current.blockNum;
        }
        SUMMARY = Some(summary);
        SUMMARY.as_ref().unwrap()
    }
}

/// Tapos information for the head block
pub fn head_tapos() -> (u8, u32) {
    match optional_status()
        .as_ref()
        .and_then(|stat| stat.head.as_ref())
    {
        Some(head) => {
            let index = (head.header.blockNum & 0x7f) as u8;
            (index, block_summary().blockSuffixes[index as usize])
        }
        // Usable for transactions in the genesis block
        None => (0, 0),
    }
}

// ---------------------------------------------------------------------
// Whether resource monitoring is on, as read once in this transaction:
// each reading is a call to open the table, which a traced transaction
// records. Only `resMonitoring` changes the row, and it sets this.

static mut RES_MONITORING: Option<bool> = None;

pub fn res_monitoring_enabled() -> bool {
    unsafe {
        if RES_MONITORING.is_none() {
            let config = ResMonitoringConfigTable::read_write()
                .get_index_pk()
                .get(&());
            RES_MONITORING = Some(config.is_some_and(|config| config.enabled));
        }
        RES_MONITORING.unwrap()
    }
}

pub fn res_monitoring_set(enable: bool) {
    unsafe {
        RES_MONITORING = Some(enable);
        // Monitoring starts here: what the transaction stored before is
        // not told at its settlement (the resource service has just
        // counted the whole database).
        if enable && WINDOW.open {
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
//            own account.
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

fn open_storage_window() {
    unsafe {
        WINDOW = CLOSED;
        WINDOW.open = true;
        WINDOW.start = kv_get_storage_usage();
        WINDOW.action_start = WINDOW.start;
        STORED_BY_ACTION.clear();
    }
}

// A root action has returned: what it stored, less the system's spans
// inside it. The next root action begins at this reading.
fn close_root_action() -> StorageUsage {
    unsafe {
        let now = kv_get_storage_usage();
        if WINDOW.sections > 0 {
            // A span the resource service has open is the system's up to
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
// stored in it, and the reading it closed at. A span the resource service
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

// ---------------------------------------------------------------------
// THE TWO AUTHORITIES OF AN ACCOUNT (gofractally/psibase#2593), and which
// of them an action is for. Held here, in one place.

// A row of the accounts service's owner table (its table 3), as
// `AccountOwner` of Accounts.hpp
#[derive(psio::PsszPack, psio::PsszUnpack)]
struct AccountOwner {
    #[allow(dead_code)]
    account: AccountNumber,
    authService: AccountNumber,
}
const ACCOUNTS_OWNER_TABLE: u16 = 3;

/// One read of the accounts service's owner table: a row only where an
/// owner is set. Opened by this service itself: it is privileged, and the
/// row is another service's.
pub fn owner_row_of(account: AccountNumber) -> Option<AccountNumber> {
    let table = KvHandle::open_direct(
        DbId::Service,
        &psio::to_key(&(accounts::SERVICE, ACCOUNTS_OWNER_TABLE)),
        KvMode::Read,
    );
    kv_get::<AccountOwner, _>(&table, &(0u8, account))
        .unwrap()
        .map(|row| row.authService)
}

/// THE OWNER-LEVEL ACTIONS of an account, when it is the sender. Told
/// from the action and the account's manager alone, which the account's
/// row gives: no read of the owner row.
///   1. accounts::setManager
///   2. accounts::setOwner
///   3. transact::runAs
///   4. any action sent to the account's manager
///   5. any action sent to setcode: an account's code speaks as the
///      account, so setting it (or consenting to it, or staging it) is its
///      owner's
/// (An action sent to the account's OWNER, where that is another service,
/// is not told here: that service asks `authorizedAsOwner`.)
///
/// `service` and `method` may be the pattern of a consent (`allowedActions`
/// of runAs), where the null name stands for any: a pattern that COVERS an
/// owner-level action is owner-level.
pub fn is_owner_level(
    manager: AccountNumber,
    service: AccountNumber,
    method: MethodNumber,
) -> bool {
    if service.value == 0 {
        return true;
    }
    if service == accounts::SERVICE {
        if method.value == 0 || method == method!("setManager") || method == method!("setOwner") {
            return true;
        }
    } else if service == TRANSACT {
        if method.value == 0 || method == method!("runAs") {
            return true;
        }
    } else if service == account!("setcode") {
        return true;
    }
    service == manager
}

/// THE AUTHORITY THE ACTION NOW RUNNING WAS LET THROUGH BY: the top-level
/// action of the transaction, or the action of the innermost `runAs`. In
/// this instance's memory, for `authorizedAsOwner`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ApprovedBy {
    /// Neither of the two below
    Other,
    /// The sender's manager, asked as a manager, and the owner row was not
    /// read: it is the owner too if the account has no owner row.
    Manager,
    /// The sender's owner: asked with the owner flag, or through its
    /// `isAuthSys` for an owner-level action or after the manager's no, or
    /// the manager of an account known to have no owner row.
    Owner,
}

#[derive(Clone, Copy)]
pub struct RunningAuthority {
    pub sender: AccountNumber,
    pub service: AccountNumber,
    pub by: ApprovedBy,
}

/// No action runs: nobody's authority is in force.
pub const NOBODY: RunningAuthority = RunningAuthority {
    sender: AccountNumber::new(0),
    service: AccountNumber::new(0),
    by: ApprovedBy::Other,
};

static mut RUNNING_AUTHORITY: RunningAuthority = NOBODY;

pub fn running_authority() -> RunningAuthority {
    unsafe { RUNNING_AUTHORITY }
}

pub fn set_running_authority(authority: RunningAuthority) {
    unsafe { RUNNING_AUTHORITY = authority }
}

/// Aborts unless the sender is a privileged service.
pub fn check_privileged_sender() {
    let code = kv_get::<CodeRow, _>(&native(KvMode::Read), &code_key(get_sender())).unwrap();
    check(
        code.is_some_and(|code| code.flags & CodeRow::IS_PRIVILEGED != 0),
        "operation requires a privileged service",
    );
}

// The consents of runAs in force: (the account acted as, the service that
// may act as it, the service and the method it may call), how many times
// each was given, and how many of those with the account's owner's
// authority: a consent given with the manager's alone covers no
// owner-level action. An entry stays when its counts return to 0.
static mut RUN_AS: BTreeMap<(u64, u64, u64, u64), (u32, u32)> = BTreeMap::new();

/// Whether a consent in force covers the action, and whether one given
/// with the owner's authority does. `owner_level`: the action is
/// owner-level, and only a consent of the owner's covers it.
pub fn run_as_matches(
    sender: AccountNumber,
    requester: AccountNumber,
    service: AccountNumber,
    method: MethodNumber,
    owner_level: bool,
) -> (bool, bool) {
    let mut matched = false;
    let mut by_owner = false;
    unsafe {
        for (key, (count, owner_count)) in RUN_AS
            .range((sender.value, requester.value, 0, 0)..)
            .take_while(|(key, _)| key.0 == sender.value && key.1 == requester.value)
        {
            if (key.2 == 0 || key.2 == service.value) && (key.3 == 0 || key.3 == method.value) {
                if *owner_count != 0 {
                    matched = true;
                    by_owner = true;
                } else if *count != 0 && !owner_level {
                    matched = true;
                }
            }
        }
    }
    (matched, by_owner)
}

pub fn run_as_count(
    sender: AccountNumber,
    authorized: AccountNumber,
    allowed: &ServiceMethod,
    by: i32,
    by_owner: bool,
) {
    unsafe {
        let counts = RUN_AS
            .entry((
                sender.value,
                authorized.value,
                allowed.service.value,
                allowed.method.value,
            ))
            .or_insert((0, 0));
        counts.0 = counts.0.wrapping_add(by as u32);
        if by_owner {
            counts.1 = counts.1.wrapping_add(by as u32);
        }
    }
}

// The accounts the transaction being processed is applied as, and its id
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
            tapos.refBlockIndex == 0 && tapos.refBlockSuffix == 0,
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
        // The long form names one block in 8,192 and would give a lifetime
        // of days: not for a sequenced transaction.
        check(
            tapos.refBlockIndex & 0x80 == 0,
            "a sequenced transaction must name one of the last 128 blocks",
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
        check(
            tapos.refBlockIndex == 0 && tapos.refBlockSuffix == 0,
            NO_BLOCK,
        );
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
    } else if let Some(summary) = &summary {
        let Some(head) = &stat.head else {
            abort_message(NO_BLOCK)
        };
        let head_num = head.header.blockNum;
        // The index names a block that exists: the first block is number
        // 2, so index i is in use once block 2 + ((i - 2) mod 128) is the
        // head or below it. (The subtractions wrap, as they always have.)
        let index = (tapos.refBlockIndex as u32).wrapping_sub(2) & 0x7f;
        if tapos.refBlockIndex & 0x80 != 0 {
            check(index <= (head_num >> 13).wrapping_sub(2), NO_BLOCK);
        } else {
            check(index <= head_num.wrapping_sub(2), NO_BLOCK);
        }
        check(
            tapos.refBlockSuffix == summary.blockSuffixes[tapos.refBlockIndex as usize],
            NO_BLOCK,
        );

        // A sequenced transaction lives as long as its reference block is
        // recent.
        if sequenced
            && (head_num.wrapping_sub(tapos.refBlockIndex as u32) & 0x7f)
                > SEQUENCED_LIFETIME_BLOCKS
        {
            abort_message(&format!(
                "transaction's reference block is more than {} blocks old",
                SEQUENCED_LIFETIME_BLOCKS
            ));
        }
    } else {
        check(
            tapos.refBlockIndex == 0 && tapos.refBlockSuffix == 0,
            NO_BLOCK,
        );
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
/// Returns who let the action through: the owner (asked with the owner
/// flag) or the manager.
pub fn check_auth(
    act: &Action,
    claims: &[Claim],
    first: bool,
    read_only: bool,
    known_auth_service: Option<AccountNumber>,
) -> ApprovedBy {
    // The sender's manager: from the account's row, read by the call that
    // gave `known_auth_service` or by this one.
    let manager = known_auth_service.unwrap_or_else(|| accounts().getAuthOf(act.sender));
    let owner_level = is_owner_level(manager, act.service, act.method);
    let mut flags = 0;
    if first && !read_only {
        flags |= FIRST_AUTH_FLAG;
        if res_monitoring_enabled() {
            // The system's own: the payer's fuel escrow may be taken here
            // and its credit row made. The check of authority below is
            // not: it runs code the account chose.
            let _system = SystemStorage::begin();
            vserver().setBillableAcc(act.sender);
        }
    }
    if read_only {
        flags |= READ_ONLY_FLAG;
    }
    // This can execute user defined code, so we must set the timer first
    let ask = |auth_service: AccountNumber, flags: u32| {
        AuthWrapper::call_to(auth_service).checkAuthSys(
            flags,
            act.sender,
            ServiceMethod {
                service: act.service,
                method: act.method,
            },
            claims.to_vec(),
        )
    };
    // THE ORDER OF ASKING (gofractally/psibase#2593).
    //
    // An owner-level action (told with no read): the manager is not asked.
    // The owner row is read to know whom to ask: the owner, or the
    // manager's service where no owner is set, with the owner flag.
    //
    // Any other action: the manager, with NO read of the owner row. Only
    // if it says no is the owner row read, and the owner, if there is one,
    // asked with the owner flag.
    let mut by = ApprovedBy::Manager;
    let authorized = if owner_level {
        by = ApprovedBy::Owner;
        ask(
            owner_row_of(act.sender).unwrap_or(manager),
            flags | OWNER_FLAG,
        )
    } else if ask(manager, flags) {
        true
    } else if let Some(owner) = owner_row_of(act.sender) {
        by = ApprovedBy::Owner;
        ask(owner, flags | OWNER_FLAG)
    } else {
        false
    };
    if !authorized {
        abort_message(&format!(
            "Authorization for {} -> {}::{} failed",
            act.sender, act.service, act.method
        ));
    }
    by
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

/// Runs a transaction: `bytes` is the packed transaction. What its actions
/// returned, one entry per action in order; empty if none of them returned
/// anything.
pub fn process_transaction(bytes: &[u8], speculative: bool) -> Vec<Vec<u8>> {
    let mut results: Vec<Vec<u8>> = Vec::new();
    // Canonical, and no members this build does not know: they would be
    // part of the transaction's id and ignored by its execution.
    let Ok(trx) = exact_pssz::<Transaction>(bytes) else {
        abort_message("transaction has invalid format")
    };
    unsafe {
        TRX_DATA = Some(bytes.to_vec());
        // A reading kept from an earlier transaction is not this one's
        RES_MONITORING = None;
    }
    // FIRST READING of what the execution has stored: before anything of
    // this transaction has run or written.
    open_storage_window();
    let id = sha256(bytes);

    check(!trx.actions.is_empty(), "transaction has no actions");
    let trx_sender = trx.actions[0].sender;
    let tapos = &trx.tapos;
    let claims = &trx.claims;

    let start_block = is_start_block(&trx);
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

    if enforce_auth && res_monitoring_enabled() {
        vserver().prestartTx(trx_sender);
    }

    for (index, act) in trx.actions.iter().enumerate() {
        // WHILE AN ACTION'S AUTHORITY IS CHECKED, AND BETWEEN ACTIONS, NOBODY
        // IS ANYBODY'S OWNER: the authority is in force for the action's
        // own run and no longer. (No check of authority: every action runs
        // as its sender's owner.)
        set_running_authority(NOBODY);
        let mut by = ApprovedBy::Owner;
        if enforce_auth {
            let first = index == 0;
            by = check_auth(
                act,
                claims,
                first,
                false,
                if first { first_auth_service } else { None },
            );
        }
        if enforce_auth {
            let first = index == 0;

            // Anything that could be billed should be done after first
            // auth, because first auth may set a billable subaccount on
            // the VirtualServer.
            if first && res_monitoring_enabled() {
                // The system's own (an escrow may be taken here too)
                let _system = SystemStorage::begin();
                vserver().useNetSys(act.sender, bytes.len() as u64);
            }
        }

        set_running_authority(RunningAuthority {
            sender: act.sender,
            service: act.service,
            by,
        });
        let result = call_action(act);
        set_running_authority(NOBODY);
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
            if act.sender.value != 0
                && APPLIED_SENDERS.len() < MAX_UI_EVENT_AUDIENCE
                && !APPLIED_SENDERS.contains(&act.sender)
            {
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

    if res_monitoring_enabled() {
        // What the system stored after the window, up to here: on the
        // capacity curve, and nobody's charge.
        window_end = kv_get_storage_usage();
        add(&mut system_stored, since(window_end, closed_at));
        if enforce_auth {
            let cpu = cpu_limit::Wrapper::rpc().getCpuTime();
            vserver().useCpuSys(trx.actions[0].sender, cpu.ticks() as u64);
        }
        // ONE settlement of the transaction, storage included.
        let by_action = unsafe { STORED_BY_ACTION.clone() };
        vserver().finishTx(by_action, system_stored);
    }

    if let Some(indexer) = EventIndexerTable::read_write().get_index_pk().get(&()) {
        // One more sync of the event indexer, for the events settlement
        // emitted.
        save_event_merkle_root(indexer.service);
    }

    // What was stored after the reading settlement was given. Nobody's
    // charge; told to the resource service only when there is a net.
    if res_monitoring_enabled() {
        let tail = since(kv_get_storage_usage(), window_end);
        if tail.objectiveAdded != tail.objectiveRemoved {
            vserver().sysStored(tail);
        }
    }

    unsafe {
        TRX_DATA = None;
        if let Some(account) = REMAINING_WORK.first() {
            abort_message(&format!("Work not completed: {}", account));
        }
    }
    results
}
